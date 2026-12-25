//! Who a burst reaches (combat-delivery.md "Area and Beam (C8c)"): a point, a radius and the characters around it.
//!
//! - **In reach**: the nearest point of the hurt shape lies within the radius, so a big body is reached where a small one with
//!   its feet at the same place is not. A target in its i-frames is spared.
//! - **Line of sight**: a closure of the host, asked for each candidate's core ([`HurtShape::core`]); [`lifted`] is where to look
//!   from, so the surface the burst went off on does not shield anyone.
//! - **Cap**: past `max` the nearest are kept, then all come out by [`CharacterId`].
//!
//! No falloff yet: what bursts today (spells) lands in full anywhere within its radius, so only the distance comes out.
//!
//! [`HurtShape::core`]: crate::HurtShape::core

use glam::Vec3;
use sf_action::CharacterId;
use sf_coords::WorldPos;
use sf_tunables::{Def, Net, Unit, def};

use crate::projectile::Target;

pub const LOS: Def<bool> = def!(bool "combat.delivery.area.los" = true)
    .help("Walls shield from an area burst; off: it reaches everyone within its radius")
    .net(Net::Gameplay);

pub const LOS_LIFT_M: Def<f32> = def!(float "combat.delivery.area.los_lift_m" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Meters)
    .help("How far off the surface it struck a burst looks for whom it reaches")
    .net(Net::Gameplay);

pub const MAX_CANDIDATES: Def<u32> = def!(count "combat.delivery.area.max_candidates" = 32)
    .range(8, 128)
    .unit(Unit::Count)
    .help("Characters one burst can reach, the nearest first; one ray each")
    .net(Net::Gameplay);

/// Someone a burst reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// Its place in the targets given.
    pub index: usize,
    /// From the centre to the nearest point of its hurt shape, m (0 inside it).
    pub distance: f32,
}

/// Whom a burst of `radius` m at `centre` reaches, `except` one (the body it struck), by id (module docs). `sees(core)`: nothing
/// stands between the burst and that point.
#[must_use]
pub fn reach(centre: WorldPos, radius: f32, targets: &[Target], except: Option<CharacterId>, max: usize, mut sees: impl FnMut(WorldPos) -> bool) -> Vec<Reach> {
    let near = targets
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.evading && Some(t.id) != except)
        .map(|(index, t)| Reach { index, distance: t.hurt.gap(centre.delta_f32(t.feet), t.yaw, Vec3::ZERO, Vec3::ZERO, 0.0).max(0.0) })
        .filter(|r| r.distance <= radius)
        .map(|r| (r.distance, r));
    nearest(near.collect(), targets, max, &mut sees)
}

/// Of `near`, each with how far off it is: the `max` nearest that are seen, by id.
pub(crate) fn nearest(mut near: Vec<(f32, Reach)>, targets: &[Target], max: usize, mut sees: impl FnMut(WorldPos) -> bool) -> Vec<Reach> {
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(targets[a.1.index].id.cmp(&targets[b.1.index].id)));
    near.truncate(max);
    let mut near: Vec<Reach> = near.into_iter().map(|(_, r)| r).collect();
    near.retain(|r| {
        let t = &targets[r.index];
        sees(t.feet.offset(t.hurt.core(Vec3::ZERO, t.yaw)))
    });
    near.sort_by_key(|r| targets[r.index].id);
    near
}

/// Where a burst at `centre` looks from: `lift` m along `normal` (unit) off what it struck, half way to whatever is nearer.
/// `ray(from, dir, len)` is how far the world lets it, `None` when it is clear.
#[must_use]
pub fn lifted(centre: WorldPos, normal: Vec3, lift: f32, ray: impl Fn(WorldPos, Vec3, f32) -> Option<f32>) -> WorldPos {
    if lift <= 0.0 {
        return centre;
    }
    centre.offset(normal * ray(centre, normal, lift).map_or(lift, |d| d * 0.5))
}

/// Nothing of the world between `from` and `to`; `ray` as in [`lifted`].
#[must_use]
pub fn clear(from: WorldPos, to: WorldPos, ray: impl Fn(WorldPos, Vec3, f32) -> Option<f32>) -> bool {
    let way = from.delta_f32(to);
    let len = way.length();
    len <= f32::EPSILON || ray(from, way / len, len).is_none()
}

#[cfg(test)]
#[path = "area_tests.rs"]
mod tests;
