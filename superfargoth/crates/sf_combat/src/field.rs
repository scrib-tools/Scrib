//! What strikes a whole shape at once (magic.md "Travel shapes"): round somebody, a cone, a beam, or round the point aimed at.
//! Nothing flies: who stands in it is struck on this tick.
//!
//! - **In it**: the nearest part of the hurt shape decides, as for a burst ([`crate::area`], whose cap, wall test and spared dodges
//!   hold here too). [`Strike::grow_m`] makes the shape bigger; [`Reach::distance`] is by how much it had to grow for this body,
//!   0 inside the plain shape, so each thing it carries can have its own size.
//! - **Walls**: seen from the middle, the tip of the cone or the beam's nearest point. A beam ends at the first wall.
//! - **The point aimed at**: the first body or wall on the line, else the ground under the end of its range, else that end.

use glam::{Quat, Vec3};
use sf_action::CharacterId;
use sf_coords::WorldPos;

use crate::area::{Reach, clear, lifted, nearest};
use crate::projectile::{Target, entry};
use crate::shape::{closest_on_segment, closest_points};

/// The shape. Lengths in m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Around { radius_m: f32 },
    /// `angle_deg`: from side to side, at most 180.
    Cone { angle_deg: f32, length_m: f32 },
    Beam { length_m: f32, radius_m: f32 },
    AtPoint { range_m: f32, radius_m: f32 },
}

/// One strike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub field: Field,
    pub from: WorldPos,
    /// Unit.
    pub dir: Vec3,
    /// The most any of what it carries makes the shape bigger, m.
    pub grow_m: f32,
    /// Who sends it: never what the line to [`Field::AtPoint`] ends on.
    pub owner: CharacterId,
    /// The owner is not struck.
    pub spares_owner: bool,
}

/// Where it went, and who was in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Struck {
    /// The middle; for a cone and a beam where it starts.
    pub from: WorldPos,
    /// Where a cone or a beam ends (its axis, at the first wall); else `from`.
    pub to: WorldPos,
    /// By id.
    pub reached: Vec<Reach>,
}

/// How the world is asked: the cap, whether walls shield and how far off a surface to look from (the tunables of [`crate::area`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Looks {
    pub max: usize,
    pub los: bool,
    pub lift_m: f32,
}

/// Whom `s` strikes. `ray(from, dir, len)`: how far the world lets it and the surface's normal, `None` when it is clear.
#[must_use]
pub fn strike(s: &Strike, targets: &[Target], looks: Looks, ray: impl Fn(WorldPos, Vec3, f32) -> Option<(f32, Vec3)>) -> Struck {
    let far = |from, dir, len| ray(from, dir, len).map(|(d, _)| d);
    let spared = |t: &Target| t.evading || (s.spares_owner && t.id == s.owner);
    let pick = |measure: &dyn Fn(&Target) -> Option<(f32, f32)>, sees: &dyn Fn(WorldPos) -> bool| {
        let near = targets.iter().enumerate().filter(|(_, t)| !spared(t)).filter_map(|(index, t)| {
            let (key, over) = measure(t)?;
            (over <= s.grow_m).then_some((key, Reach { index, distance: over.max(0.0) }))
        });
        nearest(near.collect(), targets, looks.max, |core| !looks.los || sees(core))
    };
    let round = |centre: WorldPos, eye: WorldPos, radius: f32| {
        let measure = |t: &Target| {
            let gap = gap(t, centre, Vec3::ZERO, 0.0);
            Some((gap, gap - radius))
        };
        Struck { from: centre, to: centre, reached: pick(&measure, &|core| clear(eye, core, far)) }
    };
    match s.field {
        Field::Around { radius_m } => round(s.from, s.from, radius_m),
        Field::AtPoint { range_m, radius_m } => {
            let (at, normal) = aimed(s, range_m, targets, &ray);
            round(at, lifted(at, normal, looks.lift_m, far), radius_m)
        }
        Field::Cone { angle_deg, length_m } => {
            let len = length_m + s.grow_m;
            let half = (angle_deg / 2.0).to_radians();
            let measure = |t: &Target| {
                let gap = gap(t, s.from, Vec3::ZERO, 0.0);
                (gap <= 0.0 || angle_to(t, s.from, s.dir, len) <= half).then_some((gap, gap - length_m))
            };
            let end = far(s.from, s.dir, len).unwrap_or(len);
            Struck { from: s.from, to: s.from.offset(s.dir * end), reached: pick(&measure, &|core| clear(s.from, core, far)) }
        }
        Field::Beam { length_m, radius_m } => {
            let len = far(s.from, s.dir, length_m).unwrap_or(length_m);
            let way = s.dir * len;
            let measure = |t: &Target| Some((gap(t, s.from, Vec3::ZERO, 0.0), gap(t, s.from, way, radius_m)));
            // Off the wall it ends at, or that wall would hide who stands before it.
            let seen_from = s.dir * (len - looks.lift_m).max(0.0);
            let sees = |core: WorldPos| clear(s.from.offset(closest_on_segment(Vec3::ZERO, seen_from, s.from.delta_f32(core))), core, far);
            Struck { from: s.from, to: s.from.offset(way), reached: pick(&measure, &sees) }
        }
    }
}

/// Balls that fill the shape from `struck.from` to `struck.to`, one every `every_m` along it: middle and radius, for whoever draws
/// it or tells the world where it was.
#[must_use]
pub fn balls(s: &Strike, struck: &Struck, every_m: f32) -> Vec<(WorldPos, f32)> {
    let way = struck.from.delta_f32(struck.to);
    let len = way.length();
    let along = |radius: &dyn Fn(f32) -> f32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a small count")]
        let n = (len / every_m.max(0.1)).ceil().max(1.0) as usize; // tunables: const (no endless row)
        #[allow(clippy::cast_precision_loss, reason = "a small count")]
        let share = move |i: usize| i as f32 / n as f32;
        (1..=n).map(|i| (struck.from.offset(way * share(i)), radius(len * share(i)))).collect()
    };
    match s.field {
        Field::Around { radius_m } | Field::AtPoint { radius_m, .. } => vec![(struck.from, radius_m + s.grow_m)],
        Field::Beam { radius_m, .. } => along(&|_| radius_m + s.grow_m),
        // The ball that touches both sides at that distance.
        Field::Cone { angle_deg, .. } => along(&|d| d * (angle_deg / 2.0).to_radians().sin()),
    }
}

/// From the line `from`..`from + way`, `radius` thick, to the nearest part of `t`.
fn gap(t: &Target, from: WorldPos, way: Vec3, radius: f32) -> f32 {
    t.hurt.gap(from.delta_f32(t.feet), t.yaw, Vec3::ZERO, way, radius)
}

/// The angle between `dir` and the side of the body nearest to it, rad.
fn angle_to(t: &Target, from: WorldPos, dir: Vec3, len: f32) -> f32 {
    let (feet, rot) = (from.delta_f32(t.feet), Quat::from_rotation_y(t.yaw));
    let (_, on_body) = closest_points(Vec3::ZERO, dir * len, feet + rot * t.hurt.bottom, feet + rot * t.hurt.top);
    let away = on_body.length();
    if away <= t.hurt.radius { 0.0 } else { dir.angle_between(on_body) - (t.hurt.radius / away).asin() }
}

/// Where the line of [`Field::AtPoint`] ends (module docs), and which way is off it.
fn aimed(s: &Strike, range: f32, targets: &[Target], ray: impl Fn(WorldPos, Vec3, f32) -> Option<(f32, Vec3)>) -> (WorldPos, Vec3) {
    let wall = ray(s.from, s.dir, range);
    let body = targets.iter().filter(|t| !t.evading && t.id != s.owner).filter_map(|t| {
        let start = t.feet.delta_f32(s.from);
        entry(&t.hurt, t.yaw, start, start + s.dir * range, 0.0).map(|share| share * range)
    });
    let body = body.min_by(f32::total_cmp).filter(|d| wall.is_none_or(|(w, _)| *d <= w));
    if let Some((d, normal)) = body.map(|d| (d, -s.dir)).or(wall) {
        return (s.from.offset(s.dir * d), normal);
    }
    let end = s.from.offset(s.dir * range);
    ray(end, Vec3::NEG_Y, range).map_or((end, Vec3::Y), |(d, normal)| (end.offset(Vec3::NEG_Y * d), normal))
}

#[cfg(test)]
#[path = "field_tests.rs"]
mod tests;
