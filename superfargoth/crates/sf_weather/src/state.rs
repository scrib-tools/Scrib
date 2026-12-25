//! The per-climate state machine as a pure function of time.
//!
//! Each climate's timeline is a sequence of **slots**. Slot `k` starts at
//! `t_k = phase + k·mean + jitter·(2u_k − 1)` (game hours; `u_k` hashed,
//! `jitter` a quarter of the interval range, so consecutive starts stay
//! inside `change_interval_hours`) and picks its preset by a weighted draw
//! hashed from `(seed, climate, k)`. Nothing is stepped or stored: the
//! weather at any time, past or future, is computed from the seed and the
//! explicit overrides ([`WeatherState`]), which is all a save keeps.
//!
//! A **segment** is one transition: from whatever the weather was just
//! before its start (a [`Blend`], possibly mid-transition) to one preset.
//! Segments start at slot starts, at forced changes, and when a force ends.

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use sf_records::RecordId;

use crate::book::{BookClimate, Clock, ClimateIx, PresetIx, WeatherBook};
use crate::hash::{self, salt};

/// Blend channels: each has its own lead/lag window.
pub const CHANNELS: usize = 6;
/// Continuous channels (weights sum to 1; values interpolate).
pub const CLOUDS: usize = 0;
pub const SKY: usize = 1;
pub const WIND: usize = 2;
pub const FOG: usize = 3;
/// Discrete channels (each preset's contribution fades on its own:
/// crossfade, never morph): precipitation, lightning, surface rates, tags.
pub const PRECIP: usize = 4;
/// Discrete: sound cues.
pub const CUES: usize = 5;

/// Presets with a weight per channel.
pub type Blend = SmallVec<[(PresetIx, [f32; CHANNELS]); 4]>;

/// Presets with a chance each.
pub(crate) type Weights = SmallVec<[(PresetIx, f32); 12]>;

/// "Just before" a segment start, game hours.
const EPS: f64 = 1e-6;
/// Nested transitions (a change interrupting a change) deeper than this
/// start from the target preset.
const MAX_DEPTH: u32 = 6;

/// An explicit change, kept in saves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Override {
    /// The climate changes to `preset` at `start` (scripted weather change).
    Force {
        climate: RecordId,
        preset: RecordId,
        start: f64,
        /// Transition duration, game hours (`None`: the climate's).
        transition_hours: Option<f32>,
        /// When the natural forecast resumes (`None`: at the first slot start
        /// at least one minimum interval after `start`).
        until: Option<f64>,
    },
    /// The climate's weights change for slots starting at or after `from`
    /// (e.g. a quest calms a region).
    Weights { climate: RecordId, from: f64, weights: Vec<(RecordId, f32)> },
    /// A patch of the kind `kind` that stands over one place for a time (a quest's storm). Only while weather travels.
    Park(ParkedPatch),
}

/// A patch that stays where it is put ([`WeatherState::park`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParkedPatch {
    /// The patch kind's record.
    pub kind: RecordId,
    /// World X, Z of its centre, and its radius, meters.
    pub at: [f64; 2],
    pub radius_m: f32,
    /// It lives from `start` to `until`, game hours, and takes `grow_hours` to come, and again to go.
    pub start: f64,
    pub until: f64,
    pub grow_hours: f32,
}

/// Everything the weather needs besides the records: a seed and the
/// overrides. Serializable; the save format.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WeatherState {
    pub seed: u64,
    pub overrides: Vec<Override>,
}

/// One forecast entry: from `start`, the weather turns into `preset`.
#[derive(Clone, Debug, PartialEq)]
pub struct ForecastEntry {
    pub start: f64,
    pub preset: PresetIx,
    pub transition_hours: f64,
    pub forced: bool,
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    to: PresetIx,
    start: f64,
    duration: f64,
    /// Forces starting at or after this don't exist for the `from` blend.
    bound: f64,
    forced: bool,
}

#[derive(Clone, Copy)]
struct Force {
    preset: PresetIx,
    start: f64,
    transition: Option<f64>,
    until: Option<f64>,
}

impl WeatherState {
    pub fn new(seed: u64) -> Self {
        Self { seed, overrides: Vec::new() }
    }

    /// Forces `climate` to `preset` from `start` (game hours). `hold_hours`
    /// keeps it at least that long (then the next slot start resumes the
    /// forecast); `None` holds until the first slot start one minimum
    /// interval later.
    pub fn force(&mut self, climate: &RecordId, preset: &RecordId, start: f64, transition_hours: Option<f32>, hold_hours: Option<f32>) {
        self.overrides.push(Override::Force {
            climate: climate.clone(),
            preset: preset.clone(),
            start,
            transition_hours,
            until: hold_hours.map(|h| start + f64::from(h.max(0.0))),
        });
    }

    /// Replaces `climate`'s weights for slots starting at or after `from`.
    pub fn set_weights(&mut self, climate: &RecordId, from: f64, weights: Vec<(RecordId, f32)>) {
        self.overrides.push(Override::Weights { climate: climate.clone(), from, weights });
    }

    /// Puts a patch over a place for a time. It gives way to a forced climate as those that drift do.
    pub fn park(&mut self, patch: ParkedPatch) {
        self.overrides.push(Override::Park(patch));
    }

    /// Lets every patch of `kind` that is parked at `now` go, over the time it takes to go; those still to come never do.
    pub fn unpark(&mut self, kind: &RecordId, now: f64) {
        self.overrides.retain(|o| !matches!(o, Override::Park(p) if p.kind == *kind && p.start >= now));
        for o in &mut self.overrides {
            if let Override::Park(p) = o
                && p.kind == *kind
            {
                // One that is still coming goes as far as it came: no step.
                p.until = p.until.min(now + f64::from(p.grow_hours.max(0.0)).min(now - p.start));
            }
        }
    }

    fn phase(&self, c: &Clock) -> f64 {
        hash::unit(hash::hash(self.seed, c.key, salt::PHASE, 0)) * c.mean
    }

    /// Start of slot `k`, game hours.
    pub fn slot_start(&self, book: &WeatherBook, climate: ClimateIx, k: i64) -> f64 {
        self.start_in(&book.c(climate).clock, k)
    }

    #[allow(clippy::cast_sign_loss, clippy::cast_precision_loss)]
    pub(crate) fn start_in(&self, c: &Clock, k: i64) -> f64 {
        let u = hash::unit(hash::hash(self.seed, c.key, salt::JITTER, k as u64));
        self.phase(c) + k as f64 * c.mean + c.jitter * (2.0 * u - 1.0)
    }

    /// The slot containing `t`.
    pub fn slot_at(&self, book: &WeatherBook, climate: ClimateIx, t: f64) -> i64 {
        self.slot_in(&book.c(climate).clock, t)
    }

    /// The preset slot `k` draws: a pure function of (seed, climate, k) and
    /// the weight overrides in effect at its start.
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub fn slot_preset(&self, book: &WeatherBook, climate: ClimateIx, k: i64) -> Option<PresetIx> {
        let c = book.c(climate);
        let t = self.start_in(&c.clock, k);
        if let Some(moving) = book.moving.as_deref() {
            return moving.climate_draw(book, self, climate, k, t);
        }
        let u = hash::unit(hash::hash(self.seed, c.key, salt::PICK, k as u64)) as f32;
        pick(self.weights_at(book, climate, t).into_iter(), u)
    }

    /// The climate's preset weights for draws at `t`: the latest weight override in effect, else the record's.
    pub(crate) fn weights_at(&self, book: &WeatherBook, climate: ClimateIx, t: f64) -> Weights {
        let c = book.c(climate);
        let mut edit: Option<(f64, &[(RecordId, f32)])> = None;
        for o in &self.overrides {
            if let Override::Weights { climate: id, from, weights } = o
                && *id == c.id
                && *from <= t
                && edit.is_none_or(|(f, _)| *from >= f)
            {
                edit = Some((*from, weights.as_slice()));
            }
        }
        match edit {
            Some((_, weights)) => weights.iter().filter_map(|(id, w)| Some((book.preset(id)?, *w))).filter(|(_, w)| *w > 0.0).collect(),
            None => c.weights.iter().copied().collect(),
        }
    }

    /// How far a forced change holds the climate at `t`, 0..1: it rises over the force's transition
    /// and falls over the climate's own after it. Patches make room for it.
    #[allow(clippy::cast_possible_truncation)]
    pub fn forced_share(&self, book: &WeatherBook, climate: ClimateIx, t: f64) -> f32 {
        let c = book.c(climate);
        let forces: SmallVec<[Force; 4]> = self.forces(book, c).collect();
        let ramp = |from: f64, hours: f64, t: f64| if hours > 0.0 { ((t - from) / hours).clamp(0.0, 1.0) } else { f64::from(u8::from(t >= from)) };
        let mut share = 0.0;
        for (i, f) in forces.iter().enumerate().filter(|(_, f)| f.start <= t) {
            // A later force takes over (of two at one time, the one given last).
            let next = forces.iter().enumerate().filter(|(j, o)| o.start > f.start || (o.start >= f.start && *j > i)).map(|(_, o)| o.start);
            let end = next.fold(self.force_end(c, f), f64::min);
            let hours = f.transition.unwrap_or(c.transition);
            share += if t < end { ramp(f.start, hours, t) } else { ramp(f.start, hours, end) * (1.0 - ramp(end, c.transition, t)) };
        }
        share.min(1.0) as f32
    }

    fn forces(&self, book: &WeatherBook, c: &BookClimate) -> impl Iterator<Item = Force> {
        self.overrides.iter().filter_map(move |o| match o {
            Override::Force { climate, preset, start, transition_hours, until } if *climate == c.id => Some(Force {
                preset: book.preset(preset)?,
                start: *start,
                transition: transition_hours.map(|h| f64::from(h.max(0.0))),
                until: *until,
            }),
            _ => None,
        })
    }

    fn force_end(&self, c: &BookClimate, f: &Force) -> f64 {
        if let Some(u) = f.until {
            return u.max(f.start);
        }
        let earliest = f.start + f.transition.unwrap_or(c.transition).max(c.clock.min_interval);
        let mut k = self.slot_in(&c.clock, earliest);
        if self.start_in(&c.clock, k) < earliest {
            k += 1;
        }
        self.start_in(&c.clock, k)
    }

    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn slot_in(&self, c: &Clock, t: f64) -> i64 {
        let mut k = ((t - self.phase(c)) / c.mean).floor() as i64;
        while self.start_in(c, k) > t {
            k -= 1;
        }
        while self.start_in(c, k + 1) <= t {
            k += 1;
        }
        k
    }

    fn segment(&self, book: &WeatherBook, climate: ClimateIx, t: f64, bound: f64) -> Option<Segment> {
        let c = book.c(climate);
        let k = self.slot_in(&c.clock, t);
        let natural_start = self.start_in(&c.clock, k);
        // The latest force started at or before `t` (and before `bound`).
        let mut latest: Option<Force> = None;
        for f in self.forces(book, c) {
            if f.start <= t && f.start < bound && latest.is_none_or(|l| f.start >= l.start) {
                latest = Some(f);
            }
        }
        if let Some(f) = latest {
            let end = self.force_end(c, &f);
            if t < end {
                return Some(Segment {
                    to: f.preset,
                    start: f.start,
                    duration: f.transition.unwrap_or(c.transition),
                    bound: f.start,
                    forced: true,
                });
            }
            if end >= natural_start {
                // The force ended inside this slot: back to the slot's draw.
                let to = self.slot_preset(book, climate, k)?;
                return Some(Segment { to, start: end, duration: c.transition, bound, forced: false });
            }
        }
        let to = self.slot_preset(book, climate, k)?;
        Some(Segment { to, start: natural_start, duration: c.transition, bound, forced: false })
    }

    /// The climate's weather at `t`: presets with per-channel weights.
    /// Empty when the climate has no presets.
    pub fn blend(&self, book: &WeatherBook, climate: ClimateIx, t: f64) -> Blend {
        self.blend_in(book, climate, t, f64::INFINITY, 0)
    }

    #[allow(clippy::cast_possible_truncation)]
    fn blend_in(&self, book: &WeatherBook, climate: ClimateIx, t: f64, bound: f64, depth: u32) -> Blend {
        if let Some(preset) = book.patch_preset(climate) {
            return Blend::from_slice(&[(preset, [1.0; CHANNELS])]);
        }
        let Some(seg) = self.segment(book, climate, t, bound) else {
            return Blend::new();
        };
        let s = if seg.duration > 0.0 { ((t - seg.start) / seg.duration).clamp(0.0, 1.0) as f32 } else { 1.0 };
        let target = [(seg.to, [1.0; CHANNELS])];
        if s >= 1.0 || depth >= MAX_DEPTH {
            return Blend::from_slice(&target);
        }
        let mut from = self.blend_in(book, climate, seg.start - EPS, seg.bound, depth + 1);
        if from.is_empty() {
            return Blend::from_slice(&target);
        }
        let timing = &book.p(seg.to).record.transition;
        let incoming = [
            timing.clouds.ramp(s),
            timing.sky.ramp(s),
            timing.wind.ramp(s),
            timing.fog.ramp(s),
            timing.precipitation.ramp(s),
            timing.cues.ramp(s),
        ];
        let mut has_target = false;
        for (p, w) in &mut from {
            if *p == seg.to {
                has_target = true;
                for ch in 0..CHANNELS {
                    w[ch] += (1.0 - w[ch]) * incoming[ch];
                }
                continue;
            }
            let leaving = &book.p(*p).record.transition;
            for ch in [CLOUDS, SKY, WIND, FOG] {
                w[ch] *= 1.0 - incoming[ch];
            }
            w[PRECIP] *= 1.0 - leaving.precipitation_out.ramp(s);
            w[CUES] *= 1.0 - leaving.cues_out.ramp(s);
        }
        if !has_target {
            from.push((seg.to, incoming));
        }
        from
    }

    /// The preset the climate is in, or turning into, at `t` (patches over it not counted).
    pub fn current(&self, book: &WeatherBook, climate: ClimateIx, t: f64) -> Option<PresetIx> {
        if let Some(preset) = book.patch_preset(climate) {
            return Some(preset);
        }
        self.segment(book, climate, t, f64::INFINITY).map(|s| s.to)
    }

    /// The next `count` changes from `from` on (the one in progress first).
    pub fn forecast(&self, book: &WeatherBook, climate: ClimateIx, from: f64, count: usize) -> Vec<ForecastEntry> {
        let c = book.c(climate);
        let mut out: Vec<ForecastEntry> = Vec::with_capacity(count);
        let mut t = from;
        // Each step moves to the next event, so this ends; the cap guards
        // against degenerate data (zero-length intervals).
        for _ in 0..count.saturating_mul(4).max(8) {
            if out.len() >= count {
                break;
            }
            let Some(seg) = self.segment(book, climate, t, f64::INFINITY) else { break };
            if out.last().is_none_or(|l| (l.start - seg.start).abs() > EPS) {
                out.push(ForecastEntry { start: seg.start, preset: seg.to, transition_hours: seg.duration, forced: seg.forced });
            }
            let mut next = self.start_in(&c.clock, self.slot_in(&c.clock, t) + 1);
            for f in self.forces(book, c) {
                if f.start > t {
                    next = next.min(f.start);
                }
                let end = self.force_end(c, &f);
                if f.start <= t && end > t {
                    next = next.min(end);
                }
            }
            t = next.max(t + EPS);
        }
        out
    }
}

/// Weighted draw with `u` in `[0, 1)`.
pub(crate) fn pick(weights: impl Iterator<Item = (PresetIx, f32)> + Clone, u: f32) -> Option<PresetIx> {
    let total: f32 = weights.clone().map(|(_, w)| w).sum();
    if total <= 0.0 {
        return None;
    }
    let mut x = u * total;
    let mut last = None;
    for (p, w) in weights {
        last = Some(p);
        if x < w {
            return Some(p);
        }
        x -= w;
    }
    last
}
