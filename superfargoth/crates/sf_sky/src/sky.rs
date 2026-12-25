//! Sky settings and the per-frame sky state derived from them.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::atmosphere::{AtmosphereModel, visible_disk_fraction};
use crate::celestial::{Celestial, Orbit};
use crate::clock::{Calendar, SkyClock};
use crate::curve::KeyCurve;
use crate::fill::{CloudAmbient, TwilightHold};
use crate::night::{MAX_MOONS, Moon, MoonPath, MoonState, Moonlight, NightGlow, NightSky, StarField, SunDiskLook};
use crate::weather::Weather;

/// Everything that defines a world's sky. Data-driven: adapters fill it from
/// their records; everything has a sensible Earth-like default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkySettings {
    pub calendar: Calendar,
    pub orbit: Orbit,
    pub atmosphere: AtmosphereModel,
    /// Observer altitude above the atmosphere's ground, meters (for the CPU
    /// transmittance; the GPU sky uses the camera's real position).
    pub observer_altitude: f32,
    /// Sun illuminance above the atmosphere, lux (Earth ≈ 130 000).
    pub sun_illuminance: f32,
    /// Sun disk angular diameter, radians (Earth ≈ 0.0093).
    pub sun_angular_size: f32,
    /// Full-moon illuminance above the atmosphere, lux. Earth's is ≈ 0.25;
    /// games usually exaggerate it so nights stay readable.
    pub moon_illuminance: f32,
    /// Moon disk angular diameter, radians.
    pub moon_angular_size: f32,
    /// The moons. Empty: one Earth-like moon from the orbit's lunar month,
    /// [`Self::moon_illuminance`] and [`Self::moon_angular_size`]. At most
    /// [`MAX_MOONS`] are evaluated; one moonlight carries their sum.
    pub moons: Vec<Moon>,
    /// The moonlight's strength, apart from the drawn disks (N3).
    pub moonlight: Moonlight,
    /// The star field.
    pub stars: StarField,
    /// How the sun disk is drawn (size, glare).
    pub sun_disk: SunDiskLook,
    /// Camera EV100 as a function of sun elevation in degrees.
    pub exposure: KeyCurve,
    /// Limits of the camera EV100, whatever drives it (this schedule or
    /// histogram auto exposure): UE's auto-exposure Min/Max EV100. The
    /// floor keeps a night from opening the camera so far that local lights,
    /// calibrated for a brighter exposure, blow out.
    pub exposure_range: ExposureRange,
    /// Extra ambient luminance (nits) as a function of sun elevation in
    /// degrees. Physically based sky light comes from the atmosphere's
    /// environment map; this is a small artistic floor for night readability.
    pub ambient: KeyCurve,
    /// Keeps that floor's on-screen value between night and day ([`Self::ambient_floor`]).
    pub twilight: TwilightHold,
    /// The cloud deck's own flat light by day ([`Self::cloud_ambient`]).
    pub cloud_ambient: CloudAmbient,
    /// Whether a weather's [`Weather::sun_breaks`] count ([`crate::fill::BREAKS`]).
    pub sun_breaks: bool,
    /// The night sky's own glow, tied to [`Self::ambient`] (sky-lighting.md "Night sky glow").
    pub night_glow: NightGlow,
    /// Below this sun elevation (degrees) the moon takes over shadows.
    pub sun_shadow_min_elevation_deg: f32,
    /// The moon casts shadows only above this elevation (degrees).
    pub moon_shadow_min_elevation_deg: f32,
}

impl Default for SkySettings {
    fn default() -> Self {
        Self {
            calendar: Calendar::default(),
            orbit: Orbit::default(),
            atmosphere: AtmosphereModel::earth(),
            observer_altitude: 0.0,
            sun_illuminance: 130_000.0,
            sun_angular_size: 0.009_308_42,
            moon_illuminance: 1.0,
            moon_angular_size: 0.009_04,
            moons: Vec::new(),
            moonlight: Moonlight::default(),
            stars: StarField::default(),
            sun_disk: SunDiskLook::default(),
            exposure: KeyCurve::new(vec![
                (-18.0, 0.5),
                (-12.0, 2.0),
                (-6.0, 5.5),
                (-2.0, 8.5),
                (2.0, 10.5),
                (10.0, 12.5),
                (25.0, 13.5),
                (45.0, 14.0),
            ]),
            exposure_range: ExposureRange::default(),
            ambient: KeyCurve::new(vec![(crate::fill::NIGHT_DEG, 0.03), (-4.0, 0.0)]),
            twilight: TwilightHold::default(),
            cloud_ambient: CloudAmbient::default(),
            sun_breaks: crate::fill::BREAKS.default_value(),
            night_glow: NightGlow::default(),
            sun_shadow_min_elevation_deg: -1.0,
            moon_shadow_min_elevation_deg: 3.0,
        }
    }
}

/// The range a camera's EV100 may take (inclusive). The default is wide
/// (no clamp); games set the floor from their local-light calibration.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExposureRange {
    /// Darkest scenes open the camera no further than this (night floor).
    pub min_ev100: f32,
    /// Brightest scenes close it no further than this.
    pub max_ev100: f32,
}

impl Default for ExposureRange {
    fn default() -> Self {
        Self { min_ev100: -10.0, max_ev100: 20.0 }
    }
}

impl ExposureRange {
    /// `ev100` within the range (`max` below `min` counts as `min`).
    pub fn clamp(&self, ev100: f32) -> f32 {
        ev100.clamp(self.min_ev100, self.max_ev100.max(self.min_ev100))
    }
}

/// One directional light (sun or moon) as the renderer should see it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkyLight {
    /// Unit vector from the scene toward the body (engine frame).
    pub direction: Vec3,
    /// Elevation above the horizon, radians.
    pub elevation: f32,
    /// Illuminance above the atmosphere, lux, after phase and weather. The
    /// value for shaders that apply atmospheric transmittance themselves.
    pub illuminance: f32,
    /// Atmospheric transmittance at the observer, times the visible part of
    /// the disk (RGB in `[0, 1]`). For renderers that don't apply it.
    pub transmittance: Vec3,
    /// This light should cast shadows (at most one of sun and moon does).
    pub casts_shadows: bool,
    /// Linear RGB colour of the light itself, before the atmosphere
    /// (luminance 1; the sun's is white, the moon's from the weather or the
    /// moons). The colour for shaders that apply transmittance themselves;
    /// [`Self::transmittance`] already includes it.
    pub tint: Vec3,
    /// Estimated sky light this light's scattering puts on level ground, lux
    /// ([`SkySettings::sky_fill`]): the fill a sky lit by this light adds (Bevy's atmosphere
    /// environment map). Cloud cover dims it with [`Self::under_deck`]. Zero below the horizon.
    pub sky_fill: f32,
    /// Linear RGB colour of [`Self::sky_fill`], luminance 1: what the medium scatters of the light, blue in clear air and greyer in haze.
    pub sky_tint: Vec3,
    /// Share of [`Self::illuminance`] that lights what the beam does not reach straight: the sky, the haze, the cloud
    /// deck, and the land under it where nothing shades the beam in its place. `1` unless the weather lets the beam
    /// through its gaps ([`Weather::sun_breaks`]).
    pub deck_share: f32,
}

impl Default for SkyLight {
    fn default() -> Self {
        Self {
            direction: Vec3::NEG_Y,
            elevation: 0.0,
            illuminance: 0.0,
            transmittance: Vec3::ZERO,
            casts_shadows: false,
            tint: Vec3::ONE,
            sky_fill: 0.0,
            sky_tint: Vec3::ONE,
            deck_share: 1.0,
        }
    }
}

impl SkyLight {
    /// Illuminance above the atmosphere that the deck leaves the sky and the land, lux ([`Self::deck_share`]).
    pub fn under_deck(&self) -> f32 {
        self.illuminance * self.deck_share
    }

    /// Illuminance reaching the ground in the beam, lux (luminance-weighted).
    pub fn ground_illuminance(&self) -> f32 {
        self.illuminance * luminance(self.transmittance)
    }

    /// Normalized RGB tint of the light reaching the ground (max = 1).
    pub fn ground_tint(&self) -> Vec3 {
        let max = self.transmittance.max_element();
        if max > 0.0 {
            self.transmittance / max
        } else {
            Vec3::ONE
        }
    }

    /// `(tint, illuminance)` such that `tint * illuminance` is the light at
    /// the ground, with `tint`'s largest channel 1.
    pub fn ground_light(&self) -> (Vec3, f32) {
        (
            self.ground_tint(),
            self.illuminance * self.transmittance.max_element(),
        )
    }
}

/// Rec. 709 relative luminance of a linear RGB value.
pub fn luminance(rgb: Vec3) -> f32 {
    rgb.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// The sky at one instant: what the renderer applies each frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SkyState {
    /// Hour of the day.
    pub hour: f32,
    pub celestial: Celestial,
    pub sun: SkyLight,
    pub moon: SkyLight,
    /// Camera EV100.
    pub ev100: f32,
    /// Ambient floor, nits (the night sky's glow follows it).
    pub ambient: f32,
    /// The cloud deck's own flat light, nits, in the floor's colour: zero at night and without cover.
    pub cloud_ambient: f32,
    /// How a weather with breaks meets the light now ([`Weather::deck_terms`]).
    pub deck: crate::DeckTerms,
    /// Tint of the ambient floor from the weather ([`Weather::ambient_tint`]).
    pub ambient_tint: Option<Vec3>,
    /// Hue of the night sky's glow from the weather ([`Weather::night_sky_tint`]).
    pub night_sky_tint: Option<Vec3>,
    /// The drawn moons and the stars' visibility.
    pub night: NightSky,
}

impl SkyState {
    /// The light the sky itself sends onto level ground, linear RGB lux: what its sun and its moon light
    /// ([`SkyLight::sky_fill`]), without the flat ambient.
    pub fn sky_irradiance(&self) -> Vec3 {
        self.sun.sky_tint * self.sun.sky_fill.max(0.0) + self.moon.sky_tint * self.moon.sky_fill.max(0.0)
    }

    /// The whole flat ambient on the scene, nits: the floor and the cloud deck's light.
    pub fn flat_ambient(&self) -> f32 {
        self.ambient + self.cloud_ambient
    }

    /// The part of [`Self::flat_ambient`] that is the cloud deck's light, `[0, 1]`; 0 without any.
    #[must_use]
    pub fn deck_share(&self) -> f32 {
        let whole = self.flat_ambient();
        if whole > 0.0 { (self.cloud_ambient / whole).clamp(0.0, 1.0) } else { 0.0 }
    }
}

/// Quadrature steps for the CPU transmittance (error < 0.5% at the horizon).
pub(crate) const TRANSMITTANCE_SAMPLES: u32 = 48;

/// Share of the light the atmosphere scatters that heads down to the ground
/// ([`SkySettings::sky_fill`]): Rayleigh scattering is symmetric (half down); forward-peaked
/// haze sends more of an overhead sun's light down and less of a low sun's. A model constant
/// (single-scattering geometry), not a quality setting.
pub const SKY_FILL_DOWNWARD: f32 = 0.5;

impl SkySettings {
    /// The sky at `clock` under `weather`.
    pub fn evaluate(&self, clock: &SkyClock, weather: &Weather) -> SkyState {
        let weather = &Weather { sun_breaks: if self.sun_breaks { weather.sun_breaks } else { 0.0 }, ..*weather };
        let celestial: Celestial = self.orbit.evaluate(clock, &self.calendar);
        let horizon = self.atmosphere.horizon_elevation(self.observer_altitude);
        let light = |pos: crate::SkyPosition, illuminance: f32, angular_size: f32| SkyLight {
            direction: pos.direction,
            elevation: pos.elevation,
            illuminance: illuminance * weather.beam_factor(pos.elevation),
            transmittance: self.atmosphere.transmittance(
                self.observer_altitude,
                pos.elevation,
                &weather.medium(),
                TRANSMITTANCE_SAMPLES,
            ) * visible_disk_fraction(pos.elevation, horizon, angular_size),
            casts_shadows: false,
            tint: Vec3::ONE,
            sky_fill: 0.0,
            sky_tint: Vec3::ONE,
            // Exactly 1 without breaks: every other weather's numbers stay bit for bit.
            deck_share: if weather.breaks_at(pos.elevation) > 0.0 {
                weather.sun_light_factor(pos.elevation) / weather.beam_factor(pos.elevation).max(f32::MIN_POSITIVE)
            } else {
                1.0
            },
        };
        let mut sun = light(celestial.sun, self.sun_illuminance, self.sun_angular_size);
        sun.sky_fill = self.sky_fill(sun.under_deck(), sun.elevation, weather);
        sun.sky_tint = self.sky_tint(&sun, weather);
        let night = self.evaluate_night(*clock, weather, celestial.sun.elevation_deg(), horizon);
        let gain = self.moonlight.gain(&self.moon_list());
        let mut moon = moonlight(night.moons(), gain, weather.moonlight_tint);
        moon.sky_fill = self.sky_fill(moon.illuminance, moon.elevation, weather);
        moon.sky_tint = self.sky_tint(&moon, weather);
        let sun_deg = celestial.sun.elevation_deg();
        if sun_deg > self.sun_shadow_min_elevation_deg {
            sun.casts_shadows = true;
        } else if moon.elevation.to_degrees() > self.moon_shadow_min_elevation_deg
            && moon.illuminance > 0.0
        {
            moon.casts_shadows = true;
        }
        SkyState {
            hour: clock.hour(&self.calendar),
            celestial,
            sun,
            moon,
            ev100: self.schedule_ev100(sun_deg),
            ambient: self.ambient_floor(sun_deg),
            cloud_ambient: self.cloud_ambient(celestial.sun.elevation, weather),
            deck: weather.deck_terms(celestial.sun.elevation),
            ambient_tint: weather.ambient_tint,
            night_sky_tint: weather.night_sky_tint,
            night,
        }
    }

    /// Sky light on level ground from a light of `illuminance` lux (above the atmosphere) at
    /// `elevation` radians, lux: the beam's flux through the ground plane
    /// (`illuminance · sin(elevation)`) times the share the medium scatters on the way down
    /// ([`AtmosphereModel::scattered_fraction`], luminance) times [`SKY_FILL_DOWNWARD`].
    /// Single scattering only (no multiple scattering, no ground bounce, no clouds): it errs
    /// low, so a gate comparing a light against it keeps shadows a little longer than needed.
    pub fn sky_fill(&self, illuminance: f32, elevation: f32, weather: &Weather) -> f32 {
        if elevation <= 0.0 || illuminance <= 0.0 {
            return 0.0;
        }
        let share = self.atmosphere.scattered_fraction(self.observer_altitude, elevation, &weather.medium(), TRANSMITTANCE_SAMPLES);
        illuminance * elevation.sin() * luminance(share) * SKY_FILL_DOWNWARD
    }

    /// The colour of the sky light of `light` (luminance 1): its own times what the medium scatters of each channel.
    fn sky_tint(&self, light: &SkyLight, weather: &Weather) -> Vec3 {
        if light.sky_fill <= 0.0 {
            return Vec3::ONE;
        }
        let share = self.atmosphere.scattered_fraction(self.observer_altitude, light.elevation, &weather.medium(), TRANSMITTANCE_SAMPLES) * light.tint;
        let whole = luminance(share);
        if whole > 0.0 { share / whole } else { Vec3::ONE }
    }

    /// The moons to draw: [`Self::moons`], or the Earth-like default.
    pub fn moon_list(&self) -> std::borrow::Cow<'_, [Moon]> {
        if !self.moons.is_empty() {
            return std::borrow::Cow::Borrowed(&self.moons);
        }
        if self.orbit.lunar_month_days <= 0.0 {
            return std::borrow::Cow::Borrowed(&[]);
        }
        std::borrow::Cow::Owned(vec![Moon {
            angular_size: self.moon_angular_size,
            phase_period_days: self.orbit.lunar_month_days,
            phase_at_epoch: self.orbit.moon_phase_at_epoch,
            illuminance: self.moon_illuminance,
            ..Moon::default()
        }])
    }

    fn evaluate_night(&self, clock: SkyClock, weather: &Weather, sun_deg: f32, horizon: f32) -> NightSky {
        let direct = weather.direct_light_factor();
        let mut night = NightSky::default();
        for (slot, moon) in night.moons.iter_mut().zip(self.moon_list().iter()) {
            let drive = if let MoonPath::Driven(driver) = &moon.path { Some(driver.drive(&clock)) } else { None };
            let (phase, frame) = match drive {
                Some(d) => moon.snap_phase(f64::from(d.phase)),
                None => moon.phase(&clock),
            };
            let position = match drive {
                Some(d) => self.orbit.horizontal(d.direction_enu),
                None => moon.position(&self.orbit, &clock, &self.calendar, phase),
            };
            let (alpha, texture_blend) = drive.map_or((1.0, 1.0), |d| (d.alpha.clamp(0.0, 1.0), d.texture_blend.clamp(0.0, 1.0)));
            let (illuminated, brightness) = crate::night::phase_light(phase);
            let full = moon.illuminance * direct;
            #[expect(clippy::cast_possible_truncation, reason = "fraction")]
            let phase = phase as f32;
            *slot = MoonState {
                position,
                phase,
                illuminated,
                brightness,
                frame,
                illuminance: full * brightness,
                full_illuminance: full,
                transmittance: self.atmosphere.transmittance(
                    self.observer_altitude,
                    position.elevation,
                    &weather.medium(),
                    TRANSMITTANCE_SAMPLES,
                ) * visible_disk_fraction(position.elevation, horizon, moon.angular_size),
                angular_size: moon.angular_size,
                tint: Vec3::from(moon.tint),
                occluder: moon.occluder,
                alpha,
                texture_blend,
            };
            night.moon_count += 1;
        }
        night.stars = if self.stars.enabled {
            self.stars.visibility.sample(sun_deg).clamp(0.0, 1.0)
        } else {
            0.0
        };
        night
    }
}

/// One moonlight for all moons: from the brightest moon at the ground, with
/// the illuminance that makes its ground light the sum of all of theirs
/// (one shadow-casting light rather than one per moon, as games do), times
/// `gain` ([`Moonlight::gain`]). Its colour is the weather's moonlight hue,
/// else the brightest moon's tint.
fn moonlight(moons: &[MoonState], gain: f32, weather_tint: Option<Vec3>) -> SkyLight {
    let Some(brightest) = moons
        .iter()
        .max_by(|a, b| a.ground_illuminance().total_cmp(&b.ground_illuminance()))
    else {
        return SkyLight {
            direction: Vec3::NEG_Y,
            elevation: -std::f32::consts::FRAC_PI_2,
            ..SkyLight::default()
        };
    };
    let total: f32 = moons.iter().map(MoonState::ground_illuminance).sum();
    let own = luminance(brightest.transmittance);
    let illuminance = gain * if own > 1e-6 { total / own } else { brightest.illuminance };
    // Normalized to luminance 1: the colour, not the brightness.
    let hue = weather_tint
        .filter(|t| t.is_finite() && t.min_element() >= 0.0 && luminance(*t) > 1e-6)
        .unwrap_or(brightest.tint);
    let tint = hue / luminance(hue).max(1e-6);
    SkyLight {
        direction: brightest.position.direction,
        elevation: brightest.position.elevation,
        illuminance,
        transmittance: brightest.transmittance * tint,
        casts_shadows: false,
        tint,
        sky_fill: 0.0,
        sky_tint: Vec3::ONE,
        deck_share: 1.0,
    }
}

const _: () = assert!(MAX_MOONS >= 1);
