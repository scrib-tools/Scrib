//! Wind at the ears: pressure noise of the turbulence around the head plus a soft breath. The breeze blows in from the
//! open sea (-Z), so it changes with heading. A port of Swash `src/audio/dsp/wind.ts` at commit `3ff9796` (MIT), verbatim.

use super::{BLOCK, INT_TO_UNIT, Random, SurfTuning, Wander, clamp, flush, follow_coef, lowpass_coef, noise_gain};
use super::spatial::Pose;


#[derive(Clone, Debug)]
pub struct Wind {
    pub gain: f64,
    /// Level at 1 m/s, pressure grows with the square of the speed (`surf.wind_scale`).
    pub scale: f64,
    /// Mean speed in m/s.
    pub speed: f64,
    mean: f64,
    swell: Wander,
    gust: Wander,
    buffet_l: Wander,
    buffet_r: Wander,
    rng: Random,
    rate: f64,
    density: f64,
    follow: f64,
    k1: f64,
    k2: f64,
    l1: f64,
    l2: f64,
    r1: f64,
    r2: f64,
    bl1: f64,
    bl2: f64,
    br1: f64,
    br2: f64,
    low_l: f64,
    low_r: f64,
    high_l: f64,
    high_r: f64,
}

impl Wind {
    pub fn new(sample_rate: f64, rng: Random) -> Self {
        let block_rate = sample_rate / BLOCK as f64;
        Self {
            gain: 1.0,
            scale: SurfTuning::SWASH.wind_scale,
            speed: 3.0,
            mean: 3.0,
            swell: Wander::new(3.2, block_rate),
            gust: Wander::new(0.6, block_rate),
            buffet_l: Wander::new(0.07, block_rate),
            buffet_r: Wander::new(0.07, block_rate),
            rng,
            rate: sample_rate,
            density: noise_gain(sample_rate),
            follow: follow_coef(0.8, block_rate),
            k1: lowpass_coef(55.0, sample_rate),
            k2: lowpass_coef(170.0, sample_rate),
            l1: 0.0,
            l2: 0.0,
            r1: 0.0,
            r2: 0.0,
            bl1: 0.0,
            bl2: 0.0,
            br1: 0.0,
            br2: 0.0,
            low_l: 0.0,
            low_r: 0.0,
            high_l: 0.0,
            high_r: 0.0,
        }
    }

    /// `exposure` is 1 in the open air, 0 under water.
    pub fn render(&mut self, pose: &Pose, exposure: f64, out_l: &mut [f64; BLOCK], out_r: &mut [f64; BLOCK]) {
        let rng = &mut self.rng;
        // It blows harder higher up, and flying or running makes its own wind.
        let speed = (self.speed * self.speed + 0.36 * pose.speed * pose.speed).sqrt() * (1.0 + 0.12 * ((pose.y - 2.5).max(0.0) + 1.0).ln());
        self.mean += (speed - self.mean) * self.follow;
        self.swell.step(rng);
        self.gust.step(rng);
        self.buffet_l.step(rng);
        self.buffet_r.step(rng);
        let base = self.mean * (1.0 + 0.26 * self.swell.value + 0.17 * self.gust.value);
        let left = (base * (1.0 + 0.12 * self.buffet_l.value)).max(0.0);
        let right = (base * (1.0 + 0.12 * self.buffet_r.value)).max(0.0);
        let level = self.scale * self.density * self.gain * exposure;

        // Facing the wind loads both ears, from the side the windward ear hisses and the other one rumbles.
        let front = -pose.forward_z;
        let side = -pose.right_z;
        let low_l = level * left * left * (0.78 + 0.2 * front - 0.06 * side);
        let low_r = level * right * right * (0.78 + 0.2 * front + 0.06 * side);
        let high_l = level * left * left * clamp(0.55 + 0.2 * front - 0.42 * side, 0.08, 1.2);
        let high_r = level * right * right * clamp(0.55 + 0.2 * front + 0.42 * side, 0.08, 1.2);

        let step = 1.0 / BLOCK as f64;
        let mut a_l = self.low_l;
        let mut a_r = self.low_r;
        let mut h_l = self.high_l;
        let mut h_r = self.high_r;
        let d_al = (low_l - a_l) * step;
        let d_ar = (low_r - a_r) * step;
        let d_hl = (high_l - h_l) * step;
        let d_hr = (high_r - h_r) * step;
        // The breath climbs in pitch with the gust.
        let k_l = lowpass_coef(clamp(130.0 * left, 240.0, 1500.0), self.rate);
        let k_r = lowpass_coef(clamp(130.0 * right, 240.0, 1500.0), self.rate);
        let (k1, k2) = (self.k1, self.k2);
        // Fresh seeds per block, this cheap generator repeats itself faintly after 6 s.
        let mut seed_l = rng.int();
        let mut seed_r = rng.int();
        let mut seed_c = rng.int();
        let (mut l1, mut l2, mut r1, mut r2) = (self.l1, self.l2, self.r1, self.r2);
        let (mut bl1, mut bl2, mut br1, mut br2) = (self.bl1, self.bl2, self.br1, self.br2);
        for n in 0..BLOCK {
            seed_l = seed_l.wrapping_mul(1664525).wrapping_add(1013904223);
            seed_r = seed_r.wrapping_mul(1664525).wrapping_add(1013904223);
            seed_c = seed_c.wrapping_mul(1664525).wrapping_add(1013904223);
            let c = 0.6 * INT_TO_UNIT * f64::from(seed_c);
            let nl = INT_TO_UNIT * f64::from(seed_l);
            let nr = INT_TO_UNIT * f64::from(seed_r);
            l1 += k1 * (nl + c - l1);
            l2 += k2 * (l1 - l2);
            r1 += k1 * (nr + c - r1);
            r2 += k2 * (r1 - r2);
            bl1 += k_l * (nl - bl1);
            bl2 += k2 * (bl1 - bl2);
            br1 += k_r * (nr - br1);
            br2 += k2 * (br1 - br2);
            out_l[n] += 5.0 * a_l * l2 + h_l * (bl1 - bl2);
            out_r[n] += 5.0 * a_r * r2 + h_r * (br1 - br2);
            a_l += d_al;
            a_r += d_ar;
            h_l += d_hl;
            h_r += d_hr;
        }
        self.low_l = low_l;
        self.low_r = low_r;
        self.high_l = high_l;
        self.high_r = high_r;
        self.l1 = flush(l1);
        self.l2 = flush(l2);
        self.r1 = flush(r1);
        self.r2 = flush(r2);
        self.bl1 = flush(bl1);
        self.bl2 = flush(bl2);
        self.br1 = flush(br1);
        self.br2 = flush(br2);
    }
}
