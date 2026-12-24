//! Baked navmesh tiles streamed into [`NavMeshes`] by the world streaming scheduler (nav.md
//! "Streaming", `NV5`): [`NavRingPlugin`] registers the `nav.tiles` grid product
//! ([`NAV_TILES`]) on the scheduler of [`Streaming`] (`sf_world` grid products), which plans the
//! wanted tiles from the same anchors as R0: every gameplay anchor, the far end of every door a
//! gameplay anchor stands near (open portals), and for a few seconds the worldspace an anchor
//! just left; load/unload hysteresis; nearest first with the velocity lookahead.
//!
//! Each frame, after the streaming drive ([`StreamingSystems::Drive`]):
//! - the fetches the scheduler started run as [`IoTaskPool`] tasks: the `nav.tiles` product
//!   (`sf_nav_bake::tile_subject`) from the manifest and store, decoded into a [`BakedTile`]. A
//!   manifest without the tile means "not baked" (outside the region, or the bake skipped
//!   navigation) unless the plugin has a [`NavRingPlugin::live`] builder and the tile could exist: then
//!   it is held as [`TileState::Building`] while [`crate::rebuild`] builds it, takes no read slot
//!   meanwhile, and joins the attach queue once built. A zero-byte product is an empty tile; empty and
//!   unbaked tiles are held with nothing to attach;
//! - finished reads are reported to the scheduler (a read whose tile was cancelled meanwhile is
//!   dropped);
//! - `remove_tile` and `add_tile` run on the main thread (the backend is the queries') in the
//!   scheduler's deactivate and activate budgets, shared with the cells' stages of the frame and
//!   multiplied in burst mode, each item timed.
//!
//! Radii ([`RING_LOAD_M`], [`RING_UNLOAD_M`]) and the read cap ([`RING_READS_IN_FLIGHT`]) are
//! tunables, bound live into [`NavRingSettings`]; they are gameplay (what an NPC can path), never
//! scaled by a graphics preset or an anchor's radius scale (nav.md "Streaming"). Doorway polygon
//! lists stay unused until the door overlay (nav.md "Doors").

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_tasks::{IoTaskPool, Task, TaskPool, block_on};
use serde::Serialize;
use sf_bake::{Manifest, Store};
use sf_nav::{BakedTile, NavBackend, NavError, NavRing, RingLayout, TileKey, TileState};
use sf_nav_bake::{TILES, tile_subject};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{ProductConfig, ProductEvents, ProductId, ProductTile, RingRadii, Scheduler, Stage, StageStep, TilePhase, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, Streaming, StreamingSystems};

use crate::arrival::{ARRIVAL_MAX_WAIT_S, ARRIVAL_WAIT_M, NavArrival, NavArrivalSettings, cover_is_up, hold_for_tiles};
use crate::rebuild::{
    Builds, LiveTiles, NavBuildSettings, Outcome, REBUILD_BUSY, REBUILD_ENABLED, REBUILD_MAX_SWAPS, REBUILD_RETRIES, REBUILD_RETRY_S,
    REBUILD_WORKERS, REBUILD_WORKERS_LOADING,
};
use crate::{NavMeshes, NavSystems};

/// The scheduler's name for the navmesh tile product.
pub const NAV_TILES: ProductId = ProductId(TILES);

/// `ai.nav.ring.load_m`: [`NavRingSettings::radii`] load radius. nav.md "Streaming": the R0 load
/// radius plus 64 m, so an NPC at the edge of the simulated set has mesh around it; not measured.
pub const RING_LOAD_M: Def<f32> = def!(float "ai.nav.ring.load_m" = 256.0)
    .range(16.0, 4096.0)
    .unit(Unit::Meters)
    .help("Navmesh tiles within this distance of the player become resident")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.ring.unload_m`: [`NavRingSettings::radii`] unload radius. nav.md "Streaming": the R0
/// unload radius plus 64 m (64 m of hysteresis over the load radius); not measured.
pub const RING_UNLOAD_M: Def<f32> = def!(float "ai.nav.ring.unload_m" = 320.0)
    .range(16.0, 4096.0)
    .unit(Unit::Meters)
    .help("Resident navmesh tiles farther than this from the player are dropped (at least the load distance)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.ring.reads_in_flight`: [`NavRingSettings::reads_in_flight`], tile reads (store read and
/// decode, on the IO pool) running at once, also behind a fade (cells keep the pool). The cells' fetch
/// cap is 8 too (streaming.md "Scheduler and budgets"). Bounds the IO pool share and keeps the
/// nearest-first order current as the player moves; not measured.
pub const RING_READS_IN_FLIGHT: Def<u32> = def!(count "ai.nav.ring.reads_in_flight" = 8)
    .range(1, 256)
    .unit(Unit::Count)
    .help("Navmesh tile reads running on worker threads at once at most")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&RING_LOAD_M, &RING_UNLOAD_M, &RING_READS_IN_FLIGHT];

/// The ring's radii and read cap (bound from the tunables).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct NavRingSettings {
    pub radii: RingRadii,
    /// Tile reads running at once at most.
    pub reads_in_flight: u32,
}

impl Default for NavRingSettings {
    fn default() -> Self {
        Self {
            radii: RingRadii::new(RING_LOAD_M.default_value(), RING_UNLOAD_M.default_value()),
            reads_in_flight: RING_READS_IN_FLIGHT.default_value(),
        }
    }
}

impl NavRingSettings {
    fn product(&self) -> ProductConfig {
        ProductConfig { radii: self.radii, fetches_in_flight: self.reads_in_flight }
    }
}

/// A tile read on the IO pool: what the store held for it.
enum Read {
    /// Decoded, with polygons: to `add_tile`.
    Tile(BakedTile),
    /// Nothing to add (`Empty`, `Unbaked`, `Failed`), or not yet (`Building`).
    Settled(TileState),
}

/// The baked ring: the bake store and manifest it reads, the outcome of each tile, its reads in
/// flight and the tiles read and waiting to be added.
#[derive(Resource)]
pub struct BakedNavRing {
    store: Store,
    manifest: Arc<Manifest>,
    /// The ring's layout, shared so a frame can map tiles while it updates the ring.
    layout: Arc<RingLayout>,
    ring: NavRing,
    /// Reads running on the IO pool.
    reading: HashMap<ProductTile, Task<Read>>,
    /// Read tiles waiting for the activate stage.
    read: HashMap<ProductTile, BakedTile>,
    /// Builds what the bake left out, if the host can.
    builds: Option<Builds>,
    /// Whether the product is registered on the current scheduler.
    registered: bool,
    pending: usize,
    loads: u64,
    drops: u64,
    last_ms: f32,
    /// The worldspace of the last settled-ring info line (one line per worldspace entered).
    logged: Option<WorldspaceId>,
}

impl BakedNavRing {
    pub fn new(store: Store, manifest: Arc<Manifest>, layout: RingLayout, live: Option<Arc<dyn LiveTiles>>) -> Self {
        Self {
            store,
            manifest,
            layout: Arc::new(layout.clone()),
            ring: NavRing::new(layout),
            reading: HashMap::new(),
            read: HashMap::new(),
            builds: live.map(Builds::new),
            registered: false,
            pending: 0,
            loads: 0,
            drops: 0,
            last_ms: 0.0,
            logged: None,
        }
    }

    pub fn ring(&self) -> &NavRing {
        &self.ring
    }

    /// Whether the scheduler asks for this ring's tiles.
    pub(crate) fn is_streaming(&self) -> bool {
        self.registered
    }

    /// For a host that keeps the table of tiles by itself, without [`NavRingPlugin`].
    pub fn ring_mut(&mut self) -> &mut NavRing {
        &mut self.ring
    }

    pub fn stats(&self) -> RingStats {
        let c = self.ring.counts(None);
        let builds = self.builds.as_ref().map(Builds::counts).unwrap_or_default();
        RingStats {
            resident: c.resident,
            empty: c.empty,
            unbaked: c.unbaked,
            failed: c.failed,
            pending: self.pending,
            reading: self.reading.len() + self.read.len(),
            waiting: builds.waiting,
            building: builds.running,
            built: builds.built,
            loads: self.loads,
            drops: self.drops,
            last_ms: self.last_ms,
        }
    }

    /// Drops everything (a fresh scheduler): resident tiles leave the backend.
    fn reset(&mut self, backend: &mut dyn NavBackend) {
        for k in self.ring.resident() {
            backend.remove_tile(k);
        }
        self.ring.clear();
        self.reading.clear();
        self.read.clear();
        if let Some(builds) = &mut self.builds {
            builds.clear();
        }
        self.logged = None;
    }
}

/// The ring's part of `nav.stats` and the BRP answer.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RingStats {
    pub resident: usize,
    pub empty: usize,
    pub unbaked: usize,
    pub failed: usize,
    /// Tiles wanted and not settled yet: queued, reading, or read and waiting to be added.
    pub pending: usize,
    /// Of the pending tiles, those whose read was started (on the IO pool or waiting to be added).
    pub reading: usize,
    /// Tiles the bake left out, queued for a builder.
    pub waiting: usize,
    /// Those being built now.
    pub building: usize,
    /// Those built since start (not found from an earlier run).
    pub built: u64,
    /// Tiles added since start.
    pub loads: u64,
    /// Tiles removed since start.
    pub drops: u64,
    /// Main-thread time of the last frame that added or removed tiles.
    pub last_ms: f32,
}

/// Streams baked tiles into [`NavMeshes`] through the world streaming scheduler. Add with
/// [`crate::NavPlugin`], `sf_world_bevy`'s streaming and a [`NavMeshes`] backend whose region
/// origins match `layout`'s.
pub struct NavRingPlugin {
    pub store: Store,
    pub manifest: Arc<Manifest>,
    pub layout: RingLayout,
    /// Makes tiles the bake left out ([`crate::rebuild`]); without it they stay missing.
    pub live: Option<Arc<dyn LiveTiles>>,
}

impl Plugin for NavRingPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(BakedNavRing::new(self.store.clone(), self.manifest.clone(), self.layout.clone(), self.live.clone()))
            .init_resource::<NavRingSettings>()
            .init_resource::<NavBuildSettings>()
            .init_resource::<NavArrivalSettings>()
            .init_resource::<NavArrival>()
            .configure_sets(Update, NavSystems::Residency.after(StreamingSystems::Drive))
            .add_systems(Update, (stream_tiles, hold_for_tiles.run_if(cover_is_up)).chain().in_set(NavSystems::Residency));
        let _load = app.add_tunable(&RING_LOAD_M).bind_resource(|s: &mut NavRingSettings, v| s.radii.load = v);
        let _unload = app.add_tunable(&RING_UNLOAD_M).bind_resource(|s: &mut NavRingSettings, v| s.radii.unload = v);
        let _reads = app.add_tunable(&RING_READS_IN_FLIGHT).bind_resource(|s: &mut NavRingSettings, v| s.reads_in_flight = v);
        let _on = app.add_tunable(&REBUILD_ENABLED).bind_resource(|s: &mut NavBuildSettings, v| s.enabled = v);
        let _workers = app.add_tunable(&REBUILD_WORKERS).bind_resource(|s: &mut NavBuildSettings, v| s.workers = v);
        let _loading = app.add_tunable(&REBUILD_WORKERS_LOADING).bind_resource(|s: &mut NavBuildSettings, v| s.workers_loading = v);
        let _busy = app.add_tunable(&REBUILD_BUSY).bind_resource(|s: &mut NavBuildSettings, v| s.busy_ms_per_s = v);
        let _swaps = app.add_tunable(&REBUILD_MAX_SWAPS).bind_resource(|s: &mut NavBuildSettings, v| s.max_swaps = v);
        let _retry = app.add_tunable(&REBUILD_RETRY_S).bind_resource(|s: &mut NavBuildSettings, v| s.retry_s = v);
        let _retries = app.add_tunable(&REBUILD_RETRIES).bind_resource(|s: &mut NavBuildSettings, v| s.retries = v);
        let _near = app.add_tunable(&ARRIVAL_WAIT_M).bind_resource(|s: &mut NavArrivalSettings, v| s.wait_m = v);
        let _cap = app.add_tunable(&ARRIVAL_MAX_WAIT_S).bind_resource(|s: &mut NavArrivalSettings, v| s.max_wait_s = v);
    }
}

/// One frame: register the product (again on a fresh scheduler), start the reads the scheduler
/// asked for, report finished ones, take built tiles, then detach and attach in the scheduler's budgets.
fn stream_tiles(
    settings: Res<NavRingSettings>,
    build: Res<NavBuildSettings>,
    arrival: Res<NavArrival>,
    mut baked: ResMut<BakedNavRing>,
    streaming: Option<ResMut<Streaming>>,
    meshes: Option<ResMut<NavMeshes>>,
    active: Option<Res<ActiveWorldspace>>,
) {
    let (Some(mut streaming), Some(mut meshes)) = (streaming, meshes) else {
        return;
    };
    let b = baked.bypass_change_detection();
    let backend = &mut *meshes.bypass_change_detection().0;
    let scheduler = streaming.bypass_change_detection().scheduler_mut();
    let layout = b.layout.clone();
    let created = scheduler.ensure_product(NAV_TILES, settings.product(), || layout.product_grids());
    let reset = created && b.registered;
    if reset {
        b.reset(backend);
    }
    b.registered = true;

    let loading = arrival.is_waiting() || scheduler.in_burst();
    let switched = b.follow_settings(scheduler, &build, loading);
    let events = scheduler.product_events(NAV_TILES);
    b.start_reads(&layout, scheduler, &events);
    b.collect_reads(&layout, scheduler);
    let came_in = b.collect_built(scheduler, &build, loading) || switched;

    // Main thread, in the scheduler's budgets.
    let started = Instant::now();
    let detached = scheduler.run_product_stage(NAV_TILES, Stage::Deactivate, &mut |tile| {
        let t = Instant::now();
        if let Some(key) = layout.tile_key(tile) {
            // A tile whose add failed was never in the backend: not a drop.
            if backend.remove_tile(&key) {
                b.drops += 1;
            }
            b.ring.forget(&key);
        }
        StageStep { cost: t.elapsed().as_secs_f64() * 1000.0, done: true }
    });
    let attached = scheduler.run_product_stage(NAV_TILES, Stage::Activate, &mut |tile| {
        let t = Instant::now();
        if let (Some(key), Some(read)) = (layout.tile_key(tile), b.read.remove(tile)) {
            let state = add_tile(backend, &key, &read);
            if state == TileState::Resident {
                b.loads += 1;
            }
            b.ring.settle(key, state);
        }
        StageStep { cost: t.elapsed().as_secs_f64() * 1000.0, done: true }
    });
    if detached.items + attached.items > 0 {
        b.last_ms = started.elapsed().as_secs_f32() * 1000.0;
    }
    if reset || detached.items + attached.items > 0 {
        meshes.set_changed();
    }
    let pending = scheduler.product_counts(NAV_TILES).pending();
    if detached.items + attached.items > 0 || pending != b.pending || came_in || !events.dropped.is_empty() {
        b.pending = pending;
        baked.set_changed();
    }
    if let Some(ws) = active.as_ref().and_then(|a| a.0.as_ref()) {
        baked.bypass_change_detection().log_settled(scheduler, ws);
    }
}

impl BakedNavRing {
    /// Hands the builder its settings; true when missing tiles became holes or are built from now on.
    fn follow_settings(&mut self, scheduler: &Scheduler, settings: &NavBuildSettings, loading: bool) -> bool {
        let Some(builds) = &mut self.builds else { return false };
        let turned = builds.follow(settings, loading, |t| rank_of(scheduler, t));
        let any = !turned.is_empty();
        for (key, state) in turned {
            self.ring.settle(key, state);
        }
        any
    }

    /// Forgets cancelled and dropped tiles, then starts the reads the scheduler asked for.
    fn start_reads(&mut self, layout: &RingLayout, scheduler: &mut Scheduler, events: &ProductEvents) {
        for tile in &events.cancelled {
            self.reading.remove(tile);
            self.read.remove(tile);
        }
        // A cancelled tile is known only when it was built and waited to be added. A hole may be one the
        // builder has put off.
        for key in events.cancelled.iter().chain(&events.dropped).filter_map(|t| layout.tile_key(t)) {
            if matches!(self.ring.forget(&key), Some(TileState::Building | TileState::Unbaked))
                && let Some(builds) = &mut self.builds
            {
                builds.forget(&key);
            }
        }
        let pool = IoTaskPool::get_or_init(TaskPool::default);
        for tile in &events.start {
            let Some(key) = layout.tile_key(tile) else {
                scheduler.product_fetched(NAV_TILES, tile, false);
                continue;
            };
            let (store, manifest) = (self.store.clone(), self.manifest.clone());
            let live = self.builds.as_ref().and_then(Builds::live).cloned();
            self.reading.insert(tile.clone(), pool.spawn(async move { read_tile(&store, &manifest, live.as_deref(), &key) }));
        }
    }

    /// Reports finished reads to the scheduler, in tile order (deterministic); a read whose tile
    /// was cancelled meanwhile is dropped.
    fn collect_reads(&mut self, layout: &RingLayout, scheduler: &mut Scheduler) {
        let mut done: Vec<ProductTile> = self.reading.iter().filter(|(_, t)| t.is_finished()).map(|(k, _)| k.clone()).collect();
        done.sort_unstable();
        for tile in done {
            let Some(task) = self.reading.remove(&tile) else { continue };
            let read = block_on(task);
            if !scheduler.product_fetched(NAV_TILES, &tile, matches!(read, Read::Tile(_))) {
                continue;
            }
            match read {
                Read::Tile(t) => {
                    self.read.insert(tile, t);
                }
                Read::Settled(state) => {
                    if let Some(key) = layout.tile_key(&tile) {
                        let missing = state == TileState::Building;
                        let state = if missing && !self.request_build(&key, tile, scheduler) { TileState::Unbaked } else { state };
                        self.ring.settle(key, state);
                    }
                }
            }
        }
    }

    /// Queues a tile the bake left out. False when nothing can be built.
    fn request_build(&mut self, key: &TileKey, tile: ProductTile, scheduler: &Scheduler) -> bool {
        let rank = rank_of(scheduler, &tile);
        self.builds.as_mut().is_some_and(|b| b.request(key.clone(), tile, rank))
    }

    /// Takes the tiles built since the last frame into the attach queue, and keeps the queue behind them
    /// in the scheduler's order; `loading`: behind a cover. True when anything settled.
    fn collect_built(&mut self, scheduler: &mut Scheduler, settings: &NavBuildSettings, loading: bool) -> bool {
        let Some(builds) = self.builds.as_mut().filter(|b| !b.is_idle()) else {
            return false;
        };
        builds.follow_plan(scheduler.product_plans(NAV_TILES), |t| scheduler.product_rank(NAV_TILES, t));
        let max = if loading { usize::MAX } else { usize::try_from(settings.max_swaps).unwrap_or(usize::MAX) };
        let taken = builds.take(max);
        let any = !taken.is_empty();
        for (key, tile, outcome) in taken {
            match outcome {
                // It stays `Building` until it is added.
                Outcome::Tile(t) => {
                    if scheduler.product_late(NAV_TILES, &tile) {
                        self.read.insert(tile, t);
                    }
                }
                Outcome::Empty => self.ring.settle(key, TileState::Empty),
                Outcome::Nowhere => self.ring.settle(key, TileState::Unbaked),
                Outcome::Failed => self.ring.settle(key, TileState::Failed),
            }
        }
        any
    }

    /// One info line per worldspace entered, once its wanted tiles settled.
    fn log_settled(&mut self, scheduler: &Scheduler, ws: &WorldspaceId) {
        if self.logged.as_ref() == Some(ws) {
            return;
        }
        let (mut wanted, mut pending) = (0, 0);
        for (_, phase) in scheduler.product_tiles(NAV_TILES).filter(|(t, _)| t.ws == *ws) {
            wanted += 1;
            pending += usize::from(matches!(phase, TilePhase::Queued | TilePhase::Fetching | TilePhase::Attaching));
        }
        if wanted > 0 && pending == 0 {
            self.logged = Some(ws.clone());
            let c = self.ring.counts(Some(ws));
            info!(
                "nav ring: {} tiles resident in {} ({} empty, {} unbaked, {} failed)",
                c.resident,
                ws.as_str(),
                c.empty,
                c.unbaked,
                c.failed
            );
        }
    }
}

/// The scheduler's order of a tile; last when it plans it no more.
fn rank_of(scheduler: &Scheduler, tile: &ProductTile) -> (u8, f32) {
    scheduler.product_rank(NAV_TILES, tile).unwrap_or((u8::MAX, f32::INFINITY))
}

/// Reads and decodes one `nav.tiles` product (on the IO pool). One the manifest lacks is left to the
/// builder when `live` says it exists.
fn read_tile(store: &Store, manifest: &Manifest, live: Option<&dyn LiveTiles>, key: &TileKey) -> Read {
    let subject = tile_subject(key);
    let Some(digest) = manifest.get(TILES, &subject) else {
        let missing = live.is_some_and(|l| l.exists(key));
        return Read::Settled(if missing { TileState::Building } else { TileState::Unbaked });
    };
    let bytes = match store.get(&digest) {
        Ok(b) => b,
        Err(e) => {
            warn!("nav ring: {TILES} {subject}: store read failed: {e}");
            return Read::Settled(TileState::Failed);
        }
    };
    match BakedTile::decode(&bytes) {
        Ok(Some(t)) => Read::Tile(t),
        Ok(None) => Read::Settled(TileState::Empty),
        Err(e) => {
            warn!("nav ring: {TILES} {subject}: decode failed: {e}");
            Read::Settled(TileState::Failed)
        }
    }
}

/// Makes a read tile resident (main thread: the backend is the queries').
fn add_tile(backend: &mut dyn NavBackend, key: &TileKey, tile: &BakedTile) -> TileState {
    match backend.add_tile(key.clone(), &tile.blob) {
        Ok(_) | Err(NavError::TileLoaded(_)) => TileState::Resident,
        Err(e) => {
            warn!("nav ring: {TILES} {}: {e}", tile_subject(key));
            TileState::Failed
        }
    }
}

#[cfg(test)]
impl BakedNavRing {
    /// Whether every started read has finished on the IO pool (collected or not).
    pub(crate) fn reads_finished(&self) -> bool {
        self.reading.values().all(Task::is_finished)
    }

    /// The builder threads alive; `None` before the first missing tile.
    pub(crate) fn build_threads(&self) -> Option<u32> {
        self.builds.as_ref().and_then(Builds::threads)
    }
}
