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
//! - **Where it lies** ([`lay`]): the root stays where it fell from while the layer moves the body, so combat is told the
//!   body's own place and limbs each tick; blades, shots and areas meet it there. A death while down asks the layer again.
//! - **Taken death** (a promoted NPC fighter): `npc_fighters::bury` leaves the corpse to the layer (no walkers' `Kill`).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::{Affine3A, prelude::*};
use bevy_transform::components::{GlobalTransform, Transform};
use mw_walkers_bevy::physics::{HandedBack, PhysicsTakeover, RagdollTakeover, TakeoverKind};
use sf_action::{ActionState, Push};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick, PhysicsHandBack};
use sf_character_bevy::CharacterBody;
use sf_anim_bevy::{Animator, PhysicsPose};
use sf_combat::SocketSource;
use sf_combat_bevy::{CombatData, CombatSystems, Combatant};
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
        .add_systems(FixedUpdate, take_over.after(ActionSystems::Step).before(ActionSystems::Move))
        .add_systems(FixedUpdate, lay.before(CombatSystems::Lock).before(ActionSystems::Step));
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
            let point = combatant.map_or(body.loco.position, |k| k.place(body).0).offset(push.point);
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

/// Tells combat where a body lies that a physics layer holds down ([`Combatant::lying`]): the drawn body's place and its
/// limbs in the pose the layer shows, both of the last frame.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn lay(
    data: Option<Res<CombatData>>,
    mut fighters: Query<(Entity, &ActionBody, &mut Combatant, Option<&Downed>)>,
    bodies: Query<&CharacterBody>,
    shown: Query<(&Animator, &PhysicsPose, &GlobalTransform)>,
    roots: Query<(&Transform, &GlobalTransform)>,
) {
    let Some(data) = data else { return };
    for (root, body, mut combatant, downed) in &mut fighters {
        // A corpse is no longer struck; the blow that kills is still placed.
        let struck = downed.filter(|d| !(d.terminal && combatant.fighter.dead()));
        let lying = struck.and_then(|d| d.taken).and_then(|layer| {
            let (animator, pose, at) = shown.get(bodies.get(layer).ok()?.body).ok()?;
            let (local, global) = roots.get(root).ok()?;
            let feet = body.frame_origin.offset(local.translation + (at.translation() - global.translation()));
            let (scale, rotation, _) = at.to_scale_rotation_translation();
            let joints = model(&animator.asset.skeleton, &pose.pose);
            let limbs = limbs(data.sockets.limbs(combatant.fighter.moveset), &joints, combatant.fighter.hurt.radius / scale.y.max(1e-3));
            let facing = rotation * Vec3::Z;
            Some(sf_combat::Lying { feet, yaw: facing.x.atan2(facing.z), limbs: limbs.into_iter().map(|(a, b, r)| (a * scale.y, b * scale.y, r * scale.y)).collect() })
        });
        if combatant.lying != lying {
            combatant.lying = lying;
        }
    }
}

/// The joints of a local `pose` in the skeleton's own space.
fn model(skeleton: &sf_anim::Skeleton, pose: &[sf_anim::Trs]) -> Vec<Affine3A> {
    let mut out: Vec<Affine3A> = Vec::with_capacity(pose.len());
    for (j, t) in pose.iter().enumerate() {
        out.push(skeleton.parent(j).map_or(t.to_affine(), |p| out[p] * t.to_affine()));
    }
    out
}

/// The rig's limbs on `joints`; a rig without any: one, as thick as `radius`, between the joints furthest apart.
fn limbs(set: Option<&sf_combat::HurtSet>, joints: &[Affine3A], radius: f32) -> Vec<(Vec3, Vec3, f32)> {
    let Some(set) = set else {
        let at: Vec<Vec3> = joints.iter().map(|m| Vec3::from(m.translation)).collect();
        return sf_combat::down::furthest(&at).map(|(a, b)| (a, b, radius)).into_iter().collect();
    };
    let on = |j: u16| joints.get(usize::from(j)).copied().unwrap_or(Affine3A::IDENTITY);
    set.limbs.iter().map(|l| (l, on(set.joints[usize::from(l.joint)]))).map(|(l, m)| (m.transform_point3(l.a), m.transform_point3(l.b), l.radius)).collect()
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

#[cfg(test)]
mod tests {
    use bevy_ecs::system::RunSystemOnce;
    use sf_action::CharacterId;
    use sf_controller::{Locomotion, MoverParams};
    use sf_coords::WorldPos;

    use super::*;

    /// A body thrown 5 m aside and turned to +X, on its back: combat finds it there and as low, until the layer lets go of it
    /// or it is dead.
    #[test]
    fn combat_is_told_where_a_body_lies() {
        let sheet = sf_combat::load(&mw_combat::SWORD_1H, &crate::tests_combat::slot_len).unwrap();
        let mut world = World::new();
        world.init_resource::<CombatData>();
        let asset = crate::tests_avatar::asset();
        let mut pose = asset.skeleton.rest().to_vec();
        let hips = asset.skeleton.find("hips").unwrap();
        (pose[hips].translation, pose[hips].rotation) = (Vec3::Y * 0.2, Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
        let drawn = Transform::from_xyz(5.0, 0.0, 0.0).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        let rig = world.spawn((Animator::new(asset), PhysicsPose { pose, weight: 1.0, weights: Vec::new() }, GlobalTransform::from(drawn))).id();
        let fighter = mw_combat::fighter(CharacterId(1), &sheet, 10.0, 10.0, (0.3, 1.8), false);
        let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
        let root = world.spawn((body, Combatant::new(fighter), crate::tests_company::dressed(rig), Transform::default(), GlobalTransform::default())).id();
        let mut told = |downed: Option<Downed>, health: f32| {
            world.get_mut::<Combatant>(root).unwrap().fighter.vitals.health.cur = health;
            match downed {
                Some(d) => world.entity_mut(root).insert(d),
                None => world.entity_mut(root).remove::<Downed>(),
            };
            world.run_system_once(lay).unwrap();
            world.get::<Combatant>(root).unwrap().lying.clone()
        };
        let taken = Downed { taken: Some(root), terminal: false, until: 0 };
        let l = told(Some(taken), 10.0).expect("it lies");
        assert!(WorldPos::ORIGIN.delta_f32(l.feet).distance(Vec3::X * 5.0) < 1e-4 && (l.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-4, "{l:?}");
        let [(a, b, _)] = l.limbs[..] else { panic!("one limb without a ragdoll: {l:?}") };
        assert!(a.y.max(b.y) < 0.6 && a.distance(b) > 1.2, "long and low: {l:?}");
        assert!(told(Some(taken), 0.0).is_some(), "the tick of the killing blow");
        assert!(told(Some(Downed { terminal: true, ..taken }), 0.0).is_none(), "a corpse");
        assert!(told(Some(Downed { taken: None, ..taken }), 10.0).is_none(), "its clip has it down");
        assert!(told(None, 10.0).is_none());
    }
}
