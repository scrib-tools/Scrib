//! Flat light the physical sky leaves out (`docs/specs/exposure-tonemap.md` "Light that was
//! missing"): the night ambient floor held through twilight ([`TwilightHold`]) and the cloud deck's
//! own diffuse light by day ([`CloudAmbient`]). Lighting, not exposure: both follow the sun's
//! position, the exposure *schedule* and the weather, never an adapted exposure.

use serde::{Deserialize, Serialize};
use sf_tunables::{AnyDef, Def, Group, Net, Scope, Source, Unit, def};

use crate::atmosphere::MediumScales;
use crate::sky::{SkySettings, TRANSMITTANCE_SAMPLES, luminance};
use crate::weather::Weather;

/// Sun elevation where the night starts, degrees: the end of nautical twilight. At and below it the
/// floor is [`SkySettings::ambient`] as it is.
pub const NIGHT_DEG: f32 = -12.0; // tunables: const (definition: nautical twilight's end)

/// `exposure.twilight.strength`: [`TwilightHold::strength`].
pub const TWILIGHT_STRENGTH: Def<f32> = def!(float "exposure.twilight.strength" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Dusk hold: the night ambient floor keeps its on-screen brightness through twilight (0: it fades with its own curve, darker than night at dusk)")
    .source(Source::Owner("2026-11-26: no moment between sunset and night darker than night"))
    .group(Group::Post)
    .scope(Scope::Player)
    .net(Net::Presentation);

/// `exposure.twilight.hold_deg`: [`TwilightHold::hold_deg`].
pub const TWILIGHT_HOLD: Def<f32> = def!(float "exposure.twilight.hold_deg" = 0.0)
    .range(-6.0, 6.0)
    .unit(Unit::Degrees)
    .help("Dusk hold: full up to this sun elevation, degrees")
    .source(Source::Measured("2026-12-08 exposure-tonemap.md light budget: the modelled sky gives nothing up to 0 deg"))
    .group(Group::Post)
    .scope(Scope::Player)
    .net(Net::Presentation);

/// `exposure.twilight.end_deg`: [`TwilightHold::end_deg`].
pub const TWILIGHT_END: Def<f32> = def!(float "exposure.twilight.end_deg" = 4.0)
    .range(0.0, 12.0)
    .unit(Unit::Degrees)
    .help("Dusk hold: gone at this sun elevation, degrees (the sky's own light has taken over)")
    .source(Source::Measured("2026-12-08 exposure-tonemap.md light budget: the first guess, -2..2, left half the night's value at 0 deg"))
    .group(Group::Post)
    .scope(Scope::Player)
    .net(Net::Presentation);

/// `sky.cloud.ambient_nits`: [`CloudAmbient::nits`]. 5000: with 1500 (the first guess) a covered
/// evening sky at 10 degrees of sun was still up to 0.16 stops under the night on the CPU model;
/// 4000 just missed in fog.
pub const CLOUD_AMBIENT: Def<f32> = def!(float "sky.cloud.ambient_nits" = 5000.0)
    .range(0.0, 20_000.0)
    .help("Cloud ambient: flat light of a full cloud deck under an overhead sun, nits (0: off; none at night or without cover)")
    .source(Source::Measured("2026-12-08 exposure-tonemap.md light budget: no weather darker than night by day"))
    .group(Group::Post)
    .scope(Scope::Player)
    .net(Net::Presentation);

/// `sky.cloud.weather_brightness`: [`CloudAmbient::weather_brightness`].
pub const CLOUD_WEATHER_BRIGHTNESS: Def<f32> = def!(float "sky.cloud.weather_brightness" = 1.0)
    .range(0.0, 2.0)
    .help("Cloud ambient: exponent on the weather's own brightness from its data (0: every weather alike, 1: the data's ratios)")
    .source(Source::Reference("1: the weather data's ratios as they are"))
    .group(Group::Post)
    .scope(Scope::Player)
    .net(Net::Presentation);

/// `sky.breaks.enabled`: a weather with [`Weather::sun_breaks`] lets the beam through its deck's gaps (BG-288).
pub const BREAKS: Def<bool> = def!(bool "sky.breaks.enabled" = true)
    .help("Storm light: the sun comes through the gaps of a storm's clouds, the land under them stays dark; off = the sun is dimmed everywhere")
    .source(Source::Owner("2026-12-15"))
    .group(Group::Sky)
    .net(Net::Presentation);

/// This module's tunables; `sf_sky_bevy`'s `SkyPlugin` binds them to its settings.
pub const TUNABLES: &[&dyn AnyDef] = &[&BREAKS, &TWILIGHT_STRENGTH, &TWILIGHT_HOLD, &TWILIGHT_END, &CLOUD_AMBIENT, &CLOUD_WEATHER_BRIGHTNESS];

/// The dusk hold: between night and sunrise or sunset the camera closes with the sun schedule while
/// the night floor fades, so twilight used to be darker on screen than deep night. Held, the floor
/// rises with the schedule and keeps its night value on screen until the sky takes over.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TwilightHold {
    /// 0: [`SkySettings::ambient`] as it is; 1: the full hold; between: a blend.
    pub strength: f32,
    /// Sun elevation up to which the hold is full, degrees.
    pub hold_deg: f32,
    /// Sun elevation from which nothing is left of it, degrees (linear between the two).
    pub end_deg: f32,
}

impl Default for TwilightHold {
    fn default() -> Self {
        Self {
            strength: TWILIGHT_STRENGTH.default_value(),
            hold_deg: TWILIGHT_HOLD.default_value(),
            end_deg: TWILIGHT_END.default_value(),
        }
    }
}

impl TwilightHold {
    /// How much of the held floor is left at `sun_deg`, `[0, 1]`.
    pub fn weight(&self, sun_deg: f32) -> f32 {
        if sun_deg <= self.hold_deg {
            1.0
        } else if sun_deg >= self.end_deg {
            0.0
        } else {
            (self.end_deg - sun_deg) / (self.end_deg - self.hold_deg)
        }
    }
}

/// The cloud deck's own diffuse light. The atmosphere (and its environment map) has no clouds in
/// it: cover only dims the sun that lights it, while a real deck scatters much of that light down.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudAmbient {
    /// Luminance of a full deck under an overhead sun, nits.
    pub nits: f32,
    /// Exponent on [`Weather::cloud_ambient`].
    pub weather_brightness: f32,
}

impl Default for CloudAmbient {
    fn default() -> Self {
        Self { nits: CLOUD_AMBIENT.default_value(), weather_brightness: CLOUD_WEATHER_BRIGHTNESS.default_value() }
    }
}

impl SkySettings {
    /// The exposure schedule at `sun_deg` within [`SkySettings::exposure_range`], EV100.
    pub fn schedule_ev100(&self, sun_deg: f32) -> f32 {
        self.exposure_range.clamp(self.exposure.sample(sun_deg))
    }

    /// The ambient floor at `sun_deg`, nits: [`SkySettings::ambient`], and between night
    /// ([`NIGHT_DEG`]) and day at least the night's floor scaled by how far the schedule has closed
    /// the camera since ([`TwilightHold`]). Night itself is the curve, exactly.
    pub fn ambient_floor(&self, sun_deg: f32) -> f32 {
        let floor = self.ambient.sample(sun_deg);
        let twilight = &self.twilight;
        if sun_deg <= NIGHT_DEG || twilight.strength <= 0.0 {
            return floor;
        }
        let stops = (self.schedule_ev100(sun_deg) - self.schedule_ev100(NIGHT_DEG)).max(0.0);
        let held = self.ambient.sample(NIGHT_DEG) * stops.exp2() * twilight.weight(sun_deg);
        floor + (held - floor).max(0.0) * twilight.strength.min(1.0)
    }

    /// The cloud deck's flat light at sun `elevation` (radians), nits: [`CloudAmbient::nits`] x
    /// cover x the sun on level ground above the weather (clean air, as a share of the light
    /// outside the atmosphere) x the weather's own brightness. The weather's haze and dust don't
    /// count again: its data brightness already says how bright it is below the deck.
    pub fn cloud_ambient(&self, elevation: f32, weather: &Weather) -> f32 {
        let cover = weather.cloud_cover.clamp(0.0, 1.0);
        let cloud = &self.cloud_ambient;
        if cover <= 0.0 || elevation <= 0.0 || cloud.nits <= 0.0 {
            return 0.0;
        }
        let sun = luminance(self.atmosphere.transmittance(self.observer_altitude, elevation, &MediumScales::default(), TRANSMITTANCE_SAMPLES)) * elevation.sin();
        cloud.nits * cover * sun * weather.cloud_ambient.max(0.0).powf(cloud.weather_brightness)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, reason = "exact: copied values and the curves' ends")]

    use super::*;
    use crate::{ExposureRange, KeyCurve};

    /// A game-like night: a 4-nit floor at an EV100 floor of 4.5.
    fn sky() -> SkySettings {
        SkySettings {
            ambient: KeyCurve::new(vec![(NIGHT_DEG, 4.0), (-4.0, 0.0)]),
            exposure_range: ExposureRange { min_ev100: 4.5, ..ExposureRange::default() },
            ..SkySettings::default()
        }
    }

    #[test]
    fn the_hold_keeps_the_floors_on_screen_value() {
        let s = sky();
        let shown = |deg: f32| s.ambient_floor(deg) / s.schedule_ev100(deg).exp2();
        let night = shown(NIGHT_DEG);
        for i in 0..=24_u8 {
            let deg = NIGHT_DEG + f32::from(i) * 0.5;
            assert!((shown(deg) / night - 1.0).abs() < 1e-5, "{deg} deg: {} for {night}", shown(deg));
        }
        assert_eq!(s.ambient_floor(s.twilight.end_deg), 0.0, "gone by day");
        assert_eq!(s.ambient_floor(45.0), 0.0);
        // Half way out, half is left.
        let mid = f32::midpoint(s.twilight.hold_deg, s.twilight.end_deg);
        assert!((shown(mid) / night - 0.5).abs() < 1e-5);
    }

    #[test]
    fn night_and_strength_zero_are_the_floors_own_curve() {
        for s in [sky(), SkySettings::default()] {
            for deg in [-90.0, -18.0, -12.5, NIGHT_DEG] {
                assert_eq!(s.ambient_floor(deg), s.ambient.sample(deg), "{deg} deg");
            }
            let off = SkySettings { twilight: TwilightHold { strength: 0.0, ..TwilightHold::default() }, ..s };
            for i in -40_i8..=40 {
                let deg = f32::from(i) * 0.5;
                assert_eq!(off.ambient_floor(deg), off.ambient.sample(deg), "{deg} deg");
            }
        }
    }

    /// A game's own daytime ambient is never taken away, and an end at or under the hold is a step.
    #[test]
    fn the_hold_only_adds() {
        let mut s = SkySettings { ambient: KeyCurve::new(vec![(NIGHT_DEG, 4.0), (0.0, 900.0)]), ..sky() };
        for i in -30_i8..=90 {
            let deg = f32::from(i);
            assert!(s.ambient_floor(deg) >= s.ambient.sample(deg), "{deg} deg");
        }
        s.twilight = TwilightHold { strength: 1.0, hold_deg: 1.0, end_deg: 0.0 };
        assert_eq!((s.twilight.weight(1.0), s.twilight.weight(1.1)), (1.0, 0.0));
    }

    #[test]
    fn cloud_light_needs_the_sun_and_a_deck() {
        let s = sky();
        let deck = Weather { cloud_cover: 1.0, ..Weather::default() };
        let at = |deg: f32, w: &Weather| s.cloud_ambient(deg.to_radians(), w);
        assert_eq!(at(45.0, &Weather::default()), 0.0, "no cover");
        assert_eq!((at(0.0, &deck), at(-5.0, &deck)), (0.0, 0.0), "no sun");
        assert!(at(60.0, &deck) > at(30.0, &deck) && at(30.0, &deck) > at(5.0, &deck) && at(5.0, &deck) > 0.0);
        assert!(at(90.0, &deck) < s.cloud_ambient.nits, "the air above takes its share");
        let half = Weather { cloud_cover: 0.5, ..deck };
        assert!((at(45.0, &half) / at(45.0, &deck) - 0.5).abs() < 1e-6, "by cover");
        let storm = Weather { cloud_ambient: 0.25, haze: 50.0, dust: 4.0, ..deck };
        assert!((at(45.0, &storm) / at(45.0, &deck) - 0.25).abs() < 1e-6, "by the data's brightness alone");
        let mut root = s.clone();
        root.cloud_ambient.weather_brightness = 0.5;
        assert!((root.cloud_ambient(1.0, &storm) / root.cloud_ambient(1.0, &deck) - 0.5).abs() < 1e-6);
        root.cloud_ambient.nits = 0.0;
        assert_eq!(root.cloud_ambient(1.0, &deck), 0.0, "off");
    }
}
