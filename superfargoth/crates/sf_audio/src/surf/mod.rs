//! Surf audio: the complete sound of the simulated beach, synthesised live (a port of [Swash](https://github.com/Zicore/swash)
//! `src/audio/dsp/*`, `src/audio/protocol.ts`, `src/audio/bridge.ts` and `src/sim/SurfSense.ts` at commit `3ff9796`, MIT,
//! Copyright (c) 2026 Zicore; `superfargoth/THIRD_PARTY_NOTICES.md` "Swash"). Everything is synthesised from the simulation's
//! sectors and events, there are no samples:
//!
//! - [`SurfSynth`] (`dsp/synth.ts`): one block of 128 stereo samples from surf, events, bubbles, wind, underwater and master;
//! - `spatial` (`dsp/spatial.ts`): smoothed head pose, binaural cues (interaural delay, head shadow, tone split), spatializer;
//! - `rings` (`dsp/rings.ts`): damped sinusoid pool (bubbles, drops, stone modes), Minnaert pitch and decay;
//! - `bursts` (`dsp/bursts.ts`): filtered noise burst pool for impacts, steps and splashes;
//! - `surf` (`dsp/surf.ts`): eight world-fixed sectors of six-band noise plus separate grains;
//! - `events` (`dsp/events.ts`): the twenty event kinds, dive/surface detection, lapping water;
//! - `wind` (`dsp/wind.ts`), `underwater` (`dsp/underwater.ts`), `master` (`dsp/master.ts`), `nature` (`dsp/nature.ts`);
//! - [`ShoreMap`] (`audio/bridge.ts`): signed distance to the waterline from the sand grid.
//!
//! The numbers are the DSP's tuned calibration (measured against the real simulation in Swash `docs/notes/audio.md`) and stay
//! `const` with their Swash line, like the shore solver's kernel constants.

#![allow(
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::float_cmp,
    clippy::excessive_precision,
    clippy::doc_markdown,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::suboptimal_flops,
    clippy::manual_memcpy,
    clippy::needless_range_loop,
    clippy::unreadable_literal,
    clippy::excessive_nesting,
    clippy::manual_is_multiple_of,
    clippy::unnecessary_cast,
    // A verbatim port of Swash's TypeScript (same names, same formulas).
    clippy::cast_lossless,
    clippy::enum_glob_use,
    clippy::field_reassign_with_default,
    clippy::if_not_else,
    clippy::large_stack_arrays,
    clippy::manual_midpoint,
    clippy::match_same_arms,
    clippy::module_inception,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::nonminimal_bool,
    clippy::should_implement_trait,
    clippy::struct_field_names,
    dead_code
)]

mod bursts;
mod events;
mod master;
mod nature;
mod rings;
mod shore_map;
mod spatial;
mod surf;
mod synth;
mod underwater;
mod wind;

use std::sync::OnceLock;

pub use shore_map::ShoreMap;
pub use spatial::{Cues, Pose, cues_for, make_cues, shadow_gain, tone_gain};
pub use synth::SurfSynth;

/// Samples rendered per pass. Matches the render quantum of Web Audio (`dsp/math.ts:2`).
pub const BLOCK: usize = 128;
/// Swash's synth is tuned and measured at this rate (`audio/engine.ts:31`).
pub const SAMPLE_RATE: f64 = 48000.0; // tunables: const (format: the synth is tuned and measured at this rate)

pub const TAU: f64 = std::f64::consts::TAU;
/// Scales a signed 32 bit integer to -1..1 (`dsp/math.ts:6`).
pub const INT_TO_UNIT: f64 = 1.0 / 2147483648.0;

pub fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo { lo } else if v > hi { hi } else { v }
}

pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// JavaScript `Math.round`: nearest integer, halves towards +infinity (`Math.floor(x + 0.5)`).
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

pub fn smoothstep(a: f64, b: f64, v: f64) -> f64 {
    let t = clamp((v - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn db_to_gain(db: f64) -> f64 {
    (db * 0.11512925464970229).exp()
}

/// Per-step coefficient of a one-pole follower with time constant `tau` seconds (`dsp/math.ts:17`).
pub fn follow_coef(tau: f64, rate: f64) -> f64 {
    1.0 - (-1.0 / (tau * rate)).exp()
}

/// Per-sample coefficient of a one-pole lowpass at `hz` (`dsp/math.ts:19`).
pub fn lowpass_coef(hz: f64, rate: f64) -> f64 {
    1.0 - (-(TAU * hz) / rate).exp()
}

/// Filter states below this are silence (`dsp/math.ts:22`).
pub fn flush(v: f64) -> f64 {
    if v < 1e-20 && v > -1e-20 { 0.0 } else { v }
}

/// White noise spreads its power up to half the sample rate (`dsp/math.ts:29`).
pub fn noise_gain(sample_rate: f64) -> f64 {
    (sample_rate / 48000.0).sqrt()
}

/// Every 4096th part of the normal distribution (`dsp/random.ts:31-43`).
fn quantiles() -> &'static [f64; 4096] {
    static TABLE: OnceLock<[f64; 4096]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut out = [0.0f64; 4096];
        let step: f64 = 1e-3;
        let mut x: f64 = -5.0;
        let mut area: f64 = 0.0;
        for (i, slot) in out.iter_mut().enumerate() {
            let goal = (i as f64 + 0.5) / 4096.0;
            while area < goal {
                area += step * 0.3989422804014327 * (-0.5 * x * x).exp();
                x += step;
            }
            *slot = x;
        }
        out
    })
}

/// Small fast generator (xorshift32), deterministic per seed (`dsp/random.ts:47-76`).
#[derive(Clone, Debug)]
pub struct Random {
    s: i32,
}

impl Random {
    pub fn new(seed: i32) -> Self {
        let mut h = seed.wrapping_add(0x9e3779b9u32 as i32);
        h = (h ^ ((h as u32 >> 16) as i32)).wrapping_mul(0x21f0aaad);
        h = (h ^ ((h as u32 >> 15) as i32)).wrapping_mul(0x735a2d97);
        h ^= (h as u32 >> 15) as i32;
        Self { s: if h == 0 { 0x1234567 } else { h } }
    }

    /// Signed 32 bit integer (`dsp/random.ts:59-65`).
    pub fn int(&mut self) -> i32 {
        let mut s = self.s;
        s ^= s.wrapping_shl(13);
        s ^= ((s as u32) >> 17) as i32;
        s ^= s.wrapping_shl(5);
        self.s = s;
        s
    }

    pub fn next(&mut self) -> f64 {
        ((self.int() as u32) as f64) * 2.3283064365386963e-10
    }

    pub fn bipolar(&mut self) -> f64 {
        f64::from(self.int()) * 4.656612873077393e-10
    }

    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    pub fn vary(&mut self, amount: f64) -> f64 {
        1.0 + amount * self.bipolar()
    }

    pub fn normal(&mut self) -> f64 {
        quantiles()[((self.int() as u32) >> 20) as usize]
    }

    pub fn exponential(&mut self) -> f64 {
        -(1.0 - self.next() * 0.999999).ln()
    }
}

/// Mean-reverting random walk with unit variance (`dsp/random.ts:84-96`).
#[derive(Clone, Debug)]
pub struct Wander {
    pub value: f64,
    keep: f64,
    kick: f64,
}

impl Wander {
    pub fn new(tau: f64, rate: f64) -> Self {
        let keep = (-1.0 / (tau * rate)).exp();
        Self { value: 0.0, keep, kick: (1.0 - keep * keep).sqrt() }
    }

    pub fn step(&mut self, rng: &mut Random) {
        self.value = self.value * self.keep + self.kick * rng.normal();
    }
}

/// Many random walks, `copies` times one per time constant (`dsp/random.ts:98-118`).
#[derive(Clone, Debug)]
pub struct WanderBank {
    pub values: Vec<f64>,
    keep: Vec<f64>,
    kick: Vec<f64>,
}

impl WanderBank {
    pub fn new(taus: &[f64], copies: usize, rate: f64) -> Self {
        let count = taus.len() * copies;
        let mut values = vec![0.0; count];
        let mut keep = Vec::with_capacity(count);
        let mut kick = Vec::with_capacity(count);
        for i in 0..count {
            let k = (-1.0 / (taus[i % taus.len()] * rate)).exp();
            keep.push(k);
            kick.push((1.0 - k * k).sqrt());
        }
        values.shrink_to_fit();
        Self { values, keep, kick }
    }

    pub fn step(&mut self, rng: &mut Random) {
        let mut s = rng.int();
        let table = quantiles();
        for i in 0..self.values.len() {
            s ^= s.wrapping_shl(13);
            s ^= ((s as u32) >> 17) as i32;
            s ^= s.wrapping_shl(5);
            self.values[i] = self.values[i] * self.keep[i] + self.kick[i] * table[((s as u32) >> 20) as usize];
        }
    }
}

// --- Wire format (`audio/protocol.ts:10-142`, `app/contracts.ts:58-106`) ---

pub const SECTOR_COUNT: usize = 8; // tunables: const (layout: wire format of the frame)
pub const SECTOR_STRIDE: usize = 4;
pub const FRAME_X: usize = 0;
pub const FRAME_Y: usize = 1;
pub const FRAME_Z: usize = 2;
pub const FRAME_FORWARD_X: usize = 3;
pub const FRAME_FORWARD_Y: usize = 4;
pub const FRAME_FORWARD_Z: usize = 5;
pub const FRAME_SUBMERSION: usize = 6;
pub const FRAME_SEA_STATE: usize = 7;
pub const FRAME_WIND: usize = 8;
pub const FRAME_SHORE_DISTANCE: usize = 9; // tunables: const (layout: wire format of the frame)
pub const FRAME_DT: usize = 10;
pub const FRAME_DAYLIGHT: usize = 11;
pub const FRAME_FAUNA: usize = 12;
pub const FRAME_FIRE_X: usize = 13;
pub const FRAME_FIRE_Y: usize = 14;
pub const FRAME_FIRE_Z: usize = 15;
pub const FRAME_FIRE: usize = 16;
pub const FRAME_SECTORS: usize = 20;
pub const FRAME_SIZE: usize = FRAME_SECTORS + SECTOR_COUNT * SECTOR_STRIDE;

pub const EVENT_KIND: usize = 0;
pub const EVENT_X: usize = 1;
pub const EVENT_Y: usize = 2;
pub const EVENT_Z: usize = 3;
pub const EVENT_ENERGY: usize = 4;
pub const EVENT_SIZE: usize = 5; // tunables: const (layout: wire format of the frame)
pub const EVENT_WETNESS: usize = 6;
pub const EVENT_FLOATS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfSector {
    pub breaking: f64,
    pub swash: f64,
    pub foam: f64,
    pub distance: f64,
}

impl Default for SurfSector {
    fn default() -> Self {
        Self { breaking: 0.0, swash: 0.0, foam: 0.0, distance: 10.0 } // tunables: const (sentinel: no bore sensed, 'far' as in Swash contracts.ts)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fire {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub strength: f64,
}

/// What one frame of the game means for the ears (`app/contracts.ts:69-88`).
#[derive(Clone, Debug, PartialEq)]
pub struct AudioFrame {
    pub position: [f64; 3],
    pub forward: [f64; 3],
    pub submersion: f64,
    pub sea_state: f64,
    pub wind: f64,
    pub shore_distance: f64,
    pub dt: f64,
    pub daylight: f64,
    pub fauna: f64,
    pub fire: Option<Fire>,
    pub sectors: [SurfSector; SECTOR_COUNT],
}

impl Default for AudioFrame {
    fn default() -> Self {
        Self {
            position: [0.0, 1.7, 0.0],
            forward: [0.0, 0.0, -1.0],
            submersion: 0.0,
            sea_state: 0.4,
            wind: 3.0,
            shore_distance: 10.0, // tunables: const (sentinel: no waterline sensed, 'ashore and far' as in Swash contracts.ts)
            dt: 0.0,
            daylight: 1.0,
            fauna: 0.0,
            fire: None,
            sectors: [SurfSector::default(); SECTOR_COUNT],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundKind {
    RockSand,
    RockRock,
    RockWater,
    Splash,
    Wade,
    StepDry,
    StepWet,
    StepWater,
    Dig,
    Pour,
    Dive,
    Surface,
    Ball,
    Scoop,
    Gush,
    Slosh,
    SandBall,
    Pail,
    Pat,
    Trickle,
}

impl SoundKind {
    /// Index into this list is the event id on the wire (`audio/protocol.ts:23-28`).
    pub const ALL: [SoundKind; 20] = [
        SoundKind::RockSand,
        SoundKind::RockRock,
        SoundKind::RockWater,
        SoundKind::Splash,
        SoundKind::Wade,
        SoundKind::StepDry,
        SoundKind::StepWet,
        SoundKind::StepWater,
        SoundKind::Dig,
        SoundKind::Pour,
        SoundKind::Dive,
        SoundKind::Surface,
        SoundKind::Ball,
        SoundKind::Scoop,
        SoundKind::Gush,
        SoundKind::Slosh,
        SoundKind::SandBall,
        SoundKind::Pail,
        SoundKind::Pat,
        SoundKind::Trickle,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).expect("every kind is in ALL")
    }

    pub fn from_index(i: i32) -> Option<Self> {
        usize::try_from(i).ok().and_then(|i| Self::ALL.get(i).copied())
    }

    /// Typical object size in metres when the event carries none (`audio/protocol.ts:117-121`).
    pub fn default_size(self) -> f64 {
        match self {
            SoundKind::RockSand => 0.2,
            SoundKind::RockRock => 0.15,
            SoundKind::RockWater => 0.15,
            SoundKind::Splash => 0.15,
            SoundKind::Wade => 0.3,
            SoundKind::StepDry => 0.28,
            SoundKind::StepWet => 0.28,
            SoundKind::StepWater => 0.28,
            SoundKind::Dig => 0.2,
            SoundKind::Pour => 0.2,
            SoundKind::Dive => 0.5,
            SoundKind::Surface => 0.4,
            SoundKind::Ball => 0.4,
            SoundKind::Scoop => 0.2,
            SoundKind::Gush => 0.05,
            SoundKind::Slosh => 0.2,
            SoundKind::SandBall => 0.15,
            SoundKind::Pail => 0.24,
            SoundKind::Pat => 0.1,
            SoundKind::Trickle => 0.02,
        }
    }

    pub fn default_wetness(self) -> f64 {
        match self {
            SoundKind::StepWet => 0.8,
            SoundKind::StepWater | SoundKind::RockWater | SoundKind::Splash | SoundKind::Wade | SoundKind::Dive | SoundKind::Surface
            | SoundKind::Scoop | SoundKind::Slosh => 1.0,
            _ => 0.0,
        }
    }
}

/// One-shot sound (`app/contracts.ts:97-106`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioEvent {
    pub kind: SoundKind,
    pub position: [f64; 3],
    pub energy: f64,
    pub size: Option<f64>,
    pub wetness: Option<f64>,
}

/// The surf's tunable values (`shore.audio.*` in `sf_shore::tunables`), handed to the synth between
/// blocks by `SurfSynth::set_tuning`: plain numbers, so the audio thread neither locks nor allocates for them.
/// [`SurfTuning::SWASH`] is Swash's calibration (`src/audio/dsp/*` at `3ff9796`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfTuning {
    /// Above this many noise layers the quietest one is faded out (`shore.audio.soft_limit`).
    pub soft_limit: u32,
    /// One-shot level falls with 1/r beyond this distance, m.
    pub reference_distance: f64,
    /// Splashes and sand radiate little above this corner, Hz.
    pub soften_hz: f64,
    /// How much waves stand out against pauses (1 = no stretch).
    pub contrast: f64,
    /// Memory of the wave contrast, s.
    pub contrast_seconds: f64,
    /// Seconds to arrive at a new place before the contrast learns its mean.
    pub settle_seconds: f64,
    /// Within this many metres water is heard as separate bubbles.
    pub grain_reach: f64,
    /// Foam and sheet flow reach up to the waterline: margin added to the sensed distance, m.
    pub foam_margin: f64,
    /// Height of the ear above the water, m.
    pub ear_height: f64,
    /// Overall level of the surf voice.
    pub output_gain: f64,
    /// Level of the world above when fully under water.
    pub deep_gain: f64,
    /// Stereo width of the world above when fully under water.
    pub deep_width: f64,
    /// Wind level at 1 m/s.
    pub wind_scale: f64,
}

impl SurfTuning {
    /// Swash's values, the fallback before the host hands over the store's. The `shore.audio.*` defs carry the same
    /// numbers (a test in `sf_shore_bevy::audio` pins them equal).
    // tunables: const (Bevy-free fallback copy of the declared shore.audio.* defaults, pinned equal by a test)
    pub const SWASH: Self = Self {
        soft_limit: 44,
        reference_distance: 1.5,
        soften_hz: 8500.0,
        contrast: 1.5,
        contrast_seconds: 14.0,
        settle_seconds: 0.6,
        grain_reach: 7.0,
        foam_margin: 1.2,
        ear_height: 1.5,
        output_gain: 1.0,
        deep_gain: 0.39,
        deep_width: 0.2,
        wind_scale: 0.00052,
    };
}

impl Default for SurfTuning {
    fn default() -> Self {
        Self::SWASH
    }
}

/// Linear gains per layer, 1 = calibrated to the targets (`audio/protocol.ts:47-55`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioMix {
    /// Breaking waves and sheet flow.
    pub surf: f64,
    /// Popping foam, bubbles and trickling backwash.
    pub foam: f64,
    /// Distant surf all around.
    pub bed: f64,
    pub wind: f64,
    /// Everything that only exists under water.
    pub underwater: f64,
    /// Steps, stones, splashes.
    pub events: f64,
}

impl Default for AudioMix {
    fn default() -> Self {
        Self { surf: 1.0, foam: 1.0, bed: 1.0, wind: 1.0, underwater: 1.0, events: 1.0 }
    }
}

fn finite(value: Option<f64>, fallback: f64, lo: f64, hi: f64) -> f32 {
    let v = match value {
        Some(v) if v.is_finite() => v,
        _ => fallback,
    };
    let v = if v < lo { lo } else if v > hi { hi } else { v };
    v as f32
}

/// Write a frame into `out` (`FRAME_SIZE` floats): bad values never reach the synth (`audio/protocol.ts:88-115`).
pub fn pack_frame(frame: &AudioFrame, out: &mut [f32]) {
    out[FRAME_X] = finite(Some(frame.position[0]), 0.0, -1e4, 1e4);
    out[FRAME_Y] = finite(Some(frame.position[1]), 1.7, -1e4, 1e4);
    out[FRAME_Z] = finite(Some(frame.position[2]), 0.0, -1e4, 1e4);
    out[FRAME_FORWARD_X] = finite(Some(frame.forward[0]), 0.0, -1.0, 1.0);
    out[FRAME_FORWARD_Y] = finite(Some(frame.forward[1]), 0.0, -1.0, 1.0);
    out[FRAME_FORWARD_Z] = finite(Some(frame.forward[2]), -1.0, -1.0, 1.0);
    out[FRAME_SUBMERSION] = finite(Some(frame.submersion), 0.0, 0.0, 1.0);
    out[FRAME_SEA_STATE] = finite(Some(frame.sea_state), 0.4, 0.0, 1.5);
    out[FRAME_WIND] = finite(Some(frame.wind), 3.0, 0.0, 40.0);
    out[FRAME_SHORE_DISTANCE] = finite(Some(frame.shore_distance), 10.0, -1e3, 1e3);
    out[FRAME_DT] = finite(Some(frame.dt), 1.0 / 60.0, 0.0, 1.0);
    out[FRAME_DAYLIGHT] = finite(Some(frame.daylight), 1.0, 0.0, 1.0);
    out[FRAME_FAUNA] = finite(Some(frame.fauna), 0.0, 0.0, 1.0);
    let fire = frame.fire;
    out[FRAME_FIRE_X] = finite(fire.map(|f| f.x), 0.0, -1e4, 1e4);
    out[FRAME_FIRE_Y] = finite(fire.map(|f| f.y), 0.0, -1e4, 1e4);
    out[FRAME_FIRE_Z] = finite(fire.map(|f| f.z), 0.0, -1e4, 1e4);
    out[FRAME_FIRE] = finite(fire.map(|f| f.strength), 0.0, 0.0, 1.0);
    for i in 0..SECTOR_COUNT {
        let s = frame.sectors[i];
        let at = FRAME_SECTORS + i * SECTOR_STRIDE;
        out[at] = finite(Some(s.breaking), 0.0, 0.0, 4.0);
        out[at + 1] = finite(Some(s.swash), 0.0, 0.0, 4.0);
        out[at + 2] = finite(Some(s.foam), 0.0, 0.0, 4.0);
        out[at + 3] = finite(Some(s.distance), 20.0, 0.3, 500.0);
    }
}

/// Returns false for unknown kinds, which are then dropped (`audio/protocol.ts:131-141`).
pub fn pack_event(event: &AudioEvent, out: &mut [f32]) -> bool {
    let kind = event.kind;
    out[EVENT_KIND] = kind.index() as f32;
    out[EVENT_X] = finite(Some(event.position[0]), 0.0, -1e4, 1e4);
    out[EVENT_Y] = finite(Some(event.position[1]), 0.0, -1e4, 1e4);
    out[EVENT_Z] = finite(Some(event.position[2]), 0.0, -1e4, 1e4);
    out[EVENT_ENERGY] = finite(Some(event.energy), 0.5, 0.0, 1.0);
    out[EVENT_SIZE] = finite(event.size, kind.default_size(), 0.005, 3.0);
    out[EVENT_WETNESS] = finite(event.wetness, kind.default_wetness(), 0.0, 1.0);
    true
}

#[cfg(test)]
mod tests;
