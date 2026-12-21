//! What changes when the ears go under: the world above is muffled and collapses towards the middle, the body hums,
//! water rushes past while swimming and bubbles climb past the ears.
//! A port of Swash `src/audio/dsp/underwater.ts` at commit `3ff9796` (MIT), verbatim.

use super::rings::{RingPool, bubble_decay, bubble_hz};
use super::spatial::Pose;
use super::{BLOCK, INT_TO_UNIT, Random, SurfTuning, TAU, Wander, clamp, flush, follow_coef, js_round, lowpass_coef, mix, noise_gain, smoothstep};

/// Corner of the muffling filter with the ears fully under.
const DEEP_HZ: f64 = 690.0;
const OPEN_HZ: f64 = 17000.0;
/// Bubbles close to the ear are brighter than the surf, but their onsets must not tick.
const BUBBLE_HZ: f64 = 2600.0;

#[derive(Clone, Debug)]
pub struct Underwater {
    pub gain: f64,
    /// Level of the world above when fully under (`surf.deep_gain`) and how narrow its stereo image gets (`surf.deep_width`).
    deep_gain: f64,
    deep_width: f64,
    pub target: f64,
    /// Smoothed submersion 0..1.
    pub depth: f64,
    depth1: f64,
    rng: Random,
    rate: f64,
    density: f64,
    follow: f64,
    g: f64,
    level: f64,
    width: f64,
    blend: f64,
    bl1: f64,
    bl2: f64,
    br1: f64,
    br2: f64,
    k_bubble: f64,
    ml1: f64,
    ml2: f64,
    sl1: f64,
    sl2: f64,
    h1: f64,
    h2: f64,
    h3: f64,
    h4: f64,
    f1: f64,
    f2: f64,
    fs1: f64,
    fs2: f64,
    hum: f64,
    flow: f64,
    drift: Wander,
    breath: Wander,
    eddy: Wander,
    stroke: f64,
    wait: f64,
    left: i32,
    radius: f64,
    side: f64,
}

impl Underwater {
    /// Takes the tunable values (no allocation).
    pub fn tune(&mut self, t: &SurfTuning) {
        self.deep_gain = t.deep_gain;
        self.deep_width = t.deep_width;
    }

    pub fn new(sample_rate: f64, rng: Random) -> Self {
        let block_rate = sample_rate / BLOCK as f64;
        Self {
            gain: 1.0,
            target: 0.0,
            depth: 0.0,
            depth1: 0.0,
            rng,
            rate: sample_rate,
            density: noise_gain(sample_rate),
            follow: follow_coef(0.018, block_rate),
            g: 4.0,
            level: 1.0,
            width: 1.0,
            blend: 0.0,
            bl1: 0.0,
            bl2: 0.0,
            br1: 0.0,
            br2: 0.0,
            k_bubble: lowpass_coef(BUBBLE_HZ, sample_rate),
            deep_gain: SurfTuning::SWASH.deep_gain,
            deep_width: SurfTuning::SWASH.deep_width,
            ml1: 0.0,
            ml2: 0.0,
            sl1: 0.0,
            sl2: 0.0,
            h1: 0.0,
            h2: 0.0,
            h3: 0.0,
            h4: 0.0,
            f1: 0.0,
            f2: 0.0,
            fs1: 0.0,
            fs2: 0.0,
            hum: 0.0,
            flow: 0.0,
            drift: Wander::new(2.5, block_rate),
            breath: Wander::new(1.1, block_rate),
            eddy: Wander::new(0.12, block_rate),
            stroke: 0.0,
            wait: 1.0,
            left: 0,
            radius: 0.004,
            side: 0.0,
        }
    }

    pub fn update(&mut self) {
        self.depth1 += (self.target - self.depth1) * self.follow;
        self.depth += (self.depth1 - self.depth) * self.follow;
        if self.depth < 1e-5 && self.target == 0.0 {
            self.depth = 0.0;
            self.depth1 = 0.0;
        }
    }

    /// Muffles the bus in place, then adds the sounds that only exist under water. `rings` is the shared water ring
    /// pool (`SurfSense`'s wet events spawn into it too).
    pub fn render(&mut self, pose: &Pose, left: &mut [f64; BLOCK], right: &mut [f64; BLOCK], rings: &mut RingPool) {
        let depth = self.depth;
        if depth == 0.0 && self.blend == 0.0 && rings.count == 0 {
            self.ml1 = 0.0;
            self.ml2 = 0.0;
            self.sl1 = 0.0;
            self.sl2 = 0.0;
            return;
        }
        // Hum and flow pass the same filter as everything else, so nothing bright survives down here.
        self.water(pose, left, right, depth);
        self.muffle(left, right, depth);
        self.streams(pose, depth, rings);
        if rings.render() {
            let l = rings.left;
            let r = rings.right;
            let k = self.k_bubble;
            let (mut bl1, mut bl2, mut br1, mut br2) = (self.bl1, self.bl2, self.br1, self.br2);
            for n in 0..BLOCK {
                bl1 += k * (l[n] - bl1);
                bl2 += k * (bl1 - bl2);
                br1 += k * (r[n] - br1);
                br2 += k * (br1 - br2);
                left[n] += bl2;
                right[n] += br2;
            }
            self.bl1 = flush(bl1);
            self.bl2 = flush(bl2);
            self.br1 = flush(br1);
            self.br2 = flush(br2);
        }
    }

    fn muffle(&mut self, left: &mut [f64; BLOCK], right: &mut [f64; BLOCK], depth: f64) {
        let s = smoothstep(0.0, 1.0, depth);
        let hz = OPEN_HZ * (DEEP_HZ / OPEN_HZ).powf(s);
        let g_end = (std::f64::consts::PI * hz.min(self.rate * 0.4) / self.rate).tan();
        let level_end = mix(1.0, self.deep_gain, s);
        let width_end = mix(1.0, self.deep_width, s);
        // Fade to the untouched signal close to the surface, the filter is never quite neutral.
        let blend_end = smoothstep(0.0, 0.12, depth);
        let step = 1.0 / BLOCK as f64;
        let (mut g, mut level, mut width, mut blend) = (self.g, self.level, self.width, self.blend);
        let (mut ml1, mut ml2, mut sl1, mut sl2) = (self.ml1, self.ml2, self.sl1, self.sl2);
        let d_g = (g_end - g) * step;
        let d_level = (level_end - level) * step;
        let d_width = (width_end - width) * step;
        let d_blend = (blend_end - blend) * step;
        let k = 1.3;
        for n in 0..BLOCK {
            let a1 = 1.0 / (1.0 + g * (g + k));
            let a2 = g * a1;
            let a3 = g * a2;
            let l = left[n];
            let r = right[n];
            let m = 0.5 * (l + r);
            let s0 = 0.5 * (l - r);
            let mut v3 = m - ml2;
            let mut v1 = a1 * ml1 + a2 * v3;
            let vm = ml2 + a2 * ml1 + a3 * v3;
            ml1 = 2.0 * v1 - ml1;
            ml2 = 2.0 * vm - ml2;
            v3 = s0 - sl2;
            v1 = a1 * sl1 + a2 * v3;
            let vs = sl2 + a2 * sl1 + a3 * v3;
            sl1 = 2.0 * v1 - sl1;
            sl2 = 2.0 * vs - sl2;
            left[n] = l + blend * (level * (vm + width * vs) - l);
            right[n] = r + blend * (level * (vm - width * vs) - r);
            g += d_g;
            level += d_level;
            width += d_width;
            blend += d_blend;
        }
        self.g = g_end;
        self.level = level_end;
        self.width = width_end;
        self.blend = blend_end;
        self.ml1 = flush(ml1);
        self.ml2 = flush(ml2);
        self.sl1 = flush(sl1);
        self.sl2 = flush(sl2);
    }

    fn water(&mut self, pose: &Pose, left: &mut [f64; BLOCK], right: &mut [f64; BLOCK], depth: f64) {
        let rate = self.rate;
        let under = smoothstep(0.35, 1.0, depth) * self.gain * self.density;
        // Two broad resonances of chest and skull, drifting a little.
        self.drift.step(&mut self.rng);
        self.breath.step(&mut self.rng);
        self.eddy.step(&mut self.rng);
        let drift = 1.0 + 0.05 * self.drift.value;
        let breath = 1.0 + 0.3 * self.breath.value;
        let g_a = (std::f64::consts::PI * 112.0 * drift / rate).tan();
        let g_b = (std::f64::consts::PI * 231.0 * drift / rate).tan();
        let (k_a, k_b) = (1.0 / 3.2, 1.0 / 4.0);
        let a_a1 = 1.0 / (1.0 + g_a * (g_a + k_a));
        let a_b1 = 1.0 / (1.0 + g_b * (g_b + k_b));
        // Sounds that arise under water pass the same filter but keep their level.
        let inside = 1.0 / self.deep_gain;
        let hum_end = 0.018 * inside * under * breath.max(0.2);

        // Strokes: the faster the swimmer, the stronger and quicker the pulses.
        let speed = pose.speed.min(4.0);
        self.stroke = (self.stroke + ((1.5 + 0.7 * speed) * BLOCK as f64) / rate) % 1.0;
        let pulse = (0.5 + 0.5 * (TAU * self.stroke).sin()).powf(1.4);
        let flow_end = 0.19 * inside * under * speed.powf(0.8) * (0.1 + 1.05 * pulse) * (1.0 + 0.25 * self.eddy.value).max(0.2);
        let g_f = (std::f64::consts::PI * clamp(230.0 + 190.0 * speed * pulse, 200.0, 900.0) / rate).tan();
        let k_f = 1.5;
        let a_f1 = 1.0 / (1.0 + g_f * (g_f + k_f));

        let step = 1.0 / BLOCK as f64;
        let mut seed = self.rng.int();
        let mut seed_side = self.rng.int();
        let (mut h1, mut h2, mut h3, mut h4) = (self.h1, self.h2, self.h3, self.h4);
        let (mut f1, mut f2, mut fs1, mut fs2) = (self.f1, self.f2, self.fs1, self.fs2);
        let mut hum = self.hum;
        let mut flow = self.flow;
        let d_hum = (hum_end - hum) * step;
        let d_flow = (flow_end - flow) * step;
        for n in 0..BLOCK {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed_side = seed_side.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = f64::from(seed) * INT_TO_UNIT;
            let y = f64::from(seed_side) * INT_TO_UNIT;
            let e = x * hum + 0.12 * depth * (left[n] + right[n]);
            let mut v3 = e - h2;
            let mut v1 = a_a1 * (h1 + g_a * v3);
            let mut v2 = h2 + g_a * v1;
            h1 = 2.0 * v1 - h1;
            h2 = 2.0 * v2 - h2;
            let mut out = k_a * v1 * 1.5;
            v3 = e - h4;
            v1 = a_b1 * (h3 + g_b * v3);
            v2 = h4 + g_b * v1;
            h3 = 2.0 * v1 - h3;
            h4 = 2.0 * v2 - h4;
            out += k_b * v1;
            v3 = x * flow - f2;
            v1 = a_f1 * (f1 + g_f * v3);
            v2 = f2 + g_f * v1;
            f1 = 2.0 * v1 - f1;
            f2 = 2.0 * v2 - f2;
            out += k_f * v1;
            v3 = y * flow - fs2;
            v1 = a_f1 * (fs1 + g_f * v3);
            v2 = fs2 + g_f * v1;
            fs1 = 2.0 * v1 - fs1;
            fs2 = 2.0 * v2 - fs2;
            let wide = 0.25 * k_f * v1;
            left[n] += out + wide;
            right[n] += out - wide;
            hum += d_hum;
            flow += d_flow;
        }
        self.h1 = flush(h1);
        self.h2 = flush(h2);
        self.h3 = flush(h3);
        self.h4 = flush(h4);
        self.f1 = flush(f1);
        self.f2 = flush(f2);
        self.fs1 = flush(fs1);
        self.fs2 = flush(fs2);
        self.hum = hum_end;
        self.flow = flow_end;
    }

    /// Short strings of bubbles that rise past one side of the head.
    fn streams(&mut self, pose: &Pose, depth: f64, rings: &mut RingPool) {
        self.wait -= BLOCK as f64 / self.rate;
        if self.wait > 0.0 {
            return;
        }
        if depth < 0.3 {
            self.wait = 0.2;
            self.left = 0;
            return;
        }
        if self.left <= 0 {
            let r = &mut self.rng;
            self.left = 2 + js_round(5.0 * r.next().powf(1.5)) as i32;
            self.radius = r.range(0.0024, 0.0075);
            self.side = r.bipolar();
        }
        let radius = clamp(self.radius * self.rng.vary(0.28), 0.0012, 0.011);
        let hz = bubble_hz(radius);
        let amp = 0.02 * self.gain * depth * (radius / 0.004).sqrt() * self.rng.range(0.4, 1.2) * (1.0 + 0.5 * pose.speed.min(2.0));
        let pan = 0.35 * clamp(self.side + 0.2 * self.rng.bipolar(), -1.0, 1.0);
        let decay = 1.3 * bubble_decay(hz);
        {
            let ring = &mut rings.next;
            ring.start = (self.rng.next() * BLOCK as f64) / self.rate;
            ring.hz = hz;
            ring.itd = 1.4e-4 * pan;
            ring.glide = self.rng.range(1.0, 3.5);
            ring.decay = decay;
            ring.gain_l = amp * (1.0 - pan);
            ring.gain_r = amp * (1.0 + pan);
        }
        rings.spawn(false);
        // The same ring upside down and shorter: together they swell in without a corner.
        {
            let ring = &mut rings.next;
            ring.decay = decay * 5.0 + 120.0;
            ring.gain_l = -ring.gain_l;
            ring.gain_r = -ring.gain_r;
        }
        rings.spawn(false);
        self.left -= 1;
        self.wait = if self.left > 0 {
            self.rng.range(0.035, 0.11)
        } else {
            0.5 + (4.5 / (1.0 + 3.0 * pose.speed)) * self.rng.exponential()
        };
    }
}
