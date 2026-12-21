//! Breaking waves, sheet flow and foam for eight world-fixed directions. Each sector is noise in six bands; the band
//! gains follow the energies of breaking, swash, foam and the distant surf, each with its own spectrum, and wander on
//! several time scales at once. On top of that come individually rendered bubbles: the closer the water, the more of its
//! energy is made of separate grains instead of noise.
//! A port of Swash `src/audio/dsp/surf.ts` at commit `3ff9796` (MIT), verbatim.

use super::rings::{RingPool, damp_like_bubble};
use super::spatial::{Cues, Pose, Spatializer, cues_for, make_cues, shadow_gain, tone_gain};
use super::{
    BLOCK, FRAME_SECTORS, FRAME_SHORE_DISTANCE, FRAME_SEA_STATE, FRAME_Y, INT_TO_UNIT, Random, SECTOR_COUNT, SECTOR_STRIDE, Wander, WanderBank,
    clamp, db_to_gain, flush, follow_coef, lowpass_coef, noise_gain, smoothstep, SurfTuning,
};

/// What `SurfSense` delivers for a strong wave at the waterline, per feature (`surf.ts:16`).
const INPUT_BREAKING: f64 = 3.6;
const INPUT_SWASH: f64 = 3.6;
const INPUT_FOAM: f64 = 6.5;
/// Bores further away than this many metres count less and less.
const CLOSE: f64 = 4.0;
/// Values far above 1 are bent down, heavy seas get only a little louder.
const HEADROOM: f64 = 5.0;
/// Furthest excursion that is still stretched, natural log of the energy.
const SWING: f64 = 1.4;

const BANDS: usize = 6;
/// Two filter states for each of the eleven lowpasses in `noise`.
const STATES: usize = 22;
/// Upper corner of each band in Hz, 12 dB per octave.
const CORNERS: [f64; 6] = [105.0, 320.0, 900.0, 2400.0, 6000.0, 10000.0];

/// Power per band at unit energy.
const BREAKING: [f64; 6] = [0.44, 0.56, 0.36, 0.085, 0.0044, 0.0008];
/// Loud surf is darker. Exponent of the energy per band, the target slopes.
const BREAKING_SLOPE: [f64; 6] = [1.22, 1.2, 1.04, 0.86, 0.76, 0.72];
const SWASH: [f64; 6] = [0.006, 0.018, 0.04, 0.042, 0.004, 0.001];
const FOAM: [f64; 6] = [0.0, 0.0, 0.0007, 0.006, 0.0012, 0.0005];
/// How much more than the low end each band loses behind sand and dune.
const SCREENING: [f64; 6] = [0.9, 1.0, 1.0, 1.5, 1.8, 1.9];
const BED: [f64; 6] = [0.00004, 0.00055, 0.00073, 0.00019, 0.000007, 0.0000015];

/// Random gain per band in dB: slow swell of the texture and fast roughness.
const WANDER_DB: [f64; 6] = [2.6, 2.5, 2.3, 2.2, 2.2, 2.2];
const WANDER_TAU: [f64; 6] = [0.6, 0.5, 0.36, 0.25, 0.17, 0.12];
const ROUGH_DB: [f64; 6] = [0.0, 1.0, 1.5, 2.0, 2.4, 2.6];
const ROUGH_TAU: [f64; 6] = [0.05, 0.04, 0.022, 0.013, 0.008, 0.006];
/// Random walks of one sector: two per band, then these four.
const GUST: usize = 2 * BANDS;
const FAR: usize = GUST + 1;
const CLUSTER: usize = GUST + 2;
const CLUSTER_SLOW: usize = GUST + 3;
const WALKS: usize = GUST + 4;
const WALK_TAU: [f64; 16] = [
    WANDER_TAU[0], WANDER_TAU[1], WANDER_TAU[2], WANDER_TAU[3], WANDER_TAU[4], WANDER_TAU[5],
    ROUGH_TAU[0], ROUGH_TAU[1], ROUGH_TAU[2], ROUGH_TAU[3], ROUGH_TAU[4], ROUGH_TAU[5],
    0.9, 3.5, 0.1, 0.6,
];
/// The whole beach breathes together a little, dB.
const COMMON_DB: f64 = 1.5;

/// Power of the separately rendered bubbles at unit energy close by.
const FOAM_GRAINS: f64 = 0.00007;
const BREAKING_GRAINS: f64 = 0.0009;
const TRICKLE_GRAINS: f64 = 0.00018;
const SPRAY_GRAINS: f64 = 0.000008;
/// Peak that a single grain at 4 kHz can approach.
const GRAIN_CEILING: f64 = 0.045;

/// Within `reach` metres water is heard as separate bubbles, beyond it blurs into noise.
fn nearness(metres: f64, reach: f64) -> f64 {
    1.0 / (1.0 + (metres / reach).powi(2)).powi(2)
}

/// Kinds of separate grains: popping foam, gurgling bore, running trickle, thrown drops.
const POP: usize = 0;
const GURGLE: usize = 1;
const TRICKLE: usize = 2;
const SPRAY: usize = 3;
const KINDS: usize = 4;

#[derive(Clone, Debug)]
struct Sector {
    index: usize,
    azimuth: f64,
    /// Weight of the distant surf in this direction, strongest out at sea (-Z).
    seaward: f64,
    /// Smoothed amplitudes (square roots of the energies).
    breaking: f64,
    swash: f64,
    foam: f64,
    distance: f64,
    /// Distance of foam and sheet flow in metres.
    reach: f64,
    breaking1: f64,
    swash1: f64,
    foam1: f64,
    slow_breaking: f64,
    /// Peak of the recent run-up, decays while the water drains.
    drained: f64,
    /// Backwash running off: high after a run-up while nothing new arrives.
    trickle: f64,
    /// How much the breaking has just risen.
    rise: f64,
    surge_envelope: f64,
    surge_target: f64,
    surge_band: f64,
    surge_attack: f64,
    surge_release: f64,
    /// Offset of the bore from the middle of the sector in radians.
    lean: f64,
    x: f64,
    z: f64,
    target_breaking: f64,
    target_swash: f64,
    target_foam: f64,
    target_distance: f64,
    gains: [f64; BANDS],
    states: [f64; STATES],
    spatial: Spatializer,
    cues: Cues,
    /// What is left to wait for the next grain of each kind, as a multiple of the mean interval.
    until: [f64; KINDS],
}

impl Sector {
    fn new(index: usize, sample_rate: f64) -> Self {
        let azimuth = (index as f64 * std::f64::consts::PI) / 4.0;
        let seaward = 0.5 - 0.5 * azimuth.sin();
        Self {
            index,
            azimuth,
            seaward,
            breaking: 0.0,
            swash: 0.0,
            foam: 0.0,
            distance: 20.0,
            reach: 20.0,
            breaking1: 0.0,
            swash1: 0.0,
            foam1: 0.0,
            slow_breaking: 0.0,
            drained: 0.0,
            trickle: 0.0,
            rise: 0.0,
            surge_envelope: 0.0,
            surge_target: 0.0,
            surge_band: 2.0,
            surge_attack: 0.02,
            surge_release: 0.01,
            lean: 0.0,
            x: 0.0,
            z: 0.0,
            target_breaking: 0.0,
            target_swash: 0.0,
            target_foam: 0.0,
            target_distance: 20.0,
            gains: [0.0; BANDS],
            states: [0.0; STATES],
            spatial: Spatializer::new(sample_rate),
            cues: make_cues(),
            until: [1.0; KINDS],
        }
    }

    /// Features arrive a few frames late and unevenly. Two cascaded followers turn the steps into a curve without
    /// corners, quicker on the way up than down.
    fn follow(&mut self, up: f64, down: f64, slow: f64, drain: f64) {
        let b = self.target_breaking;
        self.breaking1 += (b - self.breaking1) * if b > self.breaking1 { up } else { down };
        self.breaking += (self.breaking1 - self.breaking) * if self.breaking1 > self.breaking { up } else { down };
        let s = self.target_swash;
        self.swash1 += (s - self.swash1) * if s > self.swash1 { up } else { down };
        self.swash += (self.swash1 - self.swash) * if self.swash1 > self.swash { up } else { down };
        self.foam1 += (self.target_foam - self.foam1) * down;
        self.foam += (self.foam1 - self.foam) * down;
        self.distance += (self.target_distance - self.distance) * down;
        self.slow_breaking += (self.breaking - self.slow_breaking) * slow;
        self.rise = 0.0f64.max(self.breaking - self.slow_breaking);
        self.drained = if self.swash > self.drained { self.swash } else { self.drained + (self.swash - self.drained) * drain };
        self.trickle = clamp(self.drained - 0.75 * self.swash - 0.6 * self.breaking, 0.0, 1.0);
    }
}

#[derive(Clone, Debug)]
pub struct Surf {
    pub bubbles: RingPool,
    pub sea_state: f64,
    pub shore_distance: f64,
    pub gain_surf: f64,
    pub gain_foam: f64,
    pub gain_bed: f64,
    sectors: Vec<Sector>,
    swing: Wander,
    walks: WanderBank,
    rng: Random,
    rate: f64,
    block_rate: f64,
    density: f64,
    mono: [f64; BLOCK],
    target: [f64; BANDS],
    grain_cues: Cues,
    /// Per kind of grain: how many per second, and the level of a single one.
    rates: [f64; KINDS],
    levels: [f64; KINDS],
    // Shared by all sectors during one block.
    common: f64,
    bed: f64,
    /// Gain of what comes from the shore, below 1 behind the dune.
    inland: f64,
    /// Natural log of the factor that makes waves stand out and pauses quieter.
    lift: f64,
    corners: [f64; 6],
    up: f64,
    down: f64,
    slow: f64,
    drain: f64,
    shore_follow: f64,
    shore: f64,
    /// Slow mean of the log energy of all bores, and for how many seconds it has been watched from here.
    mean: f64,
    known: f64,
    seen_jumps: i32,
    /// Tunables (`surf.*`): the contrast stretch and its timing, the grain reach, the foam's margin, the ear's height.
    contrast: f64,
    contrast_seconds: f64,
    settle_seconds: f64,
    grain_reach: f64,
    foam_margin: f64,
    ear_height: f64,
}

impl Surf {
    pub fn new(sample_rate: f64, rng: Random) -> Self {
        let block_rate = sample_rate / BLOCK as f64;
        let mut corners = [0.0; 6];
        for i in 0..6 {
            corners[i] = lowpass_coef(CORNERS[i], sample_rate);
        }
        Self {
            bubbles: RingPool::new(sample_rate, 320),
            sea_state: 0.4,
            shore_distance: 10.0,
            gain_surf: 1.0,
            gain_foam: 1.0,
            gain_bed: 1.0,
            sectors: (0..SECTOR_COUNT).map(|i| Sector::new(i, sample_rate)).collect(),
            swing: Wander::new(0.75, block_rate),
            walks: WanderBank::new(&WALK_TAU, SECTOR_COUNT, block_rate),
            rng,
            rate: sample_rate,
            block_rate,
            density: noise_gain(sample_rate),
            mono: [0.0; BLOCK],
            target: [0.0; BANDS],
            grain_cues: make_cues(),
            rates: [0.0; KINDS],
            levels: [0.0; KINDS],
            common: 0.0,
            bed: 0.0,
            inland: 1.0,
            lift: 0.0,
            corners,
            up: follow_coef(0.042, block_rate),
            down: follow_coef(0.12, block_rate),
            slow: follow_coef(0.9, block_rate),
            drain: follow_coef(2.2, block_rate),
            shore_follow: follow_coef(0.4, block_rate),
            shore: 10.0,
            mean: 0.0,
            known: 0.0,
            seen_jumps: -1,
            contrast: SurfTuning::SWASH.contrast,
            contrast_seconds: SurfTuning::SWASH.contrast_seconds,
            settle_seconds: SurfTuning::SWASH.settle_seconds,
            grain_reach: SurfTuning::SWASH.grain_reach,
            foam_margin: SurfTuning::SWASH.foam_margin,
            ear_height: SurfTuning::SWASH.ear_height,
        }
    }

    /// Takes the tunable values (no allocation).
    pub fn tune(&mut self, t: &SurfTuning) {
        self.contrast = t.contrast;
        self.contrast_seconds = t.contrast_seconds;
        self.settle_seconds = t.settle_seconds;
        self.grain_reach = t.grain_reach;
        self.foam_margin = t.foam_margin;
        self.ear_height = t.ear_height;
    }

    pub fn set_frame(&mut self, data: &[f32], at: usize) {
        // The sensor only knows horizontal distances. From high above everything is further away.
        let height = 0.0f64.max(f64::from(data[at + FRAME_Y]) - 2.5).powi(2);
        self.sea_state = f64::from(data[at + FRAME_SEA_STATE]);
        self.shore_distance = f64::from(data[at + FRAME_SHORE_DISTANCE]);
        for i in 0..SECTOR_COUNT {
            let from = at + FRAME_SECTORS + i * SECTOR_STRIDE;
            // Amplitudes are smoother to follow than energies and match how loudness is heard.
            let flat = f64::from(data[from + 3]).powi(2);
            let distance = (flat + height).sqrt();
            let b = ((f64::from(data[from]) / INPUT_BREAKING) * (20.0 + flat)) / (20.0 + flat + height) / (1.0 + (distance / CLOSE).powi(2));
            let w = f64::from(data[from + 1]) / INPUT_SWASH / (1.0 + height / 12.0);
            let f = f64::from(data[from + 2]) / INPUT_FOAM / (1.0 + height / 8.0);
            let s = &mut self.sectors[i];
            s.target_breaking = (b / (1.0 + b / HEADROOM)).sqrt();
            s.target_swash = (w / (1.0 + w / HEADROOM)).sqrt();
            s.target_foam = (f / (1.0 + f / HEADROOM)).sqrt();
            s.target_distance = distance;
        }
    }

    /// One control tick per block, then audio. Noise goes to `out_l`/`out_r`, grains into `bubbles`.
    pub fn render(&mut self, pose: &Pose, out_l: &mut [f64; BLOCK], out_r: &mut [f64; BLOCK]) {
        self.shore += (self.shore_distance - self.shore) * self.shore_follow;
        // Soft sand and the dune crest swallow sound on the way inland, far more than distance alone.
        let ashore = 0.0f64.max(self.shore - 3.0) * smoothstep(1.2, 1.9, pose.y);
        self.inland = db_to_gain(-24.0 * (1.0 - (-ashore / 30.0).exp()));
        let open = 1.0 / (1.0 + 0.0f64.max(self.shore) / 35.0);
        self.bed = (0.25 + 0.95 * 1.2f64.min(self.sea_state)) * self.gain_bed * self.gain_bed * open * open * open.sqrt();
        self.swing.step(&mut self.rng);
        self.walks.step(&mut self.rng);
        self.common = COMMON_DB * self.swing.value;
        let beyond = 0.0f64.max(pose.y - 2.5);
        let shore = self.shore.abs() + self.foam_margin;
        let reach = (shore * shore + beyond * beyond).sqrt();
        for i in 0..SECTOR_COUNT {
            self.sectors[i].follow(self.up, self.down, self.slow, self.drain);
        }
        self.contrast(pose);
        for i in 0..SECTOR_COUNT {
            let d = self.sectors[i].distance;
            self.sectors[i].reach = d.min(reach);
            self.aim(i, pose);
            self.shape(i);
            self.grains(i, pose);
            self.noise(i);
            let s = &mut self.sectors[i];
            s.spatial.render(&self.mono, out_l, out_r);
        }
    }

    /// Updates `lift` from what the bores do compared to the last quarter of a minute.
    fn contrast(&mut self, pose: &Pose) {
        let mut total = 1e-4;
        for s in &self.sectors {
            total += s.breaking * s.breaking;
        }
        let level = total.ln();
        if pose.jumps != self.seen_jumps {
            self.seen_jumps = pose.jumps;
            self.known = 0.0;
        }
        self.known += 1.0 / self.block_rate;
        // Let the followers arrive at a new place first, then learn its mean quickly and refine it.
        let learned = self.known - self.settle_seconds;
        if learned <= 0.0 {
            self.mean = level;
            self.lift = 0.0;
            return;
        }
        // Walking changes the mean itself, it must not be mistaken for a wave.
        let memory = 0.5 + learned.min(self.contrast_seconds / (1.0 + 0.8 * pose.speed));
        self.mean += (level - self.mean) / (memory * self.block_rate);
        self.lift = (self.contrast - 1.0) * smoothstep(0.0, 6.0, learned) * clamp(level - self.mean, -SWING, SWING);
    }

    /// The bore sits between two sectors most of the time: lean towards the louder neighbour.
    fn aim(&mut self, index: usize, pose: &Pose) {
        let before = self.sectors[(index + SECTOR_COUNT - 1) % SECTOR_COUNT].breaking.powi(2);
        let after = self.sectors[(index + 1) % SECTOR_COUNT].breaking.powi(2);
        let down = self.down;
        let s = &mut self.sectors[index];
        let lean = (0.32 * (after - before)) / (before + after + s.breaking * s.breaking + 0.01);
        s.lean += (lean - s.lean) * down;
        let azimuth = s.azimuth + s.lean;
        s.x = azimuth.cos();
        s.z = azimuth.sin();
        let ear = self.ear_height;
        let d = s.distance.max(ear);
        let slant = 1.0 / (d * d + ear * ear).sqrt();
        let cues = &mut s.cues;
        cues.x = s.x * d * slant;
        cues.y = -ear * slant;
        cues.z = s.z * d * slant;
        cues_for(pose, cues);
        cues.mid *= db_to_gain(-0.02 * d);
        cues.high *= db_to_gain(-0.075 * d);
        s.spatial.aim(cues);
        let _ = pose;
    }

    /// Band gains for the current energies.
    fn shape(&mut self, index: usize) {
        let rng = &mut self.rng;
        let (density, gain_surf, gain_foam, lift) = (self.density, self.gain_surf, self.gain_foam, self.lift);
        let inland = self.inland;
        let bed = self.bed;
        let common = self.common;
        let block_rate = self.block_rate;
        let grain_reach = self.grain_reach;
        let target = &mut self.target;
        let s = &mut self.sectors[index];
        let walk = s.index * WALKS;
        let near = nearness(s.reach, grain_reach);
        let loud = gain_surf * gain_surf;
        let breaking = (s.breaking * s.breaking).max(1e-9).ln() + lift;
        let swash = s.swash * s.swash * loud * (0.5 * lift).exp();
        let foam = s.foam * s.foam * (1.0 - 0.7 * near) * gain_foam * gain_foam;
        let screen = 2.0 * inland.ln();
        let far = bed * (0.35 + 0.65 * s.seaward) * (0.5 * self.walks.values[walk + FAR]).exp();

        // Surges: the bore tumbles forward in random pulses of a tenth to half a second.
        if s.surge_target > 0.0 {
            s.surge_envelope += (s.surge_target - s.surge_envelope) * s.surge_attack;
            if s.surge_envelope > 0.85 * s.surge_target {
                s.surge_target = 0.0;
            }
        } else {
            s.surge_envelope -= s.surge_envelope * s.surge_release;
            if rng.next() * block_rate < 0.5 + 4.0 * s.breaking {
                s.surge_target = s.surge_envelope + 1.5 + 2.2 * rng.exponential();
                s.surge_band = rng.range(0.3, 4.2);
                s.surge_attack = follow_coef(rng.range(0.02, 0.07), block_rate);
                s.surge_release = follow_coef(rng.range(0.07, 0.3), block_rate);
            }
        }

        let gust = common + 1.5 * self.walks.values[walk + GUST];
        for b in 0..BANDS {
            let rise = if b == 0 { 2.2 * s.rise } else if b == 1 { 1.1 * s.rise } else { 0.0 };
            let close = loud * BREAKING[b] * (BREAKING_SLOPE[b] * breaking).exp() * (1.0 + rise) + swash * SWASH[b] + foam * FOAM[b];
            let power = close * (SCREENING[b] * screen).exp() + far * BED[b];
            let offset = b as f64 - s.surge_band;
            let db = gust + WANDER_DB[b] * self.walks.values[walk + b] + ROUGH_DB[b] * self.walks.values[walk + BANDS + b]
                + s.surge_envelope * (-0.5 * offset * offset).exp();
            target[b] = density * power.sqrt() * db_to_gain(db.min(10.0));
        }
    }

    /// Neighbouring bands draw on two independent noises. With a common source they would partly cancel at the
    /// crossovers whenever their gains drift apart.
    fn noise(&mut self, index: usize) {
        let (mono, target, corners) = (&mut self.mono, &self.target, &self.corners);
        let s = &mut self.sectors[index];
        let (gains, states) = (&mut s.gains, &mut s.states);
        let step = 1.0 / BLOCK as f64;
        let (k0, k1, k2, k3, k4, k5) = (corners[0], corners[1], corners[2], corners[3], corners[4], corners[5]);
        let mut g0 = gains[0];
        let mut g2 = gains[2];
        let mut g4 = gains[4];
        let d0 = (target[0] - g0) * step;
        let d2 = (target[2] - g2) * step;
        let d4 = (target[4] - g4) * step;
        // A fresh seed per block: left alone, this cheap generator repeats itself faintly after 6 s.
        let mut noise = self.rng.int();
        let (mut a0, mut b0, mut a1, mut b1, mut a2, mut b2) = (states[0], states[1], states[2], states[3], states[4], states[5]);
        let (mut a3, mut b3, mut a4, mut b4) = (states[6], states[7], states[8], states[9]);
        for n in 0..BLOCK {
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let u = f64::from(noise) * INT_TO_UNIT;
            // Cubed noise has rare large peaks. That is what spray sounds like, plain noise is static.
            let w = u * u * u;
            a0 += k0 * (u - a0);
            b0 += k0 * (a0 - b0);
            a1 += k1 * (u - a1);
            b1 += k1 * (a1 - b1);
            a2 += k2 * (u - a2);
            b2 += k2 * (a2 - b2);
            a3 += k3 * (w - a3);
            b3 += k3 * (a3 - b3);
            a4 += k4 * (w - a4);
            b4 += k4 * (a4 - b4);
            mono[n] = g0 * b0 + g2 * (b2 - b1) + g4 * (b4 - b3);
            g0 += d0;
            g2 += d2;
            g4 += d4;
        }
        states[0] = a0;
        states[1] = b0;
        states[2] = a1;
        states[3] = b1;
        states[4] = a2;
        states[5] = b2;
        states[6] = a3;
        states[7] = b3;
        states[8] = a4;
        states[9] = b4;

        let mut g1 = gains[1];
        let mut g3 = gains[3];
        let mut g5 = gains[5];
        let d1 = (target[1] - g1) * step;
        let d3 = (target[3] - g3) * step;
        let d5 = (target[5] - g5) * step;
        noise = self.rng.int();
        a0 = states[10];
        b0 = states[11];
        a1 = states[12];
        b1 = states[13];
        a2 = states[14];
        b2 = states[15];
        a3 = states[16];
        b3 = states[17];
        a4 = states[18];
        b4 = states[19];
        let mut a5 = states[20];
        let mut b5 = states[21];
        for n in 0..BLOCK {
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let u = f64::from(noise) * INT_TO_UNIT;
            let w = u * u * u;
            a0 += k0 * (u - a0);
            b0 += k0 * (a0 - b0);
            a1 += k1 * (u - a1);
            b1 += k1 * (a1 - b1);
            a2 += k2 * (w - a2);
            b2 += k2 * (a2 - b2);
            a3 += k3 * (w - a3);
            b3 += k3 * (a3 - b3);
            a4 += k4 * (w - a4);
            b4 += k4 * (a4 - b4);
            a5 += k5 * (w - a5);
            b5 += k5 * (a5 - b5);
            mono[n] += g1 * (b1 - b0) + g3 * (b3 - b2) + g5 * (b5 - b4);
            g1 += d1;
            g3 += d3;
            g5 += d5;
        }
        states[10] = a0;
        states[11] = b0;
        states[12] = a1;
        states[13] = b1;
        states[14] = a2;
        states[15] = b2;
        states[16] = a3;
        states[17] = b3;
        states[18] = a4;
        states[19] = b4;
        states[20] = a5;
        states[21] = b5;
        for i in 0..STATES {
            states[i] = flush(states[i]);
        }
        for i in 0..BANDS {
            gains[i] = target[i];
        }
    }

    /// Schedules the separate bubbles of one sector for this block.
    fn grains(&mut self, index: usize, pose: &Pose) {
        let near = nearness(self.sectors[index].reach, self.grain_reach);
        if near < 0.04 {
            return;
        }
        let gain = self.gain_foam * self.inland;
        // Bubbles come in gusts and gurgles, not evenly. Both factors average to one.
        let walk = self.sectors[index].index * WALKS;
        let gusts = 6.0f64
            .min((0.85 * self.walks.values[walk + CLUSTER] + 0.5 * self.walks.values[walk + CLUSTER_SLOW] - 0.486).exp());

        let (foam, breaking, swash, trickle, distance, reach) = {
            let s = &self.sectors[index];
            (s.foam * s.foam, s.breaking * s.breaking, s.swash * s.swash, s.trickle, s.distance, s.reach)
        };
        // Close by one hears few loud pops, further away many quiet ones.
        let crowd = 1.0 + (reach / 2.5).powi(2);
        let mut rates = [0.0; KINDS];
        let mut levels = [0.0; KINDS];
        rates[POP] = 1500.0f64.min(120.0 + 900.0 * foam * crowd) * 1.0f64.min(foam * 40.0);
        rates[GURGLE] = if breaking > 1e-3 { 30.0 + 380.0 * breaking } else { 0.0 };
        rates[TRICKLE] = if trickle > 0.01 { 10.0 + 110.0 * trickle } else { 0.0 };
        rates[SPRAY] = if swash > 1e-3 { 4.0 + 46.0 * swash } else { 0.0 };
        levels[POP] = FOAM_GRAINS * foam * near;
        levels[GURGLE] = BREAKING_GRAINS * breaking * nearness(distance, self.grain_reach);
        levels[TRICKLE] = TRICKLE_GRAINS * trickle * near;
        levels[SPRAY] = SPRAY_GRAINS * swash * near;
        self.rates = rates;
        for kind in 0..KINDS {
            let rate = rates[kind];
            if rate < 1e-3 {
                continue;
            }
            // Effective level of a train of such grains at one per second.
            self.levels[kind] = gain * (levels[kind] / rate).sqrt();
            self.sectors[index].until[kind] -= (rate * gusts) / self.block_rate;
            while self.sectors[index].until[kind] <= 0.0 {
                self.sectors[index].until[kind] += self.rng.exponential();
                self.grain(index, kind, pose);
            }
        }
    }

    fn grain(&mut self, index: usize, kind: usize, pose: &Pose) {
        let s = &self.sectors[index];
        let mut level = self.levels[kind];
        let mut spread = 0.9;
        let rng = &mut self.rng;
        self.bubbles.next.glide = 0.0;
        if kind == POP {
            self.bubbles.next.hz = clamp(4700.0 * (0.5 * rng.normal()).exp(), 1500.0, 14000.0);
            damp_like_bubble(&mut self.bubbles.next);
            self.bubbles.next.decay *= 1.5;
            level *= (4700.0 / self.bubbles.next.hz).sqrt();
            spread = 0.8;
        } else if kind == GURGLE {
            self.bubbles.next.hz = clamp(900.0 * (0.6 * rng.normal()).exp(), 240.0, 5000.0);
            damp_like_bubble(&mut self.bubbles.next);
            level *= (900.0 / self.bubbles.next.hz).sqrt();
            spread = 1.0;
            if rng.next() < 0.3 {
                self.bubbles.next.glide = rng.range(0.3, 1.8);
            }
        } else if kind == TRICKLE {
            self.bubbles.next.hz = clamp(980.0 * (0.52 * rng.normal()).exp(), 330.0, 3600.0);
            damp_like_bubble(&mut self.bubbles.next);
            self.bubbles.next.glide = rng.range(0.6, 5.0);
        } else {
            // Thrown drops tick with hardly any pitch.
            self.bubbles.next.hz = rng.range(1800.0, 8500.0);
            self.bubbles.next.decay = 0.4 * self.bubbles.next.hz;
            spread = 0.6;
        }
        let hz = self.bubbles.next.hz;

        let turn = rng.range(-0.42, 0.42);
        let d = 0.6f64.max((if kind == GURGLE { s.distance } else { s.reach }) * rng.range(0.6, 1.5));
        let ear = self.ear_height;
        let slant = 1.0 / (d * d + ear * ear).sqrt();
        let x = s.x - s.z * turn;
        let z = s.z + s.x * turn;
        let flat = (d * slant) / (x * x + z * z).sqrt();
        let cues = &mut self.grain_cues;
        cues.x = x * flat;
        cues.y = -ear * slant;
        cues.z = z * flat;
        cues_for(pose, cues);
        // A ring of peak A and decay d carries the energy A^2 / 4d. Log-normal spread, energy preserved.
        let wish = level * (4.0 * self.bubbles.next.decay).sqrt() * (spread * rng.normal() - spread * spread).exp();
        // Above 4 kHz the surf itself is thin, so the ceiling falls twice as fast there.
        let excess = (wish * wish * hz * 1.0f64.max(hz / 4000.0)) / (GRAIN_CEILING * GRAIN_CEILING * 4000.0);
        let amp = (wish / (1.0 + excess).sqrt()) * tone_gain(cues.mid * db_to_gain(-0.02 * d), cues.high * db_to_gain(-0.075 * d), hz);
        let ring = &mut self.bubbles.next;
        ring.start = (rng.next() * BLOCK as f64) / self.rate;
        ring.gain_l = amp * shadow_gain(cues.shadow_l, hz);
        ring.gain_r = amp * shadow_gain(cues.shadow_r, hz);
        ring.itd = cues.itd;
        self.bubbles.spawn(false);
    }
}
