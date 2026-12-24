//! Nav tile residency's table (nav.md "Streaming"): which baked tiles of which worldspace are
//! resident, and what reading the others found. Bevy-free and store-free. The streaming scheduler
//! plans which tiles are wanted (`sf_world` grid products: the gameplay and open-portal anchors,
//! load/unload hysteresis, budgets); [`RingLayout`] maps its grid tiles to [`TileKey`]s
//! ([`RingLayout::product_grids`], [`RingLayout::tile_key`]) and [`NavRing`] records the outcome of
//! each tile's read and attach for the ring-edge coverage ([`crate::NavCoverage`]) and stats.
//! `sf_nav_bevy` runs it on the bake store.
//!
//! - A tile is the class's [`BuildConfig::tile_size`] square on a grid from its region's origin
//!   (region-local meters, as the bake tiles it); distances are XZ (tiles are columns).
//! - One grid per (region, class) of a worldspace, regions first: grid `r · classes + c`.

use std::collections::BTreeMap;

use glam::Vec2;
use sf_coords::WorldPos;
use sf_world::{Location, ProductGrid, ProductGrids, ProductTile, WorldspaceId};

use crate::{AgentClassId, BuildConfig, TileKey};

/// A nav region's frame: its tiles are on a grid from `origin` (nav.md "Nav regions").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionFrame {
    pub region: u16,
    pub origin: WorldPos,
}

/// One agent class's tile grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClassTiling {
    pub class: AgentClassId,
    /// Meters per tile side ([`BuildConfig::tile_size`]).
    pub tile_size: f32,
}

impl ClassTiling {
    pub fn of(cfg: &BuildConfig) -> Self {
        Self {
            class: cfg.class.id,
            tile_size: cfg.tile_size(),
        }
    }
}

/// What the ring keeps: the classes, and the regions of each worldspace.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RingLayout {
    pub classes: Vec<ClassTiling>,
    /// Worldspaces with their own regions.
    pub regions: BTreeMap<WorldspaceId, Vec<RegionFrame>>,
    /// The regions of every other worldspace.
    pub default_regions: Vec<RegionFrame>,
}

impl RingLayout {
    pub fn regions_of(&self, ws: &WorldspaceId) -> &[RegionFrame] {
        self.regions.get(ws).unwrap_or(&self.default_regions)
    }

    fn tiling(&self, class: AgentClassId) -> Option<&ClassTiling> {
        self.classes.iter().find(|c| c.class == class)
    }

    /// Every tile within `radius` of `at`, nearest first (ties in key order).
    #[allow(
        clippy::cast_possible_truncation,
        reason = "tile indices of a region (<= 16 km) are small"
    )]
    pub fn tiles_within(&self, at: &Location, radius: f32) -> Vec<TileKey> {
        let mut found: Vec<(f32, TileKey)> = Vec::new();
        for r in self.regions_of(&at.worldspace) {
            let local = r.origin.delta_f32(at.pos);
            let p = Vec2::new(local.x, local.z);
            for c in &self.classes {
                let size = c.tile_size;
                if size <= 0.0 {
                    continue;
                }
                let (x0, x1) = (
                    ((p.x - radius) / size).floor() as i32,
                    ((p.x + radius) / size).floor() as i32,
                );
                let (z0, z1) = (
                    ((p.y - radius) / size).floor() as i32,
                    ((p.y + radius) / size).floor() as i32,
                );
                for x in x0..=x1 {
                    for z in z0..=z1 {
                        let d = tile_distance(p, x, z, size);
                        if d <= radius {
                            found.push((
                                d,
                                TileKey {
                                    ws: at.worldspace.clone(),
                                    class: c.class,
                                    region: r.region,
                                    x,
                                    z,
                                },
                            ));
                        }
                    }
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        found.into_iter().map(|(_, k)| k).collect()
    }

    /// The anchor's XZ distance to `key`'s tile; `None` when the tile is in another worldspace or
    /// its class or region isn't in the layout.
    pub fn distance(&self, key: &TileKey, at: &Location) -> Option<f32> {
        if key.ws != at.worldspace {
            return None;
        }
        let r = self
            .regions_of(&key.ws)
            .iter()
            .find(|r| r.region == key.region)?;
        let c = self.tiling(key.class)?;
        let local = r.origin.delta_f32(at.pos);
        Some(tile_distance(
            Vec2::new(local.x, local.z),
            key.x,
            key.z,
            c.tile_size,
        ))
    }

    /// The grids of `regions`: one per (region, class), regions first.
    fn grids_of(&self, regions: &[RegionFrame]) -> Vec<ProductGrid> {
        regions
            .iter()
            .flat_map(|r| {
                self.classes.iter().map(|c| ProductGrid {
                    origin: r.origin,
                    tile_size: c.tile_size,
                })
            })
            .collect()
    }

    /// This layout as the streaming scheduler's grids (one per region and class of each
    /// worldspace).
    pub fn product_grids(&self) -> ProductGrids {
        ProductGrids {
            worldspaces: self
                .regions
                .iter()
                .map(|(ws, regions)| (ws.clone(), self.grids_of(regions)))
                .collect(),
            default: self.grids_of(&self.default_regions),
        }
    }

    /// The nav tile of a scheduler grid tile; `None` for a grid the layout doesn't have.
    pub fn tile_key(&self, tile: &ProductTile) -> Option<TileKey> {
        let n = self.classes.len();
        let g = usize::try_from(tile.grid).ok()?;
        let region = self.regions_of(&tile.ws).get(g.checked_div(n)?)?;
        let class = self.classes.get(g % n)?;
        Some(TileKey {
            ws: tile.ws.clone(),
            class: class.class,
            region: region.region,
            x: tile.x,
            z: tile.z,
        })
    }

    /// The scheduler grid tile of a nav tile; `None` when its region or class isn't in the layout.
    pub fn product_tile(&self, key: &TileKey) -> Option<ProductTile> {
        let r = self
            .regions_of(&key.ws)
            .iter()
            .position(|r| r.region == key.region)?;
        let c = self.classes.iter().position(|c| c.class == key.class)?;
        Some(ProductTile {
            ws: key.ws.clone(),
            grid: u32::try_from(r * self.classes.len() + c).ok()?,
            x: key.x,
            z: key.z,
        })
    }
}

/// XZ distance from `p` (region-local) to tile `(x, z)`'s square of side `size`; zero inside.
#[allow(clippy::cast_precision_loss, reason = "small tile indices")]
pub fn tile_distance(p: Vec2, x: i32, z: i32, size: f32) -> f32 {
    let min = Vec2::new(x as f32, z as f32) * size;
    let max = min + Vec2::splat(size);
    (p.clamp(min, max) - p).length()
}

/// What reading a wanted tile found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TileState {
    /// In the backend.
    Resident,
    /// Baked with no polygons (zero bytes): nothing to add.
    Empty,
    /// It exists and nobody made it yet: a worker is to build it. Not covered until then, as a tile
    /// that wasn't read.
    Building,
    /// No product for it (outside the region's extent, or the bake didn't run).
    Unbaked,
    /// The read, decode or `add_tile` failed; not retried until the tile leaves the ring.
    Failed,
}

/// Per-state counts, for stats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RingCounts {
    pub resident: usize,
    pub empty: usize,
    pub building: usize,
    pub unbaked: usize,
    pub failed: usize,
}

/// What became of each tile the scheduler had read: its layout and the per-tile outcomes. A tile
/// is in it from its read (or attach) until the scheduler drops it.
#[derive(Clone, Debug, Default)]
pub struct NavRing {
    layout: RingLayout,
    known: BTreeMap<TileKey, TileState>,
    /// Tiles settled so far, and which one each was: what came in after a moment.
    settled: u64,
    since: BTreeMap<TileKey, u64>,
}

impl NavRing {
    pub fn new(layout: RingLayout) -> Self {
        Self {
            layout,
            known: BTreeMap::new(),
            settled: 0,
            since: BTreeMap::new(),
        }
    }

    pub fn layout(&self) -> &RingLayout {
        &self.layout
    }

    /// Records what reading (or attaching) `key` found.
    pub fn settle(&mut self, key: TileKey, state: TileState) {
        self.settled += 1;
        self.since.insert(key.clone(), self.settled);
        self.known.insert(key, state);
    }

    /// Forgets `key` (it left the ring), returning what it was.
    pub fn forget(&mut self, key: &TileKey) -> Option<TileState> {
        self.since.remove(key);
        self.known.remove(key)
    }

    /// A moment for [`Self::settled_after`].
    pub fn moment(&self) -> u64 {
        self.settled
    }

    /// Whether `key` was settled (last) after `moment`.
    pub fn settled_after(&self, key: &TileKey, moment: u64) -> bool {
        self.since.get(key).is_some_and(|at| *at > moment)
    }

    pub fn state(&self, key: &TileKey) -> Option<TileState> {
        self.known.get(key).copied()
    }

    /// Resident tiles, in key order.
    pub fn resident(&self) -> impl Iterator<Item = &TileKey> {
        self.known
            .iter()
            .filter(|(_, s)| **s == TileState::Resident)
            .map(|(k, _)| k)
    }

    /// Per-state counts; with `ws`, of that worldspace only.
    pub fn counts(&self, ws: Option<&WorldspaceId>) -> RingCounts {
        let mut c = RingCounts::default();
        for (k, s) in &self.known {
            if ws.is_some_and(|ws| *ws != k.ws) {
                continue;
            }
            match s {
                TileState::Resident => c.resident += 1,
                TileState::Empty => c.empty += 1,
                TileState::Building => c.building += 1,
                TileState::Unbaked => c.unbaked += 1,
                TileState::Failed => c.failed += 1,
            }
        }
        c
    }

    /// Forgets every outcome.
    pub fn clear(&mut self) {
        self.known.clear();
        self.since.clear();
    }
}
