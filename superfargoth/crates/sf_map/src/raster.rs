//! The baked region raster as the core sees it (map.md "Reveal and discovery", `map.regions`): a region
//! index per position. The bake (MAP2) provides the real one; tests use a synthetic one.

use glam::Vec2;
use sf_records::RecordId;

use crate::model::MapLayerId;

/// Region membership by position. Index 0 is "no region".
pub trait RegionRaster {
    /// The region index at `at` on `layer` (0 when none or outside).
    fn region_index_at(&self, layer: &MapLayerId, at: Vec2) -> u16;
    /// The raster index of a region record on `layer`, `None` when the raster does not know it.
    fn index_of(&self, layer: &MapLayerId, region: &RecordId) -> Option<u16>;
}

/// No raster: `Region` shapes reveal nothing (a world baked without regions).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoRaster;

impl RegionRaster for NoRaster {
    fn region_index_at(&self, _: &MapLayerId, _: Vec2) -> u16 {
        0
    }

    fn index_of(&self, _: &MapLayerId, _: &RecordId) -> Option<u16> {
        None
    }
}
