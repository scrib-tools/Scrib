//! The map data model (map.md "Data model"): layers, places, kinds, regions, reveal records.
//!
//! Everything here is content or saved state; nothing names a game. Opaque `RecordId` tags (`kind`,
//! `style`, `icon`) are keyed on by data and adapters, never matched by code. Positions are ground-plane
//! metres `(x, z)` of a layer; +z points down the screen (a north-up map when -z is north).

use glam::Vec2;
use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

/// Record kind of a [`MapLayer`].
pub const LAYER_KIND: &str = "sf.map.layer";
/// Record kind of a [`PlaceKind`].
pub const PLACE_KIND_KIND: &str = "sf.map.place_kind";
/// Record kind of a [`MapPlace`].
pub const PLACE_KIND: &str = "sf.map.place";
/// Record kind of a [`MapRegion`].
pub const REGION_KIND: &str = "sf.map.region";
/// Record kind of a [`RevealRecord`].
pub const REVEAL_KIND: &str = "sf.map.reveal";

/// A localisation key (Fluent); the text is looked up by the UI, never stored here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LocKey(pub String);

/// An axis-aligned rectangle in layer metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect2 {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect2 {
    pub fn new(min: Vec2, max: Vec2) -> Self {
        Self { min, max }
    }

    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    pub fn centre(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    /// The box round a point set (`None` when empty).
    pub fn of_points(points: &[Vec2]) -> Option<Self> {
        let first = *points.first()?;
        Some(points.iter().fold(Self::new(first, first), |r, p| Self::new(r.min.min(*p), r.max.max(*p))))
    }
}

/// A map surface: one per exterior worldspace now, interiors later. Stable across mods.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MapLayerId(pub RecordId);

impl MapLayerId {
    pub fn new(id: &str) -> Self {
        Self(RecordId::new(id))
    }
}

/// Record `sf.map.layer`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapLayer {
    /// Set from the record id when loaded from a database.
    #[serde(default = "no_layer")]
    pub id: MapLayerId,
    pub bounds_m: Rect2,
    /// `None`: `map.reveal.cell_m`.
    #[serde(default)]
    pub reveal_cell_m: Option<f32>,
    /// Finest baked tile resolution, metres per pixel (the bake's default is `map.bake.m_per_px`).
    pub m_per_px: f32,
    /// The map style record (tile and fog look); opaque here.
    #[serde(default = "no_record")]
    pub style: RecordId,
}

fn no_layer() -> MapLayerId {
    MapLayerId(no_record())
}

fn no_record() -> RecordId {
    RecordId::new("")
}

/// What the compass does with a place of a kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompassRule {
    #[default]
    Never,
    Discovered,
    NearHint,
}

/// Record `sf.map.place_kind`: how places of a kind look and behave.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceKind {
    /// Icon path in the VFS.
    #[serde(default)]
    pub icon: String,
    /// CSS class suffix of its label (`map-label.<class>`).
    #[serde(default)]
    pub label_class: String,
    /// Higher wins a declutter contest.
    #[serde(default)]
    pub label_priority: u8,
    /// Zoom range (screen pixels per metre) in which the place is drawn; `None` ends are open.
    #[serde(default)]
    pub zoom_min: Option<f32>,
    #[serde(default)]
    pub zoom_max: Option<f32>,
    #[serde(default)]
    pub compass: CompassRule,
    /// Discovering a place of this kind reveals its footprint in the fog.
    #[serde(default)]
    pub reveals_footprint: bool,
}

/// How a place becomes discovered (map.md "Reveal and discovery").
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum DiscoverRule {
    /// At load.
    #[default]
    Always,
    /// The player comes within the radius (`None`: `map.place.discover_radius_m`).
    Near { radius_m: Option<f32> },
    /// The player is inside the footprint.
    Inside,
    /// Only by a `Discover` command.
    Scripted,
}

/// Record `sf.map.place`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapPlace {
    /// Set from the record id when loaded from a database.
    #[serde(default = "no_record")]
    pub id: RecordId,
    pub layer: MapLayerId,
    pub name: LocKey,
    /// Language-free name for prefix filters (scripts), never the localised label.
    #[serde(default)]
    pub match_name: String,
    pub kind: RecordId,
    pub pos: Vec2,
    #[serde(default)]
    pub footprint: Option<Vec<Vec2>>,
    #[serde(default)]
    pub region: Option<RecordId>,
    #[serde(default)]
    pub discover: DiscoverRule,
}

/// Record `sf.map.region`: a named area; its geometry is the baked `map.regions` raster.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapRegion {
    #[serde(default = "no_record")]
    pub id: RecordId,
    pub layer: MapLayerId,
    pub name: LocKey,
}

/// An area a reveal covers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RevealShape {
    Disc { at: Vec2, r_m: f32 },
    Polygon(Vec<Vec2>),
    /// Every raster cell of a region.
    Region(RecordId),
    /// A place's footprint.
    PlaceFootprint(RecordId),
    /// The whole layer.
    Layer,
}

/// Record `sf.map.reveal`: a bundle of shapes and places an item, guide or interaction unlocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevealRecord {
    #[serde(default = "no_record")]
    pub id: RecordId,
    pub layer: MapLayerId,
    #[serde(default)]
    pub shapes: Vec<RevealShape>,
    #[serde(default)]
    pub places: Vec<RecordId>,
}

/// Registers every map record kind. Call once before loading mods (repeat calls are fine).
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<MapLayer>(LAYER_KIND)?;
    db.register_serde::<PlaceKind>(PLACE_KIND_KIND)?;
    db.register_serde::<MapPlace>(PLACE_KIND)?;
    db.register_serde::<MapRegion>(REGION_KIND)?;
    db.register_serde::<RevealRecord>(REVEAL_KIND)
}

/// True when `p` lies inside the polygon (even-odd rule).
pub fn point_in_polygon(p: Vec2, poly: &[Vec2]) -> bool {
    let mut inside = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}
