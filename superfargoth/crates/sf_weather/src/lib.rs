//! Bevy-free weather core (weather.md "Weather: state machine and presets
//! as data"; as built: "Weather core as built").
//!
//! - **Records** ([`WeatherPreset`], [`Climate`], [`PrecipKind`]) are
//!   `sf_records` kinds ([`register_kinds`]): adapters generate them, mods
//!   patch them field by field. [`WeatherBook`] resolves them by index.
//! - **State machine** ([`WeatherState`]): per climate, slots with hashed
//!   start jitter and a hashed weighted preset draw. The weather at any time
//!   is a pure function of `(seed, climate, slot index)` plus explicit
//!   overrides (forced changes, weight edits), which is all a save keeps;
//!   forecasts are queries ([`WeatherState::forecast`]).
//! - **Blending**: per-channel lead/lag windows (clouds lead, precipitation
//!   lags); continuous channels interpolate, discrete ones (precipitation
//!   kinds, sounds, lightning, tags, surface rates) crossfade per preset,
//!   never morph. Climates blend spatially across a border band
//!   ([`border_blend`]).
//! - **Travelling weather** ([`MainWeather`], [`Regime`], [`PatchKind`]): one main weather for the
//!   world and patches that drift over it, off until [`WeatherBook::set_moving`] (weather/patches.md).
//! - **Output**: [`evaluate`] → [`WeatherFrame`] (sky medium + wind target,
//!   clouds, fog, precipitation, surface rates, lightning strikes from a
//!   Poisson schedule, cues, tags, storm wind sources, `visibility_m`).
//! - **World map** ([`WeatherMap`], WE4): every climate evaluated once into
//!   a table, blended over a climate raster ([`ClimateRaster`]) into a
//!   world-anchored texel window; the camera's weather is the same map's
//!   sample.

mod book;
pub mod chart;
mod classes;
mod drawing;
mod frame;
mod ground;
mod hash;
mod layers;
mod map;
mod moving;
mod patch;
pub mod picture;
mod precip_wind;
pub mod bolt;
mod records;
mod regime;
mod state;
mod storm;
pub mod strike;

/// The term types' crates, for adapters that build presets from cloud
/// genera, hour curves and wind sources without depending on them directly.
pub use {sf_atmos, sf_sky, sf_wind};

pub use book::{ClimateIx, PrecipIx, PresetIx, WeatherBook};
pub use frame::{
    BORDER_BAND_M, CueFrame, LIGHTNING_CAP_PER_HOUR, LightningStrike, MAX_VISIBILITY_M, OneShotFrame, PrecipFrame, SPEED_OF_SOUND, StormFrame,
    StrikeGround, WORLD_STRIKE_CELL_M, WORLD_STRIKE_RADIUS_M, WeatherFrame, WeatherInput, border_blend, border_weight, called_strike, evaluate,
    evaluate_into, world_strikes,
};
pub use precip_wind::{CALM_MPS, DIRECTION_TAU_S, DROP_HEIGHT_M, PrecipWindFilter, SPEED_TAU_S, TURN_MIN_MPS, UNCAPPED_DEG, calm_onset, drop_drift, tilt_deg};
pub use map::{ClimateRaster, ClimateRow, MAP_EPSILON, MAP_LAYERS, MAP_SIZE, MAP_WGSL, MapGpuGeometry, MapTexel, MapUpdate, Site, WeatherMap, resolve_rects, row};
pub use ground::GroundTable;
pub use moving::{GroundEffect, LandScale, MAIN_KIND, MainWeather, PATCH_KIND, PatchKind, PatchPart, PatchScale, REGIME_KIND, Regime};
pub use classes::{ClassClimates, ClassGrid};
pub use drawing::{Relief, ClimateDrawing};
pub use patch::{LivePatch, PatchEvent, PatchGround};
pub use regime::MovingRecords;
pub use bolt::{BoltShape, FlashBudget, StrokeShape, Strokes};
pub use strike::{StrikeLand, StrikePoint, StrikeSeek};
pub use records::{
    BoltTerms, CLIMATE_KIND, Climate, CloudTerms, Cue, DeckTerms, FogTerms, ValleyFogTerms, Lightning, OneShotSet, PRECIP_KIND, PRESET_KIND, GENUS_KIND, CloudGenus, FORM_KIND, CloudForm, CloudFormGroup, FormWithin, WeatherForms, PrecipKind, PrecipLook,
    PrecipTerm, SkyTerms, SurfaceChannel, SurfaceRates, TransitionTiming, WeatherPreset, WindTerms, Window,
};
pub use state::{Blend, CHANNELS, CLOUDS, CUES, FOG, ForecastEntry, Override, ParkedPatch, PRECIP, SKY, WIND, WeatherState};

use sf_records::{RecordDb, RecordError};

/// Registers the weather record kinds (serde, so record files and patches
/// can write them by name).
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<WeatherPreset>(PRESET_KIND)?;
    db.register_serde::<Climate>(CLIMATE_KIND)?;
    db.register_serde::<PrecipKind>(PRECIP_KIND)?;
    db.register_serde::<CloudGenus>(GENUS_KIND)?;
    db.register_serde::<MainWeather>(MAIN_KIND)?;
    db.register_serde::<Regime>(REGIME_KIND)?;
    db.register_serde::<PatchKind>(PATCH_KIND)?;
    db.register_serde::<CloudForm>(FORM_KIND)
}

#[cfg(test)]
mod tests;
