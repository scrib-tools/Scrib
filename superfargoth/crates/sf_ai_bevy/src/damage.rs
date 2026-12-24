//! Damage as a perception stimulus (`MA15b`; ai.md "Stimuli" Damage, "Tier 2 sight": damage, noise
//! or notify force a check next tick). The host writes one [`AiDamaged`] per hurt actor (a weapon
//! hit, a spell, a trap); [`apply_damage`] turns it into `Stimulus::Damage` on the victim's
//! [`AiAwareness`] the same tick and forces its [`AiSightTimer`], so it looks for its attacker on
//! the next tick instead of on its stagger.
//!
//! - **Who**: `by` maps to a percept target through its [`Perceivable`] (the player body) or its
//!   [`AiActor`] key (an NPC); an unknown or missing source only wakes the victim (no entry).
//! - **Where**: the attacker's last-known position is its feet ([`PerceivablePose`], else its
//!   [`Mover`]); a source with neither is placed at the message's `at` (the hit point).
//! - **Order**: [`AiPerceptionSystems::Damage`], after [`AiPerceptionSystems::Hearing`] and not tied to
//!   `ControllerSystems::Drive`: the host orders it after whatever writes the damage (combat's hit
//!   messages run after the mover), so a hit is perceived on the tick it lands. Every tier and a
//!   `Dormant` actor take it: damage is an event, always perceived (ai.md "Tiers and budget").
//! - Combat never depends on the AI: the game's bridge reads its hit messages and writes these.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai::{PerceptTarget, Stimulus};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;

use crate::AiActor;
use crate::perception::{AiAwareness, AiEffectivePerception, AiPerceptionSettings, AiSightTimer, Perceivable, PerceivablePose};
use crate::sight::{AiPerceptClock, AiPerceptionSystems};

/// An actor was hurt (module docs).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct AiDamaged {
    /// The hurt actor (needs [`AiAwareness`] to perceive it).
    pub victim: Entity,
    /// Who did it (the blamed entity: the attacker for a weapon hit), if anyone.
    pub by: Option<Entity>,
    /// Where it landed (the attacker's position when it has none of its own).
    pub at: WorldPos,
    /// The harm as a fraction of the victim's max health (`AI15a2`: the hostility's threat); 0 when the host
    /// doesn't know it.
    pub harm: f32,
}

/// Who `by` is to perception: its [`Perceivable`] target (the player body), else its [`AiActor`] key (an NPC).
pub(crate) fn source_target(perceivable: Option<&Perceivable>, actor: Option<&AiActor>) -> Option<PerceptTarget> {
    perceivable.map(|p| p.target).or_else(|| actor.map(|a| PerceptTarget::Actor(a.0)))
}

/// Adds [`AiDamaged`] and [`apply_damage`] in [`AiPerceptionSystems::Damage`] (called by the sight plugin).
pub(crate) fn add(app: &mut App) {
    app.add_message::<AiDamaged>()
        .configure_sets(FixedUpdate, AiPerceptionSystems::Damage.in_set(crate::AiThinkSystems).after(AiPerceptionSystems::Hearing))
        .add_systems(FixedUpdate, apply_damage.in_set(AiPerceptionSystems::Damage).run_if(crate::rest::any::<AiDamaged>));
}

/// This tick's [`AiDamaged`] as `Stimulus::Damage`, then a forced sight check (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
pub fn apply_damage(
    settings: Res<AiPerceptionSettings>,
    clock: Res<AiPerceptClock>,
    mut damaged: MessageReader<AiDamaged>,
    mut victims: Query<(&mut AiAwareness, &mut AiSightTimer, Option<&AiEffectivePerception>)>,
    sources: Query<(Option<&Perceivable>, Option<&AiActor>, Option<&PerceivablePose>, Option<&Mover>)>,
) {
    let now = clock.clock();
    for d in damaged.read() {
        let Ok((mut meter, mut timer, eff)) = victims.get_mut(d.victim) else { continue };
        let source = d.by.filter(|&by| by != d.victim).and_then(|by| sources.get(by).ok());
        let by = source.and_then(|(p, a, _, _)| source_target(p, a));
        let at = source
            .and_then(|(_, _, pose, mover)| pose.map(|p| p.feet).or_else(|| mover.map(|m| m.loco.position)))
            .unwrap_or(d.at);
        let cfg = eff.map_or(&settings.awareness, |e| &e.0.cfg);
        let _ = meter.0.apply(cfg, &Stimulus::Damage { by, at }, now);
        timer.0.force();
    }
}
