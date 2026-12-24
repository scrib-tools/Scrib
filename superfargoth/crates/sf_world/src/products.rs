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
//! - **Planning** runs per worldspace, when an anchor in it entered another tile of any of its grids
//!   (now or lookahead), its anchors changed (a door prefetch, a ghost), or the config changed: a
//!   step in the street never plans the houses behind the doors near it again (BG-497). Between
//!   plans a tick only starts fetches. Loads go by (class, distance, tile), unloads oldest first.
//!   Deterministic: `BTreeMap`s and explicit tie-breaks, no clocks.

use std::collections::{BTreeMap, BTreeSet};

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

    fn of(&self, phase: TilePhase) -> usize {
        match phase {
            TilePhase::Queued => self.queued,
            TilePhase::Fetching => self.fetching,
            TilePhase::Attaching => self.attaching,
            TilePhase::Attached => self.attached,
            TilePhase::Held => self.held,
            TilePhase::Detaching => self.detaching,
        }
    }

    fn of_mut(&mut self, phase: TilePhase) -> &mut usize {
        match phase {
            TilePhase::Queued => &mut self.queued,
            TilePhase::Fetching => &mut self.fetching,
            TilePhase::Attaching => &mut self.attaching,
            TilePhase::Attached => &mut self.attached,
            TilePhase::Held => &mut self.held,
            TilePhase::Detaching => &mut self.detaching,
        }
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

impl Slot {
    fn enter(&mut self, to: TilePhase, counts: &mut ProductCounts) {
        *counts.of_mut(self.phase) -= 1;
        *counts.of_mut(to) += 1;
        self.phase = to;
    }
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

/// A tile of one worldspace: (grid, x, z), so its order is [`ProductTile`]'s.
type TileKey = (u32, i32, i32);

fn product_tile(ws: &WorldspaceId, (grid, x, z): TileKey) -> ProductTile {
    ProductTile { ws: ws.clone(), grid, x, z }
}

/// One anchor's part of a worldspace's [`Stamp`]: its class, keep-only flag and, per grid, the tile
/// it and its lookahead stand in.
type AnchorStamp = (u8, bool, Vec<(i32, i32, i32, i32)>);

/// What a worldspace's plan was made for: the anchors in it.
type Stamp = Vec<AnchorStamp>;

/// A product's part of one worldspace.
#[derive(Default)]
struct WorldTiles {
    /// `None`: never planned, or the config changed.
    stamp: Option<Stamp>,
    tiles: BTreeMap<TileKey, Slot>,
}

/// One registered product.
pub(crate) struct GridProduct {
    config: ProductConfig,
    grids: ProductGrids,
    /// Worldspaces with an anchor or a tile.
    worlds: BTreeMap<WorldspaceId, WorldTiles>,
    /// Tiles per phase, kept with every change: what a frame asks for without a walk over the tiles.
    counts: ProductCounts,
    /// Queued loads, best last.
    queue: Vec<ProductTile>,
    events: ProductEvents,
    seq: u64,
    /// Tiles looked at by plans since the start (diagnostics, tests).
    visited: u64,
    /// Ticks that planned any worldspace again ([`crate::Scheduler::product_plans`]).
    plans: u64,
}

impl GridProduct {
    pub fn new(config: ProductConfig, grids: ProductGrids) -> Self {
        Self { config, grids, worlds: BTreeMap::new(), counts: ProductCounts::default(), queue: Vec::new(), events: ProductEvents::default(), seq: 0, visited: 0, plans: 0 }
    }

    pub fn set_config(&mut self, config: ProductConfig) {
        if self.config != config {
            self.config = config;
            self.worlds.values_mut().for_each(|w| w.stamp = None);
        }
    }

    pub fn take_events(&mut self) -> ProductEvents {
        std::mem::take(&mut self.events)
    }

    pub fn visited(&self) -> u64 {
        self.visited
    }

    pub fn phase(&self, tile: &ProductTile) -> Option<TilePhase> {
        self.worlds.get(&tile.ws)?.tiles.get(&(tile.grid, tile.x, tile.z)).map(|s| s.phase)
    }

    /// How urgent the tile was in its worldspace's last plan: (anchor class, meters), the smaller the
    /// sooner.
    pub fn rank(&self, tile: &ProductTile) -> Option<(u8, f32)> {
        self.worlds.get(&tile.ws)?.tiles.get(&(tile.grid, tile.x, tile.z)).map(|s| (s.class, s.priority))
    }

    pub fn plans(&self) -> u64 {
        self.plans
    }

    pub fn tiles(&self) -> impl Iterator<Item = (ProductTile, TilePhase)> {
        self.worlds.iter().flat_map(|(ws, w)| w.tiles.iter().map(|(&k, s)| (product_tile(ws, k), s.phase)))
    }

    pub fn counts(&self) -> ProductCounts {
        self.counts
    }

    /// One tick: re-plan the worldspaces whose anchors' stamp changed, then start fetches under the
    /// cap.
    pub fn tick(&mut self, anchors: &[ProductAnchor]) {
        let with_anchors: BTreeSet<&WorldspaceId> = anchors.iter().map(|a| &a.ws).collect();
        for ws in with_anchors {
            if !self.worlds.contains_key(ws) {
                self.worlds.insert(ws.clone(), WorldTiles::default());
            }
        }
        let mut planned = false;
        for (ws, w) in &mut self.worlds {
            let stamp = stamp_of(self.grids.of(ws), ws, anchors);
            if w.stamp.as_ref() == Some(&stamp) {
                continue;
            }
            w.stamp = Some(stamp);
            planned = true;
            let mut plan = Plan {
                counts: &mut self.counts,
                events: &mut self.events,
                seq: &mut self.seq,
                visited: &mut self.visited,
                radii: self.config.radii,
            };
            plan.world(ws, &mut w.tiles, self.grids.of(ws), anchors);
        }
        if planned {
            self.plans += 1;
            self.rebuild_queue();
        }
        // Left for good: no anchor, and its last tile is gone.
        self.worlds.retain(|_, w| !w.tiles.is_empty() || w.stamp.as_ref().is_some_and(|s| !s.is_empty()));
        self.start_fetches();
    }

    /// The fetch of `tile` finished; `attach` says whether it found anything to attach. False for
    /// a tile that isn't fetching (cancelled meanwhile).
    pub fn fetched(&mut self, tile: &ProductTile, attach: bool) -> bool {
        let to = if attach { TilePhase::Attaching } else { TilePhase::Held };
        self.enter(tile, TilePhase::Fetching, to)
    }

    /// Moves `tile` from phase `from` to `to`; false when it isn't in `from`.
    fn enter(&mut self, tile: &ProductTile, from: TilePhase, to: TilePhase) -> bool {
        let slot = self.worlds.get_mut(&tile.ws).and_then(|w| w.tiles.get_mut(&(tile.grid, tile.x, tile.z)));
        match slot {
            Some(s) if s.phase == from => {
                s.enter(to, &mut self.counts);
                true
            }
            _ => false,
        }
    }

    /// A held tile has something to attach after all. False for one that isn't held (dropped meanwhile).
    pub fn late(&mut self, tile: &ProductTile) -> bool {
        self.enter(tile, TilePhase::Held, TilePhase::Attaching)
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
        if self.counts.of(phase) == 0 {
            return (0, 0.0);
        }
        let mut queue = self.in_phase(phase);
        if phase == TilePhase::Attaching {
            queue.sort_by(|a, b| a.1.class.cmp(&b.1.class).then(a.1.priority.total_cmp(&b.1.priority)).then_with(|| a.0.cmp(&b.0)));
        } else {
            queue.sort_by(|a, b| a.1.seq.cmp(&b.1.seq).then_with(|| a.0.cmp(&b.0)));
        }
        let (mut items, mut cost) = (0, 0.0);
        for (tile, _) in queue {
            if items > 0 && used + cost >= limit {
                break;
            }
            let step = work(&tile);
            cost += step.cost.max(0.0);
            items += 1;
            if step.done {
                if phase == TilePhase::Attaching {
                    self.enter(&tile, phase, TilePhase::Attached);
                } else if let Some(w) = self.worlds.get_mut(&tile.ws)
                    && w.tiles.remove(&(tile.grid, tile.x, tile.z)).is_some()
                {
                    *self.counts.of_mut(phase) -= 1;
                }
            }
        }
        (items, cost)
    }

    /// Every tile in `phase`, in tile order.
    fn in_phase(&self, phase: TilePhase) -> Vec<(ProductTile, Slot)> {
        self.worlds
            .iter()
            .flat_map(|(ws, w)| w.tiles.iter().filter(|(_, s)| s.phase == phase).map(|(&k, &s)| (product_tile(ws, k), s)))
            .collect()
    }

    fn rebuild_queue(&mut self) {
        self.queue.clear();
        if self.counts.queued == 0 {
            return;
        }
        let mut queue = self.in_phase(TilePhase::Queued);
        // Best last.
        queue.sort_by(|a, b| b.1.class.cmp(&a.1.class).then(b.1.priority.total_cmp(&a.1.priority)).then_with(|| b.0.cmp(&a.0)));
        self.queue.extend(queue.into_iter().map(|(t, _)| t));
    }

    /// Starts the best queued fetches while fewer than the cap are running (never scaled in burst
    /// mode: the fetches share the host's I/O pool with the cells', which a burst must not slow).
    fn start_fetches(&mut self) {
        let cap = usize::try_from(self.config.fetches_in_flight).unwrap_or(usize::MAX);
        while self.counts.fetching < cap {
            let Some(tile) = self.queue.pop() else { break };
            if self.enter(&tile, TilePhase::Queued, TilePhase::Fetching) {
                self.events.start.push(tile);
            }
        }
    }
}

/// The anchors of `ws` as its [`Stamp`].
#[allow(clippy::cast_possible_truncation)] // tile indices of a grid are small
fn stamp_of(grids: &[ProductGrid], ws: &WorldspaceId, anchors: &[ProductAnchor]) -> Stamp {
    anchors
        .iter()
        .filter(|a| a.ws == *ws)
        .map(|a| {
            let tiles = grids
                .iter()
                .map(|g| {
                    let s = f64::from(g.tile_size).max(f64::MIN_POSITIVE);
                    let (p, q) = (local(g, a.pos), local(g, a.pred));
                    ((p.0 / s).floor() as i32, (p.1 / s).floor() as i32, (q.0 / s).floor() as i32, (q.1 / s).floor() as i32)
                })
                .collect();
            (a.class, a.keep_only, tiles)
        })
        .collect()
}

/// One worldspace's re-plan: what it writes besides the tiles.
struct Plan<'a> {
    counts: &'a mut ProductCounts,
    events: &'a mut ProductEvents,
    seq: &'a mut u64,
    visited: &'a mut u64,
    radii: RingRadii,
}

impl Plan<'_> {
    /// What every anchor in `ws` wants, then each tile's move (see the module docs).
    #[allow(clippy::cast_possible_truncation)] // tile indices of a grid are small; distances narrowed for priority
    fn world(&mut self, ws: &WorldspaceId, tiles: &mut BTreeMap<TileKey, Slot>, grids: &[ProductGrid], anchors: &[ProductAnchor]) {
        let load = f64::from(self.radii.load);
        let unload = f64::from(self.radii.unload).max(load);
        let mut wants: BTreeMap<TileKey, Want> = BTreeMap::new();
        for a in anchors.iter().filter(|a| a.ws == *ws) {
            for (gi, g) in grids.iter().enumerate() {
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
                        *self.visited += 1;
                        let d = tile_distance(p, x, z, size).min(tile_distance(q, x, z, size));
                        if d > unload {
                            continue;
                        }
                        let w = wants.entry((u32::try_from(gi).unwrap_or(u32::MAX), x, z)).or_insert(Want::NONE);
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
        tiles.retain(|&k, slot| wants.contains_key(&k) || self.unwanted(ws, k, slot));
        for (k, want) in wants {
            match tiles.get_mut(&k) {
                Some(slot) => self.wanted(slot, want),
                None if want.load => {
                    self.counts.queued += 1;
                    tiles.insert(k, Slot { phase: TilePhase::Queued, class: want.class, priority: want.priority, seq: 0 });
                }
                None => {}
            }
        }
    }

    /// A tile past every anchor's unload radius. False when it goes at once.
    fn unwanted(&mut self, ws: &WorldspaceId, k: TileKey, slot: &mut Slot) -> bool {
        match slot.phase {
            TilePhase::Queued => {}
            TilePhase::Fetching | TilePhase::Attaching => self.events.cancelled.push(product_tile(ws, k)),
            TilePhase::Held => self.events.dropped.push(product_tile(ws, k)),
            TilePhase::Attached => {
                *self.seq += 1;
                slot.enter(TilePhase::Detaching, self.counts);
                slot.seq = *self.seq;
                return true;
            }
            TilePhase::Detaching => return true,
        }
        *self.counts.of_mut(slot.phase) -= 1;
        false
    }

    /// A tile some anchor keeps.
    fn wanted(&mut self, slot: &mut Slot, want: Want) {
        match slot.phase {
            // A held one too: what makes its content goes by the rank.
            TilePhase::Queued | TilePhase::Fetching | TilePhase::Attaching | TilePhase::Held => {}
            // Not detached yet: back in the band, it simply stays.
            TilePhase::Detaching => slot.enter(TilePhase::Attached, self.counts),
            TilePhase::Attached => return,
        }
        slot.class = want.class;
        slot.priority = want.priority;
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
