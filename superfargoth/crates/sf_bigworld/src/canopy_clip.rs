//! The cover clipmap (spec `superfargoth/docs/specs/big-world-rendering.md`, tier T2): the forest around the viewer as
//! nested square grids of [`CanopyCell`]s, each level twice as wide and twice as coarse as the one before
//! (Losasso & Hoppe 2004; toroidal, so moving rewrites only the strips that enter).
//!
//! A level never holds anything wrong: a cell is either measured or empty (`None` from [`CoverClipmap::cell`]), and an
//! empty cell shows the next coarser level or no forest. World tiles are asked for nearest first
//! ([`CoverClipmap::next_tile`]), measured anywhere in any order, and handed back ([`CoverClipmap::apply`]); a tile that
//! arrives after the viewer has left is dropped. Whatever the path, the content depends only on the windows.

use std::collections::{HashMap, HashSet};

use crate::canopy::{CanopyCell, CanopyPyramid};
use crate::tile::TileKey;
use crate::tunables;

/// The shape of a cover clipmap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipSettings {
    /// Edge of a world tile in metres (`bigworld.tile_m`: the source's trees depend on it).
    pub tile_m: f32,
    /// Finest cells along a tile's edge, a power of two.
    pub cells_per_tile: u32,
    /// Cells along the edge of every level, a power of two.
    pub size: u32,
    /// Number of levels.
    pub levels: u32,
}

impl Default for ClipSettings {
    fn default() -> Self {
        Self::new(
            tunables::TILE_M.default_value(),
            tunables::CANOPY_TEXEL_M.default_value(),
            tunables::CANOPY_TEXELS.default_value(),
            tunables::CANOPY_RADIUS_M.default_value(),
        )
    }
}

impl ClipSettings {
    /// Most levels a clipmap can have.
    // tunables: const (capacity: the shader's per-level slots are laid out from it)
    pub const MAX_LEVELS: u32 = 8;

    /// Levels enough to reach `radius_m`. `texel_m` is rounded so that a tile holds a power of two of cells, `texels`
    /// up to a power of two that holds at least four tiles.
    #[must_use]
    pub fn new(tile_m: f32, texel_m: f32, texels: u32, radius_m: f32) -> Self {
        // `as` saturates and turns NaN into 0; the clamp keeps 1..=64 cells.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let shift = (tile_m / texel_m).log2().round().clamp(0.0, 6.0) as u32;
        let cells_per_tile = 1 << shift;
        let size = texels.clamp(8, 4096).next_power_of_two().max(4 * cells_per_tile);
        let mut s = Self { tile_m, cells_per_tile, size, levels: 1 };
        while s.levels < Self::MAX_LEVELS && s.reach_m(s.levels - 1) < radius_m {
            s.levels += 1;
        }
        s
    }

    /// Edge of a cell of `level` in metres.
    #[must_use]
    pub fn texel_m(&self, level: u32) -> f32 {
        self.tile_m * pow2(level) / pow2(self.tile_level())
    }

    /// Distance from the viewer, along x or z, inside which `level` always has the four cells around a point: half its
    /// width without the outer cell and without the step its window moves by.
    #[must_use]
    pub fn reach_m(&self, level: u32) -> f32 {
        #[allow(clippy::cast_precision_loss, reason = "at most 4096")]
        let half = (self.size / 2) as f32 - 1.0;
        half * self.texel_m(level) - 0.5 * self.texel_m(level).max(self.tile_m)
    }

    /// The level whose cell is one whole tile (it may lie past the last level).
    fn tile_level(&self) -> u32 {
        self.cells_per_tile.ilog2()
    }
}

/// A rectangle of storage cells of one level that changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipRect {
    pub level: u32,
    /// Lowest storage column and row.
    pub min: [u32; 2],
    /// Width and depth in cells.
    pub size: [u32; 2],
}

/// World columns (`axis` 0) or rows (1) of a level that entered its window, as wide as the window the other way.
struct Strip {
    level: u32,
    axis: usize,
    first: i64,
    count: i64,
}

struct Level {
    /// World cell index of the window's low corner.
    min: [i64; 2],
    cells: Vec<Option<CanopyCell>>,
}

/// The clipmap: see the module docs. World cell `i` of a level is stored in column (row) `i mod size`.
pub struct CoverClipmap {
    settings: ClipSettings,
    levels: Vec<Level>,
    placed: bool,
    /// Whole-tile cells inside the widest window: what the levels coarser than a tile are merged from.
    whole: HashMap<TileKey, CanopyCell>,
    /// Tiles still to measure, the nearest last.
    queue: Vec<TileKey>,
    measuring: HashSet<TileKey>,
    dirty: Vec<ClipRect>,
    peak_lift_m: f32,
}

impl CoverClipmap {
    /// An empty clipmap; [`Self::recenter`] places it.
    #[must_use]
    pub fn new(settings: ClipSettings) -> Self {
        let count = (settings.size as usize).pow(2);
        let level = |_| Level { min: [0; 2], cells: vec![None; count] };
        Self {
            settings,
            levels: (0..settings.levels).map(level).collect(),
            placed: false,
            whole: HashMap::new(),
            queue: Vec::new(),
            measuring: HashSet::new(),
            dirty: Vec::new(),
            peak_lift_m: 0.0,
        }
    }

    #[must_use]
    pub const fn settings(&self) -> &ClipSettings {
        &self.settings
    }

    /// Moves the windows to the viewer at world `(x, z)`: cells that enter are emptied and their tiles queued, nearest
    /// first. True when a window moved. Windows move by whole tiles, or by one cell where a cell is wider than a tile.
    pub fn recenter(&mut self, x: f64, z: f64) -> bool {
        let mut entered: Vec<Strip> = Vec::new();
        let mut moved = !self.placed;
        for level in 0..self.settings.levels {
            let step = self.step(level);
            let step_m = f64::from(self.settings.texel_m(level)) * to_f64(step);
            // `as` saturates; world cells fit an i64 by far.
            #[allow(clippy::cast_possible_truncation)]
            let min = [x, z].map(|v| (v / step_m).round() as i64 * step - self.size() / 2);
            let old = self.levels[level as usize].min;
            if self.placed && old == min {
                continue;
            }
            moved = true;
            self.levels[level as usize].min = min;
            let (all, gone) = (self.size(), [min[0] - old[0], min[1] - old[1]]);
            if !self.placed || gone.iter().any(|g| g.abs() >= all) {
                entered.push(Strip { level, axis: 0, first: min[0], count: all });
                continue;
            }
            for axis in 0..2 {
                let first = if gone[axis] > 0 { old[axis] + all } else { min[axis] };
                if gone[axis] != 0 {
                    entered.push(Strip { level, axis, first, count: gone[axis].abs() });
                }
            }
        }
        self.placed = true;
        for strip in &entered {
            self.empty(strip);
        }
        if moved {
            let widest = self.settings.levels - 1;
            let mut whole = std::mem::take(&mut self.whole);
            whole.retain(|key, _| self.covers(widest, *key));
            self.whole = whole;
            self.requeue(&entered, [x, z]);
        }
        moved
    }

    /// The nearest tile still to measure; it counts as being measured until [`Self::apply`] gets it.
    pub fn next_tile(&mut self) -> Option<TileKey> {
        let key = self.queue.pop()?;
        self.measuring.insert(key);
        Some(key)
    }

    /// Tiles being measured.
    #[must_use]
    pub fn measuring(&self) -> usize {
        self.measuring.len()
    }

    /// Whether every cell is measured.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.placed && self.queue.is_empty() && self.measuring.is_empty()
    }

    /// Writes a measured tile into every window it still lies in.
    ///
    /// # Panics
    /// If the pyramid was not measured with this clipmap's `cells_per_tile`.
    pub fn apply(&mut self, tile: &CanopyPyramid) {
        let top = self.settings.tile_level();
        assert_eq!(tile.levels.len(), top as usize + 1, "a tile measured at another cell size");
        self.measuring.remove(&tile.key);
        for (level, cells) in (0..self.settings.levels).zip(&tile.levels) {
            if !self.covers(level, tile.key) {
                continue;
            }
            let n = self.step(level);
            let low = [i64::from(tile.key.x) * n, i64::from(tile.key.z) * n];
            for (at, cell) in cells.iter().enumerate() {
                let at = i64::try_from(at).expect("a tile has at most 64² cells");
                let i = self.index(low[0] + at % n, low[1] + at / n);
                self.levels[level as usize].cells[i] = Some(*cell);
                self.peak_lift_m = self.peak_lift_m.max(cell.cover * cell.height_m);
            }
            let side = self.step_u32(level);
            self.dirty.push(ClipRect { level, min: low.map(|v| self.wrap(v)), size: [side, side] });
        }
        if !self.covers(self.settings.levels - 1, tile.key) {
            return;
        }
        self.whole.insert(tile.key, tile.levels[top as usize][0]);
        for level in top + 1..self.settings.levels {
            let up = level - top;
            let (x, z) = (i64::from(tile.key.x) >> up, i64::from(tile.key.z) >> up);
            if !self.holds(level, x, z) {
                continue;
            }
            // A cell wider than a tile waits for all of its tiles.
            let Some(cell) = self.merged(up, x, z) else { break };
            let i = self.index(x, z);
            self.levels[level as usize].cells[i] = Some(cell);
            self.dirty.push(ClipRect { level, min: [self.wrap(x), self.wrap(z)], size: [1, 1] });
        }
    }

    /// The cell stored at column `x`, row `z` of `level`; `None` while it is not measured.
    #[must_use]
    pub fn cell(&self, level: u32, x: u32, z: u32) -> Option<CanopyCell> {
        self.levels[level as usize].cells[(z * self.settings.size + x) as usize]
    }

    /// The cell of `level` over world point `(x, z)`; `None` outside its window and while it is not measured.
    #[must_use]
    pub fn at(&self, level: u32, x: f64, z: f64) -> Option<CanopyCell> {
        let m = f64::from(self.settings.texel_m(level));
        #[allow(clippy::cast_possible_truncation)]
        let [x, z] = [x, z].map(|v| (v / m).floor() as i64);
        if !self.placed || !self.holds(level, x, z) {
            return None;
        }
        self.levels[level as usize].cells[self.index(x, z)]
    }

    /// The storage cells changed since the last call, for the upload.
    pub fn take_dirty(&mut self) -> Vec<ClipRect> {
        std::mem::take(&mut self.dirty)
    }

    /// The highest the forest has raised any cell's ground so far (stand height times cover), in metres. It never
    /// falls, so culling bounds built from it hold.
    #[must_use]
    pub const fn peak_lift_m(&self) -> f32 {
        self.peak_lift_m
    }

    fn size(&self) -> i64 {
        i64::from(self.settings.size)
    }

    /// Cells of `level` along a tile's edge, 1 where a cell is a tile or wider: what its window moves by.
    fn step_u32(&self, level: u32) -> u32 {
        (self.settings.cells_per_tile >> level).max(1)
    }

    fn step(&self, level: u32) -> i64 {
        i64::from(self.step_u32(level))
    }

    fn wrap(&self, v: i64) -> u32 {
        u32::try_from(v.rem_euclid(self.size())).expect("below the level's size")
    }

    fn index(&self, x: i64, z: i64) -> usize {
        self.wrap(z) as usize * self.settings.size as usize + self.wrap(x) as usize
    }

    fn holds(&self, level: u32, x: i64, z: i64) -> bool {
        let min = self.levels[level as usize].min;
        [x - min[0], z - min[1]].iter().all(|d| (0..self.size()).contains(d))
    }

    /// Whether tile `key` lies in the window of `level` (always whole: windows move by tiles).
    fn covers(&self, level: u32, key: TileKey) -> bool {
        let up = level.saturating_sub(self.settings.tile_level());
        let n = self.step(level);
        self.holds(level, (i64::from(key.x) * n) >> up, (i64::from(key.z) * n) >> up)
    }

    /// Empties the cells of a strip.
    fn empty(&mut self, &Strip { level, axis, first, count }: &Strip) {
        let n = self.settings.size;
        let mut left = u32::try_from(count).expect("at most the level's size");
        let mut from = self.wrap(first);
        while left > 0 {
            let run = left.min(n - from);
            for a in from..from + run {
                for b in 0..n {
                    let (x, z) = if axis == 0 { (a, b) } else { (b, a) };
                    self.levels[level as usize].cells[(z * n + x) as usize] = None;
                }
            }
            let (min, size) = if axis == 0 { ([from, 0], [run, n]) } else { ([0, from], [n, run]) };
            self.dirty.push(ClipRect { level, min, size });
            left -= run;
            from = 0;
        }
    }

    /// One cell `up` levels above a tile, merged 2 × 2 from its tiles; `None` while one is missing.
    fn merged(&self, up: u32, x: i64, z: i64) -> Option<CanopyCell> {
        if up == 0 {
            let key = TileKey::new(i32::try_from(x).ok()?, i32::try_from(z).ok()?);
            return self.whole.get(&key).copied();
        }
        let part = |dx, dz| self.merged(up - 1, 2 * x + dx, 2 * z + dz);
        Some(CanopyCell::merge(&[part(0, 0)?, part(1, 0)?, part(0, 1)?, part(1, 1)?]))
    }

    /// Whether a window waits for tile `key`: one that holds it with its cell there still empty.
    fn wants(&self, key: TileKey) -> bool {
        let top = self.settings.tile_level();
        (0..self.settings.levels).any(|level| {
            let (n, up) = (self.step(level), level.saturating_sub(top));
            let (x, z) = ((i64::from(key.x) * n) >> up, (i64::from(key.z) * n) >> up);
            self.holds(level, x, z)
                && self.levels[level as usize].cells[self.index(x, z)].is_none()
                // A coarse cell needs only the tiles it does not know yet.
                && (up == 0 || !self.whole.contains_key(&key))
        })
    }

    /// The queue after a move, the farthest first (tiles are taken from the end): what was queued and is still wanted,
    /// and the tiles of the cells that entered. Only these strips are looked at: everywhere else an empty cell's tiles
    /// are queued or being measured already.
    fn requeue(&mut self, entered: &[Strip], eye: [f64; 2]) {
        let top = self.settings.tile_level();
        let mut keys = std::mem::take(&mut self.queue);
        keys.retain(|key| self.wants(*key));
        for strip in entered {
            let level = strip.level;
            let (n, up) = (self.step(level), level.saturating_sub(top));
            let across = self.levels[level as usize].min[1 - strip.axis];
            let blocks = self.size() / n;
            for (deep, along) in (0..strip.count / n).flat_map(|deep| (0..blocks).map(move |along| (deep, along))) {
                let (deep, along) = (strip.first + deep * n, across + along * n);
                let (wx, wz) = if strip.axis == 0 { (deep, along) } else { (along, deep) };
                // A wide cell that entered while all its tiles were known already.
                if let Some(cell) = (up > 0).then(|| self.merged(up, wx, wz)).flatten() {
                    let i = self.index(wx, wz);
                    self.levels[level as usize].cells[i] = Some(cell);
                    self.dirty.push(ClipRect { level, min: [self.wrap(wx), self.wrap(wz)], size: [1, 1] });
                    continue;
                }
                let tiles = 1_i64 << up;
                for (dz, dx) in (0..tiles).flat_map(|dz| (0..tiles).map(move |dx| (dz, dx))) {
                    let (tx, tz) = (wx / n * tiles + dx, wz / n * tiles + dz);
                    let (Ok(tx), Ok(tz)) = (i32::try_from(tx), i32::try_from(tz)) else { continue };
                    let key = TileKey::new(tx, tz);
                    if !self.measuring.contains(&key) && (up == 0 || !self.whole.contains_key(&key)) {
                        keys.push(key);
                    }
                }
            }
        }
        let tile_m = self.settings.tile_m;
        let mut queue: Vec<(f64, TileKey)> = keys.into_iter().map(|k| (k.distance_to(eye[0], eye[1], tile_m), k)).collect();
        queue.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
        // Several levels ask for the same tile.
        queue.dedup_by_key(|q| q.1);
        self.queue = queue.into_iter().map(|(_, k)| k).collect();
    }

    /// Tiles waiting to be measured.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.queue.len()
    }

    /// The queue, and what a look at every cell of every level says it should hold.
    #[cfg(test)]
    pub(crate) fn queue_and_wanted(&self) -> (std::collections::BTreeSet<TileKey>, std::collections::BTreeSet<TileKey>) {
        let mut wanted = std::collections::BTreeSet::new();
        let widest = self.settings.levels - 1;
        let up = widest.saturating_sub(self.settings.tile_level());
        let to_key = |v: i64| i32::try_from((v << up) / self.step(widest)).expect("a tile index");
        let (min, all) = (self.levels[widest as usize].min.map(to_key), to_key(self.size()));
        for (z, x) in (0..all).flat_map(|z| (0..all).map(move |x| (z, x))) {
            let key = TileKey::new(min[0] + x, min[1] + z);
            if self.wants(key) && !self.measuring.contains(&key) {
                wanted.insert(key);
            }
        }
        (self.queue.iter().copied().collect(), wanted)
    }
}

/// `2^e` for the few levels there are.
#[allow(clippy::cast_precision_loss, reason = "exact for a power of two")]
fn pow2(e: u32) -> f32 {
    (1_u64 << e) as f32
}

#[allow(clippy::cast_precision_loss, reason = "at most 64")]
fn to_f64(v: i64) -> f64 {
    v as f64
}
