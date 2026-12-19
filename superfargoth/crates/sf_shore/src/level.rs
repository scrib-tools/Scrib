//! The simulated square built from a level: `shore-sim.md` "S1b design" decision 8. `ShoreSetup::from_level` measures
//! the frame and depths from the level's land (`frame.rs`), samples the bed into the solver's grid at cell centres and
//! rasterises the level's static objects into the solids map (`solids.rs`). Both crates are Bevy-free; the bed's
//! `cells^2` land queries run through rayon, never on a frame.

use glam::{DVec2, Vec2};
use rayon::prelude::*;
use sf_level::Level;

use crate::frame::{ShoreFrame, ShorePlacement};
use crate::sand;
use crate::sea::SeaShape;
use crate::solids::{SolidMap, bed_world, cell_position};

/// Everything the GPU side needs to start a level's shore square.
#[derive(Clone, Debug, PartialEq)]
pub struct ShoreSetup {
    /// The square's frame and side, from `LevelShore` and the sea's way.
    pub frame: ShoreFrame,
    /// Rim depth and far depth measured from the level's bed.
    pub placement: ShorePlacement,
    /// The rest surface's height, world Y, m (`LevelSea.level`).
    pub sea_level: f32,
    /// The way the sea's wind and swell run, world (x, z) (`LevelSea.toward`).
    pub toward: Vec2,
    /// Cells per side, rounded up to a multiple of 8 (8x8 workgroups; `surf`'s blocks assume it).
    pub cells: u32,
    /// Cell size, m: `frame.size / cells`.
    pub dx: f32,
    /// Bed height relative to the still sea, `cells` x `cells`, row-major (j then i), at cell centres.
    pub bed: Vec<f32>,
    /// The level's static objects, top-down.
    pub solids: SolidMap,
    /// Sand cells per side (`sand::sand_cells_for(self.cells)`).
    pub sand_cells: u32,
    /// The sand's scene map at the sand grid, `rg32float` interleaved: undisturbed height relative to the still sea,
    /// signed distance to the waterline (positive inland). Swash's analytic `scene_height` / `scene_shore`, from the
    /// level's land.
    pub sand_scene: Vec<f32>,
    /// Lowest surface of the level's static objects above each sand cell relative to the undisturbed height
    /// (`r16float` bits, `sand::EMPTY_BODY` where none): Swash's `BodyMaps.wide`, fixed only.
    pub sand_under: Vec<u16>,
    /// Negated top of the level's static objects relative to the undisturbed height (`r16float` bits, `EMPTY_BODY`
    /// where none): Swash's `BodyMaps.fixedWide`.
    pub sand_fixed: Vec<u16>,
}

/// Rounds `cells` up to a multiple of 8 (decision 5).
#[must_use]
pub fn solver_cells(cells: u32) -> u32 {
    cells.max(8).next_multiple_of(8)
}

impl ShoreSetup {
    /// The square and its measured depths for `level` at `cells` cells per side; `None` when the level has no shore or
    /// no sea.
    #[must_use]
    pub fn from_level(level: &Level, cells: u32) -> Option<Self> {
        let shore = level.shore?;
        let sea = level.sea?;
        let frame = ShoreFrame::new(shore.at, shore.size, shore.seaward_of(&sea));
        Some(Self::for_frame(level, frame, sea.level as f32, sea.toward, cells))
    }

    /// The square and its measured depths for `level` on an explicit `frame` (a moving window's grid at engage,
    /// `shore-sim.md` "The window" D3), at `cells` cells per side.
    #[must_use]
    pub fn for_frame(level: &Level, frame: ShoreFrame, sea_level: f32, toward: Vec2, cells: u32) -> Self {
        let land = level.land.as_ref();
        let bed_rel = |p: Vec2| bed_world(land, DVec2::new(f64::from(p.x), f64::from(p.y))) - sea_level;
        let placement = ShorePlacement::measure(&frame, bed_rel);
        let cells = solver_cells(cells);
        let dx = frame.size / cells as f32;
        let n = cells as usize;
        let mut bed = vec![0.0f32; n * n];
        bed.par_chunks_mut(n).enumerate().for_each(|(j, row)| {
            for (i, v) in row.iter_mut().enumerate() {
                let (lx, lz) = cell_position(u32::try_from(i).unwrap_or(0), u32::try_from(j).unwrap_or(0), dx, cells);
                let w = frame.to_world(Vec2::new(lx, lz));
                *v = bed_rel(w);
            }
        });
        let solids = SolidMap::raster(level, &frame, cells, dx, sea_level);
        let sand_cells = sand::sand_cells_for(cells);
        let sdx = frame.size / sand_cells as f32;
        let sn = sand_cells as usize;
        let mut heights = vec![0.0f32; sn * sn];
        heights.par_chunks_mut(sn).enumerate().for_each(|(j, row)| {
            for (i, v) in row.iter_mut().enumerate() {
                let (lx, lz) = cell_position(u32::try_from(i).unwrap_or(0), u32::try_from(j).unwrap_or(0), sdx, sand_cells);
                *v = bed_rel(frame.to_world(Vec2::new(lx, lz)));
            }
        });
        let shore = sand::signed_shore_distance(&heights, sand_cells, frame.size);
        let mut sand_scene = Vec::with_capacity(2 * sn * sn);
        for k in 0..sn * sn {
            sand_scene.push(heights[k]);
            sand_scene.push(shore[k]);
        }
        let (sand_under, sand_fixed) = sand::body_maps(level, &frame, sand_cells, sdx, sea_level, &heights);
        Self { frame, placement, sea_level, toward, cells, dx, bed, solids, sand_cells, sand_scene, sand_under, sand_fixed }
    }

    /// Fills the sand fields from the water bed grid, for synthetic setups built by hand: the bed resampled
    /// bilinearly to the sand grid, its signed distance to the waterline, and empty body maps (no static objects).
    pub fn fill_sand_from_bed(&mut self) {
        self.sand_cells = sand::sand_cells_for(self.cells);
        let (scene, _) = sand::scene_from_bed(&self.bed, self.cells, self.frame.size, self.sand_cells);
        self.sand_scene = scene;
        self.sand_under = sand::empty_body_map(self.sand_cells);
        self.sand_fixed = sand::empty_body_map(self.sand_cells);
    }

    /// The world numbers `sea_at` reads (`DOMAIN_SIZE`, `SHELF_DEPTH`, `FAR_DEPTH`).
    #[must_use]
    pub fn shape(&self) -> SeaShape {
        SeaShape { domain: self.frame.size, shelf: self.placement.shelf, far: self.placement.far }
    }
}
