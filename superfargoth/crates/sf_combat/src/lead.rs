//! Where to aim a shot at something that moves (combat-delivery.md "Ranged fighters (C8e)"): the launch direction whose flight,
//! stepped by [`crate::projectile::ProjectileSet`], meets a target of constant velocity. Pure maths, so every peer aims alike.
//!
//! - **Without drag**: after `t` seconds the flight has fallen `g t (t + dt) / 2` (our integrator pulls first, then moves), so it
//!   must leave toward `P(t) = to + vel t + up g t (t + dt) / 2`, and `t = |P(t)| / speed`. A few rounds of that from
//!   `|to| / speed` settle on the low arc while a second more of flight costs less than a second of way.
//! - **With drag** no such form exists: that answer is flown with the integrator itself, and aimed further by what it missed by.
//! - A shooter aims at what it saw, moved on by its reaction delay, and leads by a share of the speed that grows with its skill
//!   ([`LeadTuning::aim`]).
//! - `None`: too far, too fast, or not settled. A shooter then comes closer; it never shoots a guess.

use glam::Vec3;
use sf_action::{TICK_HZ, Tick};
use sf_coords::WorldPos;
use sf_tunables::{Def, Net, Unit, def};

use crate::npc_react::Seen;
use crate::projectile::{GRAVITY, ProjectileSpec, pull};
use crate::shot::MIN_POINT;

pub const LEAD_ITERS: Def<u32> = def!(count "combat.delivery.ranged.lead_iters" = 5)
    .range(1, 8)
    .unit(Unit::Count)
    .help("Rounds a fighter's aim gets to settle on where a moving target will be; one it does not settle on is not shot at")
    .net(Net::Gameplay);
pub const LEAD_MIN_FRAC: Def<f32> = def!(float "combat.delivery.ranged.lead_min_frac" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Share of a target's speed a shooter of skill 0 leads it by (skill 1: all of it)")
    .net(Net::Gameplay);
pub const SETTLE_S: Def<f32> = def!(float "combat.delivery.ranged.settle_s" = 0.25)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("A fighter holds its full draw this long before it lets go (the last of what its target has to see it coming)")
    .net(Net::Gameplay);
pub const LOST_HOLD_S: Def<f32> = def!(float "combat.delivery.ranged.lost_hold_s" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("A fighter whose drawn shot is blocked waits this long: behind the world it then shoots where it last had a clear line, behind an ally it breaks the draw off")
    .net(Net::Gameplay);
pub const LOS_EVERY_TICKS: Def<u32> = def!(count "combat.delivery.ranged.los_every_ticks" = 6)
    .range(1, 30)
    .unit(Unit::Count)
    .help("Ticks between two looks of a shooter along the line of its shot (one world probe each)")
    .net(Net::Gameplay);
pub const ALLY_CLEAR_M: Def<f32> = def!(float "combat.delivery.ranged.ally_clear_m" = 0.4)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .help("A shooter holds its shot while somebody else is nearer than this to its line")
    .net(Net::Gameplay);

/// How a fighter aims and times its shots (tunables above).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeadTuning {
    pub iters: u32,
    pub min_frac: f32,
    pub settle_s: f32,
    pub lost_hold_s: f32,
    /// [`MIN_POINT`]: nearer than this a point is not aimed at.
    pub min_point_m: f32,
}

impl Default for LeadTuning {
    fn default() -> Self {
        Self::from_values(Def::default_value, Def::default_value)
    }
}

impl LeadTuning {
    /// From tunable values (`read` for `f32`, `count` for `u32`).
    #[must_use]
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32, count: impl Fn(&Def<u32>) -> u32) -> Self {
        Self { iters: count(&LEAD_ITERS), min_frac: read(&LEAD_MIN_FRAC), settle_s: read(&SETTLE_S), lost_hold_s: read(&LOST_HOLD_S), min_point_m: read(&MIN_POINT) }
    }

    /// The unit direction from `muzzle` at a target last `seen` before `now`, and how far off it is by now, m; `None`: out of reach.
    /// Without the aim error ([`crate::npc_react::shot_error`]).
    #[must_use]
    pub fn aim(&self, b: &Ballistics, muzzle: WorldPos, seen: &Seen, now: Tick, skill: f32) -> Option<(Vec3, f32)> {
        #[allow(clippy::cast_precision_loss)] // ticks of a reaction delay
        let late_s = now.0.saturating_sub(seen.tick.0) as f32 * DT;
        let to = muzzle.delta_f32(seen.middle) + seen.vel * late_s;
        let share = self.min_frac + (1.0 - self.min_frac) * skill.clamp(0.0, 1.0);
        solve(b, to, seen.vel * share, self.iters).map(|(dir, _)| (dir, to.length()))
    }
}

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
