//! Buoyancy maths (BY-1, `buoyancy.md` "Model"): the per-pontoon impulse of one fixed tick
//! (Archimedes on a spherical cap, vertical heave damping, linear + quadratic drag relative to
//! the water) and the per-body angular drag factor. Pure and Bevy-free; the floaters system
//! (`sf_buoyancy_bevy`, BY-4) samples the water, calls [`pontoon_impulse`] per pontoon and
//! applies the result at the pontoon's world point.
//!
//! Industry: UE5 Water `BuoyancyComponent` (spherical pontoons, `FBuoyancyData`:
//! `BuoyancyDamp` on vertical velocity, `DragCoefficient` linear drag, capped force), Crest probes.
//! Every term is an acceleration times the pontoon's mass share, so the simulated (clamped) mass
//! of a body changes nothing but collision response.

use std::f32::consts::PI;

use glam::Vec3;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// Gameplay metadata shared by every buoyancy tunable (host-authoritative, dev scope, live).
const fn gp(d: Def<f32>) -> Def<f32> {
    d.scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

/// `buoyancy.water_density`: [`BuoyancyParams::water_density`].
pub const WATER_DENSITY: Def<f32> = gp(def!("buoyancy.water_density" = 1000.0_f32)
    .range(900.0, 1100.0)
    .unit(Unit::None)
    .help("Buoyancy: density of the water, kg/m3 (a body lighter than this floats)")
    .source(Source::Reference("fresh water at 4 C")));

/// `buoyancy.heave_damping_ratio`: [`BuoyancyParams::heave_damping_ratio`].
pub const HEAVE_DAMPING_RATIO: Def<f32> = gp(def!("buoyancy.heave_damping_ratio" = 0.5_f32)
    .range(0.0, 1.5)
    .unit(Unit::Ratio)
    .help("Buoyancy: damping ratio of a pontoon's vertical bob (1 = critically damped; vertical velocity only)")
    .source(Source::Guess));

/// `buoyancy.drag.linear_per_s`: [`BuoyancyParams::linear_drag_per_s`].
pub const LINEAR_DRAG_PER_S: Def<f32> = gp(def!("buoyancy.drag.linear_per_s" = 1.0_f32)
    .range(0.0, 10.0)
    .unit(Unit::None)
    .help("Buoyancy: linear water drag rate on all axes, 1/s, times the submerged fraction (what carries floaters with the flow)")
    .source(Source::Guess));

/// `buoyancy.drag.quadratic_cd`: [`BuoyancyParams::quadratic_cd`].
pub const QUADRATIC_CD: Def<f32> = gp(def!("buoyancy.drag.quadratic_cd" = 0.47_f32)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Buoyancy: quadratic drag coefficient of a pontoon sphere")
    .source(Source::Reference("sphere drag coefficient")));

/// `buoyancy.drag.angular_per_s`: [`BuoyancyParams::angular_drag_per_s`].
pub const ANGULAR_DRAG_PER_S: Def<f32> = gp(def!("buoyancy.drag.angular_per_s" = 1.0_f32)
    .range(0.0, 10.0)
    .unit(Unit::None)
    .help("Buoyancy: angular water drag rate, 1/s, times the body's submerged share")
    .source(Source::Guess));

/// `buoyancy.pontoon.min_radius_m`: [`BuoyancyParams::min_radius_m`].
pub const MIN_RADIUS_M: Def<f32> = gp(def!("buoyancy.pontoon.min_radius_m" = 0.01_f32)
    .range(0.002, 0.1)
    .unit(Unit::Meters)
    .help("Buoyancy: smallest pontoon radius (the volume is kept; a softer, stable waterline spring for tiny items)")
    .source(Source::Reference(
        "buoyancy research 2026-11-27 §5.3: omega dt 0.72 at 1 cm and 400 kg/m3, stable below 2",
    )));

/// The maths tunables, bound and listed with the system's by `sf_buoyancy_bevy::TUNABLES` (BY-4).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &WATER_DENSITY,
    &HEAVE_DAMPING_RATIO,
    &LINEAR_DRAG_PER_S,
    &QUADRATIC_CD,
    &ANGULAR_DRAG_PER_S,
    &MIN_RADIUS_M,
];

/// The buoyancy maths' settings. Every value is a tunable (`tunables.md`): unit and range in its doc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuoyancyParams {
    /// `buoyancy.water_density`: kg/m3, range 900-1100, default 1000 (Reference: fresh water).
    pub water_density: f32,
    /// `buoyancy.heave_damping_ratio`: ratio, range 0-1.5, default 0.5 (Guess). Vertical only.
    pub heave_damping_ratio: f32,
    /// `buoyancy.drag.linear_per_s`: 1/s, range 0-10, default 1 (Guess; UE `DragCoefficient`).
    pub linear_drag_per_s: f32,
    /// `buoyancy.drag.quadratic_cd`: ratio, range 0-2, default 0.47 (Reference: sphere).
    pub quadratic_cd: f32,
    /// `buoyancy.drag.angular_per_s`: 1/s, range 0-10, default 1 (Guess).
    pub angular_drag_per_s: f32,
    /// `buoyancy.pontoon.min_radius_m`: metres, range 0.002-0.1, default 0.01 (Reference:
    /// research §5.3).
    pub min_radius_m: f32,
}

impl Default for BuoyancyParams {
    fn default() -> Self {
        Self {
            water_density: WATER_DENSITY.default_value(),
            heave_damping_ratio: HEAVE_DAMPING_RATIO.default_value(),
            linear_drag_per_s: LINEAR_DRAG_PER_S.default_value(),
            quadratic_cd: QUADRATIC_CD.default_value(),
            angular_drag_per_s: ANGULAR_DRAG_PER_S.default_value(),
            min_radius_m: MIN_RADIUS_M.default_value(),
        }
    }
}

/// Submerged share of a sphere of radius `r` whose centre is `h` below the surface (`h` =
/// surface height minus centre height): the spherical cap `d^2 (3r - d) / (4 r^3)`, `d =
/// clamp(h + r, 0, 2r)`. 0 for a non-finite `h` or a non-positive `r`.
#[must_use]
pub fn submerged_fraction(h: f32, r: f32) -> f32 {
    if !h.is_finite() || r.is_nan() || r <= 0.0 {
        return 0.0;
    }
    let d = (h + r).clamp(0.0, 2.0 * r);
    (d * d * (3.0 * r - d) / (4.0 * r * r * r)).clamp(0.0, 1.0)
}

/// A pontoon's waterline radius from its volume: the sphere of that volume, at least `min_radius`
/// (the volume, and so the equilibrium draft, is kept).
#[must_use]
pub fn pontoon_radius(volume: f32, min_radius: f32) -> f32 {
    (3.0 * volume.max(0.0) / (4.0 * PI)).cbrt().max(min_radius)
}

/// The smallest radius that keeps the waterline spring stable at step `dt`: `3 g rho_w dt^2 /
/// (4 rho_b)`, i.e. `omega dt <= 1` (half the symplectic-Euler limit of 2), with `omega^2 = 3 g
/// rho_w / (4 rho_b r)` the steepest heave stiffness of the cap (`d frac / dd = 3 / (4 r)` at `d =
/// r`). `g` is the gravity's magnitude.
#[must_use]
pub fn stability_radius(g: f32, water_density: f32, body_density: f32, dt: f32) -> f32 {
    3.0 * g * water_density * dt * dt / (4.0 * body_density)
}

/// The heave angular frequency of a pontoon of radius `r` with the waterline through its centre,
/// rad/s.
#[must_use]
pub fn heave_omega(g: f32, water_density: f32, body_density: f32, r: f32) -> f32 {
    (3.0 * g * water_density / (4.0 * body_density * r)).sqrt()
}

/// How a long hull's drag differs by direction; a drifting box has none of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HullDrag {
    /// Where the hull points: level, of length 1 in the world's axes.
    pub toward: Vec3,
    /// Its linear and quadratic drag along `toward`, over a box's.
    pub ahead: f32,
    /// The same level across it.
    pub across: f32,
}

/// One pontoon's state for [`pontoon_impulse`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PontoonInput {
    /// The pontoon's volume `V_i`, m3.
    pub volume: f32,
    /// Its waterline radius (from [`pontoon_radius`]), m; raised to the stability radius here.
    pub radius: f32,
    /// Its mass share `m_i = m V_i / V`, kg (the body's simulated mass).
    pub mass: f32,
    /// The body's density `rho_b`, kg/m3 (the host's, else `m / V`).
    pub body_density: f32,
    /// Surface height at the pontoon's XZ minus its centre height, m; non-finite = no water.
    pub depth: f32,
    /// The pontoon point's velocity minus the water's (`v + w x (p - com) - v_water`), m/s.
    pub v_rel: Vec3,
    /// The pontoon belongs to a hull with a bow and sides.
    pub hull: Option<HullDrag>,
}

/// What [`pontoon_impulse`] gives back.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PontoonImpulse {
    /// The impulse to apply at the pontoon's world point this tick, N s (world axes, +Y up).
    pub impulse: Vec3,
    /// The pontoon's submerged fraction (for the body's angular drag and the floater's state).
    pub fraction: f32,
}

/// The impulse of one pontoon over one fixed tick `dt` under gravity of magnitude `g`:
/// `m_i ((rho_w / rho_b) g frac dt Y + dv)`, `dv` the drag terms (vertical heave damping, linear
/// and quadratic drag, all times `frac`), each term's rate times `dt` clamped to 1 and the summed
/// `dv` clamped per axis so drag never reverses `v_rel`. Zero out of the water or for a
/// non-finite or degenerate input.
#[must_use]
pub fn pontoon_impulse(p: &BuoyancyParams, input: &PontoonInput, g: f32, dt: f32) -> PontoonImpulse {
    let PontoonInput { volume, radius, mass, body_density, depth, v_rel, hull } = *input;
    let sane = [volume, radius, mass, body_density, depth, g, dt, p.water_density]
        .iter()
        .all(|x| x.is_finite())
        && v_rel.is_finite();
    if !sane || volume <= 0.0 || mass <= 0.0 || body_density <= 0.0 || dt <= 0.0 {
        return PontoonImpulse::default();
    }
    let rho_w = p.water_density;
    let r = radius.max(stability_radius(g, rho_w, body_density, dt));
    let frac = submerged_fraction(depth, r);
    if frac <= 0.0 {
        return PontoonImpulse::default();
    }
    let buoyant_dv = rho_w / body_density * g * frac * dt;

    // Drag rates times dt, each clamped to 1 (explicit-drag guard).
    let heave_rate = 2.0 * p.heave_damping_ratio * heave_omega(g, rho_w, body_density, r);
    let heave = (heave_rate * frac * dt).clamp(0.0, 1.0);
    let linear = (p.linear_drag_per_s * frac * dt).clamp(0.0, 1.0);
    let quad_rate =
        0.5 * rho_w * p.quadratic_cd * PI * r * r * v_rel.length() / (body_density * volume);
    let quad = (quad_rate * frac * dt).clamp(0.0, 1.0);
    // Summed per axis and clamped to 1: |dv| <= |v_rel|, never reversing it.
    let horizontal = (linear + quad).min(1.0);
    let vertical = (heave + linear + quad).min(1.0);
    let level = v_rel.with_y(0.0);
    let slowed = hull.map_or(horizontal * level, |h| {
        let ahead = h.toward * level.dot(h.toward);
        let rate = |share: f32| ((linear + quad) * share.max(0.0)).min(1.0);
        rate(h.ahead) * ahead + rate(h.across) * (level - ahead)
    });
    let dv = -(slowed + Vec3::Y * (vertical * v_rel.y));

    PontoonImpulse {
        impulse: mass * (Vec3::Y * buoyant_dv + dv),
        fraction: frac,
    }
}

/// The body's submerged share `f_sub = sum(V_i frac_i) / V` from `(volume, fraction)` pairs.
#[must_use]
pub fn submerged_share(pontoons: impl IntoIterator<Item = (f32, f32)>) -> f32 {
    let (wet, total) = pontoons
        .into_iter()
        .fold((0.0, 0.0), |(w, t), (v, f)| (w + v * f, t + v));
    if total > 0.0 { (wet / total).clamp(0.0, 1.0) } else { 0.0 }
}

/// The factor a body's angular velocity is scaled by this tick: `1 - min(1, lambda_ang f_sub dt)`.
#[must_use]
pub fn angular_factor(p: &BuoyancyParams, submerged_share: f32, dt: f32) -> f32 {
    if !(submerged_share.is_finite() && dt.is_finite()) {
        return 1.0;
    }
    1.0 - (p.angular_drag_per_s * submerged_share.clamp(0.0, 1.0) * dt).clamp(0.0, 1.0)
}
