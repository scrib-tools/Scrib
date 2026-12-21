//! Pool of damped sinusoids, the atom behind every bubble, droplet, popping foam cell and stone mode. Each ring is one
//! two-pole recursion that is written to both ears with its own gain and delay, so thousands per second stay cheap.
//! A port of Swash `src/audio/dsp/rings.ts` at commit `3ff9796` (MIT), verbatim.

use super::{BLOCK, TAU, flush, js_round};

/// Room for the interaural delay beyond the end of a block.
pub const TAIL: usize = 80;

const F_Y1: usize = 0;
const F_Y2: usize = 1;
const F_C1: usize = 2;
const F_C2: usize = 3;
const F_GAIN_L: usize = 4; // tunables: const (layout: slot index in the ring table)
const F_GAIN_R: usize = 5; // tunables: const (layout: slot index in the ring table)
const F_OMEGA: usize = 6;
const F_GLIDE: usize = 7;
const FS: usize = 8;
const I_START: usize = 0;
const I_LIFE: usize = 1;
const I_LAG_L: usize = 2; // tunables: const (layout: slot index in the ring table)
const I_LAG_R: usize = 3; // tunables: const (layout: slot index in the ring table)
const IS: usize = 4;

/// What a new ring is made of.
#[derive(Clone, Copy, Debug)]
pub struct Ring {
    /// Seconds from the beginning of the next block.
    pub start: f64,
    /// Starting frequency in Hz.
    pub hz: f64,
    /// Amplitude decay in 1/s (T60 = 6.9 / decay).
    pub decay: f64,
    /// Peak amplitude per ear.
    pub gain_l: f64,
    pub gain_r: f64,
    /// Seconds by which the left ear lags.
    pub itd: f64,
    /// Relative frequency change per second.
    pub glide: f64,
}

impl Default for Ring {
    fn default() -> Self {
        Self { start: 0.5, hz: 0.5, decay: 0.5, gain_l: 0.5, gain_r: 0.5, itd: 0.5, glide: 0.5 } // tunables: const (fixture: neutral mid-range ring)
    }
}

#[derive(Clone, Debug)]
pub struct RingPool {
    /// Fill this in, then call `spawn`.
    pub next: Ring,
    pub left: [f64; BLOCK + TAIL],
    pub right: [f64; BLOCK + TAIL],
    pub count: usize,
    f: Vec<f64>,
    i: Vec<i32>,
    capacity: usize,
    rate: f64,
    /// Tail of the previous block still has to play out.
    ringing: bool,
}

impl RingPool {
    pub fn new(sample_rate: f64, capacity: usize) -> Self {
        Self {
            next: Ring::default(),
            left: [0.0; BLOCK + TAIL],
            right: [0.0; BLOCK + TAIL],
            count: 0,
            f: vec![0.0; capacity * FS],
            i: vec![0; capacity * IS],
            capacity,
            rate: sample_rate,
            ringing: false,
        }
    }

    /// Starts the ring described by `next`; `important` replaces the quietest ring when the pool is full.
    pub fn spawn(&mut self, important: bool) {
        let rate = self.rate;
        let Ring { start, hz, decay, gain_l, gain_r, itd, glide } = self.next;
        let omega = (TAU * hz) / rate;
        let loudest = gain_l.abs().max(gain_r.abs());
        if omega > 2.9 || !(loudest > 2e-6) {
            return;
        }
        let mut r = self.count;
        if r >= self.capacity {
            if !important {
                return;
            }
            let q = self.quietest(loudest);
            if q < 0 {
                return;
            }
            #[expect(clippy::cast_sign_loss, reason = "quietest returns a slot")]
            {
                r = q as usize;
            }
        } else {
            self.count += 1;
        }

        let radius = (-decay / rate).exp();
        let a = r * FS;
        // State of r^n * sin(omega n) just before n = 0, so the ring begins at a zero crossing.
        self.f[a + F_Y1] = -omega.sin() / radius;
        self.f[a + F_Y2] = -(2.0 * omega).sin() / (radius * radius);
        self.f[a + F_C1] = 2.0 * radius * omega.cos();
        self.f[a + F_C2] = radius * radius;
        self.f[a + F_GAIN_L] = gain_l;
        self.f[a + F_GAIN_R] = gain_r;
        self.f[a + F_OMEGA] = omega;
        self.f[a + F_GLIDE] = if glide == 0.0 { 1.0 } else { (glide * BLOCK as f64 / rate).exp() };
        let b = r * IS;
        let lag = (js_round(itd * rate) as i32).clamp(-(TAIL as i32), TAIL as i32);
        self.i[b + I_START] = js_round(start * rate).max(0.0) as i32;
        // Until 96 dB below full scale or 60 dB below its own start, whichever is later.
        self.i[b + I_LIFE] = (((loudest / 1.6e-5).max(1000.0)).ln() / decay * rate).ceil() as i32;
        self.i[b + I_LAG_L] = if lag > 0 { lag } else { 0 };
        self.i[b + I_LAG_R] = if lag < 0 { -lag } else { 0 };
    }

    /// Index of the quietest sounding ring that is also quieter than `level`, or -1.
    fn quietest(&self, level: f64) -> i32 {
        let mut best = -1i32;
        let mut lowest = level;
        for r in 0..self.count {
            if self.i[r * IS + I_START] > 0 {
                continue;
            }
            let a = r * FS;
            let e = (self.f[a + F_Y1].abs() + self.f[a + F_Y2].abs()) * self.f[a + F_GAIN_L].abs().max(self.f[a + F_GAIN_R].abs());
            if e < lowest {
                lowest = e;
                best = r as i32;
            }
        }
        best
    }

    fn remove(&mut self, r: usize) {
        self.count -= 1;
        let last = self.count;
        if r == last {
            return;
        }
        for k in 0..FS {
            self.f[r * FS + k] = self.f[last * FS + k];
        }
        for k in 0..IS {
            self.i[r * IS + k] = self.i[last * IS + k];
        }
    }

    /// Fills `left` and `right` (first BLOCK samples are this block). Returns false when all is silent.
    pub fn render(&mut self) -> bool {
        if self.count == 0 && !self.ringing {
            return false;
        }
        for k in 0..TAIL {
            self.left[k] = self.left[BLOCK + k];
            self.right[k] = self.right[BLOCK + k];
        }
        self.left[TAIL..].fill(0.0);
        self.right[TAIL..].fill(0.0);
        self.ringing = self.count > 0;

        let mut r = 0usize;
        while r < self.count {
            let b = r * IS;
            let start = self.i[b + I_START];
            if start >= BLOCK as i32 {
                self.i[b + I_START] = start - BLOCK as i32;
                r += 1;
                continue;
            }
            let life = self.i[b + I_LIFE];
            let end = (BLOCK as i32).min(start + life);
            let a = r * FS;
            let c1 = self.f[a + F_C1];
            let c2 = self.f[a + F_C2];
            let gl = self.f[a + F_GAIN_L];
            let gr = self.f[a + F_GAIN_R];
            let dl = self.i[b + I_LAG_L] as usize;
            let dr = self.i[b + I_LAG_R] as usize;
            let mut y1 = self.f[a + F_Y1];
            let mut y2 = self.f[a + F_Y2];
            for n in start as usize..end as usize {
                let y = c1 * y1 - c2 * y2;
                y2 = y1;
                y1 = y;
                self.left[n + dl] += gl * y;
                self.right[n + dr] += gr * y;
            }
            if life <= end - start {
                self.remove(r);
                continue;
            }
            self.f[a + F_Y1] = flush(y1);
            self.f[a + F_Y2] = flush(y2);
            self.i[b + I_START] = 0;
            self.i[b + I_LIFE] = life - (end - start);
            let glide = self.f[a + F_GLIDE];
            if glide != 1.0 {
                let omega = 2.9f64.min(self.f[a + F_OMEGA] * glide);
                self.f[a + F_OMEGA] = omega;
                self.f[a + F_C1] = 2.0 * c2.sqrt() * omega.cos();
            }
            r += 1;
        }
        true
    }
}

/// Minnaert resonance of an air bubble in water, radius in metres.
pub fn bubble_hz(radius: f64) -> f64 {
    3.26 / radius
}

/// Amplitude decay of a bubble in 1/s (van den Doel 2005) plus a floor.
pub fn bubble_decay(hz: f64) -> f64 {
    16.0 + 0.0399 * hz + 0.001223 * hz * hz.sqrt()
}

/// Lets `ring` die away like a bubble that sounds at its pitch.
pub fn damp_like_bubble(ring: &mut Ring) {
    let hz = ring.hz;
    ring.decay = 16.0 + 0.0399 * hz + 0.001223 * hz * hz.sqrt();
}
