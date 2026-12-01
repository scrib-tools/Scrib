//! Knockdowns and deaths under physics (C2c; combat.md "Reactions, ragdoll and Delirium", combat-adapter.md
//! "Ragdoll routing"): the shell between the framework's `Owner::Physics` move and the game's physics layers.
//!
//! - **Takeover.** A move that starts with `ActionOutput::takeover` (the sword sheet's `(Knockdown, Front)`, or a death
//!   that falls back to it) asks the walkers' [`RagdollTakeover`] hook (Delirium for human characters, BG-168): kind
//!   `Knockdown`, or `Death` for a terminal blow on a fighter still dead (one that refilled on the blow's tick, the
//!   sparring bout and the dummies, goes down as a `Knockdown` and gets up), the impulse = the blow's direction x its
//!   motion value x `mw.combat.knockdown.impulse_per_mv` (N·s), at the blow's point. The request is `placed`: the
//!   layer holds the action body (`sf_action_bevy::PhysicsHeld`) and places it where it leaves the body at its
//!   hand-back.
//! - **Hand-back.** A taken knockdown gets up on the walkers' [`HandedBack`] for its root (the powered ragdoll's get-up,
//!   or Delirium's `Fallen` / `Balanced` hand-back forwarded by the host): [`PhysicsHandBack`] is set and the next
//!   action step takes the move's `HandBack` exit into the get-up. A taken death is never handed back.
//! - **No layer.** Nothing takes it (no hook, a beast race or creature, the app without Delirium): the down slot is the
//!   fallback, so the shell hands back once its clip has played once (Morrowind's
//!   `Knockdown` fall, 2.667 s), and for a terminal one only if the fighter is alive again by then (a refill: the
//!   sparring bout, the dummies). A fighter that stays dead stays down.
//! - **Taken death** (a promoted NPC fighter): `npc_fighters::bury` leaves the corpse to the layer (no walkers' `Kill`).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::prelude::*;
use mw_walkers_bevy::physics::{HandedBack, PhysicsTakeover, RagdollTakeover, TakeoverKind};
use sf_action::{ActionState, Push};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick, PhysicsHandBack};
use sf_character_bevy::CharacterBody;
use sf_combat_bevy::{CombatData, Combatant};
use sf_controller_bevy::Held;

use crate::combat::CombatTuning;

/// A character whose knockdown or death move holds it down ([`take_over`]).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Downed {
    /// A physics layer took the body (this entity, the root it was asked with): it gets up on the layer's
    /// [`HandedBack`] for it.
    pub taken: Option<Entity>,
    /// A death: never handed back while the fighter stays dead.
    pub terminal: bool,
    /// Not taken: the action tick its down clip has played once.
    pub until: u32,
}

/// The takeover systems. Called from [`crate::add`].
pub(crate) fn add(app: &mut App) {
    app.add_message::<HandedBack>()
        .add_systems(FixedUpdate, take_over.after(ActionSystems::Step).before(ActionSystems::Move));
}

/// A dressed body the layer may take: on the character's root (a promoted NPC fighter) or on its avatar child (the
/// player, the dummies), with whether it is held.
type Bodies = (Entity, &'static CharacterBody, Option<&'static ChildOf>, Has<Held>);

/// What [`take_over`] reads per character.
type Downs = (
    Entity,
    &'static ActionCharacter,
    &'static ActionBody,
    Option<&'static Combatant>,
    Option<&'static Downed>,
    Option<&'static mut PhysicsHandBack>,
);

/// Starts this tick's takeovers and hands back the bodies that are free again (module docs).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn take_over(
    tick: Res<ActionTick>,
    (tuning, data): (Option<Res<CombatTuning>>, Option<Res<CombatData>>),
    hook: Option<Res<RagdollTakeover>>,
    mut handed: MessageReader<HandedBack>,
    bodies: Query<Bodies>,
    mut chars: Query<Downs>,
    mut commands: Commands,
) {
    let now = tick.0.0;
    let handed: Vec<Entity> = handed.read().map(|h| h.root).collect();
    let per_mv = tuning.map_or_else(|| mw_combat::react::KNOCKDOWN_IMPULSE_PER_MV.default_value(), |t| t.knockdown_impulse_per_mv);
    for (root, c, body, combatant, downed, hand_back) in &mut chars {
        if let Some(push) = c.output.takeover {
            let point = body.loco.position.offset(push.point);
            let impulse = impulse(&push, per_mv);
            // A killing blow on a fighter alive again by now (refilled on the blow's tick) goes down and gets up.
            let dead = combatant.is_none_or(|c| c.fighter.dead());
            let kind = if push.terminal && dead { TakeoverKind::Death } else { TakeoverKind::Knockdown };
            // The root's own dressed body, else its avatar's; none: no skeleton, the layer decides (Delirium declines).
            let own = bodies.get(root).ok().or_else(|| bodies.iter().find(|b| b.2.is_some_and(|p| p.parent() == root)));
            // Always placed: the character's own `ActionBody` (this root) is what the layer holds and places again.
            let (layer_root, skeleton, held) = own.map_or((root, "", false), |(e, b, _, h)| (e, b.skeleton.as_str(), h));
            let request = PhysicsTakeover { root: layer_root, skeleton, placed: true, held, point, impulse, joint: None, kind };
            let taken = hook.as_deref().is_some_and(|hook| (hook.0)(&request, &mut commands)).then_some(layer_root);
            let until = now.saturating_add(down_ticks(data.as_deref(), &c.state));
            commands.entity(root).try_insert(Downed { taken, terminal: push.terminal, until });
            info!(
                "combat: {root} {} ({:.0} N·s){}",
                if push.terminal { "dies" } else { "is knocked down" },
                impulse.length(),
                if taken.is_some() { ", taken by the physics layer" } else { ", no physics layer: the down clip plays" }
            );
            continue;
        }
        let Some(d) = downed else { continue };
        let free = if let Some(layer) = d.taken { handed.contains(&layer) } else { now >= d.until && !(d.terminal && combatant.is_some_and(|c| c.fighter.dead())) };
        if !free {
            continue;
        }
        match hand_back {
            Some(mut h) => h.0 = true,
            None => {
                commands.entity(root).try_insert(PhysicsHandBack(true));
            }
        }
        commands.entity(root).try_remove::<Downed>();
        info!("combat: {root} handed back, gets up");
    }
}

/// The impulse a blow hands the physics layer: its direction x its strength (the hit's motion value) x `per_mv`, N·s.
pub(crate) fn impulse(push: &Push, per_mv: f32) -> Vec3 {
    push.direction * push.strength * per_mv
}

/// Ticks the current move's down clip plays once (its spec's length, rounded up); 0 without one.
fn down_ticks(data: Option<&CombatData>, state: &ActionState) -> u32 {
    data.and_then(|d| d.movesets.sheets.values().find_map(|s| s.moves.moves.get(&state.mov)))
        .map_or(0, |m| m.length.0.div_ceil(sf_action::ClockTime::from_ticks(1).0))
}
