//! `AI27a`: ambient keys for free time (`docs/specs/ai-freetime.md` section 1). Pure, Bevy-free,
//! host-only.
//!
//! - [`AmbientInput`] (storm and rain strengths 0..1, the game hour) becomes [`AmbientKeys`]
//!   (`storm`, `rain`, `night`) through [`AmbientKeys::update`]: `storm` and `rain` with
//!   **hysteresis** ([`AmbientConfig`]: on at `*_on`, off below `*_off`), so weather hovering at a
//!   threshold does not flip a town in and out of doors; `night` from the [`NightEdges`].
//! - One key set per exterior worldspace, computed by the host from the player's weather site;
//!   interiors have none (indoors is sheltered). What the strengths mean is the adapter's
//!   (Morrowind: the blend share of its storm and rain presets).
//! - **Night edges are times** ([`NightEdges::next_edge`]): tier 0 steps them exactly, as it
//!   steps schedule edges (`fast_forward`); weather edges are host events applied at the end of a
//!   time skip.
//! - [`AmbientRules`]: the adapter's seam (who shelters, which lamps a lamplighter walks, the
//!   night edges); [`NoAmbientRules`] is the `None` rules (classic: nobody shelters, no rounds).
//!
//! Directives the free-time pick pushes carry [`DirectiveSource::Ambient`](crate::DirectiveSource),
//! ranked above schedules and below memory goals, scripts and quests.

use sf_calendar::CalendarView;
use sf_ids::clock::MS_PER_MINUTE;
use sf_ids::{ActorKey, GameInstant};
use sf_world::PlacementId;

/// The host's reading of the ambient world, one per exterior worldspace.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AmbientInput {
    /// Storm strength, 0..1 (non-finite reads as 0).
    pub storm: f32,
    /// Rain strength, 0..1 (non-finite reads as 0).
    pub rain: f32,
    /// Game hour of the calendar day, 0..24.
    pub hour: f32,
}

/// Hysteresis thresholds of the weather keys (ai-freetime.md "Tunables"; the shell binds them).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmbientConfig {
    /// `storm` turns on at this strength or more, ratio (range 0-1).
    pub storm_on: f32,
    /// `storm` turns off below this strength, ratio (range 0-1).
    pub storm_off: f32,
    /// `rain` turns on at this strength or more, ratio (range 0-1).
    pub rain_on: f32,
    /// `rain` turns off below this strength, ratio (range 0-1).
    pub rain_off: f32,
}

impl Default for AmbientConfig {
    fn default() -> Self {
        Self {
            // tunables: const (bound from ai.ambient.storm_on in sf_ai_bevy, AI27c; Guess: half-way into a storm)
            storm_on: 0.5,
            // tunables: const (bound from ai.ambient.storm_off in sf_ai_bevy, AI27c; Guess)
            storm_off: 0.3,
            // tunables: const (bound from ai.ambient.rain_on in sf_ai_bevy, AI27c; Guess)
            rain_on: 0.6,
            // tunables: const (bound from ai.ambient.rain_off in sf_ai_bevy, AI27c; Guess)
            rain_off: 0.4,
        }
    }
}

/// Dusk and dawn as hours of the calendar day (the adapter's: Morrowind's torch night).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NightEdges {
    /// Night starts at this hour, 0..24.
    pub dusk_h: f32,
    /// Night ends at this hour, 0..24.
    pub dawn_h: f32,
}

impl NightEdges {
    /// Night at `hour`: `hour >= dusk_h || hour < dawn_h` (the night crosses midnight); with
    /// `dusk_h < dawn_h` (a night inside one day) `dusk_h <= hour < dawn_h`. Equal edges: never
    /// night.
    #[must_use]
    pub fn is_night(&self, hour: f32) -> bool {
        if self.dusk_h > self.dawn_h {
            hour >= self.dusk_h || hour < self.dawn_h
        } else {
            self.dusk_h <= hour && hour < self.dawn_h
        }
    }

    /// The dusk and dawn instants of calendar day `day`, rounded down to the minute (as schedule
    /// edges are), clamped into the day.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "minutes of 0..=24 h, finite, >= 0")]
    fn on_day(self, day: u64, day_ms: u64) -> [GameInstant; 2] {
        let at = |h: f32| {
            let h = if h.is_finite() { h.clamp(0.0, 24.0) } else { 0.0 };
            let minutes = (f64::from(h) * 60.0).floor() as u64;
            let t = day * day_ms + (minutes * MS_PER_MINUTE).min(day_ms);
            GameInstant(t - t % MS_PER_MINUTE)
        };
        [at(self.dusk_h), at(self.dawn_h)]
    }

    /// Night at instant `t` on `cal`: the same rule as [`NightEdges::is_night`] over the minute
    /// edges [`NightEdges::next_edge`] steps.
    #[must_use]
    pub fn is_night_at(&self, cal: &CalendarView, t: GameInstant) -> bool {
        let day_ms = cal.day_ms();
        let [dusk, dawn] = self.on_day(t.0 / day_ms, day_ms);
        if dusk > dawn {
            t >= dusk || t < dawn
        } else {
            dusk <= t && t < dawn
        }
    }

    /// The first dusk or dawn strictly after `after`; `None` when the edges are equal (no night).
    #[must_use]
    pub fn next_edge(&self, cal: &CalendarView, after: GameInstant) -> Option<GameInstant> {
        let day_ms = cal.day_ms();
        let today = after.0 / day_ms;
        let mut best: Option<GameInstant> = None;
        for day in today..=today + 1 {
            let [dusk, dawn] = self.on_day(day, day_ms);
            if dusk == dawn {
                return None;
            }
            for e in [dusk, dawn] {
                if e > after && best.is_none_or(|b| e < b) {
                    best = Some(e);
                }
            }
        }
        best
    }
}

/// The ambient keys of one exterior worldspace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AmbientKeys {
    pub storm: bool,
    pub rain: bool,
    pub night: bool,
}

/// Which keys changed between two readings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AmbientChange {
    /// `storm || rain` turned on (`Some(true)`) or off (`Some(false)`).
    pub shelter: Option<bool>,
    /// `night` turned on (dusk, `Some(true)`) or off (dawn, `Some(false)`).
    pub night: Option<bool>,
}

impl AmbientChange {
    /// Nothing changed.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        self.shelter.is_none() && self.night.is_none()
    }
}

impl AmbientKeys {
    /// The keys after `input`, from the keys before (`self`): a weather key that is on stays on
    /// until its strength drops below `*_off`; one that is off turns on at `*_on` or more.
    #[must_use]
    pub fn update(self, input: AmbientInput, cfg: &AmbientConfig, edges: &NightEdges) -> Self {
        let level = |v: f32| if v.is_finite() { v } else { 0.0 };
        let key = |was: bool, v: f32, on: f32, off: f32| if was { v >= off } else { v >= on };
        Self {
            storm: key(self.storm, level(input.storm), cfg.storm_on, cfg.storm_off),
            rain: key(self.rain, level(input.rain), cfg.rain_on, cfg.rain_off),
            night: edges.is_night(input.hour),
        }
    }

    /// The keys of a first reading (no keys before: everything off).
    #[must_use]
    pub fn first(input: AmbientInput, cfg: &AmbientConfig, edges: &NightEdges) -> Self {
        Self::default().update(input, cfg, edges)
    }

    /// Bad weather someone may shelter from: `storm || rain`.
    #[must_use]
    pub const fn sheltering(&self) -> bool {
        self.storm || self.rain
    }

    /// What changed from `before` to `self`.
    #[must_use]
    pub const fn change_from(&self, before: &Self) -> AmbientChange {
        let s = self.sheltering();
        AmbientChange {
            shelter: if s == before.sheltering() { None } else { Some(s) },
            night: if self.night == before.night { None } else { Some(self.night) },
        }
    }
}

/// The adapter's ambient rules (ai-freetime.md sections 4-5).
pub trait AmbientRules: Send + Sync {
    /// Dusk and dawn of the exterior day.
    fn night(&self) -> NightEdges;
    /// Whether `actor` goes for cover in bad weather (role, quest safety; ai-freetime.md 4).
    fn shelters(&self, actor: ActorKey) -> bool;
    /// The street lamps `actor` walks at dusk, empty for anyone who is not a lamplighter.
    fn lamp_round(&self, actor: ActorKey) -> &[PlacementId];
    /// Whether street lamps are dark by day: the lamplighter also walks a dawn round that puts its
    /// lit lamps out (ai-freetime.md section 5, `AI27g`). Default off: the dusk round only relights.
    fn lamps_dark_by_day(&self) -> bool {
        false
    }
}

/// The `None` rules (classic): nobody shelters, nobody walks a lamp round. Its night edges are
/// the ones given, so the keys still read (a console, a test).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoAmbientRules(pub NightEdges);

impl AmbientRules for NoAmbientRules {
    fn night(&self) -> NightEdges {
        self.0
    }

    fn shelters(&self, _: ActorKey) -> bool {
        false
    }

    fn lamp_round(&self, _: ActorKey) -> &[PlacementId] {
        &[]
    }
}
