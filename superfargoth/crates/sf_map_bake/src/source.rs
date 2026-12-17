//! What the adapter gives the map bake (map.md "Map bake" Inputs). Heights, water, roads, regions and
//! places come through [`MapSource`], so this crate links no terrain, water or route crate.
//!
//! Every method that reads data takes the step's [`RunCx`]: a read that shapes the product is recorded
//! there (a file or record fingerprint), and the trace is the invalidation. Results must be
//! deterministic. A grid request is `w x h` samples at the pixel centres `origin + ((i + 0.5) * step_m,
//! (j + 0.5) * step_m)`, row by row; `+z` (row direction) is south on a north-up map.

use glam::Vec2;
use sf_bake::{BakeError, RunCx};
use sf_map::{MapLayer, MapLayerId, MapPlace, MapRegion, Rect2};
use sf_records::RecordId;

use crate::style::MapStyle;

/// A square sample grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub origin: Vec2,
    pub step_m: f32,
    pub w: u32,
    pub h: u32,
}

impl Grid {
    /// The position of sample `(i, j)`.
    #[allow(clippy::cast_precision_loss, reason = "sample indices are small")]
    pub fn at(&self, i: u32, j: u32) -> Vec2 {
        self.origin + Vec2::new((i as f32 + 0.5) * self.step_m, (j as f32 + 0.5) * self.step_m)
    }
}

/// One road polyline: the adapter's tag for its kind (the style says which kinds draw and how) and its
/// points in layer metres.
#[derive(Clone, Debug, PartialEq)]
pub struct RoadPath {
    pub kind: String,
    pub points: Vec<Vec2>,
}

/// The adapter's data for the map bake.
pub trait MapSource: Send + Sync {
    /// The layer record, and the fingerprint reads that make a change re-bake.
    fn layer(&self, cx: &mut RunCx<'_>, layer: &MapLayerId) -> Result<Option<MapLayer>, BakeError>;
    fn style(&self, cx: &mut RunCx<'_>, style: &RecordId) -> Result<Option<MapStyle>, BakeError>;
    /// The layer's places (anchors and footprints).
    fn places(&self, cx: &mut RunCx<'_>, layer: &MapLayerId) -> Result<Vec<MapPlace>, BakeError>;
    /// The layer's regions, any order (the bake sorts them by id).
    fn regions(&self, cx: &mut RunCx<'_>, layer: &MapLayerId) -> Result<Vec<MapRegion>, BakeError>;
    /// The region at a point (`None`: outside every region).
    fn region_at(&self, cx: &mut RunCx<'_>, layer: &MapLayerId, at: Vec2) -> Result<Option<RecordId>, BakeError>;

    /// Terrain height in metres (the pyramid level whose spacing is at most `grid.step_m`).
    fn heights(&self, cx: &mut RunCx<'_>, layer: &MapLayerId, grid: &Grid) -> Result<Vec<f32>, BakeError>;
    /// Water depth in metres at each sample; 0 or less is dry (bodies and the sea, from the water query).
    fn water_depth(&self, cx: &mut RunCx<'_>, layer: &MapLayerId, grid: &Grid) -> Result<Vec<f32>, BakeError>;
    /// Macro albedo per sample (`None`: the world has none).
    fn macro_albedo(&self, _cx: &mut RunCx<'_>, _layer: &MapLayerId, _grid: &Grid) -> Result<Option<Vec<[u8; 3]>>, BakeError> {
        Ok(None)
    }
    /// The dominant terrain layer index per sample (`None`: the world has none).
    fn terrain_layers(&self, _cx: &mut RunCx<'_>, _layer: &MapLayerId, _grid: &Grid) -> Result<Option<Vec<u8>>, BakeError> {
        Ok(None)
    }
    /// The route graph's polylines over `rect` (`None`: there is no route graph; the map bakes without
    /// roads and says so).
    fn routes(&self, _cx: &mut RunCx<'_>, _layer: &MapLayerId, _rect: &Rect2) -> Result<Option<Vec<RoadPath>>, BakeError> {
        Ok(None)
    }
}
