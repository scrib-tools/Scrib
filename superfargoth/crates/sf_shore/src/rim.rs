//! Rims of the shore square toward the water outside it (`water-seams.md` "Design 3", J2).
//!
//! At load the host samples, for every cell of the square's rim band (`e < max(rim, river_rim)`), what water owns
//! that place outside the simulation: the river network's baked rest level and current, else the sea, else nothing.
//! [`RimTargets`] stores one texel per cell: the target level relative to the still sea, the current in the square's
//! local frame, and the kind — 0 dry (the wall of the square), 1 sea (the swell relaxation the solver already runs at
//! its rim), 2 held water (a river or lake: relaxed toward its own level and current over `shore.join.river_rim`).
//!
//! [`RimTargets::sea_share`] gives the sea's share `S` on the simulated grid: 1 at the sea rim, 0 at the held-water
//! rim, blended over `shore.join.reach_widths` x the river's width at the rim, by the distance through cells wet at
//! rest from each kind of rim cell (`water-seams.md` "Design 3"); [`RimTargets::with_river_share`] keeps `1 - S` on a
//! coarse grid for the water level map (the river inside the square shades as river, J5-look).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use glam::Vec2;

use crate::level::ShoreSetup;

/// Kind of a rim cell: dry land (a wall: no forcing).
pub const DRY: u8 = 0;
/// Kind of a rim cell: the sea (the solver's swell relaxation, `sea_at`).
pub const SEA: u8 = 1;
/// Kind of a rim cell: held water (a river or lake: relaxed toward its level and current).
pub const HELD: u8 = 2;

/// Side of the river share grid ([`RimTargets::river_share`]) at most, texels: `S` is a smooth ramp over
/// `shore.join.reach_widths` river widths (metres to tens of metres), so a 128-texel grid (0.56 m on a 72 m square)
/// carries it under bilinear filtering whatever the solver's own grid.
pub const SHARE_TEXELS: u32 = 128; // tunables: const (layout: the share texture's side; S varies over metres)

/// What water owns a place outside the simulated square (`water-seams.md` "Design 1").
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outside {
    /// Dry land: the wall of the square's rim.
    Dry,
    /// The sea: the live swell relaxation (`sea_at` in the solver's kernel).
    Sea,
    /// Held water (a river or lake): its rest level relative to the still sea, m, and its current in world (x, z),
    /// m/s. Stored in the square's local frame via [`ShoreFrame::dir_to_local`].
    Held { level: f32, current: Vec2 },
}

/// The rim targets of a square: one texel per grid cell (`rgba32float` on the GPU: level relative to the still
/// sea, local current x, local current z, kind).
#[derive(Clone, Debug, PartialEq)]
pub struct RimTargets {
    /// Cells per side (the square's grid).
    pub cells: u32,
    /// Cell size, m.
    pub dx: f32,
    /// Sponge width of the sea rim the targets were built for, m.
    pub rim: f32,
    /// Sponge width of the held-water rim the targets were built for, m.
    pub river_rim: f32,
    /// `cells * cells` texels, row-major (j then i): (level relative to the still sea, local u, local v, kind).
    /// Kind 0 outside the rim band and where no water owns the outside.
    pub texels: Vec<[f32; 4]>,
    /// Width of the held water crossing the rim, m: the kind-2 cells of the outermost ring times `dx`.
    pub river_width: f32,
    /// Highest held target level, m relative to the still sea (0 without held water): the water reached from the
    /// held rim at rest lies under it.
    pub river_level: f32,
    /// Side of [`Self::river_share`], texels (0 until [`Self::with_river_share`] fills it).
    pub share_cells: u32,
    /// The held water's share `1 - S` over the square (row-major, `share_cells²`, the same square as the grid):
    /// 1 on the held rim, 0 on the sea (J3). Empty = the sea's everywhere (no held water).
    pub river_share: Vec<f32>,
}

impl RimTargets {
    /// Builds the targets of `setup` for the sea rim `rim` m wide and the held-water rim `river_rim` m wide.
    /// `outside` gives the water owning a world point (x, z): for each cell of the rim band its centre is asked.
    #[must_use]
    pub fn build(setup: &ShoreSetup, rim: f32, river_rim: f32, outside: impl Fn(Vec2) -> Outside) -> Self {
        let cells = setup.cells;
        let n = cells as usize;
        let dx = setup.dx;
        let half = 0.5 * setup.frame.size;
        let band = rim.max(river_rim);
        let mut texels = vec![[0.0f32; 4]; n * n];
        let mut river_width = 0.0f32;
        let mut river_level = f32::NEG_INFINITY;
        for j in 0..cells {
            for i in 0..cells {
                let p = cell_local(i, j, dx, cells);
                // Grid-local +X/+Y is the square's local frame with its centre at the origin (the solver's
                // `grid_local_position`, `shore_common.wesl`).
                let e = half - p.x.abs().max(p.y.abs());
                if e >= band {
                    continue;
                }
                let world = setup.frame.to_world(p);
                let texel = match outside(world) {
                    Outside::Dry => [0.0; 4],
                    Outside::Sea => [0.0, 0.0, 0.0, f32::from(SEA)],
                    Outside::Held { level, current } => {
                        let local = setup.frame.dir_to_local(current);
                        [level, local.x, local.y, f32::from(HELD)]
                    }
                };
                texels[j as usize * n + i as usize] = texel;
                if texel[3] as u8 == HELD {
                    river_level = river_level.max(texel[0]);
                    if i == 0 || j == 0 || i + 1 == cells || j + 1 == cells {
                        river_width += dx;
                    }
                }
            }
        }
        Self {
            cells,
            dx,
            rim,
            river_rim,
            texels,
            river_width,
            river_level: if river_level.is_finite() { river_level } else { 0.0 },
            share_cells: 0,
            river_share: Vec::new(),
        }
    }

    /// The targets of a square with no river network: the sea where the cell's own bed lies under the still sea
    /// (the bed grid is sampled bilinearly, clamped at its edges), dry land elsewhere. This is the rim the solver
    /// ran with before `RimTargets`: kind 1 keeps the same sea-level gate in the kernel, so the result is unchanged.
    #[must_use]
    pub fn from_bed(setup: &ShoreSetup, rim: f32, river_rim: f32) -> Self {
        Self::build(setup, rim, river_rim, |world| {
            let local = setup.frame.to_local(world);
            if bed_at(setup, local) < 0.0 { Outside::Sea } else { Outside::Dry }
        })
    }

    /// [`Self::from_bed`] for a moved window grid (`shore-sim.md` "The window"): the sea where the grid's own bed
    /// cell (`bed`, `cells`² heights relative to the still sea, the grid's current position) lies under the still sea,
    /// dry elsewhere. A move rebuilds the rim from the shifted bed, so the rim follows the grid.
    #[must_use]
    pub fn from_grid_bed(bed: &[f32], cells: u32, size: f32, rim: f32, river_rim: f32) -> Self {
        let n = cells as usize;
        let dx = size / cells as f32;
        let half = 0.5 * size;
        let band = rim.max(river_rim);
        let mut texels = vec![[0.0f32; 4]; n * n];
        if bed.len() == n * n {
            for j in 0..cells {
                for i in 0..cells {
                    let p = cell_local(i, j, dx, cells);
                    if half - p.x.abs().max(p.y.abs()) >= band {
                        continue;
                    }
                    let k = j as usize * n + i as usize;
                    if bed[k] < 0.0 {
                        texels[k] = [0.0, 0.0, 0.0, f32::from(SEA)];
                    }
                }
            }
        }
        Self { cells, dx, rim, river_rim, texels, river_width: 0.0, river_level: 0.0, share_cells: 0, river_share: Vec::new() }
    }

    /// Puts held water (a river or lake crossing the rim, J2 kind 2) into the targets of a grid at `frame` whose bed
    /// is `bed` (`cells`² heights relative to the still sea), as [`Self::build`] does for a pinned square: `held` gives
    /// the held water at a world point (its level relative to the still sea, m, and its current in world (x, z),
    /// m/s), or `None`. A moving window's rim ([`Self::from_grid_bed`]) knows only its bed; this keeps a river's rim
    /// when the window moves. `held` is asked once per block of cells about half of `held_cell_m` (the held water's own
    /// cell, the network's) on a side, at the block's centre: its level and current cannot vary faster, and a fine
    /// grid's band holds hundreds of thousands of cells. Each cell then takes them bilinearly from the four block
    /// centres around it (over those holding water) and is held where that level stands over its own bed: the held
    /// water ends at its waterline, never on a block's edge (the staircase and upright walls at the mouth, owner look
    /// of slice A, 2026-12-20).
    #[must_use]
    pub fn with_held(mut self, frame: &crate::ShoreFrame, bed: &[f32], held_cell_m: f32, held: impl Fn(Vec2) -> Option<(f32, Vec2)>) -> Self {
        let cells = self.cells;
        let n = cells as usize;
        if bed.len() != n * n {
            return self;
        }
        let dx = self.dx;
        let half = 0.5 * dx * cells as f32;
        let band = self.rim.max(self.river_rim);
        // tunables: const (maths: half the held water's own cell samples it at its resolution)
        let block = ((0.5 * held_cell_m / dx).floor() as u32).max(1);
        let blocks = cells.div_ceil(block) as usize;
        // A block centre's local position (the last block may be short: its centre is that of its cells).
        let centre = |b: usize| {
            let (i0, i1) = (b as u32 * block, ((b as u32 + 1) * block).min(cells));
            0.5 * (cell_local(i0, 0, dx, cells).x + cell_local(i1 - 1, 0, dx, cells).x)
        };
        let centres: Vec<f32> = (0..blocks).map(centre).collect();
        // Blocks within one block of the band are asked (a band cell interpolates from its neighbours' centres).
        let reach = band + 2.0 * block as f32 * dx;
        let mut samples: Vec<Option<(f32, Vec2)>> = vec![None; blocks * blocks];
        for bj in 0..blocks {
            for bi in 0..blocks {
                let c = Vec2::new(centres[bi], centres[bj]);
                if half - c.x.abs().max(c.y.abs()) >= reach {
                    continue;
                }
                samples[bj * blocks + bi] = held(frame.to_world(c)).map(|(level, current)| (level, frame.dir_to_local(current)));
            }
        }
        // The fractional block index of a cell along one axis: its two block centres and the weight of the second.
        let between = |i: u32| {
            let f = ((i as f32 + 0.5) / block as f32 - 0.5).clamp(0.0, (blocks - 1) as f32);
            let b0 = (f.floor() as usize).min(blocks - 1);
            let b1 = (b0 + 1).min(blocks - 1);
            let t = if b1 == b0 { 0.0 } else { ((cell_local(i, 0, dx, cells).x - centres[b0]) / (centres[b1] - centres[b0])).clamp(0.0, 1.0) };
            (b0, b1, t)
        };
        let mut river_width = 0.0f32;
        let mut river_level = f32::NEG_INFINITY;
        for j in 0..cells {
            let (bj0, bj1, tj) = between(j);
            for i in 0..cells {
                let p = cell_local(i, j, dx, cells);
                if half - p.x.abs().max(p.y.abs()) >= band {
                    continue;
                }
                let (bi0, bi1, ti) = between(i);
                let (mut w_sum, mut level, mut current) = (0.0f32, 0.0f32, Vec2::ZERO);
                for (b, w) in [(bj0 * blocks + bi0, (1.0 - ti) * (1.0 - tj)), (bj0 * blocks + bi1, ti * (1.0 - tj)), (bj1 * blocks + bi0, (1.0 - ti) * tj), (bj1 * blocks + bi1, ti * tj)] {
                    if let Some((l, c)) = samples[b]
                        && w > 0.0
                    {
                        w_sum += w;
                        level += w * l;
                        current += w * c;
                    }
                }
                if w_sum <= 0.0 {
                    continue;
                }
                let (level, current) = (level / w_sum, current / w_sum);
                let k = j as usize * n + i as usize;
                if level <= bed[k] {
                    continue;
                }
                self.texels[k] = [level, current.x, current.y, f32::from(HELD)];
                river_level = river_level.max(level);
                if i == 0 || j == 0 || i + 1 == cells || j + 1 == cells {
                    river_width += dx;
                }
            }
        }
        if river_level.is_finite() {
            self.river_width = river_width;
            self.river_level = river_level;
        }
        self
    }

    /// The texel at column `i`, row `j` (grid-local: `i` along +X, `j` along +Y of the square's frame).
    #[must_use]
    pub fn texel(&self, i: u32, j: u32) -> [f32; 4] {
        self.texels[j as usize * self.cells as usize + i as usize]
    }

    /// The kind of the cell at `i`, `j`: [`DRY`], [`SEA`] or [`HELD`].
    #[must_use]
    pub fn kind(&self, i: u32, j: u32) -> u8 {
        self.texel(i, j)[3] as u8
    }

    /// The sea's share `S` at every grid cell (row-major, `cells * cells`): 1 at the sea rim and far from held
    /// water, 0 at the held-water rim, blended between by the distance through cells wet at rest.
    ///
    /// `bed` is the square's bed grid relative to the still sea (`ShoreSetup::bed`), `reach_m` the distance over
    /// which `S` rises away from the held rim (`shore.join.reach_widths` x the river's width at the rim). Cells wet at
    /// rest for the sea are those under the still sea (`bed < 0`); for held water those under the held rim's level
    /// ([`Self::river_level`]). Distance is measured through the wet cells from each kind of rim cell. The held
    /// water's pull `1 - smoothstep(d_river / reach)` counts only where the sea's own reach from its rim has not
    /// come: `S = 1 - (1 - smoothstep(d_river / reach)) x smoothstep(d_sea / reach)`.
    #[must_use]
    pub fn sea_share(&self, bed: &[f32], reach_m: f32) -> Vec<f32> {
        let n = self.cells as usize;
        assert_eq!(bed.len(), n * n, "one bed value per grid cell");
        let kinds: Vec<u8> = self.texels.iter().map(|t| t[3] as u8).collect();
        share_on(&kinds, bed, self.cells, self.dx, self.river_width, self.river_level, reach_m)
    }

    /// Fills [`Self::river_share`] (`1 - S`, [`Self::sea_share`]) on a grid of at most [`SHARE_TEXELS`] per side over
    /// the same square, with `reach_widths` x the river's width at the rim as the reach: a grid cell takes the held
    /// kind if any of its solver cells is held, else the sea if any is, and the lowest bed of its cells (wet if any of
    /// them is). Without held water the share stays empty (the sea's everywhere).
    #[must_use]
    pub fn with_river_share(mut self, bed: &[f32], reach_widths: f32) -> Self {
        let cells = self.cells as usize;
        self.share_cells = 0;
        self.river_share.clear();
        if self.river_width <= 0.0 || bed.len() != cells * cells {
            return self;
        }
        let side = SHARE_TEXELS.min(self.cells);
        let m = side as usize;
        let mut kinds = vec![DRY; m * m];
        let mut low = vec![f32::INFINITY; m * m];
        let coarse = |i: usize| i * m / cells;
        for j in 0..cells {
            let cj = coarse(j);
            for i in 0..cells {
                let c = cj * m + coarse(i);
                let k = j * cells + i;
                low[c] = low[c].min(bed[k]);
                let kind = self.texels[k][3] as u8;
                if kind == HELD || (kind == SEA && kinds[c] == DRY) {
                    kinds[c] = kind;
                }
            }
        }
        let dx = self.dx * self.cells as f32 / side as f32;
        let s = share_on(&kinds, &low, side, dx, self.river_width, self.river_level, reach_widths * self.river_width);
        self.river_share = s.into_iter().map(|v| 1.0 - v).collect();
        self.share_cells = side;
        self
    }

    /// The targets as the `rgba32float` texels the solver binds: `cells * cells * 16` bytes, little-endian.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.texels.len() * 16);
        for t in &self.texels {
            for v in t {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out
    }
}

/// `S` on a grid of `cells`² cells `dx` m wide with rim kinds `kinds` and beds `bed` ([`RimTargets::sea_share`]).
fn share_on(kinds: &[u8], bed: &[f32], cells: u32, dx: f32, river_width: f32, river_level: f32, reach_m: f32) -> Vec<f32> {
    let n = cells as usize;
    let d_sea = distances(kinds, bed, cells, dx, SEA, 0.0);
    let d_river = if river_width > 0.0 { distances(kinds, bed, cells, dx, HELD, river_level) } else { vec![f32::INFINITY; n * n] };
    let reach = reach_m.max(0.0);
    let step = |d: f32| -> f32 {
        if !d.is_finite() {
            1.0
        } else if reach <= 0.0 {
            f32::from(d > 0.0)
        } else {
            let t = (d / reach).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }
    };
    kinds
        .iter()
        .enumerate()
        .map(|(k, kind)| match *kind {
            SEA => 1.0,
            HELD => 0.0,
            // The held water's pull, only where the sea's reach from its rim has not come.
            _ => 1.0 - (1.0 - step(d_river[k])) * step(d_sea[k]),
        })
        .collect()
}

/// The grid's distances from the nearest cell of `kind` through cells wet at rest under `level` (relative to the
/// still sea), in metres.
fn distances(kinds: &[u8], bed: &[f32], cells: u32, dx: f32, kind: u8, level: f32) -> Vec<f32> {
    let n = cells as usize;
    let mut dist = vec![f32::INFINITY; n * n];
    let mut heap: BinaryHeap<Near> = BinaryHeap::new();
    for (k, c) in kinds.iter().enumerate() {
        if *c == kind {
            dist[k] = 0.0;
            heap.push(Near(0.0, k));
        }
    }
    let diag = dx * std::f32::consts::SQRT_2;
    let moves: [(i32, i32, f32); 8] = [(-1, 0, dx), (1, 0, dx), (0, -1, dx), (0, 1, dx), (-1, -1, diag), (1, -1, diag), (-1, 1, diag), (1, 1, diag)];
    while let Some(Near(d, k)) = heap.pop() {
        if d > dist[k] {
            continue;
        }
        let i = (k % n) as i32;
        let j = (k / n) as i32;
        for (di, dj, cost) in moves {
            let (ni, nj) = (i + di, j + dj);
            if ni < 0 || nj < 0 || ni >= n as i32 || nj >= n as i32 {
                continue;
            }
            let nk = nj as usize * n + ni as usize;
            if bed[nk] >= level {
                continue;
            }
            let nd = d + cost;
            if nd < dist[nk] {
                dist[nk] = nd;
                heap.push(Near(nd, nk));
            }
        }
    }
    dist
}

/// Grid-local cell centre: `i` along +X, `j` along +Y, centred on the square (Swash's `cell_position`,
/// `src/sim/water.wgsl:47-49`; `grid_local_position` in `shore_common.wesl`).
fn cell_local(i: u32, j: u32, dx: f32, cells: u32) -> Vec2 {
    let n = cells as f32;
    Vec2::new((i as f32 + 0.5 - 0.5 * n) * dx, (j as f32 + 0.5 - 0.5 * n) * dx)
}

/// The bed grid of `setup` sampled bilinearly at a local position, clamped to its edges.
fn bed_at(setup: &ShoreSetup, p: Vec2) -> f32 {
    let n = setup.cells as usize;
    let last = (n - 1) as f32;
    let fx = (p.x / setup.dx + 0.5 * setup.cells as f32 - 0.5).clamp(0.0, last);
    let fz = (p.y / setup.dx + 0.5 * setup.cells as f32 - 0.5).clamp(0.0, last);
    let (i0, j0) = (fx.floor() as usize, fz.floor() as usize);
    let (i1, j1) = ((i0 + 1).min(n - 1), (j0 + 1).min(n - 1));
    let (tx, tz) = (fx - i0 as f32, fz - j0 as f32);
    let b = |i: usize, j: usize| setup.bed[j * n + i];
    let top = b(i0, j0) * (1.0 - tx) + b(i1, j0) * tx;
    let bottom = b(i0, j1) * (1.0 - tx) + b(i1, j1) * tx;
    top * (1.0 - tz) + bottom * tz
}

/// An entry of the distance heap: smallest distance first.
struct Near(f32, usize);

impl PartialEq for Near {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0 && self.1 == other.1
    }
}

impl Eq for Near {}

impl PartialOrd for Near {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Near {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.total_cmp(&self.0).then_with(|| other.1.cmp(&self.1))
    }
}
