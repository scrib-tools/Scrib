//! Where to aim a shot at something that moves (combat-delivery.md "Ranged fighters (C8e)"): the launch direction whose flight,
//! stepped by [`crate::projectile::ProjectileSet`], meets a target of constant velocity. Pure maths, so every peer aims alike.
//!
//! - **Without drag**: after `t` seconds the flight has fallen `g t (t + dt) / 2` (our integrator pulls first, then moves), so it
//!   must leave toward `P(t) = to + vel t + up g t (t + dt) / 2`, and `t = |P(t)| / speed`. A few rounds of that from
//!   `|to| / speed` settle on the low arc while a second more of flight costs less than a second of way.
//! - **With drag** no such form exists: that answer is flown with the integrator itself, and aimed further by what it missed by.
//! - `None`: too far, too fast, or not settled. A shooter then comes closer; it never shoots a guess.

use glam::Vec3;
use sf_action::TICK_HZ;

use crate::projectile::{GRAVITY, ProjectileSpec, pull};

/// How a shot flies, as far as aiming it goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ballistics {
    /// As it leaves, m/s.
    pub speed: f32,
    /// m/s² downward, the projectile's own share counted in.
    pub gravity: f32,
    /// Quadratic, 1/m.
    pub drag: f32,
    pub life_s: f32,
}

impl Ballistics {
    /// A `spec` that leaves at `speed` m/s.
    #[must_use]
    pub fn of(spec: &ProjectileSpec, speed: f32) -> Self {
        Self { speed, gravity: GRAVITY * spec.gravity_scale, drag: spec.drag, life_s: spec.life_s }
    }
}

// tunables: const (the fixed tick the projectiles are stepped with)
#[allow(clippy::cast_precision_loss)]
const DT: f32 = 1.0 / TICK_HZ as f32;

/// The unit launch direction and the time of flight, s, to a target `to` m from the muzzle that keeps moving at `vel` m/s, in `iters`
/// rounds; `None`: the flight does not get there (module docs).
#[must_use]
pub fn solve(b: &Ballistics, to: Vec3, vel: Vec3, iters: u32) -> Option<(Vec3, f32)> {
    if !(b.speed > 0.0 && to.is_finite() && vel.is_finite()) {
        return None;
    }
    let toward = |t: f32| to + vel * t + Vec3::Y * (0.5 * b.gravity * t * (t + DT));
    let mut t = to.length() / b.speed;
    let mut moved = f32::INFINITY;
    for _ in 0..iters.max(1) {
        let next = toward(t).length() / b.speed;
        moved = (next - t).abs();
        t = next;
    }
    // Rounds close in on an answer only while a second of flight changes the way by less than the flight covers in it.
    let settles = vel.length() + b.gravity.abs() * t < b.speed;
    if !(settles && moved <= DT && t <= b.life_s) {
        return None;
    }
    let at = toward(t);
    if b.drag > 0.0 { through_drag(b, at, to, vel, iters) } else { at.try_normalize().map(|dir| (dir, t)) }
}

/// From the dragless answer `at` on: fly it, add what it missed by, again.
fn through_drag(b: &Ballistics, mut at: Vec3, to: Vec3, vel: Vec3, iters: u32) -> Option<(Vec3, f32)> {
    // tunables: const (a numerical tolerance, well inside any body)
    const MISS_M: f32 = 0.05;
    for _ in 0..iters.max(1) {
        at += nearest(b, at.try_normalize()?, to, vel).0;
    }
    let dir = at.try_normalize()?;
    let (miss, t) = nearest(b, dir, to, vel);
    (miss.length() <= MISS_M && t <= b.life_s).then_some((dir, t))
}

/// The gap from a flight along `dir` to the target where the two come nearest, and when.
fn nearest(b: &Ballistics, dir: Vec3, to: Vec3, vel: Vec3) -> (Vec3, f32) {
    let (mut fly, mut gap, mut t) = (dir * b.speed, to, 0.0);
    while t < b.life_s {
        fly = pull(fly, b.gravity, b.drag, DT);
        let next = gap + (vel - fly) * DT;
        let way = next - gap;
        let share = -gap.dot(way) / way.length_squared();
        if share.is_nan() || share < 1.0 {
            let share = share.max(0.0);
            return (gap + way * share, t + DT * share);
        }
        (gap, t) = (next, t + DT);
    }
    (gap, t)
}

/// The unit `dir` turned by `yaw_deg` (positive to the left) and raised by `pitch_deg`.
#[must_use]
pub fn turned(dir: Vec3, yaw_deg: f32, pitch_deg: f32) -> Vec3 {
    let (yaw, pitch) = angles(dir);
    let ((sy, cy), (sp, cp)) = ((yaw + yaw_deg.to_radians()).sin_cos(), (pitch + pitch_deg.to_radians()).sin_cos());
    Vec3::new(sy * cp, sp, cy * cp)
}

/// The yaw (about +Y, 0 faces +Z) and the pitch (up positive) of the unit `dir`, radians.
#[must_use]
pub fn angles(dir: Vec3) -> (f32, f32) {
    (dir.x.atan2(dir.z), dir.y.clamp(-1.0, 1.0).asin())
}

#[cfg(test)]
#[path = "lead_tests.rs"]
mod tests;
