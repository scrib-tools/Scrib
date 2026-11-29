//! Cloud lighting v2 (slices CL-4/CL-5, `weather/clouds.md` Design 4-5): a port of cloudscape's
//! light march, Nubis in-scatter probability, powder, ambient irradiance and two-lobe phase
//! (github.com/Fishypants/cloudscape, MIT (c) 2026 Michael Cook, commit 3bd765e1, `index.html`
//! :438, :725-760 `FS_IRR`, :1066-1080 `lightOD`, :1132-1150). Its km are our metres x 1000.
//!
//! CPU twin of `light2_*` / `in_scatter` / `powder_v2` / `phase_v2` in
//! `sf_atmos_bevy/src/shaders/cloud_common.wesl` and of `cloud_irradiance.wesl`: change both together.

use std::f32::consts::PI;

use glam::Vec3;

use crate::density::remap;

/// The two altitudes of the ambient irradiance (cloudscape `FS_IRR`: 0.2 and 3 km above the
/// ground), lerped by the sample's height fraction.
// tunables: const (cloudscape's sample altitudes of the ambient pass, a fixture; the knobs are ambient.scale/bottom)
pub const IRRADIANCE_HEIGHTS_M: [f32; 2] = [200.0, 3_000.0];

/// Directions of the hemisphere irradiance (cloudscape `FS_IRR`, a Fibonacci spiral).
// tunables: const (cloudscape's quadrature: the pass runs on 2 texels, cost is nil)
pub const IRRADIANCE_DIRECTIONS: u32 = 48;

/// The v2 lighting knobs (`sky.clouds.light.*`, `crease`, `ambient.*`, `powder.depth_m`,
/// `silver_lining`, `phase.*`; defaults are the tunables', `sf_atmos_bevy::light2`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light2 {
    /// Light march samples (cloudscape quality presets: Low 4, Medium 5, High 6, Ultra 6).
    pub steps: u32,
    /// First light step, metres; each next one is x1.8.
    pub step0_m: f32,
    /// The first samples that read the mid erosion octave (the rest read base x 0.8).
    pub eroded_samples: u32,
    /// Nubis in-scatter strength (dark creases, bright rims), 0..1.
    pub crease: f32,
    /// Ambient: x hemisphere irradiance / π.
    pub ambient_scale: f32,
    /// Ambient at the layer's base, x the 200 m irradiance.
    pub ambient_bottom: f32,
    /// Powder depth, metres.
    pub powder_depth_m: f32,
    /// `true` cloudscape's strong silver lining (`phase_v2` with the `phase.*` knobs); `false`
    /// today's subtle two-lobe phase, bit for bit.
    pub strong_silver: bool,
    pub g_fwd: f32,
    pub g_back: f32,
    pub fwd_weight: f32,
    /// Direct sunlight on the v2 clouds, x (cloudscape `uSunBright` "Sunlight" 2.0: the sun and the
    /// ambient are both x2 there, so their ratio is the sky's own).
    pub sun_scale: f32,
    /// Primary march samples per ray (cloudscape `uCloudSteps`, `steps = mix(0.4 N, N, seg / 12 km)`,
    /// `dt = seg / steps`; presets Low 48, Medium 80, High 120, Ultra 150).
    pub march_steps: u32,
    /// `true` keeps our lighting LOD (2 light samples past T < 0.3 or 15 % of the reach); `false`
    /// (cloudscape) every lit sample gets the full light march.
    pub light_lod: bool,
}

/// cloudscape's primary step count for a segment of `seg_m` metres with `n` steps (`marchClouds`:
/// `mix(0.4 n, n, saturate(seg / 12 km))`).
#[allow(clippy::cast_precision_loss)]
pub fn march_steps(seg_m: f32, n: u32) -> f32 {
    let n = n as f32;
    let k = (seg_m / 12_000.0).clamp(0.0, 1.0);
    (0.4 * n + (n - 0.4 * n) * k).max(1.0)
}

/// The light march's step growth (cloudscape `lightOD`).
// tunables: const (cloudscape's geometric step series: with step0 and steps it is the march; step0 is the knob)
pub const LIGHT_STEP_GROWTH: f32 = 1.8;

/// Distance the light march reaches with `steps` steps from `step0_m` (`step0 · (g^n − 1)/(g − 1)`).
#[must_use]
pub fn light_reach(step0_m: f32, steps: u32) -> f32 {
    let n = i32::try_from(steps).unwrap_or(i32::MAX);
    step0_m * (LIGHT_STEP_GROWTH.powi(n) - 1.0) / (LIGHT_STEP_GROWTH - 1.0)
}

/// What one light sample adds (density units, before the step length): base + mid erosion for the
/// first `eroded_samples`, then base x 0.8 (cloudscape `lightOD`).
#[must_use]
pub fn light_sample(i: u32, eroded_samples: u32, base: f32, eroded: impl FnOnce() -> f32) -> f32 {
    if base <= 0.0 {
        return 0.0;
    }
    if i < eroded_samples {
        eroded()
    } else {
        base * 0.8
    }
}

/// Nubis in-scatter probability (Schneider 2017; cloudscape :1137-1141): thin outer density and
/// cloud bases receive less in-scattered light. `d0` is the density before sharpness.
#[must_use]
pub fn in_scatter(d0: f32, h: f32, crease: f32) -> f32 {
    let depth_p = 0.05 + (d0 * 1.5).clamp(0.0, 1.0).powf(remap(h, 0.3, 0.85, 0.5, 2.0).clamp(0.5, 2.0));
    let vert_p = remap(h, 0.07, 0.14, 0.1, 1.0).clamp(0.1, 1.0).powf(0.8);
    mix(1.0, (depth_p * vert_p * 1.6).clamp(0.0, 1.0), crease)
}

/// The ambient's share of the in-scatter probability (cloudscape: `mix(1, in, 0.6)`, so >= 0.4).
#[must_use]
pub fn ambient_in_scatter(in_scatter: f32) -> f32 {
    mix(1.0, in_scatter, 0.6)
}

/// cloudscape's powder: `mix(1, 1 − exp(−σ · depth), 0.6 · saturate(0.5 − 0.5 cosθ) + 0.2)`.
#[must_use]
pub fn powder_v2(sigma_per_m: f32, depth_m: f32, cos_t: f32) -> f32 {
    let w = 0.6 * (0.5 - 0.5 * cos_t).clamp(0.0, 1.0) + 0.2;
    mix(1.0, 1.0 - (-sigma_per_m * depth_m).exp(), w)
}

/// The v2 ambient at height fraction `h` from the two irradiance texels (`irr[0]` at 200 m,
/// `irr[1]` at 3 km, each already / π): `mix(bottom · E0, E1, h) · scale`.
#[must_use]
pub fn ambient_v2(irr: [Vec3; 2], h: f32, l: &Light2) -> Vec3 {
    (irr[0] * l.ambient_bottom).lerp(irr[1], h.clamp(0.0, 1.0)) * l.ambient_scale
}

/// Hemisphere irradiance / π of a sky `radiance(dir)` (y up), cloudscape `FS_IRR`'s quadrature:
/// `N` Fibonacci directions uniform in z, `E = 2π/N · Σ L · z`.
pub fn irradiance_over_pi(radiance: impl Fn(Vec3) -> Vec3, n: u32) -> Vec3 {
    let mut e = Vec3::ZERO;
    for i in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let (z, phi) = ((i as f32 + 0.5) / n as f32, i as f32 * 2.399_963_2);
        let sr = (1.0 - z * z).max(0.0).sqrt();
        e += radiance(Vec3::new(sr * phi.cos(), z, sr * phi.sin())) * z;
    }
    #[allow(clippy::cast_precision_loss)]
    let scale = 2.0 * PI / n as f32 / PI;
    e * scale
}

/// Henyey-Greenstein, normalised over the sphere (`cloud_common.wesl` `henyey_greenstein`).
#[must_use]
pub fn henyey_greenstein(g: f32, cos_t: f32) -> f32 {
    let g2 = g * g;
    let d = 1.0 + g2 - 2.0 * g * cos_t;
    (1.0 - g2) / (4.0 * PI * d * d.max(1e-4).sqrt())
}

/// cloudscape `cloudPhase(c, k)`: `mix(HG(c, g_back · k), HG(c, g_fwd · k), fwd_weight)`.
#[must_use]
pub fn phase_v2(cos_t: f32, k: f32, l: &Light2) -> f32 {
    mix(henyey_greenstein(l.g_back * k, cos_t), henyey_greenstein(l.g_fwd * k, cos_t), l.fwd_weight)
}

/// The 3-term Beer of cloudscape (Wrenninge 2013, a = b = c = 0.5): `phase(1)·e^{-τ} +
/// 0.5 phase(0.5)·e^{-τ/2} + 0.25 phase(0.25)·e^{-τ/4}`.
#[must_use]
pub fn beer3(od: f32, cos_t: f32, l: &Light2) -> f32 {
    phase_v2(cos_t, 1.0, l) * (-od).exp() + 0.5 * phase_v2(cos_t, 0.5, l) * (-od * 0.5).exp() + 0.25 * phase_v2(cos_t, 0.25, l) * (-od * 0.25).exp()
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}
