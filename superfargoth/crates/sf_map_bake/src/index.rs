//! `map.index` (map.md "Map bake"): the tile grid of a layer under its budget, and the product's
//! subject strings.

use glam::Vec2;
use serde::{Deserialize, Serialize};
use sf_map::{MapLayerId, Rect2, TILE_PX, TileId};
use sf_records::RecordId;
use sf_texture::ktx2_out::bc7_level_len;

/// Format version of [`MapIndex`].
pub const INDEX_FORMAT: u32 = 1;

/// Where a region's name goes: the centroid of its raster cells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionAnchor {
    pub region: String,
    pub at: Vec2,
}

/// The product of `map.index`: everything a tile step and the map screen need to know about the
/// pyramid. Read it with [`MapIndex::decode`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapIndex {
    pub format: u32,
    pub layer: String,
    pub style: String,
    pub bounds_m: Rect2,
    /// Metres per pixel of level 0 after coarsening; a screen that places tiles uses this, not the
    /// layer record's value, when [`Self::coarsened`].
    pub m_per_px: f32,
    /// What the layer asked for (before coarsening).
    pub requested_m_per_px: f32,
    pub coarsened: bool,
    /// Levels `0..levels`; the top one is a single tile.
    pub levels: u8,
    /// Tiles across and down, per level.
    pub tiles_per_level: Vec<(u32, u32)>,
    /// An authored whole-layer image replaces the raster pass.
    pub authored: bool,
    /// The adapter has a route graph (roads bake only then).
    pub roads: bool,
    pub region_anchors: Vec<RegionAnchor>,
}

impl MapIndex {
    pub fn decode(bytes: &[u8]) -> Result<Self, postcard::Error> {
        postcard::from_bytes(bytes)
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        postcard::to_allocvec(self).expect("map index serialises")
    }

    /// Tiles in the whole pyramid.
    pub fn tile_count(&self) -> u32 {
        self.tiles_per_level.iter().map(|(x, y)| x * y).sum()
    }

    /// Every tile, coarse levels last.
    pub fn tiles(&self) -> impl Iterator<Item = TileId> + '_ {
        self.tiles_per_level.iter().enumerate().flat_map(|(level, &(nx, ny))| {
            (0..ny).flat_map(move |y| (0..nx).map(move |x| TileId { level: level as u8, x, y }))
        })
    }

    pub fn has_tile(&self, t: TileId) -> bool {
        self.tiles_per_level.get(usize::from(t.level)).is_some_and(|&(nx, ny)| t.x < nx && t.y < ny)
    }

    /// Edge of a tile of `level`, in metres.
    pub fn tile_m(&self, level: u8) -> f32 {
        TILE_PX as f32 * self.m_per_px * f32::from(1u16 << level)
    }

    /// Layer-metre position of a tile's north-west corner.
    pub fn tile_min(&self, t: TileId) -> Vec2 {
        self.bounds_m.min + Vec2::new(t.x as f32, t.y as f32) * self.tile_m(t.level)
    }
}

/// Bytes of one baked tile (BC7 payload; the KTX2 header adds a few hundred).
pub fn tile_bytes() -> usize {
    bc7_level_len(TILE_PX, TILE_PX)
}

/// The top level for `bounds` at `m_per_px`: the smallest `L` with one tile of level `L` covering the
/// layer (the same rule as `MapView::top_level`).
pub(crate) fn top_level(size: Vec2, m_per_px: f32) -> u8 {
    let ratio = size.x.max(size.y) / (TILE_PX as f32 * m_per_px);
    ratio.log2().ceil().max(0.0) as u8
}

pub(crate) fn tiles_per_level(size: Vec2, m_per_px: f32) -> Vec<(u32, u32)> {
    (0..=top_level(size, m_per_px))
        .map(|level| {
            let tile_m = TILE_PX as f32 * m_per_px * f32::from(1u16 << level);
            ((size.x / tile_m).ceil().max(1.0) as u32, (size.y / tile_m).ceil().max(1.0) as u32)
        })
        .collect()
}

/// MiB of a pyramid of these tile counts.
pub(crate) fn pyramid_mib(tiles: &[(u32, u32)]) -> f32 {
    let n: u64 = tiles.iter().map(|&(x, y)| u64::from(x) * u64::from(y)).sum();
    (n as f64 * tile_bytes() as f64 / (1024.0 * 1024.0)) as f32
}

/// `<layer>|<style>`: the subject of `map.index` and the prefix of the others.
pub fn index_subject(layer: &MapLayerId, style: &RecordId) -> String {
    format!("{}|{}", layer.0.as_str(), style.as_str())
}

/// `<layer>|<style>|<level>|<x>|<y>`: the subject of `map.px` and `map.tile`.
pub fn tile_subject(layer: &MapLayerId, style: &RecordId, t: TileId) -> String {
    format!("{}|{}|{}|{}|{}", layer.0.as_str(), style.as_str(), t.level, t.x, t.y)
}

/// The subject of `map.regions` (the layer).
pub fn regions_subject(layer: &MapLayerId) -> String {
    layer.0.as_str().to_owned()
}

/// A parsed tile subject.
pub(crate) fn parse_tile_subject(subject: &str) -> Option<(MapLayerId, RecordId, TileId)> {
    let mut it = subject.rsplitn(4, '|');
    let y = it.next()?.parse().ok()?;
    let x = it.next()?.parse().ok()?;
    let level = it.next()?.parse().ok()?;
    let (layer, style) = it.next()?.split_once('|')?;
    Some((MapLayerId::new(layer), RecordId::new(style), TileId { level, x, y }))
}

pub(crate) fn parse_index_subject(subject: &str) -> Option<(MapLayerId, RecordId)> {
    let (layer, style) = subject.split_once('|')?;
    Some((MapLayerId::new(layer), RecordId::new(style)))
}

/// VFS path of an authored whole-layer image.
pub fn authored_image_path(layer: &str, style: &str) -> String {
    format!("map/{layer}/{style}.png")
}

/// VFS path of an authored single tile.
pub fn authored_tile_path(layer: &str, style: &str, t: TileId) -> String {
    format!("map/{layer}/{style}/{}/{}_{}.png", t.level, t.x, t.y)
}
