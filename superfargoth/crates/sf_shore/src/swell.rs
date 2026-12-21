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
//!
//! Ours ([`LongWaves::from_spectrum`], `shore-sim.md` "Sea state at the rim", owner's option A 2026-12-20): the twelve
//! components can instead come from the open sea's own spectrum, so the rim follows the wind. Equal-energy frequencies
//! over the swell cascades' band (Swash's `equalEnergyFrequencies` method, `longwaves.ts:168-181`, on our S(w)),
//! stratified Donelan-Banner directions paired by the golden ratio (Swash's `spreadQuantile` pairing, `longwaves.ts:226`),
//! shoaled and refracted from the far depth to the rim (energy flux and Snell's k sin(theta), Swash
//! `docs/notes/ocean-scales.md:103,110` at `339d120`), the refracted angle capped at [`LIMIT`] as Swash caps its own, and
//! the rim's height capped by depth-limited breaking (`Hs <= breaking * h`: crests break at 0.78 h, `sea-field.md:28`,
//! and the highest wave is 1.1-1.2 Hs, `ocean-scales.md:109`).

use crate::GRAVITY;
use sf_water::{Cascades, SpectrumParams};
use std::f64::consts::{PI, TAU};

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
    /// The components' breaking reach, m: the depth at which their unbroken rim height would break (`sea_at`'s
    /// envelope beyond the rim, `sf_water::local_swell::envelope`); 0 for Swash's own swell.
    pub reach: f32,
}

/// What [`LongWaves::from_spectrum`] reads: the open sea's state and the square's depths.
#[derive(Clone, Copy, Debug)]
pub struct SeaDrive<'a> {
    /// The open sea's spectrum (wind, fetch, amplitude) as the FFT has it.
    pub sea: &'a SpectrumParams,
    /// The FFT's cascades: cascades 0 and 1 are the swell the square's components stand in for.
    pub cascades: &'a Cascades,
    /// The sea's travel direction (the wind's `toward`) in the square's local frame, radians (PI/2 = onto the beach).
    pub direction: f64,
    /// Depth at the square's rim, m.
    pub shelf: f64,
    /// Depth of the open sea the spectrum stands for, m.
    pub far: f64,
    /// Highest significant height over depth before the sea breaks (`shore.swell.breaking`).
    pub breaking: f64,
}

/// Heights [`LongWaves::from_spectrum`] arrived at, m (significant, four standard deviations).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RimSea {
    /// Of the spectrum's band at the far depth: `4 sqrt(m0)`.
    pub far: f64,
    /// At the rim after shoaling and refraction, before breaking.
    pub unbroken: f64,
    /// At the rim after the breaking cap: what the solver's rim gets.
    pub rim: f64,
    /// `unbroken / breaking`, m: the depth at which the unbroken rim swell breaks (`SeaState::reach`).
    pub reach: f64,
}

/// Points of the log-frequency grid over which [`LongWaves::from_spectrum`] integrates S(w).
// tunables: const (an integration grid: 512 log steps keep m0 within 0.1 % of `band_variance`)
const SPECTRUM_STEPS: usize = 512;
/// The equal-energy band that carries the profile (slot 0): 5 of 0..12, just below the median, where a JONSWAP peaks.
// tunables: const (a slot of the layout, fixed so slots never swap)
pub const CARRIER: usize = 5;
/// Upper wavenumber when the swell band has no upper edge (a single cascade), rad/m: 2 m waves.
// tunables: const (a band edge of the method, only reached with one cascade)
const K_TOP: f64 = PI;

/// Group velocity of angular frequency `omega` in water `depth` deep, m/s.
#[must_use]
pub fn group_velocity(omega: f64, depth: f64) -> f64 {
    let k = wavenumber(omega, depth);
    let kh2 = 2.0 * k * depth;
    let n = if kh2 > 40.0 { 0.5 } else { 0.5 * (1.0 + kh2 / kh2.sinh().max(1e-12)) };
    n * omega / k
}

/// Shoaling and refraction of one component of angular frequency `omega` from water `far` deep to the rim `shelf` deep,
/// travelling `off` radians off the beach's normal at the far depth: `(amplitude factor, angle off the normal at the
/// rim)`. Energy flux along the normal is kept (`sqrt(cg_far / cg_rim) sqrt(cos off / cos off_rim)`) and Snell's
/// `k sin(off)` too; the rim angle is capped at [`LIMIT`]. A component that runs along or away from the beach
/// (`cos off <= 0`) never reaches it: factor 0.
#[must_use]
pub fn shoal(omega: f64, off: f64, far: f64, shelf: f64) -> (f64, f64) {
    let (k_far, k_rim) = (wavenumber(omega, far), wavenumber(omega, shelf));
    let sin_rim = (off.sin() * k_far / k_rim).clamp(-1.0, 1.0);
    let rim = sin_rim.asin();
    let cos_far = off.cos();
    if cos_far <= 0.0 {
        return (0.0, rim.clamp(-LIMIT, LIMIT));
    }
    let ks = (group_velocity(omega, far) / group_velocity(omega, shelf)).sqrt();
    let kr = (cos_far / rim.cos().max(1e-9)).sqrt();
    (ks * kr, rim.clamp(-LIMIT, LIMIT))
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
    /// The heights of a swell built from the sea's spectrum ([`Self::from_spectrum`]); `None` for Swash's own.
    pub rim_sea: Option<RimSea>,
}

impl LongWaves {
    /// The components of `swell` on a rim `shelf` metres deep (`LongWaves.set`, `longwaves.ts:211-243`).
    pub fn new(swell: Swell, shelf: f64) -> Self {
        let mut waves = Self { swell, shelf, components: Vec::with_capacity(SWELL_COUNT), rim_sea: None };
        waves.set(swell);
        waves
    }

    /// The twelve components of the open sea's own swell (`shore-sim.md` "Sea state at the rim"): equal shares of the
    /// variance `m0` of S(w) over cascades 0-1 (amplitude `sqrt(2 m0 / 12)` each at the far depth), at the middles of
    /// twelve equal-energy frequency bands, in stratified quantiles of Donelan-Banner's spreading around the sea's
    /// direction, then shoaled and refracted to the rim ([`shoal`]) and all scaled by `min(1, breaking h_rim / Hs)`.
    /// Band [`CARRIER`] goes first: it carries the cnoidal profile and the depth gain beyond the rim, as Swash's
    /// groundswell does. `base` keeps the settings the solver does not read from the sea.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn from_spectrum(base: Swell, d: &SeaDrive<'_>) -> Self {
        let sea = d.sea;
        let n_c = d.cascades.len();
        let k_lo = TAU / f64::from(d.cascades.size(0));
        let k_hi = d.cascades.band(1.min(n_c.saturating_sub(1))).1.min(K_TOP);
        let (l_lo, l_hi) = (sea.omega(k_lo).ln(), sea.omega(k_hi).ln());
        let step = (l_hi - l_lo) / SPECTRUM_STEPS as f64;
        let scale = f64::from(sea.amplitude).powi(2);
        // S(w) dw = S(w) w dl over l = ln w, trapezoid.
        let f = |i: usize| {
            let w = (l_lo + step * i as f64).exp();
            sea.frequency_spectrum(w) * w * scale
        };
        let mut cdf = [0.0f64; SPECTRUM_STEPS + 1];
        let mut prev = f(0);
        for i in 1..=SPECTRUM_STEPS {
            let next = f(i);
            cdf[i] = cdf[i - 1] + 0.5 * (prev + next) * step;
            prev = next;
        }
        let m0 = cdf[SPECTRUM_STEPS].max(0.0);
        let mut i = 1;
        let omegas: Vec<f64> = (0..SWELL_COUNT)
            .map(|j| {
                let target = (j as f64 + 0.5) / SWELL_COUNT as f64 * m0;
                while i < SPECTRUM_STEPS && cdf[i] < target {
                    i += 1;
                }
                let t = (target - cdf[i - 1]) / (cdf[i] - cdf[i - 1]).max(1e-300);
                (l_lo + step * ((i - 1) as f64 + t)).exp()
            })
            .collect();
        let a_far = (2.0 * m0 / SWELL_COUNT as f64).sqrt();
        // Swash's golden-ratio pairing of frequencies and direction quantiles (`longwaves.ts:226`): 12 * 0.618 -> 7.
        let pair = (SWELL_COUNT as f64 * 0.618_033_988_75).round() as usize;
        let normal = PI / 2.0;
        let mut built: Vec<(f64, f64, f64)> = omegas
            .iter()
            .enumerate()
            .map(|(j, &w)| {
                let u = ((j * pair) % SWELL_COUNT) as f64 / SWELL_COUNT as f64 + 0.5 / SWELL_COUNT as f64;
                let dir = d.direction + sea.spreading_quantile(w, u);
                let off = (dir - normal + PI).rem_euclid(TAU) - PI;
                let (gain, rim) = shoal(w, off, d.far, d.shelf);
                (w, a_far * gain, normal + rim)
            })
            .collect();
        // The carrying component first: the band just below the energy's median, near the spectral peak. A fixed slot,
        // so a changing sea never swaps components between slots (`follow` keeps each slot's phase).
        built.swap(0, CARRIER);
        let unbroken = 4.0 * (built.iter().map(|c| c.1 * c.1).sum::<f64>() / 2.0).sqrt();
        let cap = if unbroken > 0.0 { (d.breaking * d.shelf / unbroken).min(1.0) } else { 1.0 };
        let rim_sea = RimSea { far: 4.0 * m0.sqrt(), unbroken, rim: unbroken * cap, reach: if d.breaking > 0.0 { unbroken / d.breaking } else { 0.0 } };
        let components = built
            .iter()
            .enumerate()
            .map(|(i, &(omega, amp, dir))| {
                let k = wavenumber(omega, d.shelf);
                let (dz, dx) = dir.sin_cos();
                let phase0 = 2.0 * PI * ((i as f64 * 0.569_840_290_9 + 0.17) % 1.0);
                [k * dx, k * dz, omega, phase0, amp * cap, omega / (k * d.shelf), dx, dz]
            })
            .collect();
        let swell = Swell { height: rim_sea.rim, period: TAU / built[0].0, direction: built[0].2, ..base };
        Self { swell, shelf: d.shelf, components, rim_sea: Some(rim_sea) }
    }

    /// Takes `next`'s components while keeping each component's phase at `time` (a change of sea state moves the rim
    /// smoothly: no jump in the solver's boundary).
    pub fn follow(&mut self, next: Self, time: f64) {
        let mut next = next;
        for (n, o) in next.components.iter_mut().zip(&self.components) {
            n[3] = (o[3] + (n[2] - o[2]) * time).rem_euclid(TAU);
        }
        *self = next;
    }

    /// Rebuilds the components for `swell` (`longwaves.ts:211-243`).
    pub fn set(&mut self, swell: Swell) {
        self.swell = swell;
        self.rim_sea = None;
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
        out.reach = self.rim_sea.map_or(0.0, |r| r.reach as f32);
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
