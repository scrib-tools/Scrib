//! The far forest's cover, measured from the trees themselves (spec
//! `superfargoth/docs/specs/big-world-rendering.md`, tier T2): how much of a patch of ground the crowns cover, how
//! tall they stand and what colour they are on average. It is computed from the same [`InstanceSource`] that places
//! the near trees, so the forest on the horizon stands where the trees stand, with the same clearings.
//!
//! A tile is cut into square cells. A tree counts in the cell its trunk stands in, never in a neighbour, so a tile
//! needs no other tile and the crown area is neither lost nor counted twice. Crowns overlap: with a crown area sum
//! of `tau` cell areas, trees standing independently of each other leave `exp(-tau)` of the ground open (the void
//! probability of a Poisson process of discs, Lambert-Beer for flat leaves), so the cover is `1 - exp(-tau)`.

use crate::bands::SpeciesDims;
use crate::instance::Instance;
use crate::source::InstanceSource;
use crate::tile::TileKey;

/// What the far forest needs to know of a species, at scale 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanopySpecies {
    /// Tree height and crown width.
    pub dims: SpeciesDims,
    /// Average crown colour, linear RGB.
    pub albedo: [f32; 3],
    /// Crown area seen from the side over crown area seen from above (`rho`): a sphere has 1, a tall narrow conifer
    /// 3 and more. A stand of high `rho` closes sooner towards the horizon.
    pub rho: f32,
}

/// The forest over one cell. A cell without trees is all zeros.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanopyCell {
    /// Share of the ground under crowns seen from above, `[0, 1)`.
    pub cover: f32,
    /// Mean height of the tree tops over the ground in metres, weighted by crown area.
    pub height_m: f32,
    /// Mean crown colour, linear RGB, weighted by crown area.
    pub albedo: [f32; 3],
    /// Mean side over top crown area ([`CanopySpecies::rho`]), weighted by crown area.
    pub rho: f32,
}

/// One tile's cells, row by row (`z · cells_per_side + x`).
#[derive(Clone, Debug, PartialEq)]
pub struct CanopyTile {
    pub key: TileKey,
    pub cells_per_side: u32,
    pub cells: Vec<CanopyCell>,
}

/// One tile's cells at every size from its finest down to the whole tile, each row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct CanopyPyramid {
    pub key: TileKey,
    /// `levels[0]` the finest; each next one has half the cells a side; the last has one.
    pub levels: Vec<Vec<CanopyCell>>,
}

/// Crown-area sums of one cell while the instances are counted.
#[derive(Clone, Copy, Default)]
struct Sums {
    area: f64,
    height: f64,
    albedo: [f64; 3],
    rho: f64,
}

impl CanopyTile {
    /// Generates tile `key` from `source` and measures it. `scratch` is reused between calls and holds the tile's
    /// instances afterwards.
    pub fn measure(
        source: &dyn InstanceSource,
        species: &[CanopySpecies],
        key: TileKey,
        tile_m: f32,
        cells_per_side: u32,
        scratch: &mut Vec<Instance>,
    ) -> Self {
        scratch.clear();
        source.tile(key, tile_m, scratch);
        Self::from_instances(scratch, species, key, tile_m, cells_per_side)
    }

    /// Measures the instances of tile `key`. An instance of a species outside `species` draws nothing in any tier
    /// and is skipped, as is one with a negative or non-finite size.
    #[must_use]
    pub fn from_instances(
        instances: &[Instance],
        species: &[CanopySpecies],
        key: TileKey,
        tile_m: f32,
        cells_per_side: u32,
    ) -> Self {
        let n = cells_per_side.max(1);
        let mut sums = vec![Sums::default(); (n as usize) * (n as usize)];
        let cell_m = f64::from(tile_m) / f64::from(n);
        for i in instances {
            let Some(kind) = species.get(usize::from(i.species)) else { continue };
            let radius = 0.5 * f64::from(kind.dims.crown_m) * f64::from(i.scale);
            let height = f64::from(kind.dims.height_m) * f64::from(i.scale);
            if !(radius.is_finite() && radius > 0.0 && height.is_finite() && height > 0.0) {
                continue;
            }
            let area = std::f64::consts::PI * radius * radius;
            let sum = &mut sums[cell_of(i.pos[2], cell_m, n) * (n as usize) + cell_of(i.pos[0], cell_m, n)];
            sum.area += area;
            sum.height += area * height;
            sum.rho += area * f64::from(kind.rho.max(0.0));
            for (s, a) in sum.albedo.iter_mut().zip(kind.albedo) {
                *s += area * f64::from(a);
            }
        }
        let cells = sums.iter().map(|s| s.cell(cell_m * cell_m)).collect();
        Self { key, cells_per_side: n, cells }
    }

    /// The cell at `(x, z)` in cells.
    ///
    /// # Panics
    /// If `(x, z)` is outside the tile.
    #[must_use]
    pub fn cell(&self, x: u32, z: u32) -> CanopyCell {
        assert!(x < self.cells_per_side && z < self.cells_per_side, "cell ({x}, {z}) is outside the tile");
        self.cells[(z * self.cells_per_side + x) as usize]
    }

    /// The tile halved again and again down to one cell ([`CanopyCell::merge`] of 2 × 2): the levels of the cover
    /// clipmap it fills. `cells_per_side` must be a power of two (else the last odd row and column are dropped).
    #[must_use]
    pub fn pyramid(self) -> CanopyPyramid {
        let mut n = self.cells_per_side as usize;
        let mut levels = vec![self.cells];
        while n > 1 {
            let fine = &levels[levels.len() - 1];
            let half = n / 2;
            let at = |x: usize, z: usize| fine[z * n + x];
            let coarse = (0..half * half)
                .map(|i| ((i % half) * 2, (i / half) * 2))
                .map(|(x, z)| CanopyCell::merge(&[at(x, z), at(x + 1, z), at(x, z + 1), at(x + 1, z + 1)]))
                .collect();
            levels.push(coarse);
            n = half;
        }
        CanopyPyramid { key: self.key, levels }
    }
}

impl CanopyCell {
    /// One coarser cell over `cells` of equal size: the mean cover, and the height and colour of what is covered.
    #[must_use]
    pub fn merge(cells: &[Self]) -> Self {
        let cover: f32 = cells.iter().map(|c| c.cover).sum();
        if cells.is_empty() || cover <= 0.0 {
            return Self::default();
        }
        let mean = |f: &dyn Fn(&Self) -> f32| cells.iter().map(|c| c.cover * f(c)).sum::<f32>() / cover;
        #[allow(clippy::cast_precision_loss, reason = "a handful of cells")]
        let count = cells.len() as f32;
        Self {
            cover: cover / count,
            height_m: mean(&|c| c.height_m),
            albedo: [mean(&|c| c.albedo[0]), mean(&|c| c.albedo[1]), mean(&|c| c.albedo[2])],
            rho: mean(&|c| c.rho),
        }
    }
}

impl Sums {
    #[allow(clippy::cast_possible_truncation, reason = "f64 sums to f32 results")]
    fn cell(&self, cell_area: f64) -> CanopyCell {
        if self.area <= 0.0 {
            return CanopyCell::default();
        }
        CanopyCell {
            // Below 1 even where f32 rounds up: a stand never closes completely.
            cover: (-(-self.area / cell_area).exp_m1()).min(f64::from(1.0_f32.next_down())) as f32,
            height_m: (self.height / self.area) as f32,
            albedo: self.albedo.map(|a| (a / self.area) as f32),
            rho: (self.rho / self.area) as f32,
        }
    }
}

/// Cell index of tile-local coordinate `v`; the tile's far edge belongs to the last cell.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 0..n first; NaN gives 0")]
fn cell_of(v: f32, cell_m: f64, n: u32) -> usize {
    (f64::from(v) / cell_m).max(0.0).min(f64::from(n - 1)) as usize
}
