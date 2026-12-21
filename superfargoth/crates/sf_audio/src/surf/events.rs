//! One-shot sounds: stones, steps, splashes, digging, diving. Each recipe layers noise bursts and rings from the physics
//! of the event (size, energy, moisture) with fresh random detail every time, so no two steps are alike.
//! A port of Swash `src/audio/dsp/events.ts` at commit `3ff9796` (MIT), verbatim.

use super::bursts::BurstPool;
use super::rings::{RingPool, bubble_decay, bubble_hz};
use super::spatial::{Cues, Pose, Spatializer, cues_for, make_cues, shadow_gain, tone_gain};
use super::{
    BLOCK, EVENT_ENERGY, EVENT_KIND, EVENT_SIZE, EVENT_WETNESS, EVENT_X, EVENT_Y, EVENT_Z, Random, SoundKind, SoundKind::*, clamp,
    db_to_gain, flush, lowpass_coef, mix, smoothstep, SurfTuning,
};

const SLOTS: usize = 10;
const SPEED_OF_SOUND: f64 = 343.0; // tunables: const (physics: speed of sound in air) // tunables: const (physics: speed of sound in air)
/// Going under or coming up is heard at most this often, in seconds.
const CROSSING_GAP: f64 = 0.5;

/// Loudness per kind at energy 1 (`events.ts:19-37`).
fn trim(kind: SoundKind) -> f64 {
    match kind {
        RockWater => 0.83,
        Splash => 0.86,
        RockSand => 0.79,
        RockRock => 0.95,
        StepDry => 0.47,
        StepWet => 0.86,
        StepWater => 0.8,
        Wade => 1.05,
        Dig => 0.9,
        Pour => 1.3,
        Dive => 0.51,
        Surface => 0.66,
        Ball => 0.98,
        Scoop => 0.85,
        Gush => 0.75,
        Slosh => 0.6,
        SandBall => 0.9,
        Pail => 0.8,
        Pat => 0.8,
        Trickle => 0.7,
    }
}

const BALL_MODES: [f64; 6] = [1.0, 1.83, 2.61, 3.77, 5.2, 7.1];
const PAIL_MODES: [f64; 4] = [1.0, 1.47, 2.09, 2.88];

/// Flat inside the reference distance, 1/r beyond, faded out between 80 and 120 m.
fn attenuation(d: f64, reference: f64) -> f64 {
    let near = reference / reference.max(d);
    near * clamp((120.0 - d) / 40.0, 0.0, 1.0)
}

#[derive(Clone, Debug)]
struct Slot {
    x: f64,
    y: f64,
    z: f64,
    /// Blocks left until the slot counts as free.
    hold: i32,
    age: i32,
    bus: [f64; BLOCK],
    /// State of the softening lowpass.
    soft: f64,
    spatial: Spatializer,
    cues: Cues,
}

impl Slot {
    fn new(sample_rate: f64) -> Self {
        Self { x: 0.0, y: 0.0, z: 0.0, hold: 0, age: 0, bus: [0.0; BLOCK], soft: 0.0, spatial: Spatializer::new(sample_rate), cues: make_cues() }
    }
}

#[derive(Clone, Debug)]
pub struct EventField {
    pub gain: f64,
    /// 0 above water, 1 fully submerged. Bubbles then go to the water bus.
    pub submersion: f64,
    pub rings: RingPool,
    pub water_rings: RingPool,
    pub bursts: BurstPool,
    slots: Vec<Slot>,
    touched: [u8; SLOTS],
    cues: Cues,
    rng: Random,
    rate: f64,
    k_soft: f64,
    /// Level falls with 1/r beyond this distance in metres (`surf.reference_distance`).
    reference_distance: f64,
    /// Splashing water and shearing sand radiate little above this corner (`surf.soften_hz`).
    soften_hz: f64,

    /// Number of recent events and the level of the loudest, both fade within a tenth of a second.
    crowd: f64,
    loudest: f64,
    calm: f64,
    until_lap: f64,
    below: bool,
    /// Seconds since a crossing was heard, and since the view jumped.
    since_crossing: f64,
    since_cut: f64,
    seen_jumps: i32,

    // State of the event that is being built.
    slot: usize,
    level: f64,
    delay: f64,
    wet: bool,
    /// Share of the fine grains that is rendered, less in a crowd.
    detail: f64,
}

impl EventField {
    pub fn new(sample_rate: f64, rng: Random) -> Self {
        Self {
            gain: 1.0,
            submersion: 0.0,
            rings: RingPool::new(sample_rate, 288),
            water_rings: RingPool::new(sample_rate, 160),
            bursts: BurstPool::new(sample_rate),
            slots: (0..SLOTS).map(|_| Slot::new(sample_rate)).collect(),
            touched: [0; SLOTS],
            cues: make_cues(),
            rng,
            rate: sample_rate,
            k_soft: lowpass_coef(SurfTuning::SWASH.soften_hz, sample_rate),
            reference_distance: SurfTuning::SWASH.reference_distance,
            soften_hz: SurfTuning::SWASH.soften_hz,
            crowd: 0.0,
            loudest: 0.0,
            calm: (-(BLOCK as f64) / (0.12 * sample_rate)).exp(),
            until_lap: 0.0,
            below: false,
            since_crossing: 10.0,
            since_cut: 10.0,
            seen_jumps: 0,
            slot: 0,
            level: 0.0,
            delay: 0.0,
            wet: false,
            detail: 1.0,
        }
    }

    /// Takes the tunable values (no allocation).
    pub fn tune(&mut self, t: &SurfTuning) {
        self.reference_distance = t.reference_distance;
        self.soften_hz = t.soften_hz;
        self.k_soft = lowpass_coef(t.soften_hz, self.rate);
        self.bursts.soft_limit = t.soft_limit as usize;
    }

    pub fn trigger(&mut self, data: &[f32], at: usize, pose: &Pose) {
        let kind_index = data[at + EVENT_KIND] as i32;
        let Some(kind) = SoundKind::from_index(kind_index) else { return };
        if kind == Dive || kind == Surface {
            if self.since_crossing < CROSSING_GAP {
                return;
            }
            self.since_crossing = 0.0;
        }
        self.start(
            pose,
            kind,
            f64::from(data[at + EVENT_X]),
            f64::from(data[at + EVENT_Y]),
            f64::from(data[at + EVENT_Z]),
            f64::from(data[at + EVENT_ENERGY]),
            f64::from(data[at + EVENT_SIZE]),
            f64::from(data[at + EVENT_WETNESS]),
        );
    }

    /// Going under and coming up are played as soon as the ears cross the surface.
    pub fn watch(&mut self, pose: &Pose, submersion: f64) {
        let since = self.since_crossing;
        self.since_crossing += BLOCK as f64 / self.rate;
        // A cut into or out of the water is silent. The submersion may lag a few frames behind it.
        self.since_cut += BLOCK as f64 / self.rate;
        if pose.jumps != self.seen_jumps {
            self.seen_jumps = pose.jumps;
            self.since_cut = 0.0;
        }
        let below = submersion > if self.below { 0.35 } else { 0.65 };
        if below == self.below {
            return;
        }
        self.below = below;
        if since < CROSSING_GAP || self.since_cut < CROSSING_GAP {
            return;
        }
        self.since_crossing = 0.0;
        // Waves washing over the head again and again are small matters.
        let energy = clamp(0.36 + 0.2 * pose.speed, 0.0, 1.0) * (0.4 + 0.3 * since).min(1.0);
        let kind = if below { Dive } else { Surface };
        self.start(pose, kind, pose.x, pose.y, pose.z, energy, 0.4, 1.0);
    }

    /// Water laps at the ears of somebody floating. `afloat` is 1 with the head just above the surface.
    pub fn lap(&mut self, pose: &Pose, afloat: f64) {
        self.until_lap -= BLOCK as f64 / self.rate;
        if afloat < 0.3 {
            self.until_lap = self.until_lap.max(0.2);
            return;
        }
        if self.until_lap > 0.0 {
            return;
        }
        self.until_lap = self.rng.range(0.3, 1.5);
        let side = if self.rng.next() < 0.5 { -0.3 } else { 0.3 };
        let x = pose.x + side * pose.right_x + 0.15 * pose.forward_x;
        let z = pose.z + side * pose.right_z + 0.15 * pose.forward_z;
        let level = afloat * self.rng.range(0.25, 0.7);
        if !self.prepare(pose, x, pose.y - 0.15, z, level) {
            return;
        }
        self.noise(0.0, 0.1, 0.035, 0.07, 480.0, 760.0, 0.8, 0.4, 0.004);
        self.noise(0.02, 0.04, 0.04, 0.06, 1500.0, 1900.0, 0.7, 0.5, 0.002);
        self.cloud(6.0, 0.03, 0.1, 0.0018, 0.008, 0.06, 2.0);
    }

    /// Places the next event. False if it would not be heard.
    fn prepare(&mut self, pose: &Pose, x: f64, y: f64, z: f64, level: f64) -> bool {
        let (dx, dy, dz) = (x - pose.x, y - pose.y, z - pose.z);
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        self.delay = (d / SPEED_OF_SOUND).min(0.25);
        self.level = self.gain * level * attenuation(d, self.reference_distance);
        if self.level < 1e-5 {
            return false;
        }
        // A tumbling pile of stones: skip what drowns anyway and spend less detail on the rest.
        if self.crowd > 6.0 && self.level < 0.5 * self.loudest {
            return false;
        }
        self.crowd += 1.0;
        self.loudest = self.loudest.max(self.level);
        self.detail = 1.0 / (1.0 + 0.2 * (self.crowd - 1.0));
        let inverse = 1.0 / d.max(1e-3);
        let cues = &mut self.cues;
        cues.x = dx * inverse;
        cues.y = dy * inverse;
        cues.z = dz * inverse;
        cues_for(pose, cues);
        cues.mid *= db_to_gain(-0.04 * d);
        cues.high *= db_to_gain(-0.14 * d);
        self.slot = self.claim(x, y, z);
        self.wet = self.submersion > 0.5;
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn start(&mut self, pose: &Pose, kind: SoundKind, x: f64, y: f64, z: f64, force: f64, size: f64, wetness: f64) {
        let energy = clamp(force, 0.0, 1.0);
        if !self.prepare(pose, x, y, z, trim(kind) * energy) {
            return;
        }
        match kind {
            RockWater => self.rock_water(energy, size),
            Splash => self.splash(energy, size),
            RockSand => self.rock_sand(energy, size, wetness),
            RockRock => self.rock_rock(energy, size),
            StepDry => self.step_dry(energy),
            StepWet => self.step_wet(energy, wetness),
            StepWater => self.step_water(energy),
            Wade => self.wade(energy),
            Dig => self.dig(wetness),
            Pour => self.pour(wetness),
            Dive => self.dive(energy),
            Surface => self.surface(energy),
            Ball => self.ball(energy, size, wetness),
            Scoop => self.scoop(energy),
            Gush => self.gush(energy, wetness),
            Slosh => self.slosh(energy),
            SandBall => self.sand_ball(energy, size, wetness),
            Pail => self.pail(energy, size, wetness),
            Pat => self.pat(energy, wetness),
            Trickle => self.trickle(energy, size, wetness),
        }
    }

    /// A free slot, or the sounding one that is closest to the new position.
    fn claim(&mut self, x: f64, y: f64, z: f64) -> usize {
        let mut best = 0usize;
        let mut nearest = f64::INFINITY;
        for i in 0..SLOTS {
            let s = &mut self.slots[i];
            if s.hold <= 0 {
                s.x = x;
                s.y = y;
                s.z = z;
                s.soft = 0.0;
                s.age = 0;
                s.hold = 2;
                return i;
            }
            let d = (s.x - x).powi(2) + (s.y - y).powi(2) + (s.z - z).powi(2);
            if d < nearest {
                nearest = d;
                best = i;
            }
        }
        self.slots[best].hold = self.slots[best].hold.max(2);
        best
    }

    /// Renders all layers: noise into `out_l`/`out_r`, rings into their pools.
    pub fn render(&mut self, pose: &Pose, out_l: &mut [f64; BLOCK], out_r: &mut [f64; BLOCK]) {
        self.crowd *= self.calm;
        self.loudest *= self.calm;
        self.touched.fill(0);
        for s in &mut self.slots {
            if s.hold > 0 {
                s.bus.fill(0.0);
            }
        }
        {
            let mut buses: Vec<&mut [f64; BLOCK]> = self.slots.iter_mut().map(|s| &mut s.bus).collect();
            self.bursts.render(&mut buses, &mut self.touched);
        }
        let k_soft = self.k_soft;
        for i in 0..SLOTS {
            let s = &mut self.slots[i];
            // Two extra blocks let the delay line and the filters run empty.
            if self.touched[i] != 0 {
                s.hold = 3;
            }
            if s.hold <= 0 {
                continue;
            }
            s.hold -= 1;
            let (dx, dy, dz) = (s.x - pose.x, s.y - pose.y, s.z - pose.z);
            let d = 0.05f64.max((dx * dx + dy * dy + dz * dz).sqrt());
            let cues = &mut s.cues;
            cues.x = dx / d;
            cues.y = dy / d;
            cues.z = dz / d;
            cues_for(pose, cues);
            cues.mid *= db_to_gain(-0.04 * d);
            cues.high *= db_to_gain(-0.14 * d);
            s.spatial.aim(cues);
            if s.age == 0 {
                s.spatial.snap();
            }
            s.age += 1;
            let bus = &mut s.bus;
            let mut soft = s.soft;
            for n in 0..BLOCK {
                soft += k_soft * (bus[n] - soft);
                bus[n] = soft;
            }
            s.soft = flush(soft);
            s.spatial.render(bus, out_l, out_r);
        }
    }

    // --- Building blocks ----------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn noise(&mut self, delay: f64, level: f64, attack: f64, decay: f64, from: f64, to: f64, q: f64, grain: f64, grain_seconds: f64) {
        let rng = &mut self.rng;
        let l = level * self.level * rng.vary(0.12);
        let d = decay * rng.vary(0.12);
        let f = from * rng.vary(0.1);
        let t = to * rng.vary(0.1);
        let start = self.delay + delay;
        self.bursts.spawn(self.slot, start, l, attack, d, f, t, q, grain, grain_seconds, rng);
    }

    /// Rings carry their direction from the start, they are short. `scatter` widens the image in seconds of ITD.
    fn ring(&mut self, delay: f64, hz: f64, decay: f64, amp: f64, glide: f64, scatter: f64) {
        let tone = (self.level * amp * tone_gain(self.cues.mid, self.cues.high, hz)) / (1.0 + (hz / self.soften_hz).powi(2)).sqrt();
        let (gain_l, gain_r, itd) = if self.wet {
            // Sound is four times faster in water, so the two ears hardly differ.
            let side = if scatter != 0.0 { self.rng.bipolar() * 0.3 } else { 0.0 };
            (tone * (1.0 - side), tone * (1.0 + side), self.cues.itd * 0.23)
        } else {
            let itd = clamp(self.cues.itd + scatter * self.rng.bipolar(), -7e-4, 7e-4);
            let lean = if scatter != 0.0 { 1.0 + 600.0 * (self.cues.itd - itd) } else { 1.0 };
            (tone * lean * shadow_gain(self.cues.shadow_l, hz), (tone / lean.max(0.3)) * shadow_gain(self.cues.shadow_r, hz), itd)
        };
        let pool = if self.wet { &mut self.water_rings } else { &mut self.rings };
        let start = self.delay + delay;
        let next = &mut pool.next;
        next.start = start;
        next.hz = hz;
        next.decay = decay;
        next.glide = glide;
        next.gain_l = gain_l;
        next.gain_r = gain_r;
        next.itd = itd;
        pool.spawn(true);
    }

    /// An air bubble of the given radius (m). Big ones swell in instead of clicking.
    fn bubble(&mut self, delay: f64, radius: f64, amp: f64, rise: f64) {
        let hz = bubble_hz(radius);
        let decay = bubble_decay(hz);
        self.ring(delay, hz, decay, amp, rise, 0.0);
        if hz < 900.0 {
            self.ring(delay, hz, decay * 5.0 + 120.0, -amp, rise, 0.0);
        }
    }

    /// A cloud of small bubbles with exponentially fading density.
    #[allow(clippy::too_many_arguments)]
    fn cloud(&mut self, count: f64, from: f64, spread: f64, smallest: f64, largest: f64, amp: f64, rise: f64) {
        let n = 90.0f64.min((count * self.detail * self.rng.range(0.8, 1.25) + 0.5).floor());
        for _ in 0..(n as usize) {
            let t = spread * self.rng.exponential();
            let radius = smallest * (largest / smallest).powf(self.rng.next().powf(1.6));
            let v = amp * (0.6 * self.rng.normal().min(1.6) - t / (2.5 * spread)).exp() * (radius / smallest).sqrt() * 0.6;
            let r = rise * self.rng.next();
            self.bubble(from + t, radius, v, r);
        }
    }

    /// Falling drops: a tiny tick followed by the ring of the bubble it pulls under.
    fn droplets(&mut self, count: f64, from: f64, spread: f64, amp: f64) {
        let n = 70.0f64.min((count * self.detail * self.rng.range(0.8, 1.25) + 0.5).floor());
        for _ in 0..(n as usize) {
            let t = from + spread * self.rng.next().sqrt() * self.rng.exponential() * 0.8;
            let hz = clamp(4200.0 * (0.5 * self.rng.normal()).exp(), 1500.0, 11000.0);
            let a = amp * (0.7 * self.rng.normal().min(1.4) - (t - from) / (2.0 * spread)).exp();
            let glide = if self.rng.next() < 0.4 { self.rng.range(1.0, 6.0) } else { 0.0 };
            self.ring(t, hz, 2.2 * bubble_decay(hz), a, glide, 1.5e-4);
            if self.rng.next() < 0.5 {
                let hz2 = hz * self.rng.range(1.6, 2.2);
                self.ring(t, hz2, 4500.0, a * 0.5, 0.0, 1.5e-4);
            }
        }
    }

    // --- Recipes --------------------------------------------------------------

    fn rock_water(&mut self, energy: f64, size: f64) {
        let d = clamp(size, 0.015, 1.3);
        let s = d / 0.15;
        let heavy = clamp(s.sqrt(), 0.35, 1.9);
        let loud = heavy.powf(0.55);
        // The stone slaps the surface, pushes water aside and throws up a crown.
        self.noise(0.0, 0.44 * loud, 0.0016, 0.015 * heavy, 3400.0, 2300.0, 0.4, 0.0, 0.0008);
        self.noise(0.001, 0.24 * loud, 0.003, 0.032 * heavy, 1050.0 / heavy.powf(0.4), 680.0 / heavy.powf(0.5), 0.5, 0.0, 0.0008);
        self.noise(0.003, 0.4 * loud, 0.005 * heavy, 0.06 * heavy, 6800.0, 4800.0, 0.5, 0.6, 0.0009);
        self.noise(0.002, 0.1 * loud * heavy, 0.004, 0.045 * heavy, 260.0 / heavy, 170.0 / heavy, 0.6, 0.0, 0.0008);
        self.noise(0.05 * heavy, 0.06 * loud, 0.05 * heavy, 0.15 * heavy, 6000.0, 5000.0, 0.45, 0.85, 0.0014);
        let close = self.cavity(energy, d, loud);
        self.cloud(10.0 + 26.0 * s * energy, close * 0.5, 0.11 * heavy, 0.0007, 0.0048, 0.034, 0.8);
        self.droplets(8.0 + 34.0 * energy * heavy, 0.1 + 0.07 * heavy, 0.2 * heavy, 0.04);
    }

    /// The hole behind a sinking body closes after a time that grows with the root of its size and rings as one big
    /// bubble.
    fn cavity(&mut self, energy: f64, d: f64, loud: f64) -> f64 {
        let heavy = clamp((d / 0.15).sqrt(), 0.35, 1.9);
        let close = (0.05 + 0.075 * (d / 0.15).sqrt()) * self.rng.range(0.85, 1.2) * (0.75 + 0.35 * energy);
        let radius = clamp(0.1 * d, 0.0016, 0.026) * self.rng.range(0.85, 1.15);
        let rise = self.rng.range(1.2, 2.6);
        self.bubble(close, radius, 0.17 * loud, rise);
        self.noise(close, 0.05 * loud, 0.008, 0.03 * heavy, 900.0 / heavy, 500.0 / heavy, 0.8, 0.0, 0.0008);
        let mut t = close;
        for _ in 0..3 {
            t += self.rng.range(0.035, 0.1) * heavy;
            let r = radius * self.rng.range(0.35, 0.75);
            let a = 0.09 * self.rng.range(0.5, 1.0) * loud;
            let ri = self.rng.range(1.5, 4.5);
            self.bubble(t, r, a, ri);
        }
        close
    }

    /// A fast stone, a hand or a limb. Only a forceful one drags a cavity under.
    fn splash(&mut self, energy: f64, size: f64) {
        let plop = smoothstep(0.2, 0.55, energy);
        let heavy = clamp((size / 0.15).sqrt(), 0.5, 1.8);
        self.noise(0.0, 0.3, 0.002, 0.016 * heavy, 2700.0, 1900.0, 0.45, 0.0, 0.0008);
        self.noise(0.002, 0.22 * heavy, 0.005, 0.035 * heavy, 900.0 / heavy.powf(0.5), 620.0 / heavy.powf(0.5), 0.5, 0.0, 0.0008);
        self.noise(0.004, 0.36, 0.009, 0.06 * heavy, 6200.0, 4200.0, 0.5, 0.6, 0.0008);
        self.noise(0.04, 0.05, 0.04, 0.14, 6000.0, 5000.0, 0.5, 0.85, 0.0013);
        if plop > 0.0 {
            self.cavity(energy, clamp(size, 0.015, 1.3), plop * heavy.powf(0.4));
            self.noise(0.002, 0.14 * plop * heavy, 0.004, 0.045 * heavy, 260.0 / heavy, 170.0 / heavy, 0.6, 0.0, 0.0008);
        }
        self.cloud(8.0 + 18.0 * energy, 0.02, 0.07, 0.0008, 0.0055, 0.05, 1.5);
        self.droplets(8.0 + 22.0 * energy * heavy, 0.07, 0.17, 0.04);
    }

    fn rock_sand(&mut self, energy: f64, size: f64, wetness: f64) {
        let heavy = clamp((size / 0.2).sqrt(), 0.3, 2.0);
        let loud = heavy.powf(0.8);
        let damp = clamp(wetness, 0.0, 1.0);
        // Mass coming to rest: a thump without pitch, deeper and longer for big stones.
        let thump = 104.0 / heavy.powf(0.7);
        self.ring(0.0, thump, 52.0 / heavy.powf(0.4), 0.32 * loud, -2.2, 0.0);
        self.ring(0.0, thump * 2.05, 90.0, 0.2 * loud, -2.5, 0.0);
        self.noise(
            0.0,
            mix(0.2, 0.28, damp) * loud,
            mix(0.004, 0.0016, damp),
            mix(0.018, 0.024, damp) * heavy.powf(0.5),
            mix(330.0, 470.0, damp) / heavy.powf(0.4),
            mix(210.0, 280.0, damp),
            0.5,
            0.0,
            0.0008,
        );
        // Dry sand rubs and sprays, damp sand slaps and gives a short suck.
        self.noise(
            0.001,
            mix(0.15, 0.18, damp),
            mix(0.005, 0.0016, damp),
            mix(0.028, 0.014, damp) * heavy.powf(0.3),
            mix(2600.0, 1600.0, damp),
            mix(1900.0, 1000.0, damp),
            0.45,
            0.6,
            0.0008,
        );
        if damp < 0.7 {
            self.noise(0.01, 0.055 * (1.0 - damp), 0.02, 0.07 * heavy.powf(0.4), 3500.0, 4000.0, 0.6, 0.8, 0.0012);
        }
        if damp > 0.45 {
            self.noise(0.03, 0.06 * damp, 0.02, 0.04, 700.0, 420.0, 1.6, 0.5, 0.002);
            for _ in 0..3 {
                let t = self.rng.range(0.03, 0.16);
                let r = self.rng.range(0.0025, 0.007);
                let ri = self.rng.range(1.0, 4.0);
                self.bubble(t, r, 0.05 * damp * energy, ri);
            }
        }
    }

    fn rock_rock(&mut self, energy: f64, size: f64) {
        let d = clamp(size, 0.02, 1.2);
        // Granite rings high and dies fast because it rests on sand. Modes are stretched, never harmonic.
        let base = clamp(1700.0 * (0.12 / d).powf(0.8), 360.0, 6800.0) * self.rng.vary(0.12);
        let heavy = clamp((d / 0.12).sqrt(), 0.45, 2.2);
        let loud = heavy.powf(0.1);
        let mut ratio = 1.0;
        for i in 0..9 {
            let hz = base * ratio * self.rng.vary(0.03);
            if hz < 15000.0 {
                // A hard, fast hit is short and excites the upper modes, a soft one only the lowest.
                let bright = (-(i as f64) * mix(0.7, 0.2, energy.sqrt())).exp();
                let amp = 0.34 * loud * bright * self.rng.range(0.55, 1.2);
                self.ring(0.0001 * i as f64, hz, 85.0 + 0.05 * hz, amp, 0.0, 0.0);
            }
            ratio *= self.rng.range(1.22, 1.46);
        }
        self.ring(0.0, base * 0.42, 190.0, 0.16 * loud * heavy.powf(0.5), 0.0, 0.0);
        self.noise(0.0, 0.26 * energy.sqrt() * loud, 0.0001, 0.0018, 5200.0, 4600.0, 0.45, 0.0, 0.0008);
        self.noise(0.0, 0.09 * heavy, 0.0008, 0.009, 700.0 / heavy, 420.0 / heavy, 0.6, 0.0, 0.0008);
        // Grit between the faces.
        self.noise(0.004, 0.05, 0.006, 0.022, 4600.0, 3400.0, 0.55, 0.95, 0.0016);
    }

    fn step_dry(&mut self, energy: f64) {
        let push = self.rng.range(0.06, 0.095);
        for i in 0..2 {
            let at = i as f64 * push;
            let k = if i == 0 { 1.0 } else { self.rng.range(0.55, 0.95) };
            self.noise(at, 0.13 * k, 0.005, 0.02, 380.0, 260.0, 0.55, 0.0, 0.0008);
            let hz = self.rng.range(130.0, 175.0);
            self.ring(at + 0.003, hz, 80.0, 0.035 * k, -1.5, 0.0);
            // Grains shearing against each other.
            self.noise(at + 0.003, 0.092 * k, 0.009, 0.028, if i != 0 { 2200.0 } else { 1300.0 }, if i != 0 { 2700.0 } else { 1700.0 }, 0.45, 0.65, 0.0012);
            self.noise(at + 0.006, 0.05 * k, 0.014, 0.035, 4200.0, 4500.0, 0.55, 0.8, 0.0013);
        }
        self.noise(push + 0.05, 0.016 * (0.5 + energy), 0.04, 0.07, 3800.0, 4600.0, 0.5, 0.9, 0.0018);
    }

    fn step_wet(&mut self, energy: f64, wetness: f64) {
        let push = self.rng.range(0.048, 0.07);
        for i in 0..2 {
            let at = i as f64 * push;
            let k = if i == 0 { self.rng.range(0.75, 1.0) } else { 1.0 };
            self.noise(at, 0.07 * k, 0.0025, 0.014, 430.0, 320.0, 0.6, 0.0, 0.0008);
            self.noise(at + 0.001, 0.2 * k, 0.003, 0.017, 1500.0, 1150.0, 0.55, 0.4, 0.001);
            self.noise(at + 0.002, 0.085 * k, 0.003, 0.015, 4300.0, 3400.0, 0.5, 0.6, 0.0008);
            let hz = self.rng.range(120.0, 160.0);
            self.ring(at, hz, 95.0, 0.028 * k, -2.0, 0.0);
        }
        if wetness > 0.35 {
            // The foot pulls free: a thin film closes behind it.
            let lift = push + self.rng.range(0.1, 0.17);
            self.noise(lift, 0.04 * wetness, 0.03, 0.028, 750.0, 1350.0, 2.0, 0.5, 0.0024);
            let n = 2 + (3.0 * self.rng.next() * wetness + 0.5).floor() as i32;
            for _ in 0..n {
                let t = lift + self.rng.range(-0.02, 0.07);
                let r = self.rng.range(0.0014, 0.0042);
                let ri = self.rng.range(3.0, 9.0);
                self.bubble(t, r, 0.035 * wetness * (0.5 + energy), ri);
            }
        }
    }

    fn step_water(&mut self, energy: f64) {
        self.noise(0.0, 0.22, 0.0028, 0.02, 950.0, 680.0, 0.5, 0.0, 0.0008);
        self.noise(0.002, 0.12, 0.006, 0.028, 560.0, 430.0, 0.7, 0.0, 0.0008);
        self.noise(0.005, 0.15, 0.01, 0.045, 4200.0, 3000.0, 0.5, 0.6, 0.0008);
        self.noise(0.05, 0.03, 0.04, 0.1, 5200.0, 4300.0, 0.5, 0.85, 0.0013);
        // Second contact when the foot rolls over.
        let roll = self.rng.range(0.07, 0.12);
        self.noise(roll, 0.09, 0.01, 0.03, 1000.0, 800.0, 0.6, 0.5, 0.0008);
        self.cloud(9.0 + 10.0 * energy, 0.02, 0.09, 0.0011, 0.0062, 0.07, 2.0);
        self.droplets(6.0 + 12.0 * energy, 0.08, 0.16, 0.026);
    }

    fn wade(&mut self, energy: f64) {
        // Leg pushing through: slow swell of water with gurgles in its wake.
        self.noise(0.0, 0.16, 0.05, 0.1, 620.0, 950.0, 0.6, 0.35, 0.004);
        self.noise(0.015, 0.1, 0.06, 0.09, 1300.0, 1700.0, 0.6, 0.45, 0.002);
        self.noise(0.04, 0.022, 0.07, 0.1, 3400.0, 3900.0, 0.6, 0.75, 0.0014);
        let pull = self.rng.range(0.2, 0.28);
        self.noise(pull, 0.09, 0.045, 0.07, 950.0, 600.0, 0.8, 0.4, 0.003);
        self.cloud(14.0 + 16.0 * energy, 0.05, 0.12, 0.0016, 0.0085, 0.1, 1.6);
        self.droplets(4.0 + 9.0 * energy, 0.14, 0.2, 0.016);
    }

    fn dig(&mut self, wetness: f64) {
        let damp = clamp(wetness, 0.0, 1.0);
        let stroke = self.rng.range(0.045, 0.07);
        // The hand cuts in and scoops. Dry sand hisses, wet sand is dense and dark.
        self.noise(0.0, mix(0.045, 0.13, damp), 0.005, 0.024, mix(300.0, 380.0, damp), mix(220.0, 260.0, damp), 0.6, 0.0, 0.0008);
        self.noise(0.004, mix(0.16, 0.06, damp), 0.4 * stroke, 0.055, mix(3800.0, 3200.0, damp), mix(4600.0, 2800.0, damp), 0.6, 0.7, 0.0011);
        self.noise(
            0.006,
            mix(0.05, 0.14, damp),
            0.6 * stroke,
            0.06,
            mix(1700.0, 950.0, damp),
            mix(2200.0, 1350.0, damp),
            0.55,
            mix(0.75, 0.55, damp),
            mix(0.0013, 0.0022, damp),
        );
        if damp < 0.6 {
            let at = self.rng.range(0.14, 0.2);
            self.noise(at, 0.03 * (1.0 - damp), 0.045, 0.1, 4600.0, 5200.0, 0.6, 0.9, 0.002);
        } else {
            let at = self.rng.range(0.12, 0.17);
            self.noise(at, 0.06 * damp, 0.018, 0.04, 520.0, 880.0, 1.8, 0.5, 0.003);
            for _ in 0..3 {
                let t = self.rng.range(0.1, 0.24);
                let r = self.rng.range(0.0018, 0.005);
                let ri = self.rng.range(2.0, 7.0);
                self.bubble(t, r, 0.045 * damp, ri);
            }
        }
    }

    fn pour(&mut self, wetness: f64) {
        let damp = clamp(wetness, 0.0, 1.0);
        if damp < 0.75 {
            let dry = 1.0 - damp;
            self.noise(0.0, 0.1, 0.06, 0.16, 5600.0, 6400.0, 0.55, 0.75, 0.0012);
            self.noise(0.0, 0.045 * (0.4 + dry), 0.05, 0.14, 1900.0, 2300.0, 0.5, 0.6, 0.0016);
            let grains = (60.0 * dry * self.detail + 0.5).floor() as i32;
            for _ in 0..grains {
                let hz = self.rng.range(3400.0, 9000.0);
                let at = 0.03 + 0.2 * self.rng.exponential();
                let amp = 0.034 * (0.6 * self.rng.normal()).exp();
                self.ring(at, hz, 4600.0, amp, 0.0, 1e-4);
            }
        }
        // Clumps landing.
        let clumps = (1.0 + 5.0 * damp + self.rng.next() * 2.0 + 0.5).floor() as i32;
        for _ in 0..clumps {
            let at = self.rng.range(0.02, 0.4);
            let k = self.rng.range(0.4, 1.0);
            self.noise(at, mix(0.03, 0.13, damp) * k, 0.0025, 0.015, mix(420.0, 520.0, damp), 320.0, 0.5, 0.0, 0.0008);
            if damp > 0.4 {
                self.noise(at, 0.085 * damp * k, 0.002, 0.012, 1900.0, 1400.0, 0.5, 0.5, 0.0008);
            }
        }
    }

    fn sand_ball(&mut self, energy: f64, size: f64, wetness: f64) {
        let heavy = clamp((size / 0.15).sqrt(), 0.5, 1.6);
        let damp = clamp(wetness, 0.0, 1.0);
        self.ring(0.0, 150.0 / heavy.powf(0.6), 75.0, 0.2 * heavy, -2.6, 0.0);
        self.noise(
            0.0,
            mix(0.15, 0.24, damp) * heavy,
            0.002,
            mix(0.03, 0.02, damp) * heavy.powf(0.4),
            mix(360.0, 520.0, damp),
            240.0,
            0.5,
            0.0,
            0.0008,
        );
        if damp > 0.3 {
            self.noise(0.001, 0.13 * damp, 0.0012, 0.012, 1500.0, 900.0, 0.5, 0.5, 0.0008);
        }
        let clumps = (2.0 + 4.0 * damp + self.rng.next() * 2.0 + 0.5).floor() as i32;
        for _ in 0..clumps {
            let k = self.rng.range(0.3, 0.8) * energy.sqrt();
            let at = 0.03 + 0.3 * self.rng.next() * self.rng.next();
            self.noise(at, mix(0.035, 0.1, damp) * k, 0.002, 0.012, mix(620.0, 480.0, damp), 360.0, 0.5, 0.0, 0.0008);
        }
        if damp < 0.6 {
            let dry = 1.0 - damp / 0.6;
            self.noise(0.01, 0.07 * dry, 0.03, 0.22, 4200.0, 5200.0, 0.55, 0.8, 0.0012);
            let grains = (30.0 * dry * self.detail + 0.5).floor() as i32;
            for _ in 0..grains {
                let at = 0.02 + 0.25 * self.rng.exponential();
                let hz = self.rng.range(3200.0, 8000.0);
                let amp = 0.03 * (0.5 * self.rng.normal()).exp();
                self.ring(at, hz, 4200.0, amp, 0.0, 1e-4);
            }
        }
    }

    fn pat(&mut self, energy: f64, wetness: f64) {
        let damp = clamp(wetness, 0.0, 1.0);
        let k = 0.6 + 0.4 * energy.sqrt();
        let hz = self.rng.range(105.0, 135.0);
        self.ring(0.0, hz, 90.0, 0.11 * k, -2.2, 0.0);
        self.noise(0.0, mix(0.1, 0.2, damp) * k, 0.003, mix(0.018, 0.011, damp), mix(520.0, 760.0, damp), 300.0, 0.5, 0.0, 0.0008);
        self.noise(0.0008, mix(0.05, 0.13, damp) * k, 0.0025, 0.009, mix(1500.0, 1250.0, damp), 900.0, 0.55, 0.35, 0.0012);
        // Grains shifting under the palm.
        self.noise(0.003, mix(0.06, 0.02, damp) * k, 0.006, 0.03, 3600.0, 4400.0, 0.55, 0.8, 0.0012);
        if damp > 0.5 {
            let at = self.rng.range(0.012, 0.02);
            self.noise(at, 0.035 * damp * k, 0.004, 0.018, 900.0, 600.0, 0.6, 0.5, 0.002);
        }
    }

    fn trickle(&mut self, energy: f64, size: f64, wetness: f64) {
        let dry = 1.0 - clamp(wetness / 0.3, 0.0, 1.0);
        let fall = clamp((size / 0.5).sqrt(), 0.3, 1.6);
        let k = clamp(energy, 0.0, 1.0).sqrt();
        let from = 4800.0 * self.rng.vary(0.1);
        self.noise(0.0, 0.05 * k * (0.5 + 0.5 * dry), 0.04, 0.075, from, 6200.0, 0.5, 0.7, 0.0011);
        self.noise(0.01, 0.03 * k * fall, 0.045, 0.07, 1500.0, 1900.0, 0.5, 0.6, 0.0016);
        self.noise(0.005, 0.025 * k * fall, 0.05, 0.08, 380.0, 420.0, 0.5, 0.5, 0.003);
        let grains = (6.0 * k * dry * self.detail + 0.5).floor() as i32;
        for _ in 0..grains {
            let at = 0.12 * self.rng.next();
            let hz = self.rng.range(3600.0, 8500.0);
            let amp = 0.02 * (0.5 * self.rng.normal()).exp();
            self.ring(at, hz, 4800.0, amp, 0.0, 1e-4);
        }
    }

    fn dive(&mut self, energy: f64) {
        let air = !self.wet;
        if air {
            self.noise(0.0, 0.36, 0.002, 0.026, 2300.0, 1400.0, 0.45, 0.0, 0.0008);
            self.noise(0.004, 0.26, 0.012, 0.075, 5200.0, 3400.0, 0.5, 0.6, 0.0008);
        }
        self.noise(0.0, 0.42, 0.006, 0.09, 620.0, 260.0, 0.5, 0.0, 0.0008);
        self.ring(0.0, 74.0, 15.0, 0.26, -0.7, 0.0);
        self.ring(0.0, 74.0, 130.0, -0.26, -0.7, 0.0);
        // The plume of air dragged along is heard from inside, so it always goes to the water bus.
        self.wet = true;
        for i in 0..5 {
            let t = 0.05 + 0.12 * i as f64 * self.rng.range(0.6, 1.3);
            let r = self.rng.range(0.006, 0.015);
            let ri = self.rng.range(0.6, 2.0);
            self.bubble(t, r, 0.14 * (-0.3 * i as f64).exp(), ri);
        }
        self.cloud(46.0 + 34.0 * energy, 0.03, 0.34, 0.0013, 0.0092, 0.075, 1.4);
    }

    fn surface(&mut self, energy: f64) {
        self.wet = false;
        // Breaking through, then water running off hair and ears.
        self.noise(0.0, 0.24, 0.012, 0.07, 620.0, 1500.0, 0.5, 0.3, 0.003);
        self.noise(0.006, 0.24, 0.02, 0.11, 2500.0, 3600.0, 0.5, 0.5, 0.0008);
        self.noise(0.04, 0.06, 0.06, 0.28, 4800.0, 5600.0, 0.55, 0.8, 0.0015);
        self.noise(0.12, 0.035, 0.12, 0.45, 2000.0, 2700.0, 0.5, 0.8, 0.003);
        let r = self.rng.range(0.007, 0.011);
        self.bubble(0.015, r, 0.16, 5.0);
        self.cloud(16.0 + 16.0 * energy, 0.03, 0.2, 0.0012, 0.006, 0.06, 2.5);
        self.droplets(38.0 + 24.0 * energy, 0.12, 0.55, 0.034);
        self.droplets(10.0, 0.7, 0.7, 0.02);
    }

    fn ball(&mut self, energy: f64, size: f64, wetness: f64) {
        // Thin skin around air: a few low, quickly damped modes plus the slap of the vinyl.
        let base = 150.0 * (0.4 / clamp(size, 0.1, 1.0)).powf(0.85) * self.rng.vary(0.04);
        for (i, ratio) in BALL_MODES.iter().enumerate() {
            let hz = base * ratio * self.rng.vary(0.02);
            let amp = 0.42 * (-(i as f64) * mix(0.6, 0.3, energy)).exp() * self.rng.range(0.7, 1.1);
            self.ring(0.0, hz, 26.0 + 0.07 * hz, amp, -0.25, 0.0);
        }
        self.noise(0.0, 0.16, 0.0008, 0.006, 1200.0, 850.0, 0.6, 0.0, 0.0008);
        if wetness > 0.85 {
            self.noise(0.003, 0.12, 0.006, 0.04, 2600.0, 1800.0, 0.5, 0.5, 0.0008);
            self.droplets(8.0, 0.06, 0.12, 0.025);
        }
    }

    fn pail(&mut self, energy: f64, size: f64, wetness: f64) {
        let damp = clamp(wetness, 0.0, 1.0);
        let f0 = 120.0 * self.rng.vary(0.05);
        self.ring(0.0, f0, 60.0, 0.22, -2.0, 0.0);
        self.noise(0.0, mix(0.14, 0.2, damp), 0.002, 0.02, mix(420.0, 520.0, damp), 260.0, 0.5, 0.0, 0.0008);
        // Thin walls around air: a few close modes, quickly damped by the sand and the hand that set it down.
        let base = 330.0 * (0.24 / clamp(size, 0.1, 0.6)).powf(0.7) * self.rng.vary(0.04);
        for (i, mode) in PAIL_MODES.iter().enumerate() {
            let hz = base * mode * self.rng.vary(0.02);
            let amp = 0.16 * (-0.7 * i as f64).exp() * self.rng.range(0.7, 1.1) * (0.5 + 0.5 * energy);
            self.ring(0.001, hz, 55.0 + 0.09 * hz, amp, 0.0, 0.0);
        }
        self.noise(0.001, 0.08, 0.0008, 0.008, 2400.0, 1700.0, 0.6, 0.0, 0.0008);
        if damp > 0.5 {
            self.droplets(3.0 + 4.0 * energy, 0.02, 0.15, 0.015 * damp);
        }
    }

    fn scoop(&mut self, energy: f64) {
        self.noise(0.0, 0.16 * energy, 0.003, 0.03, 900.0, 600.0, 0.5, 0.0, 0.0008);
        self.noise(0.01, 0.1, 0.04, 0.22, 750.0, 1100.0, 0.6, 0.4, 0.003);
        self.noise(0.02, 0.04, 0.05, 0.2, 3000.0, 3600.0, 0.6, 0.7, 0.0015);
        let glugs = (2.0 + 3.0 * self.rng.next() + 0.5).floor() as i32;
        for _ in 0..glugs {
            let t = 0.04 + 0.26 * self.rng.next();
            let r = self.rng.range(0.008, 0.016);
            let a = 0.12 * self.rng.range(0.6, 1.0);
            let ri = self.rng.range(1.0, 4.0);
            self.bubble(t, r, a, ri);
        }
        self.cloud(6.0 + 10.0 * energy, 0.03, 0.15, 0.0015, 0.006, 0.05, 1.5);
    }

    fn gush(&mut self, energy: f64, wetness: f64) {
        let into = smoothstep(0.75, 0.95, wetness);
        let damp = clamp(wetness, 0.0, 1.0);
        let piece = self.rng.range(0.08, 0.12);
        self.noise(0.0, mix(0.09, 0.14, into), 0.03, piece, mix(1500.0, 700.0, into), mix(1900.0, 950.0, into), 0.5, 0.45, 0.0025);
        self.noise(0.005, mix(0.07, 0.05, into), 0.025, piece, mix(4200.0, 3200.0, into), mix(5200.0, 3800.0, into), 0.55, 0.75, 0.0012);
        if into > 0.0 {
            self.cloud((6.0 + 14.0 * energy) * into, 0.0, piece, 0.001, 0.0065, 0.07 * into, 1.2);
            self.droplets(3.0 + 6.0 * energy, 0.01, piece, 0.02 * into);
        }
        if into < 1.0 {
            self.noise(0.0, 0.05 * (1.0 - damp) * (1.0 - into), 0.01, piece, 6000.0, 7200.0, 0.6, 0.9, 0.0009);
            self.droplets((2.0 + 5.0 * energy) * damp * (1.0 - into), 0.0, piece, 0.018);
        }
    }

    fn slosh(&mut self, energy: f64) {
        self.noise(0.0, 0.1, 0.05, 0.16, 480.0, 820.0, 0.7, 0.4, 0.004);
        self.noise(0.03, 0.04, 0.05, 0.12, 1700.0, 2300.0, 0.6, 0.6, 0.002);
        for _ in 0..2 {
            let t = 0.03 + 0.12 * self.rng.next();
            let r = self.rng.range(0.004, 0.009);
            let ri = self.rng.range(1.0, 3.0);
            self.bubble(t, r, 0.06, ri);
        }
        self.droplets(3.0 + 8.0 * energy, 0.08, 0.2, 0.02);
    }
}
