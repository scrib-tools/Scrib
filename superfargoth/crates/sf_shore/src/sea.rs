//! The CPU twin of the shader's `sea_at`: a port of Swash `src/ocean/seaSample.ts` (`SEA_WGSL`) at `3ff9796` (MIT), in
//! `f32` as the GPU computes it, line by line. One function for the rim of the solver (`continuity`) and the open sea the
//! material draws, so the two agree at the seam by construction (`seaSample.ts:1-12`). The WESL copy is
//! `sf_shore_bevy/src/shaders/shore_sea.wesl`; the tests hold the two to Swash's CPU `elevation`.
//!
//! Changes from Swash: `DOMAIN_SIZE`, `SHELF_DEPTH`, `FAR_DEPTH` come from [`SeaShape`] (the level's square and its
//! measured depths); `scene_shelter` is 1 (no land in the swell's path, `shore-sim.md` "Local frame and placement").

use crate::swell::{SWELL_COUNT, SWELL_PEAK, SeaState};

/// Gravity in the shader, m/s^2 (`seaSample.ts` writes `GRAVITY` in). // tunables: const (a physical constant)
const G: f32 = 9.81;
/// Metres over which the open sea deepens from the rim depth to the far depth (`sea_depth_far`, `seaSample.ts`).
/// // tunables: const (Swash's shelf geometry; the far depth itself is measured from the level)
pub const FAR_RAMP: f32 = 150.0;

/// The world numbers `sea_at` needs (Swash `WORLD_WGSL`, `contracts.ts:22-29`), per level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeaShape {
    /// Side of the simulated square, m (Swash `DOMAIN_SIZE`).
    pub domain: f32,
    /// Depth at the square's rim, m (Swash `SHELF_DEPTH`).
    pub shelf: f32,
    /// Depth of the open sea once the shelf has fallen away, m (Swash `FAR_DEPTH`).
    pub far: f32,
}

/// What `sea_at` returns (`struct SeaSample`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeaSample {
    /// Elevation above the still sea level, m.
    pub height: f32,
    /// Slope of the elevation along x and z, as far as the footprint keeps it.
    pub slope: [f32; 2],
    /// Slope variance lost to the footprint.
    pub lost: f32,
    /// Depth-mean velocity along x and z, m/s.
    pub velocity: [f32; 2],
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl SeaShape {
    /// Distance from the simulated square, zero inside (`square_distance`).
    pub fn square_distance(&self, xz: [f32; 2]) -> f32 {
        let dx = (xz[0].abs() - 0.5 * self.domain).max(0.0);
        let dz = (xz[1].abs() - 0.5 * self.domain).max(0.0);
        (dx * dx + dz * dz).sqrt()
    }

    /// Depth of the open sea `r` metres beyond the square (`sea_depth_far`).
    pub fn depth_far(&self, r: f32) -> f32 {
        self.shelf + (self.far - self.shelf) * smoothstep(0.0, FAR_RAMP, r)
    }
}

/// Wavenumber for angular frequency `w` in water `d` deep: two Newton steps from Fenton and McKee's estimate
/// (`sea_wavenumber`).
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

/// The cnoidal profile's six weights, odd sum 1 (`swell_shape`): `(a, b)` = harmonics 1-3 and 4-6.
pub fn swell_shape(height: f32, k: f32, depth: f32) -> ([f32; 3], [f32; 3]) {
    let l = 6.283_185_3 / k;
    let ursell = height * l * l / (depth * depth * depth);
    let lerp = smoothstep(10.0, 40.0, ursell);
    let q = ((ursell / 210.0) * (1.0 - lerp) + (-19.739_208_8 / (3.0 * ursell.max(1e-6)).sqrt()).exp() * lerp).min(SWELL_PEAK as f32);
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

/// The sea at local `xz` seen with a footprint of `footprint` metres (0 for the solver) (`sea_at`, `seaSample.ts:82-168`).
pub fn sea_at(u: &SeaState, shape: &SeaShape, xz: [f32; 2], footprint: f32) -> SeaSample {
    let w0 = u.wave[0];
    let mut gain = 1.0f32; // scene_shelter: no land in the swell's path
    let mut depth = shape.shelf;
    let mut ratio = 1.0f32;
    let mut rho = 1.0f32;
    let mut stretch = 0.0f32;
    let r = shape.square_distance(xz);
    if r > 0.0 {
        let k0 = sea_wavenumber(w0[2], shape.shelf);
        depth = shape.depth_far(r);
        let kd = sea_wavenumber(w0[2], depth);
        let n0 = 0.5 + k0 * shape.shelf / (2.0 * k0 * shape.shelf).sinh();
        let nd = 0.5 + kd * depth / (2.0 * kd * depth).sinh();
        gain *= (kd * n0 / (k0 * nd)).sqrt();
        ratio = kd / k0;
        let out = (-0.5 * shape.domain - xz[1]).max(0.0);
        if out > 0.0 {
            let span = out.min(FAR_RAMP);
            for j in 0..8 {
                stretch += 1.0 - sea_wavenumber(w0[2], shape.depth_far((j as f32 + 0.5) * span / 8.0)) / k0;
            }
            rho = sea_wavenumber(w0[2], shape.depth_far(out)) / k0;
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
        let w = u.wave[i];
        let a = u.amp[i];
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
    let amp = (z[0] * z[0] + z[1] * z[1]).sqrt();
    if amp < 1e-6 {
        return SeaSample {
            height: lin[0] * gain,
            slope: [lin[1] * gain, lin[2] * gain],
            lost: lost * gain * gain,
            velocity: [vel[0] * gain, vel[1] * gain],
        };
    }
    let k_rim = (w0[0] * w0[0] + w0[1] * w0[1]).sqrt();
    let (sa, sb) = swell_shape(2.0 * amp * gain, k_rim * ratio, depth);
    let c = [z[0] / amp, z[1] / amp];
    let d_a = [c[0] * zx[0] + c[1] * zx[1], c[0] * zz[0] + c[1] * zz[1]];
    let d_phase = [(c[0] * zx[1] - c[1] * zx[0]) / amp, (c[0] * zz[1] - c[1] * zz[0]) / amp];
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
        s[0] += amp * h[0] * (wn * keep);
        s[1] += (d_a[0] * h[0] - n * amp * h[1] * d_phase[0]) * (wn * keep);
        s[2] += (d_a[1] * h[0] - n * amp * h[1] * d_phase[1]) * (wn * keep);
        s[3] += 0.5 * (amp * wn) * (amp * wn) * n * n * kc * kc * (1.0 - keep * keep);
        h = [h[0] * c[0] - h[1] * c[1], h[1] * c[0] + h[0] * c[1]];
        keep *= rise;
        rise *= e2;
    }
    let a0 = u.amp[0];
    let kd = (d_phase[0] * d_phase[0] + d_phase[1] * d_phase[1]).sqrt();
    let along = if kd > 0.5 * kc && kd < 2.0 * kc {
        [d_phase[0] / kd.max(1e-6), d_phase[1] / kd.max(1e-6)]
    } else {
        u.heading
    };
    let v = [
        sa[0] * vel[0] + (s[0] - sa[0] * lin[0]) * a0[1] * along[0],
        sa[0] * vel[1] + (s[0] - sa[0] * lin[0]) * a0[1] * along[1],
    ];
    SeaSample {
        height: s[0] * gain,
        slope: [s[1] * gain, s[2] * gain],
        lost: s[3] * gain * gain,
        velocity: [v[0] * gain, v[1] * gain],
    }
}
