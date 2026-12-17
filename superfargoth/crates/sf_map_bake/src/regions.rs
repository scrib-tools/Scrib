//! The region raster (`map.regions`): a `u16` region index per reveal cell, and the runtime lookup
//! that gives `sf_map` its [`RegionRaster`] over baked data.

use std::collections::HashMap;

use glam::Vec2;
use serde::{Deserialize, Serialize};
use sf_map::{MapLayerId, RegionRaster};
use sf_records::RecordId;

/// Format version of [`RegionCells`] (a change re-bakes through the step version).
pub const REGIONS_FORMAT: u32 = 1;

/// One layer's region raster: cell `(i, j)` spans `origin + (i, j) * cell_m` to `origin + (i + 1, j + 1) * cell_m`,
/// the same grid as the layer's fog (`RevealGrid`). Index 0 is "no region"; index `k` is `ids[k - 1]`
/// (the regions sorted by id).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionCells {
    pub format: u32,
    pub origin: Vec2,
    pub cell_m: f32,
    pub w: u32,
    pub h: u32,
    pub ids: Vec<String>,
    pub cells: Vec<u16>,
}

impl RegionCells {
    /// Reads the product of `map.regions`.
    pub fn decode(bytes: &[u8]) -> Result<Self, postcard::Error> {
        postcard::from_bytes(bytes)
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        postcard::to_allocvec(self).expect("region cells serialise")
    }

    /// The region index at `at` (0 when none or outside the grid).
    pub fn index_at(&self, at: Vec2) -> u16 {
        let c = ((at - self.origin) / self.cell_m).floor();
        if c.x < 0.0 || c.y < 0.0 || c.x >= self.w as f32 || c.y >= self.h as f32 {
            return 0;
        }
        self.cells[c.y as usize * self.w as usize + c.x as usize]
    }

    /// The raster index of a region id.
    pub fn index_of(&self, region: &RecordId) -> Option<u16> {
        self.ids.iter().position(|id| id == region.as_str()).map(|k| k as u16 + 1)
    }
}

/// The baked rasters of every layer, as `sf_map` reads them: reveals of shape `Region` stamp exactly
/// the cells the raster holds.
#[derive(Clone, Debug, Default)]
pub struct BakedRegions {
    layers: HashMap<MapLayerId, RegionCells>,
}

impl BakedRegions {
    /// Adds or replaces a layer's raster.
    pub fn insert(&mut self, layer: MapLayerId, cells: RegionCells) {
        self.layers.insert(layer, cells);
    }

    pub fn get(&self, layer: &MapLayerId) -> Option<&RegionCells> {
        self.layers.get(layer)
    }
}

impl RegionRaster for BakedRegions {
    fn region_index_at(&self, layer: &MapLayerId, at: Vec2) -> u16 {
        self.layers.get(layer).map_or(0, |r| r.index_at(at))
    }

    fn index_of(&self, layer: &MapLayerId, region: &RecordId) -> Option<u16> {
        self.layers.get(layer)?.index_of(region)
    }
}
