//! Underwater light shafts, the Bevy-free side (spec `water-shafts.md` "U6: froxel shafts", slice
//! U6a): the phase, the water-or-air test, the CPU twin of one froxel column (inject + integrate),
//! the post's in-scatter with the volume (`post_inscatter`), the key light's cookie UV and the
//! history rule. `sf_water_bevy` (U6b, U6c) runs the same on the GPU.
//!
//! The volume is a camera froxel grid laid out by `sf_atmos::froxel` (exponential slices from the
//! eye). Each water froxel scatters the key light that reached it, `σ_s · J` with
//! `J = e_key · φ(cos θ) · exp(−σ_t · Kd · z) · V · M` (`z` its depth, `V` the shadow and cloud
//! cookie, `M` the caustics), and the column is integrated front to back per channel with
//! Hillaire's step. The post then adds the volume's light up to the pixel, the analytic remainder
//! past the volume's far end, and keeps the rest of the light (ambient, the other directional
//! lights) on U3's analytic term. With `g = 0` and `M = V = 1` on a level ray it equals U3.
//!
//! Industry: Frostbite's froxel volumetrics (Hillaire 2015), HDRP's volumetric fog sampling the
//! caustics (U); research `superfargoth/docs/research/underwater-shafts-2026-11-28.md`.

#![allow(clippy::many_single_char_names)] // the spec's notation (σ, J, M, V, T, d, s)

use glam::{Affine3A, Vec2, Vec3};
use sf_atmos::froxel::integrate_step;
/// The froxel layout the GPU side (`sf_water_bevy` U6b) dispatches and jitters by, re-exported so it
/// needs no dependency of its own on `sf_atmos`.
pub use sf_atmos::StoredExposure;
pub use sf_atmos::froxel::{FroxelJitter, FroxelSettings, INJECT_GROUP, frame_jitter, inject_groups};
use sf_tunables::{Def, Group, Lifetime, Scope, Source, Unit, def};

use crate::underwater::{UnderwaterLight, UnderwaterOptics};
use crate::waterline::waterline_s;

/// Look metadata shared by the shafts tunables (dev scope, live, water group).
const fn look(d: Def<f32>) -> Def<f32> {
    d.scope(Scope::Dev).lifetime(Lifetime::Live).group(Group::Water)
}

/// `water.shafts.near_m`: [`ShaftsSettings::near_m`].
pub const NEAR_M: Def<f32> = look(
    def!(float "water.shafts.near_m" = 0.25)
        .range(0.1, 1.0)
        .unit(Unit::Meters)
        .help("Underwater light shafts: near edge of the shafts volume's first slice (a swimmer's arm's length)")
        .source(Source::Guess),
);

/// `water.shafts.far_m`: [`ShaftsSettings::far_m`].
pub const FAR_M: Def<f32> = look(
    def!(float "water.shafts.far_m" = 64.0)
        .range(16.0, 128.0)
        .unit(Unit::Meters)
        .help("Underwater light shafts: far end of the shafts volume; past it the light is analytic")
        .source(Source::Guess),
);

/// `water.shafts.strength`: [`ShaftsSettings::strength`].
pub const STRENGTH: Def<f32> = look(
    def!(float "water.shafts.strength" = 1.0)
        .range(0.0, 2.0)
        .unit(Unit::Ratio)
        .help("Underwater light shafts: share of the caustic ratio that modulates the shafts (0 = shafts from shadows only)")
        .source(Source::Industry("physics: the caustic ratio at the froxel's depth (water-shafts.md)")),
);

/// The shafts tunables of this crate (the host registers and binds them with the shafts pass, U6b2;
/// the switch, slices and history live in `sf_water_bevy`).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&NEAR_M, &FAR_M, &STRENGTH];

/// The shafts settings this crate's maths reads (bound live from [`TUNABLES`] by the host).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaftsSettings {
    /// Near edge of slice 0's sampled range, m (slice 0 also covers the first `near_m`).
    pub near_m: f32,
    /// Far end of the volume, m.
    pub far_m: f32,
    /// `water.shafts.strength`: the caustics' share in `M`.
    pub strength: f32,
}

impl Default for ShaftsSettings {
    fn default() -> Self {
        Self { near_m: NEAR_M.default_value(), far_m: FAR_M.default_value(), strength: STRENGTH.default_value() }
    }
}

impl ShaftsSettings {
    /// The volume's froxel layout: `size` (the quality's grid), these distances, `history` (the
    /// weight of the previous frame), clamped history, per-froxel jitter, no lights.
    #[must_use]
    pub fn froxels(&self, size: [u32; 3], history: f32) -> FroxelSettings {
        FroxelSettings { size, near: self.near_m, far: self.far_m, history, clamp: true, max_lights: 0, jitter: FroxelJitter::PerFroxel }
    }
}

/// The key light as the shafts see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaftsLight {
    /// `sun_term` of the key light alone (linear RGB, before exposure).
    pub e_key: Vec3,
    /// The flat sea's refracted key-light direction (`caustics::flat_refracted`), unit, pointing down.
    pub t0: Vec3,
    /// Henyey-Greenstein asymmetry of the body (`WaterOptics::phase_g`).
    pub g: f32,
}

/// One view ray through the camera's body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaftsRay {
    /// The eye, world metres.
    pub eye: Vec3,
    /// Unit direction of the ray.
    pub dir: Vec3,
    /// The camera body's rest level, world metres.
    pub level: f32,
}

impl ShaftsRay {
    /// The point `t` metres along the ray.
    #[must_use]
    pub fn at(&self, t: f32) -> Vec3 {
        self.eye + self.dir * t
    }

    /// Depth of `p` below the level, 0 at or above it.
    #[must_use]
    pub fn depth(&self, p: Vec3) -> f32 {
        (self.level - p.y).max(0.0)
    }

    /// `cos θ` of the light scattered toward the eye: `−dot(dir, t0)` (1 looking up into the sun).
    #[must_use]
    pub fn cos_theta(&self, light: &ShaftsLight) -> f32 {
        -self.dir.dot(light.t0)
    }
}

/// Henyey-Greenstein phase times 4π: `(1 − g²) / (1 + g² − 2g cos θ)^{3/2}`, mean 1 over the sphere,
/// 1 everywhere at `g = 0` (U3's isotropic term).
#[must_use]
pub fn phase_n(g: f32, cos_theta: f32) -> f32 {
    let g2 = g * g;
    let denom = (1.0 + g2 - 2.0 * g * cos_theta).max(1e-6); // tunables: const (maths: a division guard at g = ±1)
    (1.0 - g2) / (denom * denom.sqrt())
}

/// 1 where the froxel point `p` is in the water, 0 in the air: above `level + band` air, below
/// `level − band` water, inside the band the sign of `waterline_s(p)` over the displaced surface
/// (`iterations` and `displaced` as [`waterline_s`]).
#[must_use]
pub fn water_or_air(p: Vec3, level: f32, band: f32, iterations: u32, displaced: impl Fn(Vec2) -> Vec3) -> f32 {
    if p.y > level + band {
        0.0
    } else if p.y < level - band || waterline_s(p, iterations, displaced) < 0.0 {
        1.0
    } else {
        0.0
    }
}

/// The CPU twin of one froxel column (inject + integrate, no jitter, no history): texel `s` holds
/// the light scattered toward the eye from 0 to slice `s`'s far edge. Each slice's source is held
/// at its centre in slice coordinate (`(s + 0.5) / n`); air (above `ray.level`) scatters nothing
/// but still carries the extinction. `m(p)` is the caustics factor `M`, `v(p)` the visibility `V`.
#[must_use]
#[allow(clippy::cast_precision_loss)] // slice counts are at most a few hundred
pub fn column(
    froxels: &FroxelSettings,
    optics: &UnderwaterOptics,
    light: &ShaftsLight,
    ray: ShaftsRay,
    m: impl Fn(Vec3) -> f32,
    v: impl Fn(Vec3) -> f32,
) -> Vec<[f32; 3]> {
    let n = froxels.size[2];
    let sigma_t = optics.extinction();
    let sigma_s = optics.scattering.max(Vec3::ZERO);
    let kd = sigma_t * optics.kd_scale.max(0.0);
    let phase = phase_n(light.g, ray.cos_theta(light));
    let mut l = [0.0_f32; 3];
    let mut t = [1.0_f32; 3];
    let mut out = Vec::with_capacity(n as usize);
    for s in 0..n {
        let p = ray.at(froxels.slice_distance((s as f32 + 0.5) / n as f32));
        let water = if p.y <= ray.level { 1.0 } else { 0.0 };
        let j = light.e_key * phase * (-kd * ray.depth(p)).exp() * (v(p) * m(p) * water);
        let source = sigma_s * j;
        let thickness = froxels.slice_thickness(s);
        for c in 0..3 {
            let (lc, tc) = integrate_step([l[c], 0.0, 0.0], t[c], [source[c], 0.0, 0.0], sigma_t[c], thickness);
            l[c] = lc[0];
            t[c] = tc;
        }
        out.push(l);
    }
    out
}

/// The volume's light up to distance `d` (`L_vol`): slice 0 ramps linearly from 0 to its texel
/// over `0..d_1`, then a linear read at slice coordinate `slice_coord(min(d, far))` (texel `s` sits
/// at `(s + 1) / n`). An empty column is 0.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // texel indices
pub fn volume_at(column: &[[f32; 3]], froxels: &FroxelSettings, d: f32) -> Vec3 {
    let Some(&first) = column.first() else { return Vec3::ZERO };
    let n = column.len();
    let d_1 = froxels.slice_distance(1.0 / n as f32);
    if d < d_1 {
        return Vec3::from(first) * (d.max(0.0) / d_1);
    }
    let x = (froxels.slice_coord(d.min(froxels.far)) * n as f32 - 1.0).clamp(0.0, (n - 1) as f32);
    let i = (x.floor() as usize).min(n - 1);
    let j = (i + 1).min(n - 1);
    Vec3::from(column[i]).lerp(Vec3::from(column[j]), x - i as f32)
}

/// The analytic remainder past the volume (`L_rest`): 0 for `d ≤ far` and when the ray's point at
/// `far` is above the level (it left the water), else
/// `albedo · e_key · φ(cos θ) · e^{−σ_t Kd z_far} · (T(far) − T(d))`; `d` infinite gives `T(d) = 0`.
#[must_use]
pub fn rest(froxels: &FroxelSettings, optics: &UnderwaterOptics, light: &ShaftsLight, ray: ShaftsRay, d: f32) -> Vec3 {
    let far = froxels.far;
    let p_far = ray.at(far);
    if d <= far || p_far.y > ray.level {
        return Vec3::ZERO;
    }
    let falloff = optics.light_at_depth(ray.depth(p_far));
    optics.albedo() * light.e_key * phase_n(light.g, ray.cos_theta(light)) * falloff * (optics.transmittance(far) - optics.transmittance(d))
}

/// The post's in-scatter for a pixel `d` metres along `ray` with the volume (U6c "Apply"):
/// `albedo · (ambient + sun − e_key) · falloff · (1 − T(d)) + L_vol(d) + L_rest(d)`, `falloff` the
/// light left at the camera's depth, `under.sun` the summed directional lights. Before exposure.
#[must_use]
pub fn post_inscatter(
    column: &[[f32; 3]],
    froxels: &FroxelSettings,
    optics: &UnderwaterOptics,
    under: UnderwaterLight,
    light: &ShaftsLight,
    ray: ShaftsRay,
    d: f32,
) -> Vec3 {
    let falloff = optics.light_at_depth(ray.depth(ray.eye));
    let analytic = optics.albedo() * (under.ambient + under.sun - light.e_key) * falloff * (Vec3::ONE - optics.transmittance(d));
    analytic + volume_at(column, froxels, d) + rest(froxels, optics, light, ray, d)
}

/// The key light's cookie UV at world point `p` (Bevy's rule, `bevy_pbr` `pbr_lighting.wesl`
/// directional `LIGHT_TEXTURES`): `local = local_from_world · p`, `uv = local.xy · (−0.5, 0.5) + 0.5`;
/// tiled or inside `0..=1`: `uv − floor(uv)`, else `None` (the cookie reads 0 there).
#[must_use]
pub fn cookie_uv(local_from_world: Affine3A, p: Vec3, tiled: bool) -> Option<Vec2> {
    let local = local_from_world.transform_point3(p);
    let uv = Vec2::new(local.x, local.y) * Vec2::new(-0.5, 0.5) + 0.5;
    (tiled || uv.clamp(Vec2::ZERO, Vec2::ONE) == uv).then(|| uv - uv.floor())
}

/// The volume's last run on a view: the render frame and the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaftsRun {
    pub frame: u32,
    pub grid: [u32; 3],
}

/// The history is valid only if the volume ran on the previous render frame at the same grid (an
/// `Above` frame does not run it, so a kept grid would read a history many frames stale).
#[must_use]
pub fn history_valid(last_run: Option<ShaftsRun>, frame: u32, grid: [u32; 3]) -> bool {
    last_run.is_some_and(|r| r.frame.wrapping_add(1) == frame && r.grid == grid)
}
