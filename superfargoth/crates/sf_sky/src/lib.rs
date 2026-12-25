//! Sky core (Bevy-free). Spec: `docs/specs/sky-lighting.md`.
//!
//! - [`SkyClock`] and [`Calendar`]: the sky's view of the game clock (`sf_ids::GameClock`) as
//!   days since an epoch.
//! - [`Orbit`]: sun and moon positions from time of day, season, latitude
//!   and axial tilt.
//! - [`AtmosphereModel`]: the scattering medium (fed to the GPU sky) and
//!   CPU sun transmittance (for render paths whose shaders don't apply it).
//! - [`SkySettings::evaluate`]: everything the renderer applies each frame
//!   ([`SkyState`]): light directions and intensities, shadow caster,
//!   exposure, ambient floor.
//! - [`Moon`], [`StarField`], [`SunDiskLook`]: the drawn sky bodies (any
//!   number of moons with their own paths and phases, stars, the sun's
//!   artistic disk and glare), evaluated into [`NightSky`].
//! - [`Weather`] and [`Wind`]: the M6 hook, and the shared wind.
//! - [`RenderPath`] and [`sphere_light_luminance`]: the raster/ray-traced
//!   switch and the emissive-proxy conversion for punctual lights.
//! - [`fill`]: the flat light the physical sky leaves out (the night floor held through twilight,
//!   the cloud deck's own light).
//! - [`cascade_hold`]: the far sun-cascade hold (decision and padded fit).
//! - [`sun_gate`]: sun/moon cascades by the direct light's visible contribution (CW-8).
//! - [`sun_step`]: the sun and moon light directions turn in discrete steps (stable shadow maps, BG-2).
//! - [`lamp_cache`]: the static lamp shadow cache policy (face states, capture queue, store
//!   pool, mover rate tiers; `docs/specs/lamp-shadow-cache.md`).
//! - [`shadow_atlas`]: the 2D shadow atlas buddy allocator, resolution-tier policy, guard-band
//!   math, and tunables.
//!
//! The Bevy glue lives in `sf_sky_bevy`.

mod atmosphere;
pub mod cascade_hold;
mod celestial;
mod clock;
mod curve;
pub mod exposure;
pub mod face_light;
pub mod fill;
pub mod glare;
pub mod lamp_cache;
pub mod lamp_sight;
pub mod local_shadows;
mod night;
pub mod shadow_atlas;
mod sky;
pub mod sun_gate;
pub mod sun_step;
mod weather;

#[cfg(test)]
mod tests;

/// The math types used in this API.
pub use glam;

pub use atmosphere::{AtmosphereModel, Falloff, MediumScales, MediumTerm, Phase, WeatherScale, visible_disk_fraction};
pub use celestial::{Celestial, Orbit, SkyPosition};
pub use clock::{Calendar, SkyClock};
pub use curve::KeyCurve;
pub use exposure::{ExposureMode, ExposurePlace, ExposureSettings};
pub use fill::{CloudAmbient, TwilightHold};
pub use night::{
    MAX_MOONS, MOON_GLOW, MOON_GLOW_SIZE, MOON_GLOW_TUNABLES, Moon, MoonDrive, MoonDriver, MoonGlow, MoonPath, MoonState, Moonlight, NIGHT_GLOW_RATIO, NIGHT_SKY_GLOW_RATIO, NIGHT_SKY_HORIZON_RATIO, NightGlow, NightSky, StarField, SunDiskLook, phase_light,
};
pub use sky::{ExposureRange, SkyLight, SkySettings, SkyState, luminance};
pub use weather::{DECK_SHADOW, DeckTerms, Weather, Wind};

use serde::{Deserialize, Serialize};

/// How the scene is lit. A runtime setting, like a graphics option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RenderPath {
    /// Rasterized lighting: clustered forward, shadow maps, screen-space
    /// effects. Runs everywhere; the performance baseline.
    #[default]
    Raster,
    /// Ray-traced direct and indirect lighting (Bevy Solari). Needs
    /// hardware ray queries; falls back to [`RenderPath::Raster`] without.
    RayTraced,
}

impl RenderPath {
    /// The path that actually runs: the requested one if supported.
    #[must_use]
    pub fn resolve(self, ray_tracing_supported: bool) -> Self {
        match self {
            Self::RayTraced if ray_tracing_supported => Self::RayTraced,
            _ => Self::Raster,
        }
    }
}

/// Temporal upscaling and anti-aliasing, a graphics setting next to
/// [`RenderPath`]. On the ray-traced path the same quality drives the
/// denoiser's upscaling (DLSS Ray Reconstruction).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Upscaling {
    /// Native resolution, the renderer's own anti-aliasing (MSAA): the Low
    /// preset, no temporal resolve.
    #[default]
    Off,
    /// Native resolution, temporal anti-aliasing (Bevy's TAA): the base for
    /// grain-free stochastic effects (soft shadows, dithered fades, fog).
    Taa,
    /// An upscaler at this quality. As a setting: whichever [`Upscaler`] allows and the machine has, else `Taa`.
    /// As what runs: NVIDIA DLSS Super Resolution.
    Dlss(UpscaleQuality),
    /// AMD FSR 3.1, on every GPU with the features. Only what runs, never parsed: [`Upscaler`] asks for it.
    Fsr(UpscaleQuality),
}

/// Which upscaler serves a quality of [`Upscaling`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Upscaler {
    /// DLSS only.
    #[default]
    Dlss,
    /// DLSS where it runs, else FSR.
    Auto,
    /// FSR only, on NVIDIA too.
    Fsr,
}

impl Upscaler {
    /// The setting's values.
    pub const NAMES: &'static [&'static str] = &["dlss", "auto", "fsr"];

    /// `dlss`, `auto` or `fsr`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "dlss" => Some(Self::Dlss),
            "auto" => Some(Self::Auto),
            "fsr" => Some(Self::Fsr),
            _ => None,
        }
    }
}

/// The upscalers a machine can run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Upscalers {
    pub dlss: bool,
    pub fsr: bool,
}

/// Render resolution of a temporal upscaler, as a fraction of the output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpscaleQuality {
    /// The upscaler picks from the output resolution.
    #[default]
    Auto,
    /// Native resolution, temporal anti-aliasing only (DLAA).
    Native,
    /// 67 % per axis.
    Quality,
    /// 58 % per axis.
    Balanced,
    /// 50 % per axis.
    Performance,
    /// 33 % per axis.
    UltraPerformance,
}

impl UpscaleQuality {
    const NAMES: [(&'static str, Self); 7] = [
        ("auto", Self::Auto),
        ("native", Self::Native),
        ("dlaa", Self::Native),
        ("quality", Self::Quality),
        ("balanced", Self::Balanced),
        ("performance", Self::Performance),
        ("ultra-performance", Self::UltraPerformance),
    ];

    /// Setting name (`quality`, `ultra-performance`, ...).
    #[must_use]
    pub fn name(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(_, q)| *q == self)
            .map_or("auto", |(n, _)| n)
    }

    /// Output pixels to a rendered one along each axis, for FSR (AMD's quality modes); DLSS brings its own.
    /// `Auto` picks the mode by the size of the output as DLSS does (`dlss_wgpu`, `types.rs` `as_quality`).
    #[must_use]
    pub fn ratio(self, output: [u32; 2]) -> f32 {
        // tunables: const (external contract: the modes' ratios, and DLSS's bounds in pixels)
        match self {
            Self::Auto => match u64::from(output[0]) * u64::from(output[1]) {
                0..2_030_000 => Self::Native,
                2_030_000..3_680_000 => Self::Quality,
                3_680_000..8_290_000 => Self::Performance,
                _ => Self::UltraPerformance,
            }
            .ratio(output),
            Self::Native => 1.0,
            Self::Quality => 1.5,
            Self::Balanced => 1.7,
            Self::Performance => 2.0,
            Self::UltraPerformance => 3.0,
        }
    }
}

impl Upscaling {
    /// Parses a setting: `off`, `taa`, or a quality name (`auto`, `native`/`dlaa`,
    /// `quality`, `balanced`, `performance`, `ultra-performance`) for an upscaler.
    ///
    /// # Errors
    /// Unknown names; the message lists the known ones.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let raw = raw.trim();
        if raw.eq_ignore_ascii_case("off") || raw.eq_ignore_ascii_case("none") {
            return Ok(Self::Off);
        }
        if raw.eq_ignore_ascii_case("taa") {
            return Ok(Self::Taa);
        }
        UpscaleQuality::NAMES
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(raw) || n.replace('-', "_").eq_ignore_ascii_case(raw))
            .map(|(_, q)| Self::Dlss(*q))
            .ok_or_else(|| {
                let names: Vec<&str> = UpscaleQuality::NAMES.iter().map(|(n, _)| *n).collect();
                format!("unknown upscaling {raw:?}; known: off, taa, {}", names.join(", "))
            })
    }

    /// What actually runs: the upscaler that is asked for and there,
    /// else TAA (the temporal resolve stays; MSAA only when asked for).
    #[must_use]
    pub fn resolve(self, upscaler: Upscaler, there: Upscalers) -> Self {
        let (Self::Dlss(quality) | Self::Fsr(quality)) = self else { return self };
        if there.dlss && upscaler != Upscaler::Fsr {
            Self::Dlss(quality)
        } else if there.fsr && upscaler != Upscaler::Dlss {
            Self::Fsr(quality)
        } else {
            Self::Taa
        }
    }

    /// Whether a temporal resolve (TAA, DLSS or FSR) runs: jittered frames,
    /// motion vectors, no MSAA.
    #[must_use]
    pub fn is_temporal(self) -> bool {
        self != Self::Off
    }

    /// `off`, `taa` or the quality name, after `fsr` where that runs.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Taa => "taa",
            Self::Dlss(q) => q.name(),
            Self::Fsr(q) => match q {
                UpscaleQuality::Auto => "fsr auto",
                UpscaleQuality::Native => "fsr native",
                UpscaleQuality::Quality => "fsr quality",
                UpscaleQuality::Balanced => "fsr balanced",
                UpscaleQuality::Performance => "fsr performance",
                UpscaleQuality::UltraPerformance => "fsr ultra-performance",
            },
        }
    }
}

impl std::fmt::Display for Upscaling {
    /// What runs, for people: `MSAA`, `TAA`, `DLSS quality`, `FSR quality`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Off => f.write_str("MSAA"),
            Self::Taa => f.write_str("TAA"),
            Self::Dlss(q) => write!(f, "DLSS {}", q.name()),
            Self::Fsr(q) => write!(f, "FSR {}", q.name()),
        }
    }
}

/// Luminance (nits) of a uniformly emitting sphere of `radius` meters whose
/// total output is `lumens`: `Φ / (4π² r²)`. Seen from afar it has the
/// intensity `Φ / 4π` candela of a point light with the same flux, so an
/// emissive proxy of this luminance replaces a punctual light one-to-one.
pub fn sphere_light_luminance(lumens: f32, radius: f32) -> f32 {
    let r = radius.max(1e-4);
    lumens / (4.0 * std::f32::consts::PI * std::f32::consts::PI * r * r)
}
