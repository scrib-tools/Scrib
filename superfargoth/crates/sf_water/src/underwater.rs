//! The underwater medium's colour, the CPU reference of the underwater post (water.md
//! "Underwater", "Medium"; research `underwater-2026-11-17.md` "Underwater medium", slice U3).
//! `sf_water_bevy` `water_underwater.wesl` computes the same per pixel; its constants are these.
//!
//! When the camera is under the water, every pixel's path from the lens to what it sees runs
//! through the body: spectral Beer-Lambert extinction `T = exp(−σt·d)` per channel (clear water
//! loses red first), plus single scattering of the light that reached the camera's depth,
//! `albedo · (ambient + sun) · exp(−Kd·z)`, filling in what was taken away: `scene·T + in·(1 − T)`.
//! `Kd` is the extinction itself times a scale (the diffuse attenuation coefficient
//! `Kd ≈ a + b_b`; Crest lights its underwater fog with the same out-scattering by depth). A ray
//! that hits nothing (looking down into the deep, or up past the surface before U2 draws it) is
//! infinitely long: `T = 0`, the medium's own colour. The optics are the body's own, the ones its
//! surface draw uses for depth colour, so the surface and the volume agree.

use glam::Vec3;

use crate::WaterOptics;

/// Extinction floor per metre: a body of zero optics still has an albedo (no 0/0) and an infinite
/// path still ends black instead of NaN (0·∞). The water draw floors it the same.
pub const MIN_EXTINCTION: f32 = 1e-4; // tunables: const (maths: a division guard, the shaders' floor)

/// The medium the camera is in: per-metre absorption and scattering (linear RGB) and the scale
/// on the extinction that sets how fast the light dims with depth (the `Kd` source).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnderwaterOptics {
    pub absorption: Vec3,
    pub scattering: Vec3,
    /// `Kd = kd_scale · σt` (1 = the extinction itself).
    pub kd_scale: f32,
}

impl UnderwaterOptics {
    /// From a body's optics record, with `Kd` = `kd_scale` × its extinction.
    #[must_use]
    pub fn from_optics(o: &WaterOptics, kd_scale: f32) -> Self {
        Self { absorption: Vec3::from(o.absorption), scattering: Vec3::from(o.scattering), kd_scale }
    }

    /// `σt = a + s` per channel, floored at [`MIN_EXTINCTION`].
    #[must_use]
    pub fn extinction(&self) -> Vec3 {
        (self.absorption + self.scattering).max(Vec3::splat(MIN_EXTINCTION))
    }

    /// Single-scattering albedo `s / σt` (0 to 1 for non-negative optics).
    #[must_use]
    pub fn albedo(&self) -> Vec3 {
        self.scattering.max(Vec3::ZERO) / self.extinction()
    }

    /// Transmittance over `distance` metres of the medium: 1 at 0 (or a negative / NaN distance),
    /// 0 at infinity.
    #[must_use]
    pub fn transmittance(&self, distance: f32) -> Vec3 {
        let d = if distance > 0.0 { distance } else { 0.0 };
        (-self.extinction() * d).exp()
    }

    /// The share of the surface light left at `depth` metres below the surface:
    /// `exp(−Kd·z)`, 1 at or above the surface, 0 at infinite depth.
    #[must_use]
    pub fn light_at_depth(&self, depth: f32) -> Vec3 {
        let z = if depth > 0.0 { depth } else { 0.0 };
        let kd = self.extinction() * self.kd_scale.max(0.0);
        // 0 · ∞ (no falloff, infinite depth) is no falloff.
        if kd.min_element() <= 0.0 {
            return Vec3::ONE;
        }
        (-kd * z).exp()
    }
}

/// The light at the surface: the sun term and the ambient, both radiance-like linear RGB (the same
/// scale the scene colour is lit at, before the view's exposure).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UnderwaterLight {
    /// [`sun_term`] summed over the directional lights.
    pub sun: Vec3,
    pub ambient: Vec3,
}

/// One directional light's contribution: illuminance × colour (`illuminance`, linear RGB) times the
/// cosine of its elevation over π (`to_light`: unit direction toward the light, +Y up), the radiance
/// a white diffuse surface lit by it reflects (Bevy shades the water's body colour that way). 0 below
/// the horizon.
#[must_use]
pub fn sun_term(illuminance: Vec3, to_light: Vec3) -> Vec3 {
    illuminance * (to_light.y.max(0.0) / std::f32::consts::PI)
}

/// The colour of a pixel seen through `distance` metres of the medium (∞: nothing hit) by a
/// camera `depth` metres below the surface (∞: no surface light reaches it):
/// `scene·T + albedo·(ambient + sun)·exp(−Kd·z)·(1 − T)`, `T = exp(−σt·d)` per channel.
#[must_use]
pub fn underwater_colour(scene: Vec3, distance: f32, depth: f32, optics: &UnderwaterOptics, light: UnderwaterLight) -> Vec3 {
    let t = optics.transmittance(distance);
    let inscatter = optics.albedo() * (light.ambient + light.sun) * optics.light_at_depth(depth);
    scene * t + inscatter * (Vec3::ONE - t)
}

/// A ray climbing slower than this per unit length never reaches the surface plane in view: no exit.
pub const EXIT_MIN_RISE: f32 = 1e-6; // tunables: const (maths: a division guard on dir.y)

/// How far a pixel's ray runs through the water before it stops (spec `water-underwater.md` U4b
/// "Exit"): `min(scene_d, t_exit)`, the plane exit `t_exit = (h − p0.y) / dir.y` for an eye under
/// the local surface (`s < 0`, `h − p0.y = −s` from the waterline grid) whose ray climbs
/// (`dir.y > EXIT_MIN_RISE`), else `∞`. `scene_d` is the distance to what the pixel sees (`∞`: sky,
/// nothing hit), `dir` the unit view ray, `p0` its start on the near plane. A ray leaving through the
/// surface stops fogging there, even where the pixel has no surface depth (sky, skirts, mesh edges).
/// `water_underwater.wesl` computes the same.
#[must_use]
pub fn fog_distance(scene_d: f32, s: f32, h: f32, p0: Vec3, dir: Vec3) -> f32 {
    let exit = if s < 0.0 && dir.y > EXIT_MIN_RISE { ((h - p0.y) / dir.y).max(0.0) } else { f32::INFINITY };
    scene_d.min(exit)
}

/// What the view is in, for a translucent's fog (spec `water-translucents.md` "Rule" step 1): the
/// mode texel `sf_render_order_bevy` packs (`MEDIUM_NONE` / `MEDIUM_WHOLE` / `MEDIUM_PLANE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMediumMode {
    /// No view medium: the air's froxel fog, as before.
    None,
    /// The view is wholly under (the post's `LINE_WHOLE`): the whole eye-to-fragment distance.
    Whole,
    /// A split view (waterline): the post's split path, one plane at the water level.
    Plane,
}

/// How far a translucent fragment's view ray runs through the water (0 = none; spec
/// `water-translucents.md` "Rule" step 1, `translucent_fog.wesl` `view_medium_length` computes the
/// same). `eye` = the view's position, `pos` the fragment's, `p0` the ray's point on the near plane
/// (at the fragment's NDC xy), `level` the water plane's height. `Whole` → `d = |pos − eye|`;
/// `Plane` → 0 where `p0` is at or above the plane (the post leaves those pixels unfogged, even with
/// the eye under), else `t0 + `[`fog_distance`]`(d − t0)` from `p0` (`t0 = |p0 − eye|`): a climbing
/// ray stops at the plane exit; `None` → 0.
#[must_use]
pub fn translucent_water_length(mode: ViewMediumMode, eye: Vec3, pos: Vec3, p0: Vec3, level: f32) -> f32 {
    let d = pos.distance(eye);
    match mode {
        ViewMediumMode::Whole => d,
        ViewMediumMode::Plane if d > 0.0 => {
            let s = p0.y - level;
            if s >= 0.0 {
                return 0.0;
            }
            let t0 = p0.distance(eye);
            t0 + fog_distance(d - t0, s, level, p0, (pos - eye) / d)
        }
        ViewMediumMode::Plane | ViewMediumMode::None => 0.0,
    }
}

/// Which colour a below-line pixel of the replace pass fogs (spec U4b "Source").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BelowSource {
    /// The opaque snapshot (before the atmosphere composite): no water in front, so no air fog to undo.
    Snapshot,
    /// The live colour: the water surface is in front (seen from below), or there is no snapshot.
    Live,
}

/// Picks the replace pass's source from the live depth and the opaque snapshot's depth (`None`:
/// the snapshot gate is off). Depths are Bevy's reverse-Z device depths (nearer = larger): the
/// snapshot when nothing nearer was drawn after it (`live <= snap`, equal on an opaque pixel), the
/// live colour when the water (or anything after the snapshot) is nearer. `water_underwater.wesl`
/// computes the same.
#[must_use]
pub fn below_source(live_depth: f32, snap_depth: Option<f32>) -> BelowSource {
    match snap_depth {
        Some(snap) if live_depth <= snap => BelowSource::Snapshot,
        _ => BelowSource::Live,
    }
}

/// Water's refractive index against air (spec `water-underwater.md` U2; visible light at 20 °C).
pub const WATER_IOR: f32 = 1.333; // tunables: const (physics: a material constant)

/// What the surface does to a view ray from below (spec U2): `r` the unpolarised Fresnel
/// reflectance from the water side (1 under total internal reflection), `cos_t` the cosine of the
/// transmitted ray's angle to the normal in the air (0 under TIR: nothing leaves).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snell {
    pub r: f32,
    pub cos_t: f32,
}

/// The surface seen from below (spec U2 "Snell window, TIR"): a ray at `cos_i` (cosine of its
/// angle to the normal, in the water) leaves into the air while `sin_t = n·sin_i < 1`, inside
/// Snell's window (critical angle asin(1/n) = 48.6°), with the exact dielectric Fresnel
/// `R = (r_s² + r_p²) / 2`; outside it the surface is a perfect mirror (`R = 1`). `R` rises
/// continuously to 1 at the critical angle. `water_material.wesl` `snell` computes the same.
#[must_use]
pub fn snell(cos_i: f32) -> Snell {
    let cos_i = cos_i.clamp(0.0, 1.0);
    let n = WATER_IOR;
    let sin_t2 = n * n * (1.0 - cos_i * cos_i);
    if sin_t2 >= 1.0 {
        return Snell { r: 1.0, cos_t: 0.0 };
    }
    let cos_t = (1.0 - sin_t2).sqrt();
    // Water (n) to air (1).
    let rs = (n * cos_i - cos_t) / (n * cos_i + cos_t);
    let rp = (n * cos_t - cos_i) / (n * cos_t + cos_i);
    Snell { r: f32::midpoint(rs * rs, rp * rp), cos_t }
}
