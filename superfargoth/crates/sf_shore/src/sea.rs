//! The CPU twin of the shader's `sea_at`: a port of Swash `src/ocean/seaSample.ts` (`SEA_WGSL`) at `339d120` (MIT), in
//! `f32` as the GPU computes it, line by line. One function for the rim of the solver (`continuity`) and the open sea the
//! material draws, so the two agree at the seam by construction (`seaSample.ts:1-12`). The WESL copy is
//! `sf_shore_bevy/src/shaders/shore_sea.wesl`; the tests hold the two to Swash's CPU `elevation`. The port itself lives in
//! [`sf_water::local_swell`] (shared with the CPU water query around a shore square, S3b); this module re-exports it for
//! the solver's rim.
//!
//! Changes from Swash: `DOMAIN_SIZE`, `SHELF_DEPTH`, `FAR_DEPTH` come from [`SeaShape`] (the level's square and its
//! measured depths); `scene_shelter` is 1 (no land in the swell's path, `shore-sim.md` "Local frame and placement").

use crate::swell::{SWELL_PEAK, SeaState};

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

/// The sea at local `xz` seen with a footprint of `footprint` metres (0 for the solver) (`sea_at`, `seaSample.ts:82-168`),
/// the port in `sf_water::local_swell` (shared with the CPU water query around a shore square, S3b).
pub fn sea_at(u: &SeaState, shape: &SeaShape, xz: [f32; 2], footprint: f32) -> SeaSample {
    let s = sf_water::local_swell::sea_at(shape.domain, shape.shelf, shape.far, u.reach, u.heading, &u.wave, &u.amp, xz, footprint);
    SeaSample { height: s.height, slope: s.slope, lost: s.lost, velocity: s.velocity }
}
