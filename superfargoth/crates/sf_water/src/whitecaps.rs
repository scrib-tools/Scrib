//! Whitecaps of the open sea (water.md "Ocean surface"; storm sea slice 1): foam where the surface folds, tested on the
//! **sum** of the wave cascades, and the fold threshold that makes the white cover follow a published law.
//!
//! The fold is the determinant of the displacement's Jacobian, `(1 + ∂Dx/∂x)(1 + ∂Dz/∂z) − (∂Dx/∂z)²` (Tessendorf 2001): 1 at
//! rest, under 1 where the crests pinch, under 0 where the surface crosses itself. It is taken on the combined displacement, as
//! Crest does (`UpdateFoam.compute:78-102` at 03cad68, MIT, read, not copied): each cascade alone hardly folds. Every tile size
//! divides the longest, so the sum repeats with the longest tile. Only the bands down to 2 m waves count ([`FOLD_CASCADES`]).

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss, clippy::many_single_char_names)] // small grids

use std::sync::Arc;

use glam::DVec2;
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::spectrum::{signed, Cascades, SpectrumParams, H0};
use crate::twin::inverse_2d;

/// Cascades whose fold counts, longest first: the default tiles' waves down to 2 m; shorter chop folds all the time and is not a
/// breaking crest.
pub const FOLD_CASCADES: usize = 3; // tunables: const (layout: the bands the fold sums on every grid)

/// The share of the sea that is white at `wind` (m/s, 10 m up): `W = 3.84e-6 U^3.41` (Monahan and O'Muircheartaigh 1980, as given
/// by Albert et al. 2016, doi 10.5194/acp-16-13725-2016, eq. 3; most of its data lies under 12 m/s, a tenth reaches 17 m/s, satellite fits
/// end at 20 m/s). Past `wind_max` it stays at that wind's cover.
#[must_use]
pub fn cover_law(wind: f32, wind_max: f32) -> f32 {
    3.84e-6 * wind.clamp(0.0, wind_max.max(0.0)).powf(3.41)
}

/// The fold's standard deviation over the sea to first order: that of `∂Dx/∂x + ∂Dz/∂z`, `λ √(∫ k² S dω)` over the first `count`
/// bands down to the grid's shortest wave. The fold's mean is 1.
#[must_use]
pub fn fold_deviation(params: &SpectrumParams, cascades: &Cascades, count: usize) -> f32 {
    let count = count.min(cascades.len());
    if count == 0 {
        return 0.0;
    }
    let (lo, hi) = (cascades.band(0).0.max(std::f64::consts::TAU / f64::from(cascades.size(0))), cascades.band(count - 1).1);
    // The last band is open: its shortest wave on the finest grid (256²).
    let hi = if hi.is_finite() { hi } else { std::f64::consts::PI * 256.0 / f64::from(cascades.size(count - 1)) };
    let steps = 512; // Simpson in log ω.
    let (l0, l1) = (params.omega(lo).ln(), params.omega(hi).ln());
    let h = (l1 - l0) / f64::from(steps);
    // Finite depth changes k(ω) little at the short waves that carry k²: deep water's.
    let f = |i: i32| {
        let w = (l0 + h * f64::from(i)).exp();
        let k = w * w / f64::from(crate::GRAVITY);
        params.frequency_spectrum(w) * w * k * k
    };
    let sum: f64 = f(0) + f(steps) + (1..steps).map(|i| f(i) * if i % 2 == 1 { 4.0 } else { 2.0 }).sum::<f64>();
    (f64::from(params.choppiness * params.amplitude) * (sum * h / 3.0).max(0.0).sqrt()) as f32
}

/// One step of the foam a point of the water holds: it fades over `decay` seconds and a fold under `threshold` renews it
/// (Dupuy and Bruneton 2012; `water_fft.wesl`).
#[must_use]
pub fn foam_step(held: f32, fold: f32, threshold: f32, gain: f32, decay: f32, dt: f32) -> f32 {
    (held * (-dt / decay.max(1e-3)).exp()).max(((threshold - fold) * gain).clamp(0.0, 1.0))
}

/// The derivatives of one cascade's horizontal displacement on its grid (x-major): `∂Dx/∂x`, `∂Dz/∂z`, `∂Dx/∂z`.
struct Layer {
    h0: H0,
    fft: Arc<dyn Fft<f32>>,
    grids: [Vec<f32>; 3],
}

/// The fold of the summed cascades on the CPU, at undisplaced points of the longest tile.
pub struct FoldTwin {
    params: SpectrumParams,
    layers: Vec<Layer>,
}

impl FoldTwin {
    #[must_use]
    pub fn new(params: &SpectrumParams, cascades: &Cascades, count: usize, n: usize, seed: u32) -> Self {
        let layers = (0..count.min(cascades.len())).map(|c| Layer { h0: H0::generate(params, cascades, c, n, seed), fft: FftPlanner::new().plan_fft_inverse(n), grids: std::array::from_fn(|_| vec![0.0; n * n]) });
        Self { params: *params, layers: layers.collect() }
    }

    /// Evolves every cascade to `t` seconds, as `CascadeTwin::evaluate`.
    pub fn evaluate(&mut self, t: f64) {
        let lam = self.params.choppiness;
        for l in &mut self.layers {
            let n = l.h0.n;
            let dk = std::f64::consts::TAU / f64::from(l.h0.size);
            let mut spectra = [vec![Complex32::ZERO; n * n], vec![Complex32::ZERO; n * n]];
            for iz in 0..n {
                for ix in 0..n {
                    let (i, m) = (iz * n + ix, ((n - iz) % n) * n + (n - ix) % n);
                    let (a, b) = (l.h0.h0[i], l.h0.h0[m].conj());
                    if a == Complex32::ZERO && b == Complex32::ZERO {
                        continue;
                    }
                    let k = DVec2::new(f64::from(signed(ix, n)), f64::from(signed(iz, n))) * dk;
                    let (s, c) = ((self.params.omega_repeat(k.length()) * t).rem_euclid(std::f64::consts::TAU) as f32).sin_cos();
                    let h = a * Complex32::new(c, -s) + b * Complex32::new(c, s);
                    let (k, to) = (k.as_vec2(), k.normalize().as_vec2());
                    spectra[0][i] = -h * Complex32::new(lam * k.x * to.x, lam * k.y * to.y);
                    spectra[1][i] = -h * (lam * k.x * to.y);
                }
            }
            let mut scratch = vec![Complex32::ZERO; l.fft.get_inplace_scratch_len()];
            for s in &mut spectra {
                inverse_2d(&*l.fft, s, &mut scratch, n);
            }
            for (j, (both, cross)) in spectra[0].iter().zip(&spectra[1]).enumerate() {
                l.grids[0][j] = both.re;
                l.grids[1][j] = both.im;
                l.grids[2][j] = cross.re;
            }
        }
    }

    /// The fold at undisplaced `x`, `z` (m) of the longest tile, of the cascades in `which` (bilinear, as the GPU samples: grid point
    /// `i` is drawn at the middle of texel `i`).
    #[must_use]
    pub fn fold(&self, x: f32, z: f32, which: std::ops::Range<usize>) -> f32 {
        let mut d = [0.0f32; 3];
        for l in &self.layers[which] {
            let n = l.h0.n;
            let u = (x * n as f32 / l.h0.size as f32 - 0.5).rem_euclid(n as f32);
            let v = (z * n as f32 / l.h0.size as f32 - 0.5).rem_euclid(n as f32);
            let (i, j) = (u as usize % n, v as usize % n);
            let (i1, j1, fu, fv) = ((i + 1) % n, (j + 1) % n, u.fract(), v.fract());
            for (d, g) in d.iter_mut().zip(&l.grids) {
                *d += (g[i * n + j] * (1.0 - fv) + g[i * n + j1] * fv) * (1.0 - fu) + (g[i1 * n + j] * (1.0 - fv) + g[i1 * n + j1] * fv) * fu;
            }
        }
        (1.0 + d[0]) * (1.0 + d[1]) - d[2] * d[2]
    }
}
