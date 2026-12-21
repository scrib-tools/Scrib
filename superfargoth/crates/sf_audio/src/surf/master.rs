//! Output stage: rumble filter, faint early reflections and a look-ahead limiter.
//! A port of Swash `src/audio/dsp/master.ts` at commit `3ff9796` (MIT), verbatim.

use super::{BLOCK, clamp, flush, lowpass_coef};

const CEILING: f64 = 0.94;
/// Peaks above this are bent towards the ceiling instead of being cut.
const KNEE: f64 = 0.5;
const HALF: usize = BLOCK / 2;

/// Second order highpass (trapezoidal state variable form), one per channel.
#[derive(Clone, Debug)]
struct Rumble {
    s1: f64,
    s2: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    k: f64,
}

impl Rumble {
    fn new(hz: f64, rate: f64) -> Self {
        let k = 1.4;
        let g = (std::f64::consts::PI * hz / rate).tan();
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        Self { s1: 0.0, s2: 0.0, a1, a2, a3, k }
    }

    fn render(&mut self, x: &mut [f64; BLOCK]) {
        let (a1, a2, a3, k) = (self.a1, self.a2, self.a3, self.k);
        let (mut s1, mut s2) = (self.s1, self.s2);
        for n in 0..BLOCK {
            let v3 = x[n] - s2;
            let v1 = a1 * s1 + a2 * v3;
            let v2 = s2 + a2 * s1 + a3 * v3;
            s1 = 2.0 * v1 - s1;
            s2 = 2.0 * v2 - s2;
            x[n] -= k * v1 + v2;
        }
        self.s1 = flush(s1);
        self.s2 = flush(s2);
    }
}

/// Tap times in milliseconds, mutually prime-ish so no pitch builds up.
const TAPS_L: [f64; 5] = [8.3, 14.9, 23.7, 34.1, 47.3];
const TAPS_R: [f64; 5] = [9.7, 13.1, 26.3, 31.7, 51.1];
const TAP_GAINS: [f64; 5] = [0.5, -0.42, 0.36, 0.3, -0.24]; // tunables: const (algorithm: the reverb tap pattern, with TAPS_L and TAPS_R)

/// Sparse reflections off rocks and dune. Keeps dry impacts from sounding glued to the ear.
#[derive(Clone, Debug)]
struct Reflections {
    left: Vec<f64>,
    right: Vec<f64>,
    mask: isize,
    taps_l: [usize; 5],
    taps_r: [usize; 5],
    at: usize,
    lo_l: f64,
    lo_r: f64,
    hi_l: f64,
    hi_r: f64,
    k_low: f64,
    k_high: f64,
}

impl Reflections {
    fn new(rate: f64) -> Self {
        let size = 2f64.powf((0.056 * rate + BLOCK as f64).log2().ceil()) as usize;
        let tap = |ms: f64| (ms * rate / 1000.0 + 0.5).floor() as usize;
        Self {
            left: vec![0.0; size],
            right: vec![0.0; size],
            mask: (size - 1) as isize,
            taps_l: TAPS_L.map(tap),
            taps_r: TAPS_R.map(tap),
            at: 0,
            lo_l: 0.0,
            lo_r: 0.0,
            hi_l: 0.0,
            hi_r: 0.0,
            k_low: lowpass_coef(260.0, rate),
            k_high: lowpass_coef(3400.0, rate),
        }
    }

    fn render(&mut self, l: &mut [f64; BLOCK], r: &mut [f64; BLOCK], amount: f64) {
        let (mask, taps_l, taps_r, k_low, k_high) = (self.mask, self.taps_l, self.taps_r, self.k_low, self.k_high);
        let mut at = self.at;
        let (mut lo_l, mut lo_r, mut hi_l, mut hi_r) = (self.lo_l, self.lo_r, self.hi_l, self.hi_r);
        let (l0, l1, l2, l3, l4) = (taps_l[0], taps_l[1], taps_l[2], taps_l[3], taps_l[4]);
        let (r0, r1, r2, r3, r4) = (taps_r[0], taps_r[1], taps_r[2], taps_r[3], taps_r[4]);
        let (g0, g1, g2, g3, g4) = (TAP_GAINS[0], TAP_GAINS[1], TAP_GAINS[2], TAP_GAINS[3], TAP_GAINS[4]);
        let tap = |at: usize, delay: usize| -> usize {
            let idx = (at as isize - delay as isize) & mask;
            idx as usize
        };
        for n in 0..BLOCK {
            self.left[at] = l[n];
            self.right[at] = r[n];
            // Every second tap comes from the other side, which spreads the image.
            let a = g0 * self.left[tap(at, l0)]
                + g1 * self.right[tap(at, l1)]
                + g2 * self.left[tap(at, l2)]
                + g3 * self.right[tap(at, l3)]
                + g4 * self.left[tap(at, l4)];
            let b = g0 * self.right[tap(at, r0)]
                + g1 * self.left[tap(at, r1)]
                + g2 * self.right[tap(at, r2)]
                + g3 * self.left[tap(at, r3)]
                + g4 * self.right[tap(at, r4)];
            hi_l += k_high * (a - hi_l);
            lo_l += k_low * (hi_l - lo_l);
            hi_r += k_high * (b - hi_r);
            lo_r += k_low * (hi_r - lo_r);
            l[n] += amount * (hi_l - lo_l);
            r[n] += amount * (hi_r - lo_r);
            at = (at + 1) & (mask as usize);
        }
        self.at = at;
        self.lo_l = flush(lo_l);
        self.lo_r = flush(lo_r);
        self.hi_l = flush(hi_l);
        self.hi_r = flush(hi_r);
    }
}

/// Peak limiter working on half blocks. The gain at each half-block edge is the smaller of the two neighbours' needs,
/// so a straight ramp between edges can never let a peak through. Costs half a block of latency.
#[derive(Clone, Debug)]
struct Limiter {
    /// Lowest gain since the last `take_lowest`.
    lowest: f64,
    gain: f64,
    pending: f64,
    held_l: [f64; HALF],
    held_r: [f64; HALF],
    release: f64,
}

impl Limiter {
    fn new(rate: f64) -> Self {
        Self {
            lowest: 1.0,
            gain: 1.0,
            pending: 1.0,
            held_l: [0.0; HALF],
            held_r: [0.0; HALF],
            release: 1.0 - (-(HALF as f64) / (0.22 * rate)).exp(),
        }
    }

    fn take_lowest(&mut self) -> f64 {
        let v = self.lowest;
        self.lowest = self.gain;
        v
    }

    fn need(l: &[f64; BLOCK], r: &[f64; BLOCK], from: usize) -> f64 {
        let mut peak = 0.0f64;
        for n in from..from + HALF {
            let a = l[n].abs();
            let b = r[n].abs();
            if a > peak {
                peak = a;
            }
            if b > peak {
                peak = b;
            }
        }
        if peak <= KNEE {
            return 1.0;
        }
        let room = CEILING - KNEE;
        (KNEE + room * (1.0 - ((KNEE - peak) / room).exp())) / peak
    }

    /// Writes the limited signal, delayed by HALF samples.
    fn render(&mut self, l: &[f64; BLOCK], r: &[f64; BLOCK], out_l: &mut [f32], out_r: &mut [f32], offset: usize) {
        for part in 0..2 {
            let from = part * HALF;
            let next = Self::need(l, r, from);
            // `pending` belongs to the held samples that are played now, `next` to the ones that follow.
            let free = self.gain + (1.0 - self.gain) * self.release;
            let end = self.pending.min(next).min(free);
            let mut g = self.gain;
            let d = (end - g) / HALF as f64;
            for n in 0..HALF {
                g += d;
                out_l[offset + from + n] = clamp(self.held_l[n] * g, -0.999, 0.999) as f32;
                out_r[offset + from + n] = clamp(self.held_r[n] * g, -0.999, 0.999) as f32;
                self.held_l[n] = l[from + n];
                self.held_r[n] = r[from + n];
            }
            self.gain = end;
            self.pending = next;
            if end < self.lowest {
                self.lowest = end;
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Master {
    rumble_l: Rumble,
    rumble_r: Rumble,
    reflections: Reflections,
    limiter: Limiter,
}

impl Master {
    pub fn new(rate: f64) -> Self {
        Self { rumble_l: Rumble::new(27.0, rate), rumble_r: Rumble::new(27.0, rate), reflections: Reflections::new(rate), limiter: Limiter::new(rate) }
    }

    pub fn render(&mut self, l: &mut [f64; BLOCK], r: &mut [f64; BLOCK], space: f64, out_l: &mut [f32], out_r: &mut [f32], offset: usize) {
        self.reflections.render(l, r, space);
        self.rumble_l.render(l);
        self.rumble_r.render(r);
        self.limiter.render(l, r, out_l, out_r, offset);
    }

    pub fn take_limiter(&mut self) -> f64 {
        self.limiter.take_lowest()
    }
}
