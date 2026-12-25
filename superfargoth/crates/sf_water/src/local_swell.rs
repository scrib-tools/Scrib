//! The local swell around a square of open sea (`shore-sim.md` S3b; water-look doc 2.5, 3): Swash's `sea_at`, one
//! function for the rim of a shallow-water solver and for the open sea around it, ported from `src/ocean/seaSample.ts`
//! (`SEA_WGSL`, `sea_at` `:82-168`) at commit `339d120` (MIT, Copyright (c) 2026 Zicore), in `f32` as the GPU computes
//! it. `sf_water_bevy/src/shaders/water_local_swell.wesl` is the WESL twin; the tests hold the two together.
//!
//! Changes from Swash: `DOMAIN_SIZE`, `SHELF_DEPTH`, `FAR_DEPTH` are [`LocalSwell`]'s (the level's square and its
//! measured depths); `scene_shelter` is 1 (no land in the swell's path, `shore-sim.md` "Local frame and placement");
//! [`LocalSwell`] places the square anywhere in the world with its own axes ([`LocalSwell::at`],
//! [`LocalSwell::ex`], [`LocalSwell::ez`]), and [`LocalSwell::weight`] is the swell's weight around the square (1 inside,
//! fading to 0 over `sea_depth_far`'s 150 m ramp, where the FFT swell and shore trains take over).
//!
//! Ours (sea state into the square, `shore-sim.md` "Sea state at the rim"): beyond the rim the height follows the
//! depth-limited envelope [`envelope`] when the square's components carry a breaking `reach` (the depth at which their
//! unbroken rim height would break; 0 keeps Swash's pure shoaling gain).

// A verbatim port keeps Swash's one-letter names (k, q, z, ...) and literals (6.2831853, 19.7392088) as written, as
// `sf_shore::sea` does; docs quote Swash's identifiers as written.
#![allow(
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::approx_constant,
    clippy::excessive_precision,
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use std::f32::consts::FRAC_PI_2;

use glam::{DVec2, Vec2};

/// Components of the swell (`SWELL_COUNT`, `longwaves.ts:83`). // tunables: const (a layout: the shaders' uniform arrays hold this many)
pub const SWELL_COUNT: usize = 12;
/// Metres over which the open sea deepens from the rim depth to the far depth (`sea_depth_far`, `seaSample.ts:26`) and
/// over which the local swell hands back to our own swell. // tunables: const (Swash's shelf geometry, `seaSample.ts`)
pub const FAR_RAMP_M: f32 = 150.0;
/// Gravity in the shader, m/s^2 (`seaSample.ts` writes `GRAVITY` in). // tunables: const (a physical constant)
const G: f32 = 9.81;
/// Crest-to-trough height over depth at which a single wave breaks (McCowan 1894, the solitary wave's limit; the rim's cap 0.68
/// is a sea's significant height). // tunables: const (a physical limit, as in water_local_swell.wesl)
const BREAKS_AT: f32 = 0.78;
/// Highest nome q of the cnoidal profile (`SWELL_PEAK`, `longwaves.ts:108`; also the cap in `swell_shape`).
const SWELL_PEAK: f32 = 0.15; // tunables: const (Swash's profile cap, as in sf_shore::swell)

/// What `sea_at` returns (`struct SeaSample`, `seaSample.ts:70-76`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeaSample {
    /// Elevation above the still sea level, m.
    pub height: f32,
    /// Slope of the elevation along local x and z, as far as the footprint keeps it.
    pub slope: [f32; 2],
    /// Slope variance lost to the footprint.
    pub lost: f32,
    /// Depth-mean velocity along local x and z, m/s.
    pub velocity: [f32; 2],
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance from the square, zero inside (`square_distance`, `seaSample.ts:22-24`).
pub fn square_distance(domain: f32, xz: [f32; 2]) -> f32 {
    let dx = (xz[0].abs() - 0.5 * domain).max(0.0);
    let dz = (xz[1].abs() - 0.5 * domain).max(0.0);
    (dx * dx + dz * dz).sqrt()
}

/// Depth of the open sea `r` metres beyond the square: the shelf, falling to the far depth within 150 m
/// (`sea_depth_far`, `seaSample.ts:26-28`).
pub fn depth_far(shelf: f32, far: f32, r: f32) -> f32 {
    shelf + (far - shelf) * smoothstep(0.0, FAR_RAMP_M, r)
}

/// Wavenumber for angular frequency `w` in water `d` deep: two Newton steps from Fenton and McKee's estimate
/// (`sea_wavenumber`, `seaSample.ts:33-43`).
pub fn sea_wavenumber(w: f32, d: f32) -> f32 {
    let w2 = w * w;
    let deep = w2 / G;
    let mut k = deep / (deep * d).powf(0.75).tanh().powf(0.666_666_7);
    for _ in 0..2 {
        let t = (k * d).tanh();
        k -= (G * k * t - w2) / (G * (t + k * d * (1.0 - t * t)));
    }
    k
}

/// The cnoidal profile's six weights, odd sum 1 (`swell_shape`, `seaSample.ts:48-66`): `(a, b)` = harmonics 1-3 and 4-6.
pub fn swell_shape(height: f32, k: f32, depth: f32) -> ([f32; 3], [f32; 3]) {
    let l = 6.283_185_3 / k;
    let ursell = height * l * l / (depth * depth * depth);
    let lerp = smoothstep(10.0, 40.0, ursell);
    let q = ((ursell / 210.0) * (1.0 - lerp) + (-19.739_208_8 / (3.0 * ursell.max(1e-6)).sqrt()).exp() * lerp).min(SWELL_PEAK);
    let q2 = q * q;
    let q3 = q2 * q;
    let q4 = q2 * q2;
    let q5 = q4 * q;
    let q6 = q3 * q3;
    let s = 1.0 - q2;
    let a = [1.0, 2.0 * q * s / (1.0 - q4), 3.0 * q2 * s / (1.0 - q6)];
    let b = [4.0 * q3 * s / (1.0 - q4 * q4), 5.0 * q4 * s / (1.0 - q5 * q5), 6.0 * q5 * s / (1.0 - q6 * q6)];
    let odd = a[0] + a[2] + b[1];
    (a.map(|v| v / odd), b.map(|v| v / odd))
}

/// The height gain beyond the rim in water `depth` deep, for a carrying wave whose shoaling gain from the rim is `shoal`
/// (`sqrt(cg_rim / cg(depth))`, Swash's `gain`): `min(shoal Hf, γ h) / min(Hf, γ h_rim)` with `Hf` the unbroken rim
/// height and `γ` the breaking ratio, written with `reach = Hf / γ` so `γ` cancels. 1 at the rim; `shoal` itself while
/// nothing breaks; the surf zone's growth to the open sea's height when the rim's swell is capped. `reach <= 0`: `shoal`.
#[must_use]
pub fn envelope(shelf: f32, reach: f32, depth: f32, shoal: f32) -> f32 {
    if reach <= 0.0 {
        return shoal;
    }
    (shoal * reach).min(depth) / reach.min(shelf).max(1e-6)
}

/// The sea at local `xz` seen with a footprint of `footprint` metres (0 for the solver) (`sea_at`, `seaSample.ts:82-168`).
/// `reach`: the components' breaking reach, m ([`envelope`]; 0 = Swash's shoaling gain beyond the rim).
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn sea_at(
    domain: f32,
    shelf: f32,
    far: f32,
    reach: f32,
    heading: [f32; 2],
    wave: &[[f32; 4]; SWELL_COUNT],
    amp: &[[f32; 4]; SWELL_COUNT],
    xz: [f32; 2],
    footprint: f32,
) -> SeaSample {
    let w0 = wave[0];
    let mut gain = 1.0f32; // scene_shelter: no land in the swell's path
    let mut depth = shelf;
    let mut ratio = 1.0f32;
    let mut rho = 1.0f32;
    let mut stretch = 0.0f32;
    let r = square_distance(domain, xz);
    if r > 0.0 {
        let k0 = sea_wavenumber(w0[2], shelf);
        depth = depth_far(shelf, far, r);
        let kd = sea_wavenumber(w0[2], depth);
        let n0 = 0.5 + k0 * shelf / (2.0 * k0 * shelf).sinh();
        let nd = 0.5 + kd * depth / (2.0 * kd * depth).sinh();
        gain *= envelope(shelf, reach, depth, (kd * n0 / (k0 * nd)).sqrt());
        ratio = kd / k0;
        let out = (-0.5 * domain - xz[1]).max(0.0);
        if out > 0.0 {
            let span = out.min(FAR_RAMP_M);
            for j in 0..8 {
                stretch += 1.0 - sea_wavenumber(w0[2], depth_far(shelf, far, (j as f32 + 0.5) * span / 8.0)) / k0;
            }
            rho = sea_wavenumber(w0[2], depth_far(shelf, far, out)) / k0;
            stretch = stretch * span / 8.0 + (out - span) * (1.0 - rho);
        }
    }
    let p = [xz[0], xz[1] + stretch];

    let f2 = footprint * footprint;
    let mut z = [0.0f32; 2];
    let mut zx = [0.0f32; 2];
    let mut zz = [0.0f32; 2];
    let mut lin = [0.0f32; 3];
    let mut lost = 0.0f32;
    let mut vel = [0.0f32; 2];
    for i in 0..SWELL_COUNT {
        let w = wave[i];
        let a = amp[i];
        let kv = [w[0], rho * w[1]];
        let k2 = kv[0] * kv[0] + kv[1] * kv[1];
        let keep = (-0.5 * k2 * f2).exp();
        let phase = w[0] * p[0] + w[1] * p[1] + w[3];
        let e = [a[0] * phase.cos(), a[0] * phase.sin()];
        z = [z[0] + e[0], z[1] + e[1]];
        zx = [zx[0] + kv[0] * -e[1], zx[1] + kv[0] * e[0]];
        zz = [zz[0] + kv[1] * -e[1], zz[1] + kv[1] * e[0]];
        lin = [lin[0] + e[0] * keep, lin[1] - e[1] * kv[0] * keep, lin[2] - e[1] * kv[1] * keep];
        lost += 0.5 * a[0] * a[0] * k2 * (1.0 - keep * keep);
        vel = [vel[0] + e[0] * keep * a[1] * a[2], vel[1] + e[0] * keep * a[1] * a[3]];
    }
    let z_amp = (z[0] * z[0] + z[1] * z[1]).sqrt();
    if z_amp < 1e-6 {
        return SeaSample {
            height: lin[0] * gain,
            slope: [lin[1] * gain, lin[2] * gain],
            lost: lost * gain * gain,
            velocity: [vel[0] * gain, vel[1] * gain],
        };
    }
    let k_rim = (w0[0] * w0[0] + w0[1] * w0[1]).sqrt();
    let (sa, sb) = swell_shape(2.0 * z_amp * gain, k_rim * ratio, depth);
    let c = [z[0] / z_amp, z[1] / z_amp];
    let d_a = [c[0] * zx[0] + c[1] * zx[1], c[0] * zz[0] + c[1] * zz[1]];
    let d_phase = [(c[0] * zx[1] - c[1] * zx[0]) / z_amp, (c[0] * zz[1] - c[1] * zz[0]) / z_amp];
    let weight = [sa[1], sa[2], sb[0], sb[1], sb[2]];
    let mut s = [lin[0] * sa[0], lin[1] * sa[0], lin[2] * sa[0], lost * sa[0] * sa[0]];
    let kc = (w0[0] * w0[0] + (rho * w0[1]) * (rho * w0[1])).sqrt();
    let e1 = (-0.5 * kc * kc * f2).exp();
    let e2 = e1 * e1;
    let mut keep = e2 * e2;
    let mut rise = keep * e1;
    let mut h = [c[0] * c[0] - c[1] * c[1], 2.0 * c[0] * c[1]];
    for (j, &wn) in weight.iter().enumerate() {
        let n = (j + 2) as f32;
        s[0] += z_amp * h[0] * (wn * keep);
        s[1] += (d_a[0] * h[0] - n * z_amp * h[1] * d_phase[0]) * (wn * keep);
        s[2] += (d_a[1] * h[0] - n * z_amp * h[1] * d_phase[1]) * (wn * keep);
        s[3] += 0.5 * (z_amp * wn) * (z_amp * wn) * n * n * kc * kc * (1.0 - keep * keep);
        h = [h[0] * c[0] - h[1] * c[1], h[1] * c[0] + h[0] * c[1]];
        keep *= rise;
        rise *= e2;
    }
    let a0 = amp[0];
    let kd = (d_phase[0] * d_phase[0] + d_phase[1] * d_phase[1]).sqrt();
    let along = if kd > 0.5 * kc && kd < 2.0 * kc {
        [d_phase[0] / kd.max(1e-6), d_phase[1] / kd.max(1e-6)]
    } else {
        heading
    };
    let v = [
        sa[0] * vel[0] + (s[0] - sa[0] * lin[0]) * a0[1] * along[0],
        sa[0] * vel[1] + (s[0] - sa[0] * lin[0]) * a0[1] * along[1],
    ];
    SeaSample { height: s[0] * gain, slope: [s[1] * gain, s[2] * gain], lost: s[3] * gain * gain, velocity: [v[0] * gain, v[1] * gain] }
}

/// Where the waves of [`sea_at`] break on the way in: (breaking ratio 0..1, phase of the local wave, 0 at its crest and falling
/// with time). The ratio is each wave's own height as if nothing had broken it, against what the depth holds, through the shore
/// trains' smooth minimum, so [`crate::SurfFoam`]'s thresholds mean the same here. None (0) in deeper water and behind the square's rim.
pub fn sea_breaking(domain: f32, shelf: f32, far: f32, reach: f32, wave: &[[f32; 4]; SWELL_COUNT], amp: &[[f32; 4]; SWELL_COUNT], xz: [f32; 2]) -> [f32; 2] {
    let w = wave[0][2];
    let r = square_distance(domain, xz);
    let depth = depth_far(shelf, far, r);
    let k0 = sea_wavenumber(w, shelf);
    let kd = sea_wavenumber(w, depth);
    let n0 = 0.5 + k0 * shelf / (2.0 * k0 * shelf).sinh();
    let nd = 0.5 + kd * depth / (2.0 * kd * depth).sinh();
    // The height gain from the rim as if nothing broke: the rim's own cap undone, no cap here.
    let gain = (kd * n0 / (k0 * nd)).sqrt() * if reach > 0.0 { reach / reach.min(shelf).max(1e-6) } else { 1.0 };
    let most: f32 = amp.iter().map(|a| a[0]).sum();
    if 2.0 * most * gain < 0.5 * BREAKS_AT * depth {
        return [0.0, 0.0];
    }
    let mut stretch = 0.0f32;
    let out = (-0.5 * domain - xz[1]).max(0.0);
    if out > 0.0 {
        let span = out.min(FAR_RAMP_M);
        for j in 0..8 {
            stretch += 1.0 - sea_wavenumber(w, depth_far(shelf, far, (j as f32 + 0.5) * span / 8.0)) / k0;
        }
        stretch = stretch * span / 8.0 + (out - span) * (1.0 - sea_wavenumber(w, depth_far(shelf, far, out)) / k0);
    }
    let mut z = [0.0f32; 2];
    for (w, a) in wave.iter().zip(amp) {
        let phase = w[0] * xz[0] + w[1] * (xz[1] + stretch) + w[3];
        z = [z[0] + a[0] * phase.cos(), z[1] + a[0] * phase.sin()];
    }
    let x = 2.0 * (z[0] * z[0] + z[1] * z[1]).sqrt() * gain / (BREAKS_AT * depth);
    [x / (x * x * x * x + 1.0).powf(0.25), z[1].atan2(z[0])]
}

/// The local swell around a shore square: the components `LongWaves.pack` gives the solver's rim, the square's frame
/// and the depths `sea_at` reads. One function, `sea_at`, is the solver's rim and the open sea around it, so the seam
/// closes by construction (`seaSample.ts:1-12`). The GPU's uniform is `WaterParams::local_swell` (`sf_water_bevy`).
#[derive(Clone, Debug, PartialEq)]
pub struct LocalSwell {
    /// Middle of the square, world XZ, m.
    pub at: Vec2,
    /// Local +X in world XZ, unit (`ShoreFrame::ex`).
    pub ex: Vec2,
    /// Local +Z in world XZ, unit: from the open sea onto the beach (`ShoreFrame::ez`).
    pub ez: Vec2,
    /// Side of the square, m (`DOMAIN_SIZE`).
    pub domain: f32,
    /// Depth at the square's rim, m (`SHELF_DEPTH`).
    pub shelf: f32,
    /// Depth of the open sea once the shelf has fallen away, m (`FAR_DEPTH`).
    pub far: f32,
    /// The components' breaking reach, m ([`envelope`]; 0 = Swash's shoaling gain beyond the rim).
    pub reach: f32,
    /// Per component kx, kz, omega, phase at the moment drawn (`sea_wave`).
    pub wave: [[f32; 4]; SWELL_COUNT],
    /// Per component amplitude times gain, c / h, direction x and z (`sea_amp`).
    pub amp: [[f32; 4]; SWELL_COUNT],
    /// Travel direction of the swell, local x and z (`sea_heading`).
    pub heading: [f32; 2],
    /// The two seas share the ramp by their power, so the height stays (`water.sea_even_join`); off: by their height, which
    /// loses up to 30 % half way, as two seas that know nothing of each other partly cancel.
    pub even: bool,
}

impl LocalSwell {
    /// World XZ `p` in the square's local frame (`ShoreFrame`).
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_local(&self, p: DVec2) -> [f32; 2] {
        let d = p - self.at.as_dvec2();
        [(d.x * f64::from(self.ex.x) + d.y * f64::from(self.ex.y)) as f32, (d.x * f64::from(self.ez.x) + d.y * f64::from(self.ez.y)) as f32]
    }

    /// A local xz direction (slope or velocity) in world XZ: `ex * v.x + ez * v.y`.
    #[must_use]
    pub fn to_world(&self, v: [f32; 2]) -> Vec2 {
        self.ex * v[0] + self.ez * v[1]
    }

    /// Distance from the square, zero inside, m.
    #[must_use]
    pub fn square_distance(&self, p: DVec2) -> f32 {
        square_distance(self.domain, self.to_local(p))
    }

    /// Weight of the local swell at world XZ `p`: 1 inside and at the rim, fading over `sea_depth_far`'s 150 m ramp to
    /// 0, where our own FFT swell and shore trains take over (the FFT swell's complement, as the shore trains are).
    #[must_use]
    pub fn weight(&self, p: DVec2) -> f32 {
        1.0 - smoothstep(0.0, FAR_RAMP_M, self.square_distance(p))
    }

    /// What is drawn of (this swell, our own FFT swell and shore trains) at world XZ `p`.
    #[must_use]
    pub fn shares(&self, p: DVec2) -> [f32; 2] {
        let w = self.weight(p);
        if !self.even {
            return [w, 1.0 - w];
        }
        if w <= 0.0 || w >= 1.0 {
            return [w, 1.0 - w];
        }
        [(w * FRAC_PI_2).sin(), (w * FRAC_PI_2).cos()]
    }

    /// [`sea_breaking`] at world XZ `p`.
    #[must_use]
    pub fn breaking(&self, p: DVec2) -> [f32; 2] {
        sea_breaking(self.domain, self.shelf, self.far, self.reach, &self.wave, &self.amp, self.to_local(p))
    }

    /// `sea_at` at world XZ `p` seen with `footprint` metres, slope and velocity in world XZ (directions only; the
    /// height is above the still sea level).
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn sea_at(&self, p: DVec2, footprint: f32) -> SeaSample {
        let local = sea_at(self.domain, self.shelf, self.far, self.reach, self.heading, &self.wave, &self.amp, self.to_local(p), footprint);
        let slope = self.to_world(local.slope);
        let velocity = self.to_world(local.velocity);
        SeaSample { height: local.height, slope: [slope.x, slope.y], lost: local.lost, velocity: [velocity.x, velocity.y] }
    }
}
