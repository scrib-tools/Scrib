//! What a player aims at (BG-418): the queries a host fills [`crate::FocusCandidates`] from, so that a fix to one reaches
//! every game. Two ways, for the two kinds of camera:
//!
//! - [`by_eye`]: the first thing on the camera's line, past the player's own depth (a crosshair, first or third person).
//! - [`by_facing`]: how well a box can be used from where a body stands and looks (no crosshair).
//!
//! Whose a body is, and what a character is called, is the host's: the handle `H` is any type of its own.

use glam::Vec3;
use sf_controller::ProbeQuery;
use sf_coords::WorldPos;
use sf_interaction::Frame;
use sf_physics_bevy::sf_physics::{BodyId, Layer, PhysicsWorld};

/// What the eye's line stops at: placed statics, doors and items, and what lies loose. Terrain does not block it,
/// characters are tested as [`AimBody`]s, and a held item (`Layer::HELD`) doesn't hide what is behind it.
pub const AIM_LAYERS: Layer = Layer::STATIC.union(Layer::PROP).union(Layer::DEBRIS);

/// A character as the eye's line sees it: an upright capsule at its feet. Tested by calculation, not through the physics
/// world: a character's kinematic capsule exists only while its mover simulates (`sf_physics_bevy` skips `Dormant` movers),
/// somebody standing out of processing range must still be talked to, and the player's own capsule must not catch the
/// third-person line.
#[derive(Clone, Copy, Debug)]
pub struct AimBody<H> {
    pub handle: H,
    pub feet: WorldPos,
    pub radius: f32,
    pub height: f32,
}

/// The nearest thing a line from `eye` along `dir` (normalized) hits past the player, who stands `arm` metres down the line
/// (0 in first person), within `max` metres of them: a physics body of `world` ([`AIM_LAYERS`], mapped to its handle by
/// `owner`; a body with none blocks) or one of `characters`. Returns its handle and its distance from the player.
#[must_use]
pub fn by_eye<H: Copy>(
    world: Option<&PhysicsWorld>,
    eye: WorldPos,
    dir: Vec3,
    arm: f32,
    max: f32,
    owner: impl FnOnce(BodyId) -> Option<H>,
    characters: &[AimBody<H>],
) -> Option<(H, f32)> {
    let (met, distance) = first_met(world, AIM_LAYERS, eye.offset(dir * arm), dir, max, characters)?;
    let handle = match met {
        Met::Character(handle) => handle,
        Met::Body(body) => owner(body)?,
    };
    Some((handle, distance))
}

/// What a line meets first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Met<H> {
    Character(H),
    Body(BodyId),
}

/// The nearest of `world`'s bodies on `layers` and the `characters` along `dir` (normalized) from `origin`, within `max`
/// metres, and how far it is.
#[must_use]
pub fn first_met<H: Copy>(
    world: Option<&PhysicsWorld>,
    layers: Layer,
    origin: WorldPos,
    dir: Vec3,
    max: f32,
    characters: &[AimBody<H>],
) -> Option<(Met<H>, f32)> {
    let mut best = world.and_then(|w| w.probe(layers).cast(&ProbeQuery::ray(origin, dir, max))).map(|(body, hit)| (Met::Body(body), hit.distance));
    for c in characters {
        let base = origin.delta_f32(c.feet);
        let r = c.radius.max(0.05);
        let lo = base + Vec3::Y * r;
        let hi = base + Vec3::Y * (c.height - r).max(r);
        if let Some(t) = ray_capsule(dir, lo, hi, r)
            && t <= max
            && best.is_none_or(|(_, bt)| t < bt)
        {
            best = Some((Met::Character(c.handle), t));
        }
    }
    best
}

/// Distance along `dir` (normalized, from the origin) to the capsule around the segment `lo`-`hi` of radius `r`: the
/// cylinder side and the end spheres, nearest first. `None` when the line misses or starts inside.
fn ray_capsule(dir: Vec3, lo: Vec3, hi: Vec3, r: f32) -> Option<f32> {
    let sphere = |center: Vec3| {
        let along = center.dot(dir);
        let disc = along * along - (center.length_squared() - r * r);
        (disc >= 0.0).then(|| along - disc.sqrt()).filter(|t| *t >= 0.0)
    };
    let mut best = sphere(lo).into_iter().chain(sphere(hi)).reduce(f32::min);
    let len = (hi - lo).length();
    if len > 1e-4 {
        // The infinite cylinder around the axis, in the plane perpendicular to it.
        let axis = (hi - lo) / len;
        let flat_dir = dir - axis * dir.dot(axis);
        let flat_origin = -lo + axis * lo.dot(axis);
        let qa = flat_dir.length_squared();
        let qb = flat_dir.dot(flat_origin);
        let disc = qb * qb - qa * (flat_origin.length_squared() - r * r);
        if qa > 1e-8 && disc >= 0.0 {
            let t = (-qb - disc.sqrt()) / qa;
            let along_axis = (dir * t - lo).dot(axis);
            if t >= 0.0 && (0.0..=len).contains(&along_axis) {
                best = Some(best.map_or(t, |s| s.min(t)));
            }
        }
    }
    best
}

/// A body that looks for something to use, with its reach.
#[derive(Clone, Copy, Debug)]
pub struct Facing {
    pub feet: WorldPos,
    pub height: f32,
    pub radius: f32,
    /// Where the body looks (normalized, level).
    pub forward: Vec3,
    /// How far from its skin it reaches, metres.
    pub reach: f32,
    /// How far to the side of `forward` it reaches, radians.
    pub angle: f32,
}

/// How well the box `min`-`max`, placed at `at` (metres from [`WorldPos::ORIGIN`]), can be used by `who` (higher is better),
/// and its point nearest to them; `None` out of reach or not in front. What stands between is the host's to check.
#[must_use]
pub fn by_facing(who: &Facing, at: &Frame, min: Vec3, max: Vec3) -> Option<(f32, Vec3)> {
    let ground = WorldPos::ORIGIN.delta_f32(who.feet);
    let chest = ground + Vec3::Y * (0.5 * who.height);
    let nearest = at.translation + at.rotation * (at.rotation.inverse() * (chest - at.translation)).clamp(min, max);
    let to = nearest - ground.with_y(nearest.y.clamp(ground.y, ground.y + who.height));
    let gap = (to.length() - who.radius).max(0.0);
    let angle = to.with_y(0.0).try_normalize().map_or(0.0, |d| who.forward.angle_between(d));
    (gap <= who.reach && angle <= who.angle).then(|| (angle.cos() / (1.0 + gap), nearest))
}
