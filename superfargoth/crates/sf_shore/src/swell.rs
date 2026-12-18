//! The swell that drives the shore's rim and the open sea around it: a port of Swash `src/ocean/longwaves.ts` at
//! `3ff9796` (MIT), function by function and in double precision, as there.
//!
//! Two systems from two storms: one long-crested groundswell component at the peak period with most of the energy
//! (`regular`), and eleven components of a younger swell (a narrow JONSWAP, gamma `peakedness`, 0.85..1.25 of its own
//! peak at `young_peak` times the groundswell's frequency), spread in direction by cos^2s with Mitsuyasu's s(f), paired by
//! a golden-ratio permutation; the two systems cross at `crossing` (`longwaves.ts:1-38`).
//!
//! The one change: Swash builds every wavenumber for its fixed shelf depth `SHELF_DEPTH` 2.2 m; here the depth is the
//! square's measured rim depth ([`LongWaves::shelf`], `shore-sim.md` "Local frame and placement"), the mechanism and not
//! the case.

use crate::GRAVITY;
use std::f64::consts::PI;

/// Components of the swell: 1 groundswell + 11 younger swell (`longwaves.ts:83`).
// tunables: const (a layout: the shaders' uniform arrays hold this many)
pub const SWELL_COUNT: usize = 12;
/// Frequencies of the younger swell in units of its own peak (`longwaves.ts:85`). // tunables: const (the spectrum's core)
pub const SWELL_BAND: [f64; 2] = [0.85, 1.25];
/// No component comes in further than this off the beach's normal, radians (`longwaves.ts:93`).
// tunables: const (refraction limit of the method)
const LIMIT: f64 = PI / 4.0;
/// Within this of the normal the two systems close up and change sides, radians (`longwaves.ts:98`).
// tunables: const (continuity of the method)
const SIDE_BLEND: f64 = 0.05;
/// Harmonics of the cnoidal profile (`longwaves.ts:100`). // tunables: const (fixed by the shader's six weights)
pub const SWELL_HARMONICS: usize = 6;
/// Highest nome q of the profile (`longwaves.ts:108`, also the cap of `swell_shape` in the shader). // tunables: const
/// (keeps the dispersion-free solver from breaking set waves early; Swash's 1D replica)
pub const SWELL_PEAK: f64 = 0.15;

/// The swell's settings (`Swell`, `longwaves.ts:41-81`). Directions in the square's local frame: 0 = towards +X,
/// PI/2 = towards +Z, onto the beach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swell {
    /// Significant height on the shelf in front of the beach, m (four standard deviations).
    pub height: f64,
    /// Peak period of the groundswell, s.
    pub period: f64,
    /// Mean travel direction, radians, local frame.
    pub direction: f64,
    /// s_max of the younger swell's spreading at its peak.
    pub spreading: f64,
    /// JONSWAP peak enhancement gamma of the younger swell.
    pub peakedness: f64,
    /// Share of the energy in the groundswell, 0..1.
    pub regular: f64,
    /// Angle between the two systems' mean directions, radians.
    pub crossing: f64,
    /// Peak frequency of the younger swell in units of the groundswell's.
    pub young_peak: f64,
}

impl Default for Swell {
    /// Swash's defaults (`longwaves.ts:196`).
    fn default() -> Self {
        Self {
            // tunables: const (Swash's default; the tunable shore.swell.height overrides it in ShoreSettings::read)
            height: 0.42,
            period: 7.7,
            direction: PI / 2.0 - 0.16,
            // tunables: const (Swash's default; the tunable shore.swell.spreading overrides it in ShoreSettings::read)
            spreading: 25.0,
            peakedness: 7.0,
            regular: 0.9,
            crossing: PI / 4.0,
            young_peak: 1.15,
        }
    }
}

/// Linear dispersion, solved with Newton's method from Eckart's estimate (`wavenumber`, `longwaves.ts:111-121`).
pub fn wavenumber(omega: f64, depth: f64) -> f64 {
    let deep = omega * omega / GRAVITY;
    let mut k = deep / (deep * depth).max(1e-6).tanh().sqrt();
    for _ in 0..6 {
        let t = (k * depth).tanh();
        let f = GRAVITY * k * t - omega * omega;
        let df = GRAVITY * (t + k * depth * (1.0 - t * t));
        k -= f / df;
    }
    k
}

/// Weights of the cnoidal harmonics for a wave of crest-to-trough `height`, wavenumber `k`, in water `depth` deep,
/// relative to the first and scaled so the odd ones sum to 1 (`swellShape`, `longwaves.ts:129-140`).
pub fn swell_shape(height: f64, k: f64, depth: f64) -> [f64; SWELL_HARMONICS] {
    let l = 2.0 * PI / k;
    let u = height * l * l / (depth * depth * depth);
    let t = ((u - 10.0) / 30.0).clamp(0.0, 1.0);
    let blend = t * t * (3.0 - 2.0 * t);
    let q = (u / 210.0 * (1.0 - blend) + (-2.0 * PI * PI / (3.0 * u.max(1e-6)).sqrt()).exp() * blend).min(SWELL_PEAK);
    let mut r = [0.0; SWELL_HARMONICS];
    for (i, v) in r.iter_mut().enumerate() {
        let n = (i + 1) as f64;
        *v = n * q.powi(i as i32) * (1.0 - q * q) / (1.0 - q.powi(2 * (i as i32 + 1)));
    }
    let odd: f64 = r.iter().step_by(2).sum();
    r.map(|v| v / odd)
}

/// JONSWAP spectrum up to a constant at `f` in units of the peak frequency (`jonswap`, `longwaves.ts:143-147`).
pub fn jonswap(f: f64, gamma: f64) -> f64 {
    if f <= 0.0 {
        return 0.0;
    }
    let sigma = if f <= 1.0 { 0.07 } else { 0.09 };
    f.powf(-5.0) * (-1.25 * f.powf(-4.0)).exp() * gamma.powf((-(f - 1.0).powi(2) / (2.0 * sigma * sigma)).exp())
}

/// Mitsuyasu's spreading exponent at `f` (units of the peak frequency) (`spreadingAt`, `longwaves.ts:150-152`).
pub fn spreading_at(f: f64, s_max: f64) -> f64 {
    s_max * if f <= 1.0 { f.powi(5) } else { f.powf(-2.5) }
}

/// The angle below which a share `u` of cos^2s(theta/2) lies, theta in -PI..PI (`spreadQuantile`, `longwaves.ts:155-165`).
pub fn spread_quantile(s: f64, u: f64) -> f64 {
    const N: usize = 720; // tunables: const (Swash's integration grid)
    let density = |i: usize| ((-PI + 2.0 * PI * i as f64 / N as f64) / 2.0).cos().powf(2.0 * s);
    let mut cdf = [0.0f64; N + 1];
    for i in 1..=N {
        cdf[i] = cdf[i - 1] + 0.5 * (density(i - 1) + density(i));
    }
    let target = u * cdf[N];
    let mut i = 1;
    while i < N && cdf[i] < target {
        i += 1;
    }
    let t = (target - cdf[i - 1]) / (cdf[i] - cdf[i - 1]).max(1e-300);
    -PI + 2.0 * PI / N as f64 * ((i - 1) as f64 + t)
}

/// Frequencies splitting the JONSWAP over `band` into `count` parts of equal energy, at their middles
/// (`equalEnergyFrequencies`, `longwaves.ts:168-181`).
pub fn equal_energy_frequencies(gamma: f64, count: usize, band: [f64; 2]) -> Vec<f64> {
    const N: usize = 400; // tunables: const (Swash's integration grid)
    let [lo, hi] = band;
    let step = (hi - lo) / N as f64;
    let mut cdf = [0.0f64; N + 1];
    for i in 1..=N {
        cdf[i] = cdf[i - 1] + 0.5 * (jonswap(lo + (i - 1) as f64 * step, gamma) + jonswap(lo + i as f64 * step, gamma)) * step;
    }
    let mut out = Vec::with_capacity(count);
    let mut i = 1;
    for j in 0..count {
        let target = (j as f64 + 0.5) / count as f64 * cdf[N];
        while i < N && cdf[i] < target {
            i += 1;
        }
        out.push(lo + step * ((i - 1) as f64 + (target - cdf[i - 1]) / (cdf[i] - cdf[i - 1]).max(1e-300)));
    }
    out
}

/// The swell at one moment as the GPU gets it (`SeaState`, `longwaves.ts:184-191`; WGSL struct `SwellParams`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeaState {
    /// Per component kx, kz, omega and the phase at that moment wrapped to [-PI, PI).
    pub wave: [[f32; 4]; SWELL_COUNT],
    /// Per component amplitude times the gain, velocity factor c/h, direction x and z.
    pub amp: [[f32; 4]; SWELL_COUNT],
    /// Travel direction of the swell, x and z.
    pub heading: [f32; 2],
}

/// The twelve swell components (`LongWaves`, `longwaves.ts:195-296`).
#[derive(Clone, Debug, PartialEq)]
pub struct LongWaves {
    /// The settings the components were built from.
    pub swell: Swell,
    /// Depth the wavenumbers are built for, m: the square's rim depth (Swash: `SHELF_DEPTH` 2.2).
    pub shelf: f64,
    /// `[kx, kz, omega, phase at time 0, amplitude, speed factor c/h, dirX, dirZ]`; the groundswell first.
    pub components: Vec<[f64; 8]>,
}

impl LongWaves {
    /// The components of `swell` on a rim `shelf` metres deep (`LongWaves.set`, `longwaves.ts:211-243`).
    pub fn new(swell: Swell, shelf: f64) -> Self {
        let mut waves = Self { swell, shelf, components: Vec::with_capacity(SWELL_COUNT) };
        waves.set(swell);
        waves
    }

    /// Rebuilds the components for `swell` (`longwaves.ts:211-243`).
    pub fn set(&mut self, swell: Swell) {
        self.swell = swell;
        let Swell { height, period, direction, spreading, peakedness, regular, crossing, young_peak } = swell;
        let young = SWELL_COUNT - 1;
        let normal = PI / 2.0;
        let side = ((direction - normal) / SIDE_BLEND).clamp(-1.0, 1.0);
        let core = normal + (direction + side * (1.0 - regular) * crossing - normal).clamp(-LIMIT, LIMIT);
        let mean = normal + (direction - side * regular * crossing - normal).clamp(-LIMIT, LIMIT);
        // JS Math.round: half rounds up; 11 * 0.618 = 6.80 is no half either way.
        let step = (young as f64 * 0.618_033_988_75).round() as usize;
        let own = equal_energy_frequencies(peakedness, young, SWELL_BAND);
        let off: Vec<f64> = own
            .iter()
            .enumerate()
            .map(|(j, &f)| spread_quantile(spreading_at(f, spreading), ((j * step) % young) as f64 / young as f64 + 0.5 / young as f64))
            .collect();
        let m = mean - normal;
        let max_off = off.iter().copied().fold(1e-9, f64::max);
        let max_neg = off.iter().map(|v| -v).fold(1e-9, f64::max);
        let narrow = ((LIMIT - m) / max_off).min((LIMIT + m) / max_neg).clamp(0.0, 1.0);
        let mut waves = vec![(1.0, core)];
        waves.extend(own.iter().zip(&off).map(|(&f, &o)| (f * young_peak, mean + narrow * o)));
        self.components.clear();
        for (i, (f, dir)) in waves.into_iter().enumerate() {
            let omega = 2.0 * PI * f / period;
            let k = wavenumber(omega, self.shelf);
            let (dz, dx) = dir.sin_cos();
            let share = if i == 0 { regular } else { (1.0 - regular) / young as f64 };
            let amp = height / 4.0 * (2.0 * share).sqrt();
            let phase0 = 2.0 * PI * ((i as f64 * 0.569_840_290_9 + 0.17) % 1.0);
            self.components.push([k * dx, k * dz, omega, phase0, amp, omega / (k * self.shelf), dx, dz]);
        }
    }

    /// The swell at `time` with every amplitude times `gain`; phases formed here in double precision
    /// (`pack`, `longwaves.ts:250-260`).
    pub fn pack(&self, time: f64, gain: f64) -> SeaState {
        let mut out = SeaState::default();
        for (i, c) in self.components.iter().enumerate() {
            let phase = c[3] - c[2] * time;
            let wrapped = phase - 2.0 * PI * (phase / (2.0 * PI) + 0.5).floor();
            out.wave[i] = [c[0] as f32, c[1] as f32, c[2] as f32, wrapped as f32];
            out.amp[i] = [(c[4] * gain) as f32, c[5] as f32, c[6] as f32, c[7] as f32];
        }
        let (s, c) = self.swell.direction.sin_cos();
        out.heading = [c as f32, s as f32];
        out
    }

    /// `sea_at` inside the square on the CPU, without shelter: the elevation at local (x, z) and `time`
    /// (`elevation`, `longwaves.ts:282-295`).
    pub fn elevation(&self, x: f64, z: f64, time: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for c in &self.components {
            let p = c[0] * x + c[1] * z - c[2] * time + c[3];
            re += c[4] * p.cos();
            im += c[4] * p.sin();
        }
        let a = re.hypot(im);
        if a < 1e-9 {
            return 0.0;
        }
        let c0 = &self.components[0];
        let w = swell_shape(2.0 * a, c0[0].hypot(c0[1]), self.shelf);
        let phi = im.atan2(re);
        a * w.iter().enumerate().map(|(n, v)| v * ((n + 1) as f64 * phi).cos()).sum::<f64>()
    }
}
