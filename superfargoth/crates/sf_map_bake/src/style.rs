//! `MapStyle`, record `sf.map.style` (map.md "Map bake"): everything about how a layer looks that is
//! not geometry. Colours, strokes, light direction and the colour rule are data; nothing here is a
//! constant of a particular game.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// Record kind of a [`MapStyle`].
pub const STYLE_KIND: &str = "sf.map.style";

/// An sRGB colour.
pub type Rgb = [u8; 3];

/// How terrain is coloured before the shade multiplies it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ColorRule {
    /// Piecewise linear in height: `(height m, colour)` stops, ascending.
    Height(Vec<(f32, Rgb)>),
    /// The source's macro albedo (mid grey where it has none).
    Macro,
    /// The source's dominant terrain layer per pixel through a palette (macro albedo, then grey, where
    /// the source has no layers).
    Layers(Vec<Rgb>),
    /// The region at each pixel through a palette (region index 1 is the first colour, wrapping).
    Regions(Vec<Rgb>),
}

/// A stroke in pixels of the finest level.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub color: [u8; 4],
    pub width_px: f32,
}

/// A fill and an outline for place footprints.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FootprintStyle {
    pub fill: [u8; 4],
    pub outline: Stroke,
}

/// The road stroke of one route kind. The kind is the adapter's tag; the style names the ones it draws,
/// in drawing order (later over earlier).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoadStyle {
    pub kind: String,
    pub stroke: Stroke,
}

/// Water by depth: shallow to deep over `depth_m`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaterStyle {
    pub shallow: Rgb,
    pub deep: Rgb,
    pub depth_m: f32,
}

/// Paper texture: value noise on world position multiplied over the finished tile.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaperStyle {
    /// 0 = none; the darkest grain multiplies by `1 - strength`.
    pub strength: f32,
    /// Grain size in pixels of the finest level.
    pub grain_px: f32,
    pub seed: u32,
}

/// Record `sf.map.style`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapStyle {
    /// Colour outside the layer's bounds and for what no rule colours.
    pub background: Rgb,
    pub color: ColorRule,
    /// Light azimuth in degrees clockwise from north (the cartographic convention).
    pub light_azimuth_deg: f32,
    pub light_altitude_deg: f32,
    /// Vertical exaggeration of the relief; `None`: `map.bake.relief_exaggeration`.
    #[serde(default)]
    pub exaggeration: Option<f32>,
    /// How much of the shade shows: 0 = flat colours, 1 = full Lambert.
    pub shade_strength: f32,
    pub water: WaterStyle,
    /// The line where water meets land.
    pub coast: Stroke,
    /// A wider, fainter band under the coast line.
    #[serde(default)]
    pub shallow_band: Option<Stroke>,
    #[serde(default)]
    pub roads: Vec<RoadStyle>,
    #[serde(default)]
    pub footprint: Option<FootprintStyle>,
    #[serde(default)]
    pub paper: Option<PaperStyle>,
}

impl MapStyle {
    /// Registers the record kind (repeat calls are fine).
    pub fn register_kind(db: &mut RecordDb) -> Result<(), RecordError> {
        db.register_serde::<Self>(STYLE_KIND)
    }
}
