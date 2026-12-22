//! Script fight orders: `StartCombat` and `StopCombat` as hostilities (`docs/specs/ai-adapter.md`). `mw_rpg_bevy` sends
//! one [`ScriptFight`] per call, in call order; [`apply_script_fights`] writes them into [`AiHostilities`] before the
//! combat decision of the tick reads it.
//!
//! - **Start**: the actor becomes hostile to the target with [`HostileReason::Script`] and knows where it is, as a blow
//!   would tell it ([`sf_ai_bevy::AiDamaged`]): whoever is spoken to may be looking away. An actor already hostile to the
//!   target is left alone, so a script that repeats the call every tick keeps one fight.
//! - **Nobody**: a dead actor or target takes no part (`OpenMW` `apps/openmw/mwscript/aiextensions.cpp` @ 4e718b50,
//!   :499-513), nor does one without a body, nor an actor told to fight itself.
//! - **Stop**: every fight of the actor ends, on the other side too (`apps/openmw/mwmechanics/actors.cpp` @ 4e718b50,
//!   `Actors::stopCombat`, :602-616), and both forget each other: awareness left over would have the actor search for
//!   whom it was just told to leave alone. Its Fight rating may start the next one (scripts lower it with `SetFight`).
//! - **Left out**: the actor's allies do not lay down their arms with it.
//! - Tunables: none (the awareness and combat ones apply).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_log::debug;
use bevy_math::Vec3;
use sf_ai::{AwarenessBand, HostileReason, LastSeen, PerceptTarget};
use sf_ai_bevy::{
    AiActor, AiAwareness, AiCombatConfig, AiCombatSystems, AiEffectivePerception, AiHostilities, AiPerceptClock, AiPerceptionSettings,
    AiPerceptionSystems, AiSightTimer, Perceivable, PerceivablePose,
};
use sf_combat_bevy::Combatant;
use sf_coords::WorldPos;
use sf_ids::ActorKey;

use crate::fight_sight::{Body, FightSightSystems, feet};
use crate::physics::Dead;

/// A script's fight order for an actor (module docs). One message for both, so their order holds.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptFight {
    /// `StartCombat`: `actor` attacks `target`.
    Start { actor: ActorKey, target: PerceptTarget },
    /// `StopCombat`: every fight of `actor` ends.
    Stop { actor: ActorKey },
}

/// Adds the orders, before anything reads this tick's hostilities.
pub fn add(app: &mut App) {
    app.add_message::<ScriptFight>().add_systems(
        FixedUpdate,
        apply_script_fights
            .run_if(resource_exists::<AiHostilities>)
            .after(AiPerceptionSystems::Damage)
            .before(FightSightSystems)
            .before(AiCombatSystems),
    );
}

/// This tick's [`ScriptFight`]s (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn apply_script_fights(
    mut orders: MessageReader<ScriptFight>,
    settings: Res<AiPerceptionSettings>,
    clock: Res<AiPerceptClock>,
    cfg: Res<AiCombatConfig>,
    mut book: ResMut<AiHostilities>,
    mut meters: Query<(&AiActor, &mut AiAwareness, &mut AiSightTimer, Option<&AiEffectivePerception>)>,
    bodies: Query<(Option<&Perceivable>, Option<&AiActor>, Option<&PerceivablePose>, Body, Has<Dead>, Option<&Combatant>)>,
) {
    let now = clock.clock();
    // Where `who` stands, if it is here and alive.
    let alive_at = |who: PerceptTarget| -> Option<WorldPos> {
        bodies.iter().find_map(|(perceivable, actor, pose, body, dead, combatant)| {
            let is = perceivable.is_some_and(|p| p.target == who) || actor.is_some_and(|a| PerceptTarget::Actor(a.0) == who);
            let alive = !dead && !combatant.is_some_and(|c| c.fighter.dead());
            if is && alive { pose.map(|p| p.feet).or_else(|| feet(body)) } else { None }
        })
    };
    for order in orders.read() {
        match *order {
            ScriptFight::Start { actor, target } => {
                let own = PerceptTarget::Actor(actor);
                if target == own || book.hostile(actor, target) {
                    continue;
                }
                let (Some(_), Some(at)) = (alive_at(own), alive_at(target)) else {
                    debug!("script: {actor:?} can't fight {target:?}: one of them is dead or not here");
                    continue;
                };
                let Some((_, mut meter, mut timer, eff)) = meters.iter_mut().find(|(a, ..)| a.0 == actor) else {
                    debug!("script: {actor:?} can't fight {target:?}: it perceives nothing");
                    continue;
                };
                let _ = book.entry(actor).add(target, HostileReason::Script, now, &cfg.0);
                let seen = LastSeen { pos: at, tick: now.tick, velocity: Vec3::ZERO, confidence: 1.0 };
                let awareness = eff.map_or(&settings.awareness, |e| &e.0.cfg);
                let _ = meter.0.raise_to_floor(awareness, target, AwarenessBand::Alerted, seen, now);
                timer.0.force();
            }
            ScriptFight::Stop { actor } => {
                let own = PerceptTarget::Actor(actor);
                let Some(fights) = book.remove(actor) else { continue };
                for target in fights.iter().map(|h| h.target) {
                    forget(&mut meters, actor, target);
                    if let PerceptTarget::Actor(other) = target
                        && book.hostile(other, own)
                    {
                        book.entry(other).drop_target(own);
                        forget(&mut meters, other, own);
                    }
                }
            }
        }
    }
}

/// `actor` forgets `whom`.
fn forget(
    meters: &mut Query<(&AiActor, &mut AiAwareness, &mut AiSightTimer, Option<&AiEffectivePerception>)>,
    actor: ActorKey,
    whom: PerceptTarget,
) {
    if let Some((_, mut meter, ..)) = meters.iter_mut().find(|(a, ..)| a.0 == actor) {
        meter.0.forget(whom);
    }
}
