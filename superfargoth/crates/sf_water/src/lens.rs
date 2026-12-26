//! Lens droplets after surfacing, the wetness state (`water-underwater.md` "W-LENS", slice W-LENS1).
//! `sf_water_bevy`'s lens pass (W-LENS2) draws the drops from [`LensWetness::wet`]; this module only
//! keeps the number, Bevy-free.
//!
//! A camera that stays under the water collects a full lens: on surfacing the lens is as wet as the
//! time spent under (`under_s / full_after_s`), never less than [`LensSettings::min_wet`] (a short dip
//! still leaves a few drops), and dries linearly over [`LensSettings::duration_s`]. Going under again
//! clears the lens (the water washes the drops off). First and third person alike: the state follows
//! the camera's own `underwater` cue ([`crate::medium::MediumCues`]).
//!
//! Industry: a wet-lens overlay that fades after leaving the water is the standard surfacing cue
//! (Battlefield, Far Cry, GTA V's camera droplets); the timings here are the owner's (~4 s, 2026-11-26)
//! and guesses (spec "Tunables").

use sf_tunables::{Def, Group, Lifetime, Scope, Source, Unit, def};

use crate::lens_rain::{self, LensRainSettings, LensSky};

/// Look metadata shared by every lens tunable (dev scope, live, water group).
const fn look(d: Def<f32>) -> Def<f32> {
    d.scope(Scope::Dev).lifetime(Lifetime::Live).group(Group::Water)
}

/// `water.lens.duration_s`: [`LensSettings::duration_s`].
pub const DURATION_S: Def<f32> = look(
    def!(float "water.lens.duration_s" = 4.0)
        .range(1.0, 10.0)
        .unit(Unit::Seconds)
        .help("Lens droplets: seconds a fully wet lens takes to dry after surfacing")
        .source(Source::Owner("2026-11-26: drops for about 4 s after surfacing")),
);

/// `water.lens.full_after_s`: [`LensSettings::full_after_s`].
pub const FULL_AFTER_S: Def<f32> = look(
    def!(float "water.lens.full_after_s" = 1.0)
        .range(0.1, 5.0)
        .unit(Unit::Seconds)
        .help("Lens droplets: seconds under water after which the lens surfaces fully wet")
        .source(Source::Guess),
);

/// `water.lens.min_wet`: [`LensSettings::min_wet`].
pub const MIN_WET: Def<f32> = look(
    def!(float "water.lens.min_wet" = 0.3)
        .range(0.0, 1.0)
        .unit(Unit::Ratio)
        .help("Lens droplets: how wet the lens is after even a short dip (0 = a dip leaves no drops)")
        .source(Source::Guess),
);

/// `water.lens.density`: drop cells across the screen height (the pass, W-LENS2).
pub const DENSITY: Def<u32> = def!("water.lens.density" = 14_u32)
    .range(4, 40)
    .unit(Unit::Count)
    .help("Lens droplets: drop cells across the screen height; more = smaller, more numerous drops")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.lens.refract`: how far a drop shifts what is behind it, in screen heights (W-LENS2).
pub const REFRACT: Def<f32> = look(
    def!(float "water.lens.refract" = 0.005)
        .range(0.0, 0.02)
        .unit(Unit::Ratio)
        .help("Lens droplets: refraction offset inside a drop, in screen heights")
        .source(Source::Guess),
);

/// `water.lens.blur`: the 4-tap blur radius inside a drop, in screen heights (W-LENS2).
pub const BLUR: Def<f32> = look(
    def!(float "water.lens.blur" = 0.0015)
        .range(0.0, 0.005)
        .unit(Unit::Ratio)
        .help("Lens droplets: blur radius inside a drop, in screen heights")
        .source(Source::Guess),
);

/// `water.lens.trail_speed`: how fast running drops slide down, screen heights per second (W-LENS2).
pub const TRAIL_SPEED: Def<f32> = look(
    def!(float "water.lens.trail_speed" = 0.35)
        .range(0.0, 2.0)
        .unit(Unit::Ratio)
        .help("Lens droplets: speed of the running drops down the lens, screen heights per second")
        .source(Source::Guess),
);

/// The lens tunables (the host registers and binds them with the lens pass, W-LENS2; the switch
/// `water.lens` is a feature switch in `sf_water_bevy`).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] =
    &[&DURATION_S, &FULL_AFTER_S, &MIN_WET, &DENSITY, &REFRACT, &BLUR, &TRAIL_SPEED];

/// The wetness rule's settings (bound live from [`TUNABLES`] by the host).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensSettings {
    /// The switch `water.lens`: off = the lens is never wet.
    pub enabled: bool,
    /// Seconds a fully wet lens takes to dry, s ([`DURATION_S`]).
    pub duration_s: f32,
    /// Seconds under after which the lens surfaces fully wet, s ([`FULL_AFTER_S`]).
    pub full_after_s: f32,
    /// Wetness after even a short dip, 0-1 ([`MIN_WET`]).
    pub min_wet: f32,
}

impl Default for LensSettings {
    fn default() -> Self {
        Self {
            enabled: true, // tunables: const (the switch `water.lens` is sf_water_bevy's feature switch; the host binds it)
            duration_s: DURATION_S.default_value(),
            full_after_s: FULL_AFTER_S.default_value(),
            min_wet: MIN_WET.default_value(),
        }
    }
}

/// One camera's lens wetness, kept across frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LensWetness {
    /// How wet the lens is, 0 (dry, no drops) to 1 (fully wet). The pass keeps a drop cell while
    /// its hash is above `1 - wet`, so drops clear one by one as this falls.
    pub wet: f32,
    /// Seconds spent under water since the last dive (0 above water).
    pub under_s: f32,
    /// Whether the camera is under water (from the last `underwater` cue).
    pub under: bool,
    /// How wet the rain keeps the lens, 0 to 1 ([`crate::lens_rain`]), beside [`Self::wet`].
    pub rain: f32,
}

impl LensWetness {
    /// Steps the rain on the lens (after [`Self::update`]): towards what `sky` leaves on a lens looking along `forward`. None
    /// under water; it dries as the dive's drops do.
    pub fn step_rain(&mut self, sky: &LensSky, forward: glam::Vec3, dt: f32, settings: &LensSettings, rain: &LensRainSettings) -> f32 {
        self.rain = if self.under || !settings.enabled || !rain.enabled {
            0.0
        } else {
            lens_rain::step(self.rain, lens_rain::goal(sky, forward, rain), sky.busy, dt, settings.duration_s, rain)
        };
        self.rain
    }

    /// Steps the lens by `dt` seconds given this frame's `underwater` cue (`Some(true)` went under,
    /// `Some(false)` came out, `None` no change) and returns the new wetness.
    ///
    /// Under water the lens is dry (`wet = 0`) and `under_s` counts up; on surfacing `wet =
    /// clamp(under_s / full_after_s, min_wet, 1)` (that frame does not dry); above water `wet` falls
    /// by `dt / duration_s` to 0. With the switch off the lens stays dry, the dive time still kept.
    pub fn update(&mut self, underwater: Option<bool>, dt: f32, settings: &LensSettings) -> f32 {
        match underwater {
            Some(true) => {
                self.under = true;
                self.under_s = 0.0;
                self.wet = 0.0;
            }
            Some(false) => {
                self.under = false;
                let full = settings.full_after_s.max(f32::EPSILON);
                self.wet = (self.under_s / full).clamp(settings.min_wet.clamp(0.0, 1.0), 1.0);
                self.under_s = 0.0;
            }
            None => {}
        }
        if self.under {
            self.under_s += dt.max(0.0);
            self.wet = 0.0;
        } else if underwater.is_none() {
            let rate = 1.0 / settings.duration_s.max(f32::EPSILON);
            self.wet = (self.wet - dt.max(0.0) * rate).max(0.0);
        }
        if !settings.enabled {
            self.wet = 0.0;
        }
        self.wet
    }
}
