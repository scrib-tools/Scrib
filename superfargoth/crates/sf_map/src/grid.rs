//! The fog: one [`RevealGrid`] per player and layer (map.md "Reveal and discovery").
//!
//! A cell is revealed when its centre lies inside the shape (a disc: centre distance <= r). Cell `(i, j)`
//! spans `origin + (i, j) * cell_m` to `origin + (i + 1, j + 1) * cell_m`.

use fixedbitset::FixedBitSet;
use glam::Vec2;

use crate::model::{Rect2, point_in_polygon};

/// A revealed-or-not bit per cell. `revision` grows whenever a bit changes (the screen re-uploads the
/// fog mask on a new revision).
#[derive(Clone, Debug)]
pub struct RevealGrid {
    origin: Vec2,
    cell_m: f32,
    w: u32,
    h: u32,
    bits: FixedBitSet,
    revision: u32,
}

/// Equal geometry and bits; the revision is a change counter, not state.
impl PartialEq for RevealGrid {
    fn eq(&self, other: &Self) -> bool {
        (self.origin, self.cell_m, self.w, self.h) == (other.origin, other.cell_m, other.w, other.h) && self.bits == other.bits
    }
}

/// The most cells a side: a cover is drawn as one texture, a texel a cell, and every graphics card holds one this wide.
// tunables: const (a graphics limit)
const MAX_SIDE: u32 = 8192;

impl RevealGrid {
    /// Cell size, width and height of the grid of `bounds` with cells of `cell_m`, at least one cell each way. A land too
    /// wide for one texture gets cells twice the size, as often as it needs.
    pub fn dims(bounds: &Rect2, mut cell_m: f32) -> (f32, u32, u32) {
        let size = bounds.size();
        while cell_m > 0.0 && size.max_element().is_finite() && size.max_element() / cell_m > MAX_SIDE as f32 {
            cell_m *= 2.0;
        }
        // tunables: const (a grid always has a cell)
        let cells = |m: f32| ((m / cell_m).ceil() as u32).max(1);
        (cell_m, cells(size.x), cells(size.y))
    }

    /// An all-fog grid covering `bounds` with cells of `cell_m` (at least one cell each way).
    pub fn new(bounds: &Rect2, cell_m: f32) -> Self {
        let (cell_m, w, h) = Self::dims(bounds, cell_m);
        Self::with_dims(bounds.min, cell_m, w, h)
    }

    /// An all-fog grid of exact dimensions (a load builds the saved one first).
    pub fn with_dims(origin: Vec2, cell_m: f32, w: u32, h: u32) -> Self {
        Self { origin, cell_m, w, h, bits: FixedBitSet::with_capacity(w as usize * h as usize), revision: 0 }
    }

    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    pub fn cell_m(&self) -> f32 {
        self.cell_m
    }

    pub fn width(&self) -> u32 {
        self.w
    }

    pub fn height(&self) -> u32 {
        self.h
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn bits(&self) -> &FixedBitSet {
        &self.bits
    }

    /// Revealed cells.
    pub fn count(&self) -> usize {
        self.bits.count_ones(..)
    }

    pub fn is_set(&self, i: u32, j: u32) -> bool {
        i < self.w && j < self.h && self.bits.contains(self.index(i, j))
    }

    /// Sets a cell directly (loads, resampling, tests); returns true when it changed.
    pub fn set(&mut self, i: u32, j: u32) -> bool {
        if i >= self.w || j >= self.h {
            return false;
        }
        let idx = self.index(i, j);
        let was = self.bits.put(idx);
        if !was {
            self.revision = self.revision.wrapping_add(1);
        }
        !was
    }

    fn index(&self, i: u32, j: u32) -> usize {
        j as usize * self.w as usize + i as usize
    }

    /// Centre of cell `(i, j)`.
    pub fn cell_centre(&self, i: u32, j: u32) -> Vec2 {
        self.origin + (Vec2::new(i as f32, j as f32) + 0.5) * self.cell_m
    }

    /// The cell holding `p`, if inside the grid.
    pub fn cell_of(&self, p: Vec2) -> Option<(u32, u32)> {
        let c = ((p - self.origin) / self.cell_m).floor();
        (c.x >= 0.0 && c.y >= 0.0 && c.x < self.w as f32 && c.y < self.h as f32).then_some((c.x as u32, c.y as u32))
    }

    /// Whether the cell holding `p` is revealed.
    pub fn is_revealed(&self, p: Vec2) -> bool {
        self.cell_of(p).is_some_and(|(i, j)| self.is_set(i, j))
    }

    /// The cell index range whose centres can lie in `[lo, hi]`, clamped to the grid; `None` when empty.
    fn range_of(&self, lo: Vec2, hi: Vec2) -> Option<(u32, u32, u32, u32)> {
        let a = ((lo - self.origin) / self.cell_m - 0.5).ceil().max(Vec2::ZERO);
        let b = ((hi - self.origin) / self.cell_m - 0.5).floor().min(Vec2::new(self.w as f32 - 1.0, self.h as f32 - 1.0));
        (a.x <= b.x && a.y <= b.y).then_some((a.x as u32, a.y as u32, b.x as u32, b.y as u32))
    }

    /// Reveals every cell whose centre is within `r_m` of `at`; returns how many cells are new.
    pub fn stamp_disc(&mut self, at: Vec2, r_m: f32) -> u32 {
        if r_m < 0.0 {
            return 0;
        }
        let Some((i0, j0, i1, j1)) = self.range_of(at - Vec2::splat(r_m), at + Vec2::splat(r_m)) else { return 0 };
        let r2 = r_m * r_m;
        let mut new = 0;
        for j in j0..=j1 {
            for i in i0..=i1 {
                if self.cell_centre(i, j).distance_squared(at) <= r2 && self.set(i, j) {
                    new += 1;
                }
            }
        }
        new
    }

    /// Reveals every cell whose centre is inside the polygon; returns how many cells are new.
    pub fn stamp_polygon(&mut self, poly: &[Vec2]) -> u32 {
        let Some(bb) = Rect2::of_points(poly) else { return 0 };
        let Some((i0, j0, i1, j1)) = self.range_of(bb.min, bb.max) else { return 0 };
        let mut new = 0;
        for j in j0..=j1 {
            for i in i0..=i1 {
                if point_in_polygon(self.cell_centre(i, j), poly) && self.set(i, j) {
                    new += 1;
                }
            }
        }
        new
    }

    /// Reveals every cell for which `keep(centre)` is true; returns how many are new.
    pub fn stamp_where(&mut self, mut keep: impl FnMut(Vec2) -> bool) -> u32 {
        let mut new = 0;
        for j in 0..self.h {
            for i in 0..self.w {
                if keep(self.cell_centre(i, j)) && self.set(i, j) {
                    new += 1;
                }
            }
        }
        new
    }

    /// Reveals everything; returns how many cells are new.
    pub fn reveal_all(&mut self) -> u32 {
        let before = self.count();
        let total = self.w as usize * self.h as usize;
        if before == total {
            return 0;
        }
        self.bits.insert_range(..);
        self.revision = self.revision.wrapping_add(1);
        (total - before) as u32
    }

    /// ORs `other` in (same geometry required; a shared reveal between equal grids). Returns new cells.
    pub fn union_with(&mut self, other: &Self) -> u32 {
        debug_assert!(self.w == other.w && self.h == other.h, "union of different grids");
        let before = self.count();
        self.bits.union_with(&other.bits);
        let new = self.count() - before;
        if new > 0 {
            self.revision = self.revision.wrapping_add(1);
        }
        new as u32
    }

    /// Alternating run lengths over the row-major bits, fog run first (it may be 0).
    pub fn runs(&self) -> Vec<u32> {
        let total = self.w as usize * self.h as usize;
        let mut runs = Vec::new();
        let (mut cur, mut len) = (false, 0u32);
        for idx in 0..total {
            let bit = self.bits.contains(idx);
            if bit == cur {
                len += 1;
            } else {
                runs.push(len);
                cur = bit;
                len = 1;
            }
        }
        runs.push(len);
        runs
    }

    /// Rebuilds the bits from [`Self::runs`]; `false` when the runs do not add up to the grid.
    pub fn set_runs(&mut self, runs: &[u32]) -> bool {
        let total = self.w as usize * self.h as usize;
        if runs.iter().map(|r| *r as usize).sum::<usize>() != total {
            return false;
        }
        self.bits.clear();
        let (mut pos, mut on) = (0usize, false);
        for r in runs {
            if on && *r > 0 {
                self.bits.insert_range(pos..pos + *r as usize);
            }
            pos += *r as usize;
            on = !on;
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Reveals the cells of `src` into this grid conservatively: a cell here is revealed when any
    /// overlapping source cell was (map.md "Co-op and saves"). Returns cells set.
    pub fn resample_from(&mut self, src: &Self) -> u32 {
        let mut new = 0;
        let tol = 1e-4 * self.cell_m.min(src.cell_m);
        for idx in src.bits.ones() {
            let (si, sj) = ((idx % src.w as usize) as f32, (idx / src.w as usize) as f32);
            let lo = src.origin + Vec2::new(si, sj) * src.cell_m;
            let hi = lo + Vec2::splat(src.cell_m);
            // Target cells whose open interval overlaps [lo, hi].
            let a = ((lo - self.origin) / self.cell_m + Vec2::splat(tol / self.cell_m)).floor().max(Vec2::ZERO);
            let b = ((hi - self.origin) / self.cell_m - Vec2::splat(tol / self.cell_m))
                .ceil()
                .min(Vec2::new(self.w as f32, self.h as f32))
                - Vec2::ONE;
            if a.x > b.x || a.y > b.y {
                continue;
            }
            for j in a.y as u32..=b.y as u32 {
                for i in a.x as u32..=b.x as u32 {
                    if self.set(i, j) {
                        new += 1;
                    }
                }
            }
        }
        new
    }
}
