//! Grid products (streaming.md "Grid products"): content that streams on its own square tile grids
//! instead of in stream cells (navmesh tiles, or any per-tile product a host registers), planned by
//! the [`crate::Scheduler`] from the same effective anchors as R0 and run through its stages.
//!
//! - **Who drives.** The gameplay anchors (class 0), the door prefetch anchors at the far end of a
//!   link a gameplay anchor stands near (class 1), and the keep-only ghosts of anchors that just
//!   left a worldspace (`SchedulerConfig::linger_secs`, class 3). Visual anchors never do.
//! - **Distance.** XZ from the anchor to the tile's square (tiles are columns), the smaller of
//!   now and the velocity lookahead (`min(dist(now), dist(now + v·t))`, as cells). The radii are
//!   the product's own ([`ProductConfig::radii`]): never scaled by an anchor's `radius_scale` or a
//!   quality preset.
//! - **Hysteresis.** A tile loads once an anchor's distance is within the load radius and stays
//!   (loading or loaded) while it is within the unload radius; a load in flight is cancelled only
//!   past the unload radius, so an anchor wobbling across the edge never thrashes.
//! - **Stages.** Load = fetch (async, the host's task pool; at most
//!   [`ProductConfig::fetches_in_flight`] at once, also in burst mode, so cells keep the I/O pool
//!   behind a fade) then attach on the main thread (the scheduler's [`Stage::Activate`] budget);
//!   unload = detach ([`Stage::Deactivate`] budget). The budgets are shared with the cells' stages
//!   of the same frame (cells first; a product still gets one item a frame) and multiplied in
//!   burst mode. A fetch that found nothing to attach (`attach = false`) holds the
//!   tile with no main-thread work at either end. A held tile whose content turns up later (it was
//!   being made: [`crate::Scheduler::product_late`]) joins the attach queue from there.
//! - **Planning** runs when an anchor entered another tile of any grid (now or lookahead), the
//!   anchors changed (a door prefetch, a ghost, a worldspace), or the config changed; between
//!   plans a tick only starts fetches. Loads go by (class, distance, tile), unloads oldest first.
//!   Deterministic: `BTreeMap`s and explicit tie-breaks, no clocks.

use std::collections::BTreeMap;

use glam::DVec3;
use sf_coords::WorldPos;

use crate::scheduler::{LINGER_CLASS, Stage, StageStep};
use crate::{RingRadii, WorldspaceId};

/// A grid product's name (e.g. `nav.tiles`). Products are keyed by it, so a host can tell a fresh
/// scheduler from the one it registered with ([`crate::Scheduler::ensure_product`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProductId(pub &'static str);

/// One square grid: tile `(x, z)` covers `origin + [x, x + 1) · tile_size` on X and the same on Z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProductGrid {
    pub origin: WorldPos,
    /// Meters per tile side; a grid with a size ≤ 0 holds nothing.
    pub tile_size: f32,
}

/// A product's grids per worldspace.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProductGrids {
    /// Worldspaces with grids of their own.
    pub worldspaces: BTreeMap<WorldspaceId, Vec<ProductGrid>>,
    /// The grids of every other worldspace.
    pub default: Vec<ProductGrid>,
}

impl ProductGrids {
    pub fn of(&self, ws: &WorldspaceId) -> &[ProductGrid] {
        self.worldspaces.get(ws).unwrap_or(&self.default)
    }
}

/// A product's residency settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProductConfig {
    /// Load and unload radius, meters, from an anchor to a tile's square. An unload radius under
    /// the load radius acts as the load radius.
    pub radii: RingRadii,
    /// Fetches running at once at most (not scaled in burst mode).
    pub fetches_in_flight: u32,
}

/// One tile of one grid of a product.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProductTile {
    pub ws: WorldspaceId,
    /// Index into [`ProductGrids::of`] the worldspace.
    pub grid: u32,
    pub x: i32,
    pub z: i32,
}

/// Where a tile is in its load or unload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TilePhase {
    /// Wanted, its fetch not started yet.
    Queued,
    /// Its fetch is running (the host's task).
    Fetching,
    /// Fetched, waiting for the attach stage.
    Attaching,
    /// Attached by the host.
    Attached,
    /// Fetched with nothing to attach: resident, no main-thread work at either end.
    Held,
    /// No longer wanted, waiting for the detach stage.
    Detaching,
}

/// What a product's host must do, gathered since its last [`crate::Scheduler::product_events`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProductEvents {
    /// Start these fetches; report each with [`crate::Scheduler::product_fetched`].
    pub start: Vec<ProductTile>,
    /// Loads abandoned (fetching or waiting to attach): drop what their fetch made. A late
    /// `product_fetched` for one returns false.
    pub cancelled: Vec<ProductTile>,
    /// [`TilePhase::Held`] tiles no longer wanted: forgotten, nothing to detach.
    pub dropped: Vec<ProductTile>,
}

/// Tiles per phase.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProductCounts {
    pub queued: usize,
    pub fetching: usize,
    pub attaching: usize,
    pub attached: usize,
    pub held: usize,
    pub detaching: usize,
}

impl ProductCounts {
    /// Loads not finished: queued, fetching or waiting to attach.
    pub fn pending(&self) -> usize {
        self.queued + self.fetching + self.attaching
    }
}

/// An effective anchor as products see it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProductAnchor {
    pub ws: WorldspaceId,
    pub pos: DVec3,
    pub pred: DVec3,
    /// 0 gameplay, 1 door prefetch, 3 keep-only ghost.
    pub class: u8,
    pub keep_only: bool,
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    phase: TilePhase,
    class: u8,
    priority: f32,
    /// Order of the last change into `Detaching` (unloads go oldest first).
    seq: u64,
}

#[derive(Clone, Copy)]
struct Want {
    load: bool,
    keep: bool,
    class: u8,
    priority: f32,
}

impl Want {
    const NONE: Self = Self { load: false, keep: false, class: u8::MAX, priority: f32::INFINITY };
}

/// One anchor's part of a [`Stamp`]: its worldspace, class, keep-only flag and, per grid, the tile
/// it and its lookahead stand in.
type AnchorStamp = (WorldspaceId, u8, bool, Vec<(i32, i32, i32, i32)>);

/// What a plan was made for: every anchor's [`AnchorStamp`] and the radii.
#[derive(Clone, Debug, PartialEq)]
struct Stamp {
    anchors: Vec<AnchorStamp>,
    radii: (u32, u32),
}

/// One registered product.
pub(crate) struct GridProduct {
    config: ProductConfig,
    grids: ProductGrids,
    tiles: BTreeMap<ProductTile, Slot>,
    /// Queued loads, best last.
    queue: Vec<ProductTile>,
    stamp: Option<Stamp>,
    events: ProductEvents,
    seq: u64,
    /// Plans made ([`crate::Scheduler::product_plans`]).
    plans: u64,
}

impl GridProduct {
    pub fn new(config: ProductConfig, grids: ProductGrids) -> Self {
        Self { config, grids, tiles: BTreeMap::new(), queue: Vec::new(), stamp: None, events: ProductEvents::default(), seq: 0, plans: 0 }
    }

    pub fn set_config(&mut self, config: ProductConfig) {
        if self.config != config {
            self.config = config;
            self.stamp = None;
        }
    }

    pub fn take_events(&mut self) -> ProductEvents {
        std::mem::take(&mut self.events)
    }

    pub fn phase(&self, tile: &ProductTile) -> Option<TilePhase> {
        self.tiles.get(tile).map(|s| s.phase)
    }

    /// How urgent the tile was in the last plan: (anchor class, meters), the smaller the sooner.
    pub fn rank(&self, tile: &ProductTile) -> Option<(u8, f32)> {
        self.tiles.get(tile).map(|s| (s.class, s.priority))
    }

    pub fn plans(&self) -> u64 {
        self.plans
    }

    pub fn tiles(&self) -> impl Iterator<Item = (&ProductTile, TilePhase)> {
        self.tiles.iter().map(|(t, s)| (t, s.phase))
    }

    pub fn counts(&self) -> ProductCounts {
        let mut c = ProductCounts::default();
        for s in self.tiles.values() {
            match s.phase {
                TilePhase::Queued => c.queued += 1,
                TilePhase::Fetching => c.fetching += 1,
                TilePhase::Attaching => c.attaching += 1,
                TilePhase::Attached => c.attached += 1,
                TilePhase::Held => c.held += 1,
                TilePhase::Detaching => c.detaching += 1,
            }
        }
        c
    }

    /// One tick: re-plan when the stamp changed, then start fetches under the cap.
    pub fn tick(&mut self, anchors: &[ProductAnchor]) {
        let stamp = self.stamp_of(anchors);
        if self.stamp.as_ref() != Some(&stamp) {
            self.stamp = Some(stamp);
            self.plan(anchors);
        }
        self.start_fetches();
    }

    /// The fetch of `tile` finished; `attach` says whether it found anything to attach. False for
    /// a tile that isn't fetching (cancelled meanwhile).
    pub fn fetched(&mut self, tile: &ProductTile, attach: bool) -> bool {
        match self.tiles.get_mut(tile) {
            Some(s) if s.phase == TilePhase::Fetching => {
                s.phase = if attach { TilePhase::Attaching } else { TilePhase::Held };
                true
            }
            _ => false,
        }
    }

    /// A held tile has something to attach after all. False for one that isn't held (dropped meanwhile).
    pub fn late(&mut self, tile: &ProductTile) -> bool {
        match self.tiles.get_mut(tile) {
            Some(s) if s.phase == TilePhase::Held => {
                s.phase = TilePhase::Attaching;
                true
            }
            _ => false,
        }
    }

    /// Runs `work` on the attach ([`Stage::Activate`]) or detach ([`Stage::Deactivate`]) queue while
    /// `used + this run's cost` is under `limit`, and at least one item: cells run first, so a
    /// product never starves behind a frame they filled. Returns (items, cost).
    pub fn run_stage(&mut self, stage: Stage, limit: f64, used: f64, work: &mut dyn FnMut(&ProductTile) -> StageStep) -> (u32, f64) {
        let phase = match stage {
            Stage::Activate => TilePhase::Attaching,
            Stage::Deactivate => TilePhase::Detaching,
            _ => return (0, 0.0),
        };
        let mut queue: Vec<(&ProductTile, &Slot)> = self.tiles.iter().filter(|(_, s)| s.phase == phase).collect();
        if queue.is_empty() {
            return (0, 0.0);
        }
        if phase == TilePhase::Attaching {
            queue.sort_by(|a, b| a.1.class.cmp(&b.1.class).then(a.1.priority.total_cmp(&b.1.priority)).then(a.0.cmp(b.0)));
        } else {
            queue.sort_by(|a, b| a.1.seq.cmp(&b.1.seq).then(a.0.cmp(b.0)));
        }
        let queue: Vec<ProductTile> = queue.into_iter().map(|(t, _)| t.clone()).collect();
        let (mut items, mut cost) = (0, 0.0);
        for tile in queue {
            if items > 0 && used + cost >= limit {
                break;
            }
            let step = work(&tile);
            cost += step.cost.max(0.0);
            items += 1;
            if step.done {
                if phase == TilePhase::Attaching {
                    if let Some(s) = self.tiles.get_mut(&tile) {
                        s.phase = TilePhase::Attached;
                    }
                } else {
                    self.tiles.remove(&tile);
                }
            }
        }
        (items, cost)
    }

    #[allow(clippy::cast_possible_truncation)] // tile indices of a grid are small
    fn stamp_of(&self, anchors: &[ProductAnchor]) -> Stamp {
        let anchors = anchors
            .iter()
            .map(|a| {
                let tiles = self
                    .grids
                    .of(&a.ws)
                    .iter()
                    .map(|g| {
                        let s = f64::from(g.tile_size).max(f64::MIN_POSITIVE);
                        let (p, q) = (local(g, a.pos), local(g, a.pred));
                        ((p.0 / s).floor() as i32, (p.1 / s).floor() as i32, (q.0 / s).floor() as i32, (q.1 / s).floor() as i32)
                    })
                    .collect();
                (a.ws.clone(), a.class, a.keep_only, tiles)
            })
            .collect();
        Stamp { anchors, radii: (self.config.radii.load.to_bits(), self.config.radii.unload.to_bits()) }
    }

    /// What every anchor wants, then each tile's move (see the module docs).
    #[allow(clippy::cast_possible_truncation)] // tile indices of a grid are small; distances narrowed for priority
    fn plan(&mut self, anchors: &[ProductAnchor]) {
        self.plans += 1;
        let load = f64::from(self.config.radii.load);
        let unload = f64::from(self.config.radii.unload).max(load);
        let mut wants: BTreeMap<ProductTile, Want> = BTreeMap::new();
        for a in anchors {
            for (gi, g) in self.grids.of(&a.ws).iter().enumerate() {
                let size = f64::from(g.tile_size);
                if size <= 0.0 {
                    continue;
                }
                let (p, q) = (local(g, a.pos), local(g, a.pred));
                // The square around each point on its own: a teleport's velocity puts the lookahead
                // kilometres away, and one box spanning both would scan everything between.
                let both = if p == q { &[p][..] } else { &[p, q][..] };
                for &c in both {
                    let (x0, x1) = (((c.0 - unload) / size).floor() as i32, ((c.0 + unload) / size).floor() as i32);
                    let (z0, z1) = (((c.1 - unload) / size).floor() as i32, ((c.1 + unload) / size).floor() as i32);
                    for (x, z) in (x0..=x1).flat_map(|x| (z0..=z1).map(move |z| (x, z))) {
                        let d = tile_distance(p, x, z, size).min(tile_distance(q, x, z, size));
                        if d > unload {
                            continue;
                        }
                        let tile = ProductTile { ws: a.ws.clone(), grid: u32::try_from(gi).unwrap_or(u32::MAX), x, z };
                        let w = wants.entry(tile).or_insert(Want::NONE);
                        w.load |= d <= load && !a.keep_only;
                        w.keep = true;
                        let class = if a.keep_only { LINGER_CLASS } else { a.class };
                        let prio = d as f32;
                        if (class, prio) < (w.class, w.priority) {
                            w.class = class;
                            w.priority = prio;
                        }
                    }
                }
            }
        }
        // Tiles nobody wants any more.
        let gone: Vec<ProductTile> = self.tiles.keys().filter(|t| !wants.contains_key(*t)).cloned().collect();
        for tile in gone {
            self.decide(tile, Want::NONE);
        }
        for (tile, want) in wants {
            self.decide(tile, want);
        }
        let mut queue: Vec<(&ProductTile, &Slot)> = self.tiles.iter().filter(|(_, s)| s.phase == TilePhase::Queued).collect();
        // Best last.
        queue.sort_by(|a, b| b.1.class.cmp(&a.1.class).then(b.1.priority.total_cmp(&a.1.priority)).then(b.0.cmp(a.0)));
        self.queue = queue.into_iter().map(|(t, _)| t.clone()).collect();
    }

    fn decide(&mut self, tile: ProductTile, want: Want) {
        let Some(slot) = self.tiles.get_mut(&tile) else {
            if want.load {
                self.tiles.insert(tile, Slot { phase: TilePhase::Queued, class: want.class, priority: want.priority, seq: 0 });
            }
            return;
        };
        match slot.phase {
            TilePhase::Queued | TilePhase::Fetching | TilePhase::Attaching => {
                if want.keep {
                    slot.class = want.class;
                    slot.priority = want.priority;
                } else {
                    let phase = slot.phase;
                    self.tiles.remove(&tile);
                    if phase != TilePhase::Queued {
                        self.events.cancelled.push(tile);
                    }
                }
            }
            TilePhase::Attached => {
                if !want.keep {
                    self.seq += 1;
                    slot.phase = TilePhase::Detaching;
                    slot.seq = self.seq;
                }
            }
            TilePhase::Held => {
                if want.keep {
                    slot.class = want.class;
                    slot.priority = want.priority;
                } else {
                    self.tiles.remove(&tile);
                    self.events.dropped.push(tile);
                }
            }
            // Not detached yet: back in the band, it simply stays.
            TilePhase::Detaching => {
                if want.keep {
                    slot.phase = TilePhase::Attached;
                    slot.class = want.class;
                    slot.priority = want.priority;
                }
            }
        }
    }

    /// Starts the best queued fetches while fewer than the cap are running (never scaled in burst
    /// mode: the fetches share the host's I/O pool with the cells', which a burst must not slow).
    fn start_fetches(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let cap = usize::try_from(self.config.fetches_in_flight).unwrap_or(usize::MAX);
        let mut running = self.tiles.values().filter(|s| s.phase == TilePhase::Fetching).count();
        while running < cap {
            let Some(tile) = self.queue.pop() else { break };
            if let Some(s) = self.tiles.get_mut(&tile)
                && s.phase == TilePhase::Queued
            {
                s.phase = TilePhase::Fetching;
                self.events.start.push(tile);
                running += 1;
            }
        }
    }
}

/// `p` in `g`'s frame, XZ.
fn local(g: &ProductGrid, p: DVec3) -> (f64, f64) {
    let d = p - g.origin.to_f64();
    (d.x, d.z)
}

/// XZ distance from `p` (grid-local) to tile `(x, z)`'s square of side `size`; zero inside.
fn tile_distance(p: (f64, f64), x: i32, z: i32, size: f64) -> f64 {
    let (x0, z0) = (f64::from(x) * size, f64::from(z) * size);
    let dx = (x0 - p.0).max(p.0 - (x0 + size)).max(0.0);
    let dz = (z0 - p.1).max(p.1 - (z0 + size)).max(0.0);
    dx.hypot(dz)
}
