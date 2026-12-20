//! The entering strips of a moving shore window (`shore-sim.md` "The window" D2-D3): the CPU twin of what fills the
//! cells a copy-shift leaves empty. The GPU path fills the bed and the sand scene map from the terrain (`fill_bed`,
//! C2); the solids and the sand body maps come from the level's objects here, on the CPU, and a level with no terrain
//! (a greybox test level) also gets its bed and scene heights from here.

use glam::Vec2;
use rayon::prelude::*;
use sf_level::Level;

use crate::frame::ShoreFrame;
use crate::sand::{body_maps_rect, sand_cells_for, signed_shore_distance};
use crate::solids::{SolidMap, bed_world, cell_position};
use crate::window::{Shift, entering_rects};

/// Cells per side of the coarse height grid the strip's signed shore distance is measured on.
// tunables: const (sampling grid of the CPU twin's distance, not a trade-off)
const COARSE: u32 = 128;

/// The data a window move fills on the entering strips it leaves empty (`shore-sim.md` D2): per rect, row-major.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StripFill {
    /// Water-grid rects and the bed heights relative to the still sea (`r32float`).
    pub bed: Vec<([u32; 4], Vec<f32>)>,
    /// Water-grid rects and the solids map (`rgba16float`, four `u16` half-floats per cell).
    pub solids: Vec<([u32; 4], Vec<u16>)>,
    /// Sand-grid rects and the scene map (`(height, signed shore distance)`).
    pub scene: Vec<([u32; 4], Vec<[f32; 2]>)>,
    /// Sand-grid rects and the `under` body map (`r16float` bits).
    pub under: Vec<([u32; 4], Vec<u16>)>,
    /// Sand-grid rects and the `fixed` body map (`r16float` bits).
    pub fixed: Vec<([u32; 4], Vec<u16>)>,
    /// The CPU twin of the bed after the move, `cells` x `cells` row-major, for hosts that keep a copy (the audio
    /// `ShoreMap` rebuilds from it); `None` when the host does not need it.
    pub full_bed: Option<Vec<f32>>,
}

/// Builds the entering-strip fill of a move by `shift` water cells, the grid at `frame` (the new grid's frame) on
/// `level`'s land and objects, `cells` water cells and `sand_cells_for(cells)` sand cells per side. The CPU twin of
/// the bed and the sand scene map is computed too; a level drawn through the terrain (`LandDraw::Terrain`) uses
/// [`strip_fill_objects`], since the GPU `fill_bed` fills the scene map on the strips.
#[must_use]
pub fn strip_fill(level: &Level, frame: &ShoreFrame, cells: u32, sea_level: f32, shift: Shift) -> StripFill {
    strip_fill_with(level, frame, cells, sea_level, shift, true)
}

/// The solids, the sand body maps and the CPU twin of the bed of the entering strips, without the sand scene map:
/// what a moving window on a terrain-filled level needs (`shore-sim.md` D3). The GPU `fill_bed` fills the solver's
/// bed and the scene map on the strips from the terrain; the bed values here are the land's, for the host's CPU copy
/// (the rim targets and the audio `ShoreMap` rebuild from it after a move) and for the upload when no terrain covers
/// the grid. The scene list carries the rects with empty values so `fill_bed` knows which strips to fill.
#[must_use]
pub fn strip_fill_objects(level: &Level, frame: &ShoreFrame, cells: u32, sea_level: f32, shift: Shift) -> StripFill {
    strip_fill_with(level, frame, cells, sea_level, shift, false)
}

/// [`strip_fill`] with or without the CPU sand scene map (`cpu_scene`); the CPU bed is always computed.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn strip_fill_with(level: &Level, frame: &ShoreFrame, cells: u32, sea_level: f32, shift: Shift, cpu_scene: bool) -> StripFill {
    let cells = crate::solver_cells(cells);
    let dx = frame.size / cells as f32;
    let sand_cells = sand_cells_for(cells);
    let sdx = frame.size / sand_cells as f32;
    let land = level.land.as_ref();
    let ground = |i: u32, j: u32, n: u32, d: f32| -> f32 {
        let (lx, lz) = cell_position(i, j, d, n);
        let w = frame.to_world(Vec2::new(lx, lz));
        bed_world(land, glam::DVec2::new(f64::from(w.x), f64::from(w.y))) - sea_level
    };

    let water_rects = entering_rects(cells, shift);
    let mut bed = Vec::with_capacity(water_rects.len());
    let mut solids = Vec::with_capacity(water_rects.len());
    for rect in water_rects {
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        let heights = (0..w * h).into_par_iter().map(|k| ground(rect[0] + k % w, rect[1] + k / w, cells, dx)).collect();
        bed.push((rect, heights));
        solids.push((rect, SolidMap::raster_rect(level, frame, cells, dx, sea_level, rect)));
    }

    let sand_shift = shift.scaled(cells, sand_cells);
    let sand_rects = entering_rects(sand_cells, sand_shift);
    let mut scene = Vec::with_capacity(sand_rects.len());
    let mut under = Vec::with_capacity(sand_rects.len());
    let mut fixed = Vec::with_capacity(sand_rects.len());
    if cpu_scene {
        // The scene's signed shore distance: a coarse map of the window's land, sampled bilinearly on the strip.
        let n = COARSE as usize;
        let mut coarse = vec![0.0f32; n * n];
        for j in 0..COARSE {
            for i in 0..COARSE {
                let lx = ((i as f32 + 0.5) / COARSE as f32 - 0.5) * frame.size;
                let lz = ((j as f32 + 0.5) / COARSE as f32 - 0.5) * frame.size;
                let w = frame.to_world(Vec2::new(lx, lz));
                coarse[j as usize * n + i as usize] = bed_world(land, glam::DVec2::new(f64::from(w.x), f64::from(w.y))) - sea_level;
            }
        }
        let coarse_dist = signed_shore_distance(&coarse, COARSE, frame.size);
        let sample_dist = |lx: f32, lz: f32| -> f32 {
            let fx = ((lx / frame.size + 0.5) * COARSE as f32 - 0.5).clamp(0.0, (COARSE - 1) as f32);
            let fz = ((lz / frame.size + 0.5) * COARSE as f32 - 0.5).clamp(0.0, (COARSE - 1) as f32);
            let (i0, j0) = (fx.floor() as usize, fz.floor() as usize);
            let (i1, j1) = ((i0 + 1).min(n - 1), (j0 + 1).min(n - 1));
            let (tx, tz) = (fx - i0 as f32, fz - j0 as f32);
            let at = |i: usize, j: usize| coarse_dist[j * n + i];
            let top = at(i0, j0) * (1.0 - tx) + at(i1, j0) * tx;
            let bottom = at(i0, j1) * (1.0 - tx) + at(i1, j1) * tx;
            top * (1.0 - tz) + bottom * tz
        };
        for rect in &sand_rects {
            let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
            let cells_scene: Vec<[f32; 2]> = (0..w * h)
                .into_par_iter()
                .map(|k| {
                    let (i, j) = (rect[0] + k % w, rect[1] + k / w);
                    let (lx, lz) = cell_position(i, j, sdx, sand_cells);
                    [ground(i, j, sand_cells, sdx), sample_dist(lx, lz)]
                })
                .collect();
            scene.push((*rect, cells_scene));
        }
    } else {
        for rect in &sand_rects {
            scene.push((*rect, Vec::new()));
        }
    }
    for rect in sand_rects {
        let (u, f) = body_maps_rect(level, frame, sand_cells, sdx, sea_level, rect);
        under.push((rect, u));
        fixed.push((rect, f));
    }
    StripFill { bed, solids, scene, under, fixed, full_bed: None }
}

impl StripFill {
    /// The CPU copy of the new grid's bed: the levels' heights on all `cells` x `cells` cells at `frame`, for hosts
    /// that keep the bed on the CPU after a move (the audio map). Only for the CPU twin; a terrain level fills its
    /// bed on the GPU.
    #[must_use]
    pub fn full_bed(level: &Level, frame: &ShoreFrame, cells: u32, sea_level: f32) -> Vec<f32> {
        let cells = crate::solver_cells(cells);
        let dx = frame.size / cells as f32;
        let land = level.land.as_ref();
        let mut out = vec![0.0f32; (cells * cells) as usize];
        for j in 0..cells {
            for i in 0..cells {
                let (lx, lz) = cell_position(i, j, dx, cells);
                let w = frame.to_world(Vec2::new(lx, lz));
                out[(j * cells + i) as usize] = bed_world(land, glam::DVec2::new(f64::from(w.x), f64::from(w.y))) - sea_level;
            }
        }
        out
    }
}
