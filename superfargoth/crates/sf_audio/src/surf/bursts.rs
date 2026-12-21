//! Pool of enveloped, filtered noise layers for impacts, steps and splashes. Every layer plays into the mono bus of an
//! event slot. A port of Swash `src/audio/dsp/bursts.ts` at commit `3ff9796` (MIT), verbatim.

use super::{BLOCK, INT_TO_UNIT, flush, Random, SurfTuning};

const CAPACITY: usize = 56;
const STEAL_SECONDS: f64 = 0.003;

#[derive(Clone, Debug, Default)]
struct Burst {
    active: bool,
    slot: usize,
    start: f64,
    gain: f64,
    /// env = p * (1 - q): smooth attack and exponential decay without corners.
    p: f64,
    q: f64,
    keep_p: f64,
    keep_q: f64,
    hz: f64,
    hz_end: f64,
    hz_keep: f64,
    damping: f64,
    s1: f64,
    s2: f64,
    noise: i32,
    grain: f64,
    hold: f64,
    level: f64,
    grain_span: f64,
}

#[derive(Clone, Debug)]
pub struct BurstPool {
    pub active: usize,
    /// Above this many layers the quietest one is faded out quickly to make room (`surf.soft_limit`).
    pub soft_limit: usize,
    pool: Vec<Burst>,
    rate: f64,
}

impl BurstPool {
    pub fn new(sample_rate: f64) -> Self {
        Self { active: 0, soft_limit: SurfTuning::SWASH.soft_limit as usize, pool: vec![Burst { damping: 1.0, noise: 1, grain_span: 32.0, ..Burst::default() }; CAPACITY], rate: sample_rate }
    }

    /// Spawns one layer; `rng` is the event field's generator (the same shared source as `EventField`).
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(&mut self, slot: usize, start: f64, level: f64, attack: f64, decay: f64, from: f64, to: f64, q: f64, grain: f64, grain_seconds: f64, rng: &mut Random) {
        if !(level > 1e-5) {
            return;
        }
        if self.active >= self.soft_limit {
            self.fade_quietest();
        }
        let mut b: Option<usize> = None;
        for i in 0..CAPACITY {
            if !self.pool[i].active {
                b = Some(i);
                break;
            }
        }
        let Some(b) = b else { return };
        let rate = self.rate;
        let top = rate * 0.42;
        let hz = from.min(top);
        let hz_end = to.min(top);
        // Scale so that `level` is the RMS of the filtered noise whatever the bandwidth is.
        let centre = (hz * hz_end).sqrt();
        let width = (1.57 * centre) / q;
        // The envelope p * (1 - q) peaks below 1 when attack and decay are similar.
        let ratio = attack / decay;
        let peak = (ratio / (1.0 + ratio)).powf(ratio) / (1.0 + ratio);
        let noise = rng.int() | 1;
        let x = &mut self.pool[b];
        x.active = true;
        x.slot = slot;
        x.start = js_round_f64(start * rate).max(0.0);
        x.gain = (level * ((1.5 * rate) / width.max(40.0)).sqrt()) / peak;
        x.p = 1.0;
        x.q = 1.0;
        x.keep_p = (-1.0 / (decay * rate)).exp();
        x.keep_q = (-1.0 / (attack * rate)).exp();
        x.hz = hz;
        x.hz_end = hz_end;
        x.hz_keep = (-(BLOCK as f64) / (decay * rate)).exp();
        x.damping = 1.0 / q;
        x.s1 = 0.0;
        x.s2 = 0.0;
        x.noise = noise;
        x.grain = grain;
        x.hold = 0.0;
        x.level = 1.0;
        x.grain_span = (grain_seconds * rate * 2.0).max(2.0);
        self.active += 1;
    }

    fn fade_quietest(&mut self) {
        let mut quietest: Option<usize> = None;
        let mut lowest = f64::INFINITY;
        for i in 0..CAPACITY {
            let b = &self.pool[i];
            if !b.active || b.start > 0.0 {
                continue;
            }
            let e = b.p * (1.0 - b.q) * b.gain;
            if e < lowest {
                lowest = e;
                quietest = Some(i);
            }
        }
        if let Some(i) = quietest {
            let keep = (-1.0 / (STEAL_SECONDS * self.rate)).exp();
            self.pool[i].keep_p = self.pool[i].keep_p.min(keep);
        }
    }

    /// Adds every layer to the bus of its slot and marks those slots in `touched`.
    pub fn render(&mut self, buses: &mut [&mut [f64; BLOCK]], touched: &mut [u8]) {
        if self.active == 0 {
            return;
        }
        let nyquist_warp = std::f64::consts::PI / self.rate;
        for i in 0..CAPACITY {
            let b = &mut self.pool[i];
            if !b.active {
                continue;
            }
            touched[b.slot] = 1;
            if b.start >= BLOCK as f64 {
                b.start -= BLOCK as f64;
                continue;
            }
            let out = &mut *buses[b.slot];
            // State variable filter (Zavalishin, trapezoidal): stays stable while the corner glides.
            let g = (nyquist_warp * b.hz).tan();
            let k = b.damping;
            let a1 = 1.0 / (1.0 + g * (g + k));
            let a2 = g * a1;
            let a3 = g * a2;
            let (gain, keep_p, keep_q, grain, grain_span) = (b.gain, b.keep_p, b.keep_q, b.grain, b.grain_span);
            let mut p = b.p;
            let mut q = b.q;
            let mut s1 = b.s1;
            let mut s2 = b.s2;
            let mut noise = b.noise;
            let mut hold = b.hold;
            let mut level = b.level;
            for n in b.start as usize..BLOCK {
                noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                let mut x = f64::from(noise) * INT_TO_UNIT;
                if grain > 0.0 {
                    hold -= 1.0;
                    if hold <= 0.0 {
                        // The upper bits of the noise double as a random source here.
                        let r = f64::from((noise as u32) >> 8) * 5.960464477539063e-8;
                        hold = 1.0 + ((r * 7919.0) % 1.0) * grain_span;
                        level = 1.0 - grain + grain * r * r * r * 2.65;
                    }
                    x *= level;
                }
                let v3 = x - s2;
                let v1 = a1 * s1 + a2 * v3;
                let v2 = s2 + a2 * s1 + a3 * v3;
                s1 = 2.0 * v1 - s1;
                s2 = 2.0 * v2 - s2;
                p *= keep_p;
                q *= keep_q;
                out[n] += gain * p * (1.0 - q) * k * v1;
            }
            b.p = p;
            b.q = flush(q);
            b.s1 = flush(s1);
            b.s2 = flush(s2);
            b.noise = noise;
            b.hold = hold;
            b.level = level;
            b.start = 0.0;
            b.hz = b.hz_end + (b.hz - b.hz_end) * b.hz_keep;
            if p * gain < 2e-6 || p < 1e-5 {
                b.active = false;
                self.active -= 1;
            }
        }
    }
}

fn js_round_f64(x: f64) -> f64 {
    (x + 0.5).floor()
}
