//! The camera's exposure (`docs/specs/exposure-tonemap.md` "Exposure"): the mode, anchored eye
//! adaptation, and what each place wants. Every place has a **reference** EV100 (what we want there)
//! and an **expected** reading (what a meter reads there when nothing is unusual). The eye follows
//! part of the departure from it: `EV = reference + follow(metered - expected)`, within
//! [`crate::ExposureRange`]. The GPU runs it (vendored `auto_exposure.wesl`, `AutoExposureAnchor`);
//! [`Adaptation::follow`] and [`Speeds::step`] are its CPU twins.
//!
//! Presentation only: nothing in the game may read an adapted exposure.

use serde::{Deserialize, Serialize};
use sf_tunables::{AnyDef, Def, Group, Net, Scope, Source, Unit, def};

use crate::fill::NIGHT_DEG;

const fn post(d: Def<f32>) -> Def<f32> {
    d.group(Group::Post).scope(Scope::Player).net(Net::Presentation)
}

/// `exposure.mode`: [`ExposureMode`].
pub const MODE: Def<&'static str> = def!(choice "exposure.mode" = "auto")
    .choices(&["auto", "schedule", "fixed"])
    .help("Camera exposure: auto (the eye adapts around each place's reference), schedule (the reference itself: sun curve outdoors, the indoor value inside), fixed (exposure.fixed_ev100)")
    .source(Source::Owner("2026-12-08: eye adaptation in interactive play; measurements keep the schedule"))
    .group(Group::Post)
    .scope(Scope::Player)
    .net(Net::Presentation);

/// `exposure.fixed_ev100`: the camera's EV100 in the fixed mode.
pub const FIXED: Def<f32> = post(
    def!(float "exposure.fixed_ev100" = 10.0)
        .range(-10.0, 20.0)
        .help("Camera exposure in the fixed mode, EV100")
        .source(Source::Guess),
);

/// `exposure.max_ev100`: [`crate::ExposureRange::max_ev100`].
pub const MAX: Def<f32> = post(
    def!(float "exposure.max_ev100" = 16.0)
        .range(4.0, 20.0)
        .help("Brightest scenes close the camera no further than this, EV100 (the schedule's noon is 14)")
        .source(Source::Guess),
);

/// `exposure.adapt.dark_near`: [`Adaptation::dark_near`].
pub const DARK_NEAR: Def<f32> = post(
    def!(float "exposure.adapt.dark_near" = 0.5)
        .range(0.0, 0.95)
        .unit(Unit::Ratio)
        .help("Eye adaptation: share followed of the first stops the scene meters darker than its place (0: none)")
        .source(Source::Owner("2026-11-26: overcast about 1.5 stops under clear (0.5 gives it on the light budget of exposure-tonemap.md)")),
);

/// `exposure.adapt.dark_far`: [`Adaptation::dark_far`].
pub const DARK_FAR: Def<f32> = post(
    def!(float "exposure.adapt.dark_far" = 0.7)
        .range(0.0, 0.95)
        .unit(Unit::Ratio)
        .help("Eye adaptation: share followed of every further stop darker (under 1: a dark place stays dark)")
        .source(Source::Guess),
);

/// `exposure.adapt.bright_near`: [`Adaptation::bright_near`]. Less than the dark side's: a lamp-lit
/// street at night meters over open ground, and it must not darken (owner 2026-11-05).
pub const BRIGHT_NEAR: Def<f32> = post(
    def!(float "exposure.adapt.bright_near" = 0.25)
        .range(0.0, 0.95)
        .unit(Unit::Ratio)
        .help("Eye adaptation: share followed of the first stops the scene meters brighter than its place (0: none)")
        .source(Source::Guess),
);

/// `exposure.adapt.bright_far`: [`Adaptation::bright_far`].
pub const BRIGHT_FAR: Def<f32> = post(
    def!(float "exposure.adapt.bright_far" = 0.6)
        .range(0.0, 0.95)
        .unit(Unit::Ratio)
        .help("Eye adaptation: share followed of every further stop brighter")
        .source(Source::Guess),
);

/// `exposure.adapt.knee_stops`: [`Adaptation::knee_stops`].
pub const KNEE: Def<f32> = post(
    def!(float "exposure.adapt.knee_stops" = 2.0)
        .range(0.0, 8.0)
        .help("Eye adaptation: departures up to this many stops use the near shares, the rest the far ones")
        .source(Source::Guess),
);

/// `exposure.adapt.speed_bright`: [`Speeds::bright`].
pub const SPEED_BRIGHT: Def<f32> = post(
    def!(float "exposure.adapt.speed_bright" = 3.0)
        .range(0.05, 50.0)
        .help("Eye adaptation toward a brighter scene, stops per second of real time")
        .source(Source::Reference("Bevy's AutoExposure default")),
);

/// `exposure.adapt.speed_dark`: [`Speeds::dark`].
pub const SPEED_DARK: Def<f32> = post(
    def!(float "exposure.adapt.speed_dark" = 1.0)
        .range(0.05, 50.0)
        .help("Eye adaptation toward a darker scene, stops per second of real time")
        .source(Source::Reference("Bevy's AutoExposure default")),
);

/// `exposure.adapt.ease_stops`: [`Speeds::ease_stops`].
pub const EASE: Def<f32> = post(
    def!(float "exposure.adapt.ease_stops" = 1.5)
        .range(0.01, 8.0)
        .help("Eye adaptation slows down within this many stops of its target")
        .source(Source::Reference("Bevy's AutoExposure and Unreal's default: exponential within 1.5 stops")),
);

/// `exposure.adapt.cut_stops`: a jump of the reference that is a cut, not a change of light.
pub const CUT: Def<f32> = post(
    def!(float "exposure.adapt.cut_stops" = 0.5)
        .range(0.05, 20.0)
        .help("A reference exposure that jumps this many stops in one frame (hours skipped) resets the adaptation instead of ramping")
        .source(Source::Guess),
);

/// `exposure.meter.trim_dark`: the darkest share of the frame the meter leaves out.
pub const TRIM_DARK: Def<f32> = post(
    def!(float "exposure.meter.trim_dark" = 0.1)
        .range(0.0, 0.49)
        .unit(Unit::Ratio)
        .help("Meter: share of the frame left out at the dark end")
        .source(Source::Reference("Bevy's AutoExposure default filter, 10-90 %")),
);

/// `exposure.meter.trim_bright`: the brightest share of the frame the meter leaves out.
pub const TRIM_BRIGHT: Def<f32> = post(
    def!(float "exposure.meter.trim_bright" = 0.1)
        .range(0.0, 0.49)
        .unit(Unit::Ratio)
        .help("Meter: share of the frame left out at the bright end")
        .source(Source::Reference("Bevy's AutoExposure default filter, 10-90 %")),
);

/// `exposure.meter.centre`: [`meter_weight`].
pub const CENTRE: Def<f32> = post(
    def!(float "exposure.meter.centre" = 0.5)
        .range(0.0, 1.0)
        .unit(Unit::Ratio)
        .help("Meter: how much less the frame's corners count than its centre (0: all alike)")
        .source(Source::Guess),
);

/// `exposure.expected.night`: [`ExpectedOffset::night`].
pub const EXPECTED_NIGHT: Def<f32> = post(
    def!(float "exposure.expected.night" = -1.9)
        .range(-12.0, 12.0)
        .help("What open ground meters over the reference exposure in deep night, stops (add the departure the `exposure` command shows there)")
        .source(Source::Measured("2026-12-08 `print_metered_clear_sky` on a GPU: -1.9 at -16 deg, -1.6 at -12")),
);

/// `exposure.expected.horizon`: [`ExpectedOffset::horizon`].
pub const EXPECTED_HORIZON: Def<f32> = post(
    def!(float "exposure.expected.horizon" = 2.0)
        .range(-12.0, 12.0)
        .help("What open ground meters over the reference exposure with the sun on the horizon, stops (add the shown departure)")
        .source(Source::Measured("2026-12-08 `print_metered_clear_sky` on a GPU: 1.9-2.3 at 0 deg")),
);

/// `exposure.expected.day`: [`ExpectedOffset::day`].
pub const EXPECTED_DAY: Def<f32> = post(
    def!(float "exposure.expected.day" = 2.4)
        .range(-12.0, 12.0)
        .help("What open ground meters over the reference exposure on a clear day, stops (add the shown departure)")
        .source(Source::Measured("2026-12-08 `print_metered_clear_sky` on a GPU: 2.1-2.8 from 45 to 8 deg, by view direction")),
);

/// `exposure.indoor.ev100`: the reference indoors, unless the place's data says otherwise.
pub const INDOOR: Def<f32> = post(
    def!(float "exposure.indoor.ev100" = 7.0)
        .range(-4.0, 16.0)
        .help("Reference exposure indoors, EV100, where the place's own data gives none")
        .source(Source::Reference("the exposure the interiors' lamps are calibrated at")),
);

/// `exposure.indoor.expected`: what an ordinary room meters over its reference.
pub const INDOOR_EXPECTED: Def<f32> = post(
    def!(float "exposure.indoor.expected" = 0.0)
        .range(-12.0, 12.0)
        .help("What an ordinary lamp-lit room meters over its reference exposure, stops, where the place's own data gives none (add the shown departure)")
        .source(Source::Guess),
);

/// `exposure.compensation_stops`: [`ExposureSettings::compensation_stops`], the photographer's exposure compensation.
pub const COMPENSATION: Def<f32> = post(
    def!(float "exposure.compensation_stops" = 0.0)
        .range(-6.0, 6.0)
        .help("Exposure compensation, stops: positive brighter, negative darker, in every mode (auto, schedule, fixed)")
        .source(Source::Industry("UE `Exposure Compensation` (PostProcessSettings::AutoExposureBias), a camera's EV compensation dial")),
);

/// This module's tunables; `sf_sky_bevy`'s `SkyPlugin` binds them.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &MODE,
    &FIXED,
    &MAX,
    &DARK_NEAR,
    &DARK_FAR,
    &BRIGHT_NEAR,
    &BRIGHT_FAR,
    &KNEE,
    &SPEED_BRIGHT,
    &SPEED_DARK,
    &EASE,
    &CUT,
    &TRIM_DARK,
    &TRIM_BRIGHT,
    &CENTRE,
    &EXPECTED_NIGHT,
    &EXPECTED_HORIZON,
    &EXPECTED_DAY,
    &INDOOR,
    &INDOOR_EXPECTED,
    &COMPENSATION,
];

/// Who decides the camera's exposure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExposureMode {
    /// The eye adapts around the place's reference.
    #[default]
    Auto,
    /// The place's reference itself.
    Schedule,
    /// One value everywhere.
    Fixed,
}

impl ExposureMode {
    /// From [`MODE`]'s choices.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "auto" => Some(Self::Auto),
            "schedule" => Some(Self::Schedule),
            "fixed" => Some(Self::Fixed),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Schedule => "schedule",
            Self::Fixed => "fixed",
        }
    }
}

/// How much of a departure from the expected reading the eye follows: every share under 1, so
/// what is darker stays darker, and a part of the frame whose colours ignore the exposure (the meter
/// then reads the camera's own setting back) can't run away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adaptation {
    /// Share of the first [`Self::knee_stops`] darker than expected, then of every further stop.
    pub dark_near: f32,
    pub dark_far: f32,
    /// The same for brighter than expected.
    pub bright_near: f32,
    pub bright_far: f32,
    pub knee_stops: f32,
}

impl Default for Adaptation {
    fn default() -> Self {
        Self {
            dark_near: DARK_NEAR.default_value(),
            dark_far: DARK_FAR.default_value(),
            bright_near: BRIGHT_NEAR.default_value(),
            bright_far: BRIGHT_FAR.default_value(),
            knee_stops: KNEE.default_value(),
        }
    }
}

impl Adaptation {
    /// The same eye following only `share` of what it would of a darker scene ([`crate::Weather::eye_dark`]).
    #[must_use]
    pub fn dark_share(self, share: f32) -> Self {
        Self { dark_near: self.dark_near * share, dark_far: self.dark_far * share, ..self }
    }

    /// The exposure change, in stops, for a scene metered `departure` stops off what its place
    /// expects (positive: brighter). Twin of `anchored_ev100` in `auto_exposure.wesl`.
    pub fn follow(&self, departure: f32) -> f32 {
        let (near, far) = if departure < 0.0 { (self.dark_near, self.dark_far) } else { (self.bright_near, self.bright_far) };
        let stops = departure.abs();
        let knee = stops.min(self.knee_stops);
        (near * knee + far * (stops - knee)).copysign(departure)
    }
}

/// How fast the eye moves, in stops per second of real time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speeds {
    pub bright: f32,
    pub dark: f32,
    /// Closer to the target than this it eases in.
    pub ease_stops: f32,
}

impl Default for Speeds {
    fn default() -> Self {
        Self { bright: SPEED_BRIGHT.default_value(), dark: SPEED_DARK.default_value(), ease_stops: EASE.default_value() }
    }
}

impl Speeds {
    /// `ev100` after `dt` seconds toward `target`. Twin of `compute_average` in `auto_exposure.wesl`.
    pub fn step(&self, ev100: f32, target: f32, dt: f32) -> f32 {
        let delta = target - ev100;
        let speed = if delta > 0.0 { self.bright } else { self.dark } * dt;
        ev100 + (delta * (speed / self.ease_stops).min(1.0)).clamp(-speed, speed)
    }
}

/// What a meter reads on open ground under a clear sky, in stops over the schedule's EV100, by the
/// sun's height: linear between deep night ([`NIGHT_DEG`]), the horizon and [`DAY_DEG`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExpectedOffset {
    pub night: f32,
    pub horizon: f32,
    pub day: f32,
}

/// Sun elevation from which the schedule and the meter run in parallel, degrees.
pub const DAY_DEG: f32 = 8.0; // tunables: const (definition: the measured offset is flat from here up)

impl Default for ExpectedOffset {
    fn default() -> Self {
        Self { night: EXPECTED_NIGHT.default_value(), horizon: EXPECTED_HORIZON.default_value(), day: EXPECTED_DAY.default_value() }
    }
}

impl ExpectedOffset {
    pub fn at(&self, sun_deg: f32) -> f32 {
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t.clamp(0.0, 1.0);
        if sun_deg < 0.0 { mix(self.horizon, self.night, sun_deg / NIGHT_DEG) } else { mix(self.horizon, self.day, sun_deg / DAY_DEG) }
    }
}

/// Record kind of [`ExposurePlace`]: the id is the place's (the worldspace's).
pub const PLACE_KIND: &str = "sf.exposure.place";

/// What one place wants of the camera, where it differs from [`INDOOR`] and [`INDOOR_EXPECTED`]
/// (a record of [`PLACE_KIND`]; any mod may add one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ExposurePlace {
    /// Reference exposure, EV100.
    pub ev100: Option<f32>,
    /// What the place meters over its reference when nothing is unusual, stops.
    pub expected: Option<f32>,
}

/// Every exposure setting but the range, which is [`crate::SkySettings::exposure_range`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExposureSettings {
    pub mode: ExposureMode,
    pub fixed_ev100: f32,
    pub adaptation: Adaptation,
    pub speeds: Speeds,
    pub cut_stops: f32,
    /// Shares of the frame the meter leaves out, dark end and bright end.
    pub trim: [f32; 2],
    pub centre: f32,
    pub expected: ExpectedOffset,
    /// Indoors where the place says nothing: reference EV100 and expected offset.
    pub indoor_ev100: f32,
    pub indoor_expected: f32,
    /// Stops brighter (negative: darker) than the reference everywhere, in every mode: the reference and the fixed value
    /// move, the expected reading does not, so the eye adapts around the moved reference.
    pub compensation_stops: f32,
}

impl Default for ExposureSettings {
    fn default() -> Self {
        Self {
            mode: ExposureMode::default(),
            fixed_ev100: FIXED.default_value(),
            adaptation: Adaptation::default(),
            speeds: Speeds::default(),
            cut_stops: CUT.default_value(),
            trim: [TRIM_DARK.default_value(), TRIM_BRIGHT.default_value()],
            centre: CENTRE.default_value(),
            expected: ExpectedOffset::default(),
            indoor_ev100: INDOOR.default_value(),
            indoor_expected: INDOOR_EXPECTED.default_value(),
            compensation_stops: COMPENSATION.default_value(),
        }
    }
}

/// A place's reference EV100 and the reading expected there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anchor {
    pub reference_ev100: f32,
    pub expected_ev100: f32,
}

impl ExposureSettings {
    /// Under the sky: `schedule_ev100` is [`crate::SkyState::ev100`].
    pub fn outdoors(&self, schedule_ev100: f32, sun_deg: f32) -> Anchor {
        let expected_ev100 = schedule_ev100 + self.expected.at(sun_deg);
        Anchor { reference_ev100: schedule_ev100 - self.compensation_stops, expected_ev100 }
    }

    /// Inside `place`, the reference kept within `range`.
    pub fn indoors(&self, place: &ExposurePlace, range: &crate::ExposureRange) -> Anchor {
        let reference_ev100 = range.clamp(place.ev100.unwrap_or(self.indoor_ev100));
        let expected_ev100 = reference_ev100 + place.expected.unwrap_or(self.indoor_expected);
        Anchor { reference_ev100: reference_ev100 - self.compensation_stops, expected_ev100 }
    }

    /// The camera's EV100 in [`ExposureMode::Fixed`]: the fixed value, compensated.
    pub fn fixed(&self) -> f32 {
        self.fixed_ev100 - self.compensation_stops
    }

    /// Where the eye settles for a scene that meters `metered_ev100`.
    pub fn settled(&self, anchor: &Anchor, range: &crate::ExposureRange, metered_ev100: f32) -> f32 {
        range.clamp(anchor.reference_ev100 + self.adaptation.follow(metered_ev100 - anchor.expected_ev100))
    }
}

/// The meter's weight at `(u, v)` of the frame, `[0, 1]`: 1 at the centre, `1 - centre` in the corners.
pub fn meter_weight(u: f32, v: f32, centre: f32) -> f32 {
    let off = |at: f32| (2.0 * at - 1.0).powi(2);
    let edge = f32::midpoint(off(u), off(v)).sqrt().min(1.0);
    1.0 - centre * edge * edge * (3.0 - 2.0 * edge)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ExposureRange;

    #[test]
    fn the_eye_follows_part_of_a_departure_and_more_of_a_large_one() {
        let a = Adaptation::default();
        assert!(a.follow(0.0).abs() < 1e-6);
        assert!((a.follow(-1.5) + 0.75).abs() < 1e-6, "{}", a.follow(-1.5));
        assert!((a.follow(-6.0) + 3.8).abs() < 1e-5, "{}", a.follow(-6.0));
        assert!((a.follow(1.0) - 0.25).abs() < 1e-6 && (a.follow(4.0) - 1.7).abs() < 1e-5);
        // A darker scene always ends up darker on screen, a brighter one brighter: never grey noon.
        for i in -200..200_i16 {
            let (d, next) = (f32::from(i) * 0.1, f32::from(i + 1) * 0.1);
            assert!(next - a.follow(next) > d - a.follow(d), "at {d}");
        }
    }

    /// Colours that ignore the exposure make the meter read the camera's own setting back. Even a
    /// frame of nothing else settles, from any start.
    #[test]
    fn reading_its_own_exposure_back_settles() {
        let (s, range) = (ExposureSettings::default(), ExposureRange { min_ev100: 4.5, max_ev100: 16.0 });
        let anchor = Anchor { reference_ev100: 7.0, expected_ev100: 7.0 };
        // Stored value 1 whatever the exposure: meters 3.26 stops over the camera's EV100.
        let settle = |mut ev: f32| {
            for _ in 0..2000 {
                ev = s.speeds.step(ev, s.settled(&anchor, &range, ev + 3.26), 1.0 / 60.0);
            }
            ev
        };
        let (low, high) = (settle(4.5), settle(16.0));
        assert!((low - high).abs() < 1e-2 && low < range.max_ev100, "{low} {high}");
    }

    #[test]
    fn steps_run_at_the_set_speeds() {
        let speeds = Speeds::default();
        let run = |from: f32, to: f32, frames: u32| (0..frames).fold(from, |ev, _| speeds.step(ev, to, 1.0 / 90.0));
        assert!((run(7.0, 14.0, 90) - 10.0).abs() < 0.05, "3 stops in the first second: {}", run(7.0, 14.0, 90));
        assert!((run(14.0, 7.0, 90) - 13.0).abs() < 0.05, "1 stop in the first second: {}", run(14.0, 7.0, 90));
        // Within the ease distance: exponential, never past the target.
        let close = run(8.0, 7.0, 135);
        assert!((close - 7.0 - (-1.0_f32).exp()).abs() < 0.02, "{close}");
        assert!((speeds.step(7.0, 8.0, 10.0) - 8.0).abs() < 1e-6, "a long frame lands on the target");
    }

    #[test]
    fn places_and_the_range() {
        let s = ExposureSettings::default();
        let range = ExposureRange { min_ev100: 4.5, max_ev100: 16.0 };
        let room = s.indoors(&ExposurePlace::default(), &range);
        assert_eq!(room, Anchor { reference_ev100: 7.0, expected_ev100: 7.0 });
        let own = s.indoors(&ExposurePlace { ev100: Some(2.0), expected: Some(-1.0) }, &range);
        assert_eq!(own, Anchor { reference_ev100: 4.5, expected_ev100: 3.5 }, "the range holds for a place's own value");
        assert!((s.settled(&room, &range, -8.0) - 4.5).abs() < 1e-6 && (s.settled(&room, &range, 40.0) - 16.0).abs() < 1e-6);
        assert!((s.expected.at(-30.0) - s.expected.night).abs() < 1e-6 && (s.expected.at(60.0) - s.expected.day).abs() < 1e-6);
        assert!((s.expected.at(0.0) - s.expected.horizon).abs() < 1e-6);
    }

    /// Compensation moves where the eye settles by exactly its stops, outdoors and indoors, and the fixed value; the
    /// expected reading stays, so the eye's departure is the same.
    #[test]
    fn compensation_moves_the_result_by_its_stops() {
        let range = ExposureRange { min_ev100: 4.5, max_ev100: 16.0 };
        let (plain, bright) = (ExposureSettings::default(), ExposureSettings { compensation_stops: 1.5, ..ExposureSettings::default() });
        for (a, b) in [(plain.outdoors(13.0, 45.0), bright.outdoors(13.0, 45.0)), (plain.indoors(&ExposurePlace::default(), &range), bright.indoors(&ExposurePlace::default(), &range))] {
            assert!((a.reference_ev100 - b.reference_ev100 - 1.5).abs() < 1e-6 && (a.expected_ev100 - b.expected_ev100).abs() < 1e-6, "{a:?} {b:?}");
            let metered = a.expected_ev100 + 0.7;
            assert!((plain.settled(&a, &range, metered) - bright.settled(&b, &range, metered) - 1.5).abs() < 1e-5, "auto: 1.5 stops brighter");
        }
        assert!((plain.fixed() - bright.fixed() - 1.5).abs() < 1e-6, "fixed");
        assert!((plain.outdoors(13.0, 45.0).reference_ev100 - 13.0).abs() < 1e-6, "0 is no change");
    }

    #[test]
    fn the_centre_weighs_more() {
        assert!((meter_weight(0.5, 0.5, 0.5) - 1.0).abs() < 1e-6 && (meter_weight(0.0, 1.0, 0.5) - 0.5).abs() < 1e-6);
        assert!((meter_weight(0.1, 0.9, 0.0) - 1.0).abs() < 1e-6, "0: all alike");
    }
}
