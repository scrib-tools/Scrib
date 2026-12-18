//! The fighter glue (`AI15c`; ai-combat.md "The combat root", "The C6 seam"): the combat drive's [`AiCombat`] as
//! combat's [`NpcEngage`] (whom) and [`NpcSteer`] (where to stand) on an NPC, so C6's brain (`sf_combat_bevy::npc`)
//! presses the buttons. Combat never depends on the AI; this module is the AI writing combat's seam.
//!
//! - **A walker** (a `Mover`) in an `Engage` fight within its ring radius of the target gets an [`NpcEngage`] naming
//!   the target's character: that asks the host to promote it to an action character (C17a); the walkers' own combat
//!   phase walked it there on the navmesh.
//! - **A fighter** (an action character): `Engage` = [`NpcEngage`] with the target, and an [`NpcSteer`] to the point
//!   on the line to the target at the standoff C6 asked for last tick ([`FighterIntent`]: `Close { to_m }`, `Wait {
//!   ring_m }`; before C6 said anything, the drive's ring radius). Before ring slots (AI36) the wait point is on the
//!   current line, so a waiting fighter holds its distance. `Search` = engaged with nobody, steered to the last known
//!   position; `Hold` = engaged with nobody, no steer. The steer slows inside `ai.combat.arrive_m` of its point
//!   (Reynolds' arrival: the stick is the distance over the radius, full beyond it), so a fighter at its point stands.
//! - **The drive drops** (no [`AiCombat`]): the components this module wrote go ([`AiEngaged`] marks them; an engage a
//!   test level or a script wrote is never touched), and the host may demote the fighter when it is idle.
//! - **The target**: a [`Perceivable`] body (the player) or an [`AiActor`] that is an action character, by its
//!   `CharacterId`; a target that is not a fighter (a walker) leaves the NPC engaged with nobody.
//! - **Order**: [`AiFighterSystems`], `FixedUpdate`, after [`crate::AiCombatSystems`]; combat's command step reads it on
//!   the next tick (its `ActionSystems::Command` runs before the hits the drive answers).

use std::collections::HashMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_action::CharacterId;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_ai::{CombatMethod, PerceptTarget};
use sf_combat::npc::NpcIntent;
use sf_combat_bevy::npc::{FighterIntent, NpcEngage, NpcSteer};
use sf_coords::WorldPos;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::AiActor;
use crate::body::{AiBody, loco};
use crate::combat::{AiCombat, AiCombatSystems};
use crate::perception::Perceivable;

pub const ARRIVE_M: Def<f32> = def!(float "ai.combat.arrive_m" = 0.75)
    .range(0.05, 5.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("A fighter's steer slows inside this of its point (full stick beyond, standing at it)");

/// The fighter glue's tunables (the game's catalog lists them).
pub const FIGHTER_TUNABLES: &[&dyn AnyDef] = &[&ARRIVE_M];

/// The fighter glue's values (module docs), bound from the store.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiFighterConfig {
    /// Arrival radius of a steer, m.
    pub arrive_m: f32,
}

impl Default for AiFighterConfig {
    fn default() -> Self {
        Self { arrive_m: ARRIVE_M.default_value() }
    }
}

/// The [`NpcEngage`] / [`NpcSteer`] on this entity are the AI's (module docs, "The drive drops").
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiEngaged;

/// The fighter glue on `FixedUpdate`, after [`AiCombatSystems`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiFighterSystems;

/// Adds the glue and its tunable (called by [`crate::AiConcernPlugin`] after the combat drive).
pub(crate) fn add(app: &mut App) {
    app.init_resource::<AiFighterConfig>()
        .configure_sets(FixedUpdate, AiFighterSystems.after(AiCombatSystems))
        .add_systems(FixedUpdate, engage_fighters.in_set(AiFighterSystems));
    let _ = app.add_tunable(&ARRIVE_M).bind_resource(|c: &mut AiFighterConfig, v| c.arrive_m = v);
}

/// The steer toward `to` from `from`, slowing inside `arrive_m` (module docs).
#[must_use]
pub fn arrive(from: WorldPos, to: WorldPos, arrive_m: f32) -> NpcSteer {
    let d = from.delta_f32(to).with_y(0.0).length();
    // tunables: const (a full stick: how fast that is, walk or run, is the character's rules, not the AI's)
    let full = 1.0;
    NpcSteer { to, gait: if arrive_m > 0.0 { (d / arrive_m).min(full) } else { full } }
}

/// The point `standoff_m` from `target` on the line toward `from` (the target itself when they meet).
#[must_use]
pub fn standoff(from: WorldPos, target: WorldPos, standoff_m: f32) -> WorldPos {
    let away = target.delta_f32(from).with_y(0.0).normalize_or_zero();
    target.offset(away * standoff_m.max(0.0))
}

type Actors = (
    Entity,
    Option<&'static AiCombat>,
    AiBody,
    Has<ActionCharacter>,
    Option<&'static NpcEngage>,
    Option<&'static NpcSteer>,
    Option<&'static FighterIntent>,
    Has<AiEngaged>,
);

/// [`AiCombat`] to [`NpcEngage`] and [`NpcSteer`] (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::implicit_hasher)] // system parameters
pub fn engage_fighters(
    cfg: Res<AiFighterConfig>,
    actors: Query<Actors, Or<(With<AiCombat>, With<AiEngaged>)>>,
    perceivable: Query<(&Perceivable, &ActionCharacter, &ActionBody)>,
    npcs: Query<(&AiActor, &ActionCharacter, &ActionBody)>,
    mut commands: Commands,
    mut targets: Local<HashMap<PerceptTarget, (CharacterId, WorldPos)>>,
) {
    if actors.is_empty() {
        return;
    }
    targets.clear();
    for (p, ch, body) in &perceivable {
        targets.insert(p.target, (ch.id, body.loco.position));
    }
    for (a, ch, body) in &npcs {
        targets.entry(PerceptTarget::Actor(a.0)).or_insert((ch.id, body.loco.position));
    }
    for (entity, fight, body, fighter, engage, steer, intent, ours) in &actors {
        let Some(fight) = fight else {
            // The drive dropped: only what this module wrote goes.
            commands.entity(entity).remove::<(NpcEngage, NpcSteer, AiEngaged)>();
            continue;
        };
        let pos = loco(body).position;
        let target = targets.get(&fight.target.target).copied();
        let (want, want_steer) = if fighter {
            match fight.method {
                CombatMethod::Engage => {
                    // Seen: its live feet; the drive's last known position otherwise.
                    let at = target.map_or(fight.goal, |t| t.1);
                    let stand_m = match intent.and_then(|i| i.0.as_ref()) {
                        Some(NpcIntent::Close { to_m }) => *to_m,
                        Some(NpcIntent::Wait { ring_m }) => *ring_m,
                        _ => fight.ring_m,
                    };
                    (Some(target.map(|t| t.0)), Some(arrive(pos, standoff(pos, at, stand_m), cfg.arrive_m)))
                }
                CombatMethod::Search => (Some(None), Some(arrive(pos, fight.goal, cfg.arrive_m))),
                CombatMethod::Hold => (Some(None), None),
            }
        } else {
            let close = pos.delta_f32(fight.goal).with_y(0.0).length() <= fight.ring_m;
            let asks = (fight.method == CombatMethod::Engage && close).then(|| target.map(|t| t.0)).flatten();
            // A walker only ever asks to be promoted; the walkers' combat phase moves it.
            (asks.map(Some), None)
        };
        let mut e = commands.entity(entity);
        match want {
            Some(target) => {
                if engage.is_none_or(|g| g.target != target) {
                    e.insert(NpcEngage { target });
                }
                if !ours {
                    e.insert(AiEngaged);
                }
            }
            None if ours => {
                e.remove::<(NpcEngage, NpcSteer, AiEngaged)>();
                continue;
            }
            None => continue,
        }
        match want_steer {
            Some(s) if steer != Some(&s) => {
                e.insert(s);
            }
            None if steer.is_some() => {
                e.remove::<NpcSteer>();
            }
            _ => {}
        }
    }
}
