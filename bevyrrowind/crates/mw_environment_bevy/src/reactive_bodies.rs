//! The host half of the reacting water (water-river-flow.md RF-5): every frame, who touches water near the player. People
//! (`ActionBody`, `Mover`: the player's body is the first) and things (every [`Floater`]: items, loose bodies, corpse bones) become
//! [`WaterBody`]s in [`WaterBodies`]; `sf_water_bevy::reactive::follow` drops the ones at rest. Presentation only: nothing here
//! feeds gameplay, and what stands clear of the water or deep under it is left out.

use bevy_app::App;
use bevy_ecs::prelude::*;
use glam::{DVec3, Vec2, Vec3};
use mw_game_core::player::PlayerBody;
use sf_action_bevy::ActionBody;
use sf_buoyancy_bevy::Floater;
use sf_controller_bevy::{Dormant, Locomotion, Mover, MoverMode, MoverParams};
use sf_physics_bevy::Physics;
use sf_water::WaterQuery;
use sf_water_bevy::reactive::{WaterBodies, WaterBody, WaterReactiveSettings};
use sf_water_bevy::{WaterQuality, WaterSystems};
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use crate::water::Water;

/// The key of body `index` of the entity `e` (one body: the entity's own bits).
fn key(e: Entity, index: usize, of: usize) -> u64 {
    if of <= 1 {
        e.to_bits()
    } else {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        (e, index).hash(&mut h);
        h.finish()
    }
}

/// A person standing or swimming at `loco`: round, as wide as the capsule, as deep as the water over its feet. `None`: flying, dry
/// feet, or the head more than `deep_m` under the surface.
fn person(key: u64, loco: &Locomotion, params: &MoverParams, water: &dyn WaterQuery, ws: &WorldspaceId, deep_m: f32) -> Option<WaterBody> {
    if matches!(loco.mode, MoverMode::Fly { .. }) {
        return None;
    }
    let feet = loco.position;
    let s = water.sample(ws, feet)?;
    let f = feet.to_f64();
    #[allow(clippy::cast_possible_truncation)]
    let (over, top) = ((s.height - f.y) as f32, (f.y + f64::from(params.height) - s.height) as f32);
    if over <= 0.0 || top < -deep_m {
        return None;
    }
    let mut velocity = loco.motion.velocity;
    if loco.mode == MoverMode::Ground && loco.grounded.is_none() {
        velocity.y = loco.vertical_speed;
    }
    // Against the surface: a swimmer on a swell is at rest.
    velocity.y -= s.velocity.y;
    Some(WaterBody { key, at: DVec3::new(f.x, s.height, f.z), axis: Vec2::ZERO, half: Vec2::splat(params.radius), draft: over.min(params.height), velocity })
}

/// A thing of pontoons (`centres` are world places of their middles, `radii` the spheres'), moving at `lin`/`spin` about its
/// middle `com`: its footprint (long axis, half length, half width), the water it sits in and how far down it reaches.
#[allow(clippy::cast_possible_truncation)]
fn thing(key: u64, spheres: &[(DVec3, f32)], (lin, spin): (Vec3, Vec3), com: DVec3, water: &dyn WaterQuery, ws: &WorldspaceId, deep_m: f32) -> Option<WaterBody> {
    if spheres.is_empty() {
        return None;
    }
    #[allow(clippy::cast_precision_loss)] // a handful of spheres
    let n = spheres.len() as f64;
    let mid = spheres.iter().fold(DVec3::ZERO, |a, (c, _)| a + *c) / n;
    let s = water.sample(ws, sf_coords::WorldPos::from_f64(mid))?;
    let low = spheres.iter().map(|(c, r)| c.y - f64::from(*r)).fold(f64::MAX, f64::min);
    let high = spheres.iter().map(|(c, r)| c.y + f64::from(*r)).fold(f64::MIN, f64::max);
    let draft = (s.height - low) as f32;
    if draft <= 0.0 || s.height - high > f64::from(deep_m) {
        return None;
    }
    // The long axis: towards the sphere farthest from the middle (round for one).
    let flat = |c: DVec3| Vec2::new((c.x - mid.x) as f32, (c.z - mid.z) as f32);
    let far = spheres.iter().max_by(|a, b| flat(a.0).length_squared().total_cmp(&flat(b.0).length_squared()));
    let axis = far.map_or(Vec2::ZERO, |f| flat(f.0)).normalize_or_zero();
    let (mut along, mut across) = (0.0f32, 0.0f32);
    for (c, r) in spheres {
        let d = flat(*c);
        along = along.max(d.dot(axis).abs() + r);
        across = across.max(d.perp_dot(axis).abs() + r);
    }
    let r = spheres.iter().map(|(_, r)| *r).fold(0.0, f32::max);
    // The velocity of the point at the surface under the middle (a spinning log drives the water where it touches).
    let arm = (DVec3::new(mid.x, s.height, mid.z) - com).as_vec3();
    let mut velocity = lin + spin.cross(arm);
    velocity.y -= s.velocity.y;
    Some(WaterBody { key, at: DVec3::new(mid.x, s.height, mid.z), axis, half: Vec2::new(along.max(r), across.max(r)), draft: draft.min((high - low) as f32), velocity })
}

/// Fills [`WaterBodies`]: the focus is the player's feet; the bodies are the people and things within the window's reach that touch
/// water in the active worldspace.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub(crate) fn feed_bodies(
    water: Res<Water>,
    active: Res<ActiveWorldspace>,
    quality: Res<WaterQuality>,
    settings: Res<WaterReactiveSettings>,
    physics: Option<Res<Physics>>,
    people: Query<(Entity, &ActionBody, Has<PlayerBody>)>,
    movers: Query<(Entity, &Mover), Without<Dormant>>,
    floaters: Query<(Entity, &Floater)>,
    mut out: ResMut<WaterBodies>,
    mut exterior: Local<Option<WorldspaceId>>,
) {
    out.bodies.clear();
    out.focus = None;
    let ws = crate::swim::worldspace(&active, &mut exterior);
    let Some((size, texel)) = quality.reactive(&settings).filter(|_| settings.on) else { return };
    let Some(focus) = people.iter().find(|(_, _, player)| *player).map(|(_, b, _)| b.loco.position.to_f64()) else { return };
    out.focus = Some(focus);
    if water.world.get(ws).is_none() {
        return;
    }
    let reach = 0.5 * f64::from(size) * texel;
    let near = |p: DVec3| p.distance_squared(focus) < reach * reach;
    let deep = settings.wave_m;
    let q: &dyn WaterQuery = &water.world;
    let mut list = Vec::new();
    for (e, body, _) in &people {
        if near(body.loco.position.to_f64()) {
            list.extend(person(key(e, 0, 1), &body.loco, &body.params, q, ws, deep));
        }
    }
    for (e, mover) in &movers {
        if near(mover.loco.position.to_f64()) {
            list.extend(person(key(e, 0, 1), &mover.loco, &mover.params, q, ws, deep));
        }
    }
    let world = physics.as_deref().and_then(|p| p.worlds.get(ws));
    if let Some(world) = world {
        for (e, f) in floaters.iter().filter(|(_, f)| f.worldspace == *ws) {
            for (i, b) in f.bodies.iter().enumerate() {
                let (Some(pose), Some((lin, spin)), Some((com, _))) = (world.pose(b.id), world.velocity(b.id), world.mass_center(b.id)) else { continue };
                if !near(pose.pos.to_f64()) {
                    continue;
                }
                let spheres: Vec<(DVec3, f32)> = b.pontoons.iter().map(|p| (pose.pos.offset(pose.rotation * p.center).to_f64(), p.radius)).collect();
                let com = pose.pos.offset(pose.rotation * com).to_f64();
                list.extend(thing(key(e, i, f.bodies.len()), &spheres, (lin, spin), com, q, ws, deep));
            }
        }
    }
    out.bodies = list;
}

/// Adds [`feed_bodies`] before the water's drive, beside `feed_cover`.
pub(crate) fn add(app: &mut App) {
    app.add_systems(bevy_app::PostUpdate, feed_bodies.after(sf_terrain_bevy::TerrainSystems::Update).before(WaterSystems::Drive));
}

#[cfg(test)]
#[path = "reactive_bodies_tests.rs"]
mod tests;
