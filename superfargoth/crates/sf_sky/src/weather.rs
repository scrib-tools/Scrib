//! Weather inputs (the M6 hook) and the shared wind.
//!
//! M2 ships the data and the few effects that need no new rendering:
//! cloud cover dims direct sun and moon light, haze scales aerosol density,
//! dust scales the absorbing dust/ash term (weather.md N1/N2).
//! M6 adds presets with blending, clouds, fog and precipitation on top of
//! the same [`Weather`] values. [`Wind`] lives in `sf_wind` (the shared
//! wind field, weather.md "Wind") and is re-exported here.

use glam::Vec3;
use serde::{Deserialize, Serialize};
pub use sf_wind::Wind;

use crate::atmosphere::MediumScales;
use crate::exposure::DAY_DEG;

/// Sun elevation from which [`Weather::deck_light`]'s second value holds, degrees.
pub const DECK_HIGH_DEG: f32 = 45.0; // tunables: const (definition: the elevation the weather data is given at)

/// [`Weather::deck_shadow`] of a weather that says nothing: the cloud renderer's own (`sf_atmos::CloudLook`).
pub const DECK_SHADOW: f32 = 0.9; // tunables: const (the renderer's default, held equal by a test in sf_weather_bevy)

/// What a weather with breaks does to the light at one instant, its terms faded to every other weather's with the sun
/// on the horizon and by night, when nothing comes through the gaps.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeckTerms {
    /// How far the beam is open now, `[0, 1]` ([`Weather::breaks_at`]).
    pub breaks: f32,
    /// [`Weather::deck_shadow`], [`Weather::deck_sun`] and [`Weather::eye_dark`] now.
    pub shadow: f32,
    pub sun: f32,
    pub eye_dark: f32,
}

impl Default for DeckTerms {
    fn default() -> Self {
        Self { breaks: 0.0, shadow: DECK_SHADOW, sun: 1.0, eye_dark: 1.0 }
    }
}

/// The current weather, as continuous values that blend linearly.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weather {
    /// Sky fraction covered by cloud, `[0, 1]`.
    pub cloud_cover: f32,
    /// Fraction of direct sun/moon light that overcast blocks at full cover.
    pub overcast_dimming: f32,
    /// What a thick deck leaves of the sunlight its cover lets through (and of the sky that light
    /// makes): with the sun on the horizon, then from [`DECK_HIGH_DEG`] up. `[1, 1]`: no more
    /// than its cover takes. A storm cloud blocks most with the sun over it and least when the light
    /// comes in under its edge. The sun only: the night is the floor's.
    pub deck_light: [f32; 2],
    /// How far the beam keeps the sun the deck takes from the land, `[0, 1]`, with the sun from [`DAY_DEG`] up: the direct light is then cut only by what
    /// stands in its way (a cloud shadow map), so a gap in the deck lights the ground under it. `0`: the cover and
    /// [`Self::deck_light`] cut it everywhere. What the sky, the haze and the deck itself get stays at
    /// [`Self::sun_light_factor`] either way ([`crate::SkyLight::deck_share`]).
    pub sun_breaks: f32,
    /// With [`Self::sun_breaks`]: how much of the direct sun the deck's shadow takes from the land under its thick parts,
    /// `[0, 1]` (the strength of the cloud shadow map). The default is every other weather's.
    pub deck_shadow: f32,
    /// With [`Self::sun_breaks`]: multiplier on the sunlight that lights the clouds themselves. `1`: what the deck leaves
    /// of the sun ([`crate::SkyLight::deck_share`]), as without breaks.
    pub deck_sun: f32,
    /// With [`Self::sun_breaks`]: share of the eye's usual adaptation to a scene darker than its place expects
    /// ([`crate::exposure::Adaptation`]). `1`: all of it; `0`: the dark stays as dark as the schedule shows it.
    pub eye_dark: f32,
    /// Share of the day's light (the sky's and the deck's) that the weather's fog scatters, the sun from
    /// [`DAY_DEG`] up; all of it with the sun on the horizon and by night. `1`: as bright as light from
    /// every side makes it, which under a thick deck is brighter than the deck itself.
    pub fog_light: f32,
    /// Aerosol density multiplier: 1 is a clear day, higher is hazy or dusty.
    pub haze: f32,
    /// Density of the absorbing dust/ash terms (weather.md N2): 0 is none,
    /// 1 a dusty day, 4-5 an ash storm.
    pub dust: f32,
    /// Per-channel multiplier on the dust terms' absorption: `ONE` is the
    /// model's grey-brown dust; more absorption in green and blue reddens
    /// what is left (a red dust storm).
    pub dust_tint: Vec3,
    /// Multiplier on `SunDiskLook::glare`, `[0, 1]`: 1 a clear sky, 0 no
    /// halo (overcast, rain, fog).
    pub sun_glare: f32,
    /// Linear RGB tint of the ambient floor ([`crate::SkySettings::ambient`]),
    /// its luminance relative to the renderer's default tint: luminance 1
    /// keeps the floor's brightness and changes only its colour. `None`: the
    /// renderer's default tint (no weather feeds one).
    pub ambient_tint: Option<Vec3>,
    /// How bright this weather's cloud deck is below, relative to a reference overcast (1): scales
    /// the deck's own light ([`crate::CloudAmbient`]).
    pub cloud_ambient: f32,
    /// Linear RGB hue of the night sky's glow ([`crate::NightGlow`]); only the hue is used
    /// (the brightness follows the ambient floor). `None`: the floor's colour.
    pub night_sky_tint: Option<Vec3>,
    /// Linear RGB hue of the moonlight (N3); only the hue is used (the
    /// brightness is [`crate::Moonlight`]'s). `None`: the brightest moon's tint.
    pub moonlight_tint: Option<Vec3>,
    pub wind: Wind,
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            cloud_cover: 0.0,
            overcast_dimming: 0.8,
            deck_light: [1.0; 2],
            sun_breaks: 0.0,
            deck_shadow: DECK_SHADOW,
            deck_sun: 1.0,
            eye_dark: 1.0,
            fog_light: 1.0,
            haze: 1.0,
            dust: 0.0,
            dust_tint: Vec3::ONE,
            sun_glare: 1.0,
            ambient_tint: None,
            cloud_ambient: 1.0,
            night_sky_tint: None,
            moonlight_tint: None,
            wind: Wind::default(),
        }
    }
}

impl Weather {
    /// Linear blend toward `to` (t = 0 is `self`). Wind direction blends as
    /// a vector so a 180° change passes through calm, not sideways.
    #[must_use]
    pub fn lerp(&self, to: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            cloud_cover: mix(self.cloud_cover, to.cloud_cover),
            overcast_dimming: mix(self.overcast_dimming, to.overcast_dimming),
            deck_light: [mix(self.deck_light[0], to.deck_light[0]), mix(self.deck_light[1], to.deck_light[1])],
            sun_breaks: mix(self.sun_breaks, to.sun_breaks),
            deck_shadow: mix(self.deck_shadow, to.deck_shadow),
            deck_sun: mix(self.deck_sun, to.deck_sun),
            eye_dark: mix(self.eye_dark, to.eye_dark),
            fog_light: mix(self.fog_light, to.fog_light),
            haze: mix(self.haze, to.haze),
            dust: mix(self.dust, to.dust),
            dust_tint: self.dust_tint.lerp(to.dust_tint, t),
            sun_glare: mix(self.sun_glare, to.sun_glare),
            // A side without a tint has no say: the other side's tint holds.
            ambient_tint: match (self.ambient_tint, to.ambient_tint) {
                (Some(a), Some(b)) => Some(a.lerp(b, t)),
                (a, b) => b.or(a),
            },
            cloud_ambient: mix(self.cloud_ambient, to.cloud_ambient),
            night_sky_tint: match (self.night_sky_tint, to.night_sky_tint) {
                (Some(a), Some(b)) => Some(a.lerp(b, t)),
                (a, b) => b.or(a),
            },
            moonlight_tint: match (self.moonlight_tint, to.moonlight_tint) {
                (Some(a), Some(b)) => Some(a.lerp(b, t)),
                (a, b) => b.or(a),
            },
            wind: self.wind.lerp(&to.wind, t),
        }
    }

    /// What this weather does to the atmosphere's medium.
    pub fn medium(&self) -> MediumScales {
        MediumScales {
            haze: self.haze,
            dust: self.dust,
            dust_tint: self.dust_tint,
        }
    }

    /// Multiplier on the sun at `elevation` radians: [`Self::direct_light_factor`] and the deck's own
    /// ([`Self::deck_light`], by the sine of the elevation).
    pub fn sun_light_factor(&self, elevation: f32) -> f32 {
        let high = (elevation.sin() / DECK_HIGH_DEG.to_radians().sin()).clamp(0.0, 1.0);
        let [low, top] = self.deck_light;
        self.direct_light_factor() * (low + (top - low) * high).clamp(0.0, 1.0)
    }

    /// Multiplier on the sun's beam at `elevation` radians: [`Self::sun_light_factor`], opened toward the whole sun by
    /// [`Self::sun_breaks`].
    pub fn beam_factor(&self, elevation: f32) -> f32 {
        let deck = self.sun_light_factor(elevation);
        deck + (1.0 - deck) * self.breaks_at(elevation)
    }

    /// [`Self::sun_breaks`] with the sun at `elevation` radians: all of it from [`DAY_DEG`] up, none on the horizon.
    pub fn breaks_at(&self, elevation: f32) -> f32 {
        self.sun_breaks.clamp(0.0, 1.0) * (elevation.to_degrees() / DAY_DEG).clamp(0.0, 1.0)
    }

    /// The deck's terms with the sun at `elevation` radians; the default without breaks.
    pub fn deck_terms(&self, elevation: f32) -> DeckTerms {
        let (breaks, plain) = (self.breaks_at(elevation), DeckTerms::default());
        let open = |from: f32, to: f32| from + (to - from) * breaks;
        DeckTerms {
            breaks,
            shadow: open(plain.shadow, self.deck_shadow.clamp(0.0, 1.0)),
            sun: open(plain.sun, self.deck_sun.max(0.0)),
            eye_dark: open(plain.eye_dark, self.eye_dark.clamp(0.0, 1.0)),
        }
    }

    /// Multiplier on the fog's sky fill with the sun at `elevation` radians ([`Self::fog_light`]).
    pub fn fog_light_factor(&self, elevation: f32) -> f32 {
        let day = (elevation.to_degrees() / DAY_DEG).clamp(0.0, 1.0);
        (1.0 + (self.fog_light - 1.0) * day).max(0.0)
    }

    /// Multiplier on direct sun and moon light from cloud cover.
    pub fn direct_light_factor(&self) -> f32 {
        1.0 - self.cloud_cover.clamp(0.0, 1.0) * self.overcast_dimming.clamp(0.0, 1.0)
    }
}
