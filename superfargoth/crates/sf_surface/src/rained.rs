//! The ground that rain drifting by has made wet (weather/patches.md), over what the climates' own rain makes of it.
//!
//! Patches are soft and hundreds of meters wide, so their rain is stepped on a lattice of nodes, one per
//! [`NODE_CELLS`] cells each way, and blended between them. A dry node enters when a patch rains on it, with what its
//! climates have there, is stepped with all that falls on it, and dries once the patch is gone. What shows is the wetter
//! of the two ([`Rained::over`]), so no border shows a step. It is not saved: the ground forgets rain within
//! [`SurfaceTuning::rain_memory_h`], and the patches of those hours are a pure function of the clock, so a loaded game
//! rains them again.

use glam::{DVec2, IVec2};
use sf_weather::{LivePatch, Site, SurfaceRates};

use crate::{CELL_M, CellGrid, ClimateSurface, RateSource, SurfaceTuning, Worldspace, unit};

/// Cells from node to node: 128 m, under half the soft edge of a small patch.
const NODE_CELLS: i32 = 4; // tunables: const (resolution of a field that is blended)

/// The nodes over a grid of cells; the first lies on the grid's first cell, the last on or past its last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Lattice {
    min: IVec2,
    size: IVec2,
}

impl Lattice {
    fn over(grid: &CellGrid) -> Self {
        let (min, size) = grid.extent();
        Self { min, size: (size - 1 + NODE_CELLS - 1) / NODE_CELLS + 1 }
    }

    #[allow(clippy::cast_sign_loss)]
    fn len(self) -> usize {
        (self.size.x * self.size.y) as usize
    }

    #[allow(clippy::cast_sign_loss)]
    fn index(self, n: IVec2) -> usize {
        (n.x + n.y * self.size.x) as usize
    }

    /// The four nodes around `cell` and how much each counts (`None`: outside).
    fn around(self, cell: IVec2) -> Option<[(usize, f32); 4]> {
        let l = cell - self.min;
        if l.cmplt(IVec2::ZERO).any() || l.cmpgt((self.size - 1) * NODE_CELLS).any() {
            return None;
        }
        let a = l / NODE_CELLS;
        let b = (a + 1).min(self.size - 1);
        let f = (l - a * NODE_CELLS).as_vec2() / IVec2::splat(NODE_CELLS).as_vec2();
        Some([
            (self.index(a), (1.0 - f.x) * (1.0 - f.y)),
            (self.index(IVec2::new(b.x, a.y)), f.x * (1.0 - f.y)),
            (self.index(IVec2::new(a.x, b.y)), (1.0 - f.x) * f.y),
            (self.index(b), f.x * f.y),
        ])
    }

    /// The nodes from `lo` to `hi` (world X, Z), with their cells.
    #[allow(clippy::cast_possible_truncation)]
    fn within(self, lo: DVec2, hi: DVec2) -> impl Iterator<Item = (usize, IVec2)> {
        let node = |p: DVec2| (p / CELL_M - 0.5 - self.min.as_dvec2()) / f64::from(NODE_CELLS);
        let a = node(lo).ceil().as_ivec2().max(IVec2::ZERO);
        let b = node(hi).floor().as_ivec2().min(self.size - 1);
        (a.y..=b.y).flat_map(move |z| (a.x..=b.x).map(move |x| IVec2::new(x, z))).map(move |n| (self.index(n), self.min + n * NODE_CELLS))
    }
}

/// The nodes patches rained on that are still wet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rained {
    /// The world they lie in; `None`: the rain of the last hours has not been stepped (a new or a loaded state).
    world: Option<Worldspace>,
    lattice: Lattice,
    /// Empty while all is dry.
    nodes: Vec<ClimateSurface>,
}

/// What patches bring to a place, and how much of what the climates bring they leave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fall {
    pub left: f32,
    pub brought: SurfaceRates,
}

impl Fall {
    const NONE: Self = Self { left: 1.0, brought: SurfaceRates { wet: 0.0, puddle: 0.0, snow: 0.0, ash: 0.0, drying: 0.0 } };

    pub fn covers(&self) -> bool {
        self.brought.snow > 0.0 || self.brought.ash > 0.0
    }
}

/// What falls from patches in one step.
#[derive(Default)]
pub(crate) struct Falls {
    lattice: Lattice,
    /// Empty without patches over the grid.
    nodes: Vec<Fall>,
    /// Whether snow or ash falls from some.
    pub covers: bool,
}

impl Falls {
    /// What patches bring to `cell` (`None`: nothing).
    pub fn at(&self, cell: IVec2) -> Option<Fall> {
        if self.nodes.is_empty() {
            return None;
        }
        let around = self.lattice.around(cell)?;
        let mut out = Fall { left: 0.0, ..Fall::NONE };
        for (i, w) in around {
            let n = &self.nodes[i];
            out.left += n.left * w;
            for (o, x) in [
                (&mut out.brought.wet, n.brought.wet),
                (&mut out.brought.puddle, n.brought.puddle),
                (&mut out.brought.snow, n.brought.snow),
                (&mut out.brought.ash, n.brought.ash),
                (&mut out.brought.drying, n.brought.drying),
            ] {
                *o += x * w;
            }
        }
        (out.left < 1.0).then_some(out)
    }
}

/// What the patches at `t_h` bring to `grid`.
pub(crate) fn falls(grid: &CellGrid, src: &dyn RateSource, t_h: f64) -> Falls {
    let live = src.patches(t_h);
    let mut out = Falls { lattice: Lattice::over(grid), ..Falls::default() };
    for patch in &live {
        let reach = DVec2::splat(f64::from(patch.reach()));
        for (i, cell) in out.lattice.within(patch.centre - reach, patch.centre + reach) {
            let at = (cell.as_dvec2() + 0.5) * CELL_M;
            // A node under two patches has both from the first.
            if out.nodes.get(i).is_some_and(|n| n.left < 1.0) || patch.weight_at(at) <= 0.0 {
                continue;
            }
            let fall = fall_on(grid, src, &live, cell, at, t_h);
            if fall.left < 1.0 {
                if out.nodes.is_empty() {
                    out.nodes = vec![Fall::NONE; out.lattice.len()];
                }
                out.covers |= fall.covers();
                out.nodes[i] = fall;
            }
        }
    }
    out
}

fn fall_on(grid: &CellGrid, src: &dyn RateSource, live: &[LivePatch], cell: IVec2, at: DVec2, t_h: f64) -> Fall {
    // The last nodes may lie past the grid: they have its last cells' climates.
    let (min, size) = grid.extent();
    let Some(ix) = grid.index(cell.min(min + size - 1)) else { return Fall::NONE };
    let climates: Site = grid.site(ix).iter().map(|e| (e.climate, e.weight)).collect();
    let mut out = Fall::NONE;
    for (c, share) in src.under_patches(&climates, live, at, t_h) {
        if share <= 0.0 || climates.iter().any(|e| e.0 == c) {
            continue;
        }
        let r = src.rates(c, t_h);
        out.left -= share;
        out.brought.wet += r.wet * share;
        out.brought.puddle += r.puddle * share;
        out.brought.snow += r.snow * share;
        out.brought.ash += r.ash * share;
        out.brought.drying += r.drying * share;
    }
    out.left = out.left.max(0.0);
    out
}

impl Rained {
    /// Number of wet nodes.
    pub fn len(&self) -> usize {
        self.nodes.iter().filter(|c| wet(**c)).count()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Whether the nodes are those of `ws`, up to date.
    pub(crate) fn holds(&self, ws: &Worldspace) -> bool {
        self.world.as_ref() == Some(ws)
    }

    /// Starts over, dry, in the world of `grid`.
    pub(crate) fn enter(&mut self, grid: &CellGrid) {
        *self = Self { world: Some(grid.worldspace().clone()), lattice: Lattice::over(grid), nodes: Vec::new() };
    }

    pub(crate) fn dry(&mut self) {
        self.nodes.clear();
    }

    /// What shows in `cell` of `ws` where the climates have `base`.
    #[must_use]
    pub fn over(&self, ws: &Worldspace, cell: IVec2, base: ClimateSurface) -> ClimateSurface {
        if self.is_empty() || !self.holds(ws) {
            return base;
        }
        let Some(around) = self.lattice.around(cell) else { return base };
        let sum = |of: fn(&ClimateSurface) -> f32| around.iter().map(|(i, w)| of(&self.nodes[*i]) * w).sum::<f32>();
        ClimateSurface { wet: base.wet.max(sum(|c| c.wet)), puddle: base.puddle.max(sum(|c| c.puddle)) }
    }

    /// One step under `falls`, with the climates' `rates`; `base` is what the climates of a cell had before it.
    pub(crate) fn step(&mut self, grid: &CellGrid, falls: &Falls, rates: &[SurfaceRates], base: impl Fn(usize) -> ClimateSurface, dt: f32, t: &SurfaceTuning) {
        if self.nodes.is_empty() {
            if falls.nodes.is_empty() {
                return;
            }
            self.nodes = vec![ClimateSurface::default(); self.lattice.len()];
        }
        let (min, size) = grid.extent();
        for i in 0..self.nodes.len() {
            let fall = falls.nodes.get(i).filter(|f| f.left < 1.0);
            let c = &mut self.nodes[i];
            if fall.is_none() && !wet(*c) {
                continue;
            }
            let i = i32::try_from(i).expect("fewer than 2^31 nodes");
            let cell = min + IVec2::new(i % self.lattice.size.x, i / self.lattice.size.x) * NODE_CELLS;
            let ix = grid.index(cell.min(min + size - 1));
            let mut r = SurfaceRates::default();
            for e in ix.map_or(&[][..], |ix| grid.site(ix)) {
                let Some(own) = rates.get(e.climate.0 as usize) else { continue };
                r.drying += own.drying * e.weight;
                // Once the patch has gone, its climates' own rain is theirs to show; what is left here dries.
                if fall.is_some() {
                    r.wet += own.wet * e.weight;
                    r.puddle += own.puddle * e.weight;
                }
            }
            if let Some(f) = fall {
                r = SurfaceRates {
                    wet: r.wet * f.left + f.brought.wet,
                    puddle: r.puddle * f.left + f.brought.puddle,
                    drying: r.drying * f.left + f.brought.drying,
                    ..r
                };
                if let Some(ix) = ix.filter(|_| !wet(*c)) {
                    *c = base(ix);
                }
            }
            c.step(&r, dt, t);
        }
        if !self.nodes.iter().any(|c| wet(*c)) {
            self.nodes.clear();
        }
    }
}

fn wet(c: ClimateSurface) -> bool {
    c.wet > 0.0 || c.puddle > 0.0
}

impl ClimateSurface {
    /// One step under `r`.
    pub(crate) fn step(&mut self, r: &SurfaceRates, dt: f32, t: &SurfaceTuning) {
        let d = t.drying(r);
        self.wet = unit(self.wet + (r.wet - d) * dt);
        self.puddle = unit(if r.puddle > 0.0 && self.wet >= t.puddle_from_wet {
            self.puddle + r.puddle * dt
        } else {
            self.puddle - t.puddle_dry_mult * d * dt
        });
    }
}
