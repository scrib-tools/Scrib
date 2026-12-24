//! What of a running game pushes the cloth near the camera (`docs/specs/cloth.md` slice 7). `sf_cloth_bevy` knows a ball and a capsule and
//! nobody who has one; this plugin tells it of what the engine moves, whatever game it is:
//!
//! - **People and creatures** ([`CharacterCapsule`], [`Mover`]): the capsule they stand in, as a [`ClothPusher`] on their root, which is drawn
//!   between two ticks. Not one without a capsule (no-clip), nor a [`Dormant`] one.
//! - **What flies in a fight** ([`Projectiles`]): its way from the launch to where it struck.
//! - **Blows** ([`BladeSwept`]): the ray from the body's axis to the blade's end, tick by tick. The host adds the plugin that tells them.
//! - **Loose things** of the physics that are awake: thrown by hand, knocked over, a falling body's limbs.
//!
//! The last three live in the fixed step and are no entities, or gone before the frame ends: their ways go through [`track`] into
//! [`ClothPushes`], as they are drawn. Each kind has its firmness (`cloth.push.*`), 0 = it passes through.
//!
//! **Cost**: with no cloth swinging near the camera ([`NearCloths::count`]) no system of this plugin runs. Presentation only: nobody here
//! writes what the game reads.

mod track;

#[cfg(test)]
mod tests;

use bevy_app::{App, FixedUpdate, Plugin, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time};
use sf_cloth_bevy::sf_cloth;
use sf_cloth_bevy::{ClothPusher, ClothPushes, ClothSystems, NearCloths};
use sf_combat_bevy::CombatSystems;
use sf_combat_bevy::projectile::{ProjectileEnded, ProjectileSpawned, Projectiles};
use sf_combat_bevy::swing_path::{BladeSwept, SwingPathSystems};
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::WorldPos;
use sf_physics_bevy::sf_physics::BodyId;
use sf_physics_bevy::{CharacterCapsule, Physics, PhysicsSystems};
use sf_tunables_bevy::TunablesAppExt;
use track::Tracks;

/// How firmly each kind pushes (`cloth.push.*`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ClothPushSettings {
    pub bodies: f32,
    pub flying: f32,
    pub blades: f32,
    pub loose: f32,
}

impl Default for ClothPushSettings {
    fn default() -> Self {
        Self {
            bodies: sf_cloth::PUSH_BODIES.default_value(),
            flying: sf_cloth::PUSH_FLYING.default_value(),
            blades: sf_cloth::PUSH_BLADES.default_value(),
            loose: sf_cloth::PUSH_LOOSE.default_value(),
        }
    }
}

/// Which way it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Way {
    /// A flight's token.
    Flight(u64),
    /// Who strikes, the tick the swing began and its hit row.
    Blade(Entity, u32, u8),
    Loose(BodyId),
}

#[derive(Resource, Debug, Default)]
struct Ways(Tracks<Way>);

/// Its [`ClothPusher`] is this plugin's; one the host put there stays as it is.
#[derive(Component, Clone, Copy, Debug)]
struct Ours;

/// Everything of this plugin, before [`ClothSystems::Near`] reads it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClothPushSystems;

/// See the crate. After `sf_cloth_bevy::ClothPlugin`; what of a fight or of the physics the app does not have pushes nothing.
pub struct ClothPushPlugin;

impl Plugin for ClothPushPlugin {
    fn build(&self, app: &mut App) {
        use ClothPushSettings as S;
        app.init_resource::<S>().init_resource::<Ways>().add_message::<ProjectileSpawned>().add_message::<ProjectileEnded>().add_message::<BladeSwept>();
        let _bound = app.add_tunable(&sf_cloth::PUSH_BODIES).bind_resource(|s: &mut S, v| s.bodies = v);
        let _bound = app.add_tunable(&sf_cloth::PUSH_FLYING).bind_resource(|s: &mut S, v| s.flying = v);
        let _bound = app.add_tunable(&sf_cloth::PUSH_BLADES).bind_resource(|s: &mut S, v| s.blades = v);
        let _bound = app.add_tunable(&sf_cloth::PUSH_LOOSE).bind_resource(|s: &mut S, v| s.loose = v);
        app.configure_sets(PostUpdate, ClothPushSystems.after(ClothSystems::Hang).before(ClothSystems::Near))
            .add_systems(
                FixedUpdate,
                (
                    flights.after(CombatSystems::Delivery).run_if(resource_exists::<Projectiles>),
                    blades.after(SwingPathSystems).after(CombatSystems::Apply),
                    loose.after(PhysicsSystems::Step).run_if(resource_exists::<Physics>),
                )
                    .run_if(some_swing),
            )
            .add_systems(PostUpdate, (bodies.run_if(some_swing), tell.run_if(under_way)).in_set(ClothPushSystems));
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn some_swing(near: Res<NearCloths>) -> bool {
    near.count() > 0
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn under_way(ways: Res<Ways>) -> bool {
    !ways.0.is_empty()
}

type Standing = Or<(With<CharacterCapsule>, With<Mover>, With<Ours>)>;
type Free = Or<(Without<ClothPusher>, With<Ours>)>;

/// Everybody's capsule on their root, whose place is their feet, and off those that have none any more.
#[allow(clippy::type_complexity, clippy::needless_pass_by_value)] // system parameters
fn bodies(
    mut commands: Commands,
    settings: Res<ClothPushSettings>,
    all: Query<(Entity, Option<&CharacterCapsule>, Option<&Mover>, Has<Dormant>, Option<&ClothPusher>), (Standing, Free)>,
) {
    for (body, capsule, mover, dormant, now) in &all {
        let shape = capsule.map(|c| (c.shape.radius, c.shape.height)).or_else(|| mover.filter(|_| !dormant).map(|m| (m.params.radius, m.params.height)));
        let Some((radius, height)) = shape.filter(|_| settings.bodies > 0.0) else {
            if now.is_some() {
                commands.entity(body).try_remove::<(ClothPusher, Ours)>();
            }
            continue;
        };
        let low = radius.min(0.5 * height);
        let pusher = ClothPusher { firmness: settings.bodies, ..ClothPusher::capsule(Vec3::Y * low, Vec3::Y * (height - low), radius) };
        if now != Some(&pusher) {
            commands.entity(body).try_insert((pusher, Ours));
        }
    }
}

/// Where every flight is after the tick, and where those that ended struck.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn flights(
    time: Res<Time<Fixed>>,
    settings: Res<ClothPushSettings>,
    flying: Res<Projectiles>,
    mut spawned: MessageReader<ProjectileSpawned>,
    mut ended: MessageReader<ProjectileEnded>,
    mut ways: ResMut<Ways>,
) {
    if settings.flying <= 0.0 {
        spawned.clear();
        ended.clear();
        return;
    }
    let (now, tick) = (time.elapsed_secs_f64(), time.timestep().as_secs_f64());
    let ways = &mut ways.0;
    // One that left this tick has flown a tick already. What was read late, because no cloth swung, is not in the air by its launch any more.
    let mut left: Vec<(u64, WorldPos, f32)> = spawned.read().map(|s| (s.launch.token, s.launch.from, s.launch.spec.radius)).collect();
    for (_, p) in flying.0.iter() {
        let size = (p.spec.radius, settings.flying);
        if let Some(i) = left.iter().position(|(token, ..)| *token == p.token) {
            let (token, from, _) = left.swap_remove(i);
            #[allow(clippy::cast_possible_truncation)] // a tick
            if p.age_s < 1.5 * tick as f32 {
                ways.note(Way::Flight(token), now - tick, [from; 2], size);
            }
        }
        ways.note(Way::Flight(p.token), now, [p.pos; 2], size);
    }
    for e in ended.read() {
        let way = Way::Flight(e.ended.token);
        // Left and struck in one tick: the flight was never seen in the air.
        if let Some((_, from, radius)) = left.iter().find(|(token, ..)| *token == e.ended.token) {
            ways.note(way, now - tick, [*from; 2], (*radius, settings.flying));
        }
        ways.end(&way, now, [e.ended.at; 2]);
    }
}

/// The blades' rays, spread over the tick they were swept in.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn blades(time: Res<Time<Fixed>>, settings: Res<ClothPushSettings>, mut swept: MessageReader<BladeSwept>, mut ways: ResMut<Ways>) {
    if settings.blades <= 0.0 {
        swept.clear();
        return;
    }
    let (now, tick) = (time.elapsed_secs_f64(), time.timestep().as_secs_f64());
    for blow in swept.read() {
        let last = blow.rays.len().saturating_sub(1).max(1);
        for (i, (from, reach)) in blow.rays.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)] // a few rays
            let at = now - tick * (1.0 - i as f64 / last as f64);
            ways.0.note(Way::Blade(blow.attacker, blow.swing.0, blow.hit), at, [*from, from.offset(*reach)], (blow.radius, settings.blades));
        }
    }
}

/// How far ahead a loose thing is looked at before it comes to a cloth, so that its way is known when it does.
const AHEAD_S: f32 = 0.1; // tunables: const (method: a few ticks)

/// Loose things that move and are, or will soon be, within reach of a cloth: a capsule along their longest side.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn loose(time: Res<Time<Fixed>>, settings: Res<ClothPushSettings>, physics: Res<Physics>, near: Res<NearCloths>, mut ways: ResMut<Ways>) {
    let Some(world) = physics.worlds.active_world().filter(|_| settings.loose > 0.0) else { return };
    let now = time.elapsed_secs_f64();
    for id in world.awake() {
        let (Some(pose), Some((speed, _))) = (world.pose(id), world.velocity(id)) else { continue };
        // Its size is asked only of what is about there at all.
        if !near.reached(pose.pos, LARGEST_M + speed.length() * AHEAD_S) {
            continue;
        }
        let Some((low, high)) = world.local_bounds(id) else { continue };
        let (middle, half) = ((low + high) * 0.5, (high - low) * 0.5);
        let (along, longest) = [(Vec3::X, half.x), (Vec3::Y, half.y), (Vec3::Z, half.z)].into_iter().fold((Vec3::X, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        // The middle one of the three: a plate is as wide as that, a stick as thick.
        let radius = half.x + half.y + half.z - longest - half.min_element();
        let ends = [-1.0, 1.0].map(|side| pose.pos.offset(pose.rotation * (middle + along * (side * (longest - radius)))));
        ways.0.note(Way::Loose(id), now, ends, (radius, settings.loose));
    }
}

/// Loose things are taken for at most this large, from their origin, when asked whether they come near.
const LARGEST_M: f32 = 2.0; // tunables: const (method: a first, coarse question)

/// The ways of this frame, as far as they are drawn: between the last two ticks, as every body is.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell(time: Res<Time<Fixed>>, near: Res<NearCloths>, mut ways: ResMut<Ways>, mut pushes: ResMut<ClothPushes>) {
    if near.count() == 0 {
        ways.0.clear();
        return;
    }
    let shown = time.elapsed_secs_f64() - time.timestep().as_secs_f64() + time.overstep().as_secs_f64();
    ways.0.tell(shown, &mut pushes.0);
}
