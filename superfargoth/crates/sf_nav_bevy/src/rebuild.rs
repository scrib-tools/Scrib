//! Tiles the bake left out, made while the game runs (nav.md "Runtime rebuild", `NV10c`). A tile the
//! ring ([`crate::residency`]) wants, that can exist and is in no manifest, is queued here, built by an
//! own small set of threads, and handed back to the ring, which adds it as it adds a read one.
//!
//! - **What builds** is the host's [`LiveTiles`] (a [`TileBuilder`] over its bake).
//! - **Nothing missing, nothing runs.** The threads start with the first missing tile and end with the
//!   last one; a frame without a missing tile does no work here.
//! - **Order.** The nearest tile of the scheduler's last plan, picked when a thread becomes free, so
//!   it follows the player. One job per tile. A tile the ring drops leaves the queue; one being built
//!   is finished (its builder keeps it) and thrown away here.
//! - **The frame never waits.** It takes the queue's lock for moments, joins no thread, also not when
//!   the app ends: a build in flight goes on until the process does.
//! - **A build can't be cut in slices**, so its share of the processor is kept by a rest after it
//!   ([`REBUILD_BUSY`]); behind a loading screen (the scheduler's burst mode) nobody rests.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_nav::{BakedTile, TileKey};
use sf_nav_bake::{TILES, TileBuilder, tile_subject};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_world::ProductTile;

/// `ai.nav.rebuild.workers`: [`NavBuildSettings::workers`]. One is enough for a walk (some seven new
/// tiles a second at 5 m/s, tens of milliseconds each); not measured.
pub const REBUILD_WORKERS: Def<u32> = def!(count "ai.nav.rebuild.workers" = 1)
    .range(1, 8)
    .unit(Unit::Count)
    .help("Threads that build missing navmesh tiles during play")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.rebuild.workers_loading`: [`NavBuildSettings::workers_loading`]. The cells' loading shares
/// the processor; not measured.
pub const REBUILD_WORKERS_LOADING: Def<u32> = def!(count "ai.nav.rebuild.workers_loading" = 4)
    .range(1, 32)
    .unit(Unit::Count)
    .help("Threads that build missing navmesh tiles behind a loading screen or a fade")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.rebuild.busy_ms_per_s`: [`NavBuildSettings::busy_ms_per_s`]. Not measured.
pub const REBUILD_BUSY: Def<u32> = def!(count "ai.nav.rebuild.busy_ms_per_s" = 500)
    .range(10, 1000)
    .unit(Unit::Millis)
    .help("How long a thread building navmesh tiles works per second during play; it rests in between")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.rebuild.max_swaps`: [`NavBuildSettings::max_swaps`]. Every frame that adds a tile makes the
/// paths that fell short be asked again; not measured.
pub const REBUILD_MAX_SWAPS: Def<u32> = def!(count "ai.nav.rebuild.max_swaps" = 4)
    .range(1, 32)
    .unit(Unit::Count)
    .help("Newly built navmesh tiles added per frame at most during play")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&REBUILD_WORKERS, &REBUILD_WORKERS_LOADING, &REBUILD_BUSY, &REBUILD_MAX_SWAPS];

/// How fast missing tiles are built (bound from the tunables).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavBuildSettings {
    /// Threads during play.
    pub workers: u32,
    /// Threads while the scheduler is in burst mode (behind a loading screen or a fade).
    pub workers_loading: u32,
    /// Milliseconds of each second a thread builds during play.
    pub busy_ms_per_s: u32,
    /// Built tiles added per frame at most during play (in burst mode the stage's budget is the limit).
    pub max_swaps: u32,
}

impl Default for NavBuildSettings {
    fn default() -> Self {
        Self {
            workers: REBUILD_WORKERS.default_value(),
            workers_loading: REBUILD_WORKERS_LOADING.default_value(),
            busy_ms_per_s: REBUILD_BUSY.default_value(),
            max_swaps: REBUILD_MAX_SWAPS.default_value(),
        }
    }
}

/// The host's maker of tiles its bake left out.
pub trait LiveTiles: Send + Sync + 'static {
    /// Whether the bake could have had this tile. Asked on the IO pool, once for each tile the manifest
    /// lacks, so also for every place outside the world: it must answer without opening the builder.
    fn exists(&self, key: &TileKey) -> bool;

    /// The tile, built or from where earlier ones were kept. As slow as it needs: it runs on a builder
    /// thread, on several at once, never twice at once for one tile.
    ///
    /// # Errors
    /// [`NoTile`].
    fn make(&self, key: &TileKey) -> Result<MadeTile, NoTile>;
}

/// A tile from [`LiveTiles::make`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeTile {
    /// The `nav.tiles` product; empty when nothing in it can be walked on.
    pub bytes: Vec<u8>,
    /// Built now, not one kept from before: the thread rests after it.
    pub built: bool,
}

/// Why there is no tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoTile {
    /// The world isn't there.
    Nowhere,
    /// This one can't be built.
    Failed(String),
    /// None can (the bake is of another version, or damaged): logged once, nothing is asked again.
    Never(String),
}

/// One tile of a finished bake, as [`LiveTiles::make`] answers it.
///
/// # Errors
/// [`NoTile::Nowhere`] and [`NoTile::Failed`].
pub fn make_tile(builder: &TileBuilder, key: &TileKey) -> Result<MadeTile, NoTile> {
    if !builder.bake().has_tile(key) {
        return Err(NoTile::Nowhere);
    }
    let tile = builder.tile(key).map_err(|e| NoTile::Failed(e.to_string()))?;
    Ok(MadeTile { bytes: tile.bytes, built: tile.built })
}

impl LiveTiles for TileBuilder {
    fn exists(&self, key: &TileKey) -> bool {
        self.bake().has_tile(key)
    }

    fn make(&self, key: &TileKey) -> Result<MadeTile, NoTile> {
        make_tile(self, key)
    }
}

/// What a finished job gives the ring.
pub(crate) enum Outcome {
    Tile(BakedTile),
    Empty,
    Nowhere,
    Failed,
}

/// What the scheduler's last plan says of a tile: the anchor's class, then meters.
type Rank = (u8, f32);

/// How fast the threads may go now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Speed {
    threads: u32,
    busy_ms_per_s: u32,
}

/// What the frame and the threads share.
struct Jobs {
    speed: Speed,
    /// Threads alive.
    threads: u32,
    waiting: BTreeMap<TileKey, Rank>,
    running: BTreeSet<TileKey>,
    done: Vec<(TileKey, Result<Outcome, String>)>,
    /// Tiles built, not found.
    built: u64,
    /// Why nothing can be built at all.
    never: Option<String>,
    /// The app is gone: no more jobs.
    stop: bool,
}

struct Pool {
    live: Arc<dyn LiveTiles>,
    jobs: Mutex<Jobs>,
    /// The speed changed, or the app ended: a resting thread looks again.
    wake: Condvar,
}

impl Pool {
    /// Held for moments only, by either side.
    fn lock(&self) -> MutexGuard<'_, Jobs> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts threads until there is one per job, up to the limit. False when the system gives none.
    fn staff(self: &Arc<Self>, jobs: &mut Jobs) -> bool {
        let work = u32::try_from(jobs.waiting.len() + jobs.running.len()).unwrap_or(u32::MAX);
        while jobs.threads < jobs.speed.threads.min(work) {
            let pool = self.clone();
            if let Err(e) = std::thread::Builder::new().name("nav tiles".into()).spawn(move || pool.run()) {
                if jobs.threads == 0 {
                    jobs.never = Some(format!("no thread to build navmesh tiles on: {e}"));
                }
                return jobs.threads > 0;
            }
            jobs.threads += 1;
        }
        true
    }

    /// A thread: the nearest waiting tile, a rest, the next; it ends when none waits.
    fn run(&self) {
        let mut jobs = self.lock();
        loop {
            let nearest = jobs.waiting.iter().min_by(|a, b| by_rank(*a.1, *b.1).then_with(|| a.0.cmp(b.0)));
            let key = nearest.map(|(k, _)| k.clone());
            let Some(key) = key.filter(|_| !jobs.stop && jobs.never.is_none() && jobs.threads <= jobs.speed.threads) else {
                jobs.threads -= 1;
                return;
            };
            jobs.waiting.remove(&key);
            jobs.running.insert(key.clone());
            drop(jobs);

            let started = Instant::now();
            let (outcome, built) = self.job(&key);
            let took = started.elapsed();

            jobs = self.lock();
            jobs.running.remove(&key);
            jobs.built += u64::from(built);
            match outcome {
                Ok(outcome) => jobs.done.push((key, Ok(outcome))),
                Err(NoTile::Never(why)) => jobs.never = Some(jobs.never.take().unwrap_or(why)),
                Err(NoTile::Failed(why)) => jobs.done.push((key, Err(why))),
                Err(NoTile::Nowhere) => jobs.done.push((key, Ok(Outcome::Nowhere))),
            }
            if built {
                jobs = self.rest(jobs, took);
            }
        }
    }

    /// Makes one tile; true when it was built now. A panic fails the tile, not the thread.
    fn job(&self, key: &TileKey) -> (Result<Outcome, NoTile>, bool) {
        let made = catch_unwind(AssertUnwindSafe(|| self.live.make(key)));
        match made.unwrap_or_else(|_| Err(NoTile::Failed("the build panicked".into()))) {
            Ok(tile) => {
                let outcome = match BakedTile::decode(&tile.bytes) {
                    Ok(Some(t)) => Ok(Outcome::Tile(t)),
                    Ok(None) => Ok(Outcome::Empty),
                    Err(e) => Err(NoTile::Failed(format!("decode failed: {e}"))),
                };
                (outcome, tile.built)
            }
            Err(why) => (Err(why), false),
        }
    }

    /// Rests as long as `took` of work asks for at the speed set now, which may change meanwhile.
    fn rest<'a>(&'a self, mut jobs: MutexGuard<'a, Jobs>, took: Duration) -> MutexGuard<'a, Jobs> {
        const SECOND: u32 = 1000; // tunables: const (milliseconds in a second)
        let since = Instant::now();
        loop {
            let busy = jobs.speed.busy_ms_per_s.clamp(1, SECOND);
            let whole = took * (SECOND - busy) / busy;
            let Some(left) = whole.checked_sub(since.elapsed()).filter(|l| !l.is_zero() && !jobs.stop) else {
                return jobs;
            };
            jobs = self.wake.wait_timeout(jobs, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

fn by_rank(a: Rank, b: Rank) -> std::cmp::Ordering {
    a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
}

/// Jobs under way, for `nav.stats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BuildCounts {
    pub waiting: usize,
    pub running: usize,
    pub built: u64,
}

/// The frame's end of the queue: the tiles the ring is waiting for.
pub(crate) struct Builds {
    live: Arc<dyn LiveTiles>,
    /// Made with the first missing tile.
    pool: Option<Arc<Pool>>,
    /// Tiles the ring holds as [`sf_nav::TileState::Building`] and nobody handed back yet.
    wanted: BTreeMap<TileKey, ProductTile>,
    speed: Speed,
    /// The plan the waiting tiles' ranks are of.
    plan: u64,
    /// Nothing can be built this run.
    off: bool,
    /// Failures logged already.
    failed: BTreeSet<TileKey>,
}

impl Builds {
    pub fn new(live: Arc<dyn LiveTiles>) -> Self {
        let s = NavBuildSettings::default();
        let speed = Speed { threads: s.workers, busy_ms_per_s: s.busy_ms_per_s };
        Self { live, pool: None, wanted: BTreeMap::new(), speed, plan: 0, off: false, failed: BTreeSet::new() }
    }

    /// Who knows whether a missing tile exists; `None` once nothing can be built.
    pub fn live(&self) -> Option<&Arc<dyn LiveTiles>> {
        (!self.off).then_some(&self.live)
    }

    /// Whether the ring waits for no tile: nothing to do this frame.
    pub fn is_idle(&self) -> bool {
        self.wanted.is_empty()
    }

    /// Queues a tile. False when nothing can be built this run.
    pub fn request(&mut self, key: TileKey, tile: ProductTile, rank: Rank) -> bool {
        if self.off {
            return false;
        }
        let pool = self.pool.get_or_insert_with(|| {
            let jobs = Jobs {
                speed: self.speed,
                threads: 0,
                waiting: BTreeMap::new(),
                running: BTreeSet::new(),
                done: Vec::new(),
                built: 0,
                never: None,
                stop: false,
            };
            Arc::new(Pool { live: self.live.clone(), jobs: Mutex::new(jobs), wake: Condvar::new() })
        });
        self.wanted.insert(key.clone(), tile);
        let mut jobs = pool.lock();
        // Dropped and wanted again meanwhile: its job goes on, or is over and not collected yet.
        if !jobs.running.contains(&key) && !jobs.done.iter().any(|(k, _)| *k == key) {
            jobs.waiting.insert(key, rank);
            pool.staff(&mut jobs);
        }
        true
    }

    /// The ring dropped this tile.
    pub fn forget(&mut self, key: &TileKey) {
        if self.wanted.remove(key).is_some()
            && let Some(pool) = &self.pool
        {
            pool.lock().waiting.remove(key);
        }
    }

    /// The ring dropped every tile.
    pub fn clear(&mut self) {
        self.wanted.clear();
        if let Some(pool) = &self.pool {
            pool.lock().waiting.clear();
        }
    }

    /// Sets how fast to go: `loading` behind a loading screen or a fade.
    pub fn set_speed(&mut self, s: &NavBuildSettings, loading: bool) {
        let speed = if loading {
            Speed { threads: s.workers_loading, busy_ms_per_s: 1000 }
        } else {
            Speed { threads: s.workers, busy_ms_per_s: s.busy_ms_per_s }
        };
        if speed == self.speed {
            return;
        }
        self.speed = speed;
        if let Some(pool) = &self.pool {
            let mut jobs = pool.lock();
            jobs.speed = speed;
            pool.staff(&mut jobs);
            pool.wake.notify_all();
        }
    }

    /// Ranks the waiting tiles again when the scheduler made another plan.
    pub fn follow_plan(&mut self, plan: u64, rank: impl Fn(&ProductTile) -> Option<Rank>) {
        if self.plan == plan {
            return;
        }
        self.plan = plan;
        let ranks: Vec<(&TileKey, Rank)> = self.wanted.iter().filter_map(|(k, t)| Some((k, rank(t)?))).collect();
        if let Some(pool) = &self.pool {
            let mut jobs = pool.lock();
            for (key, rank) in ranks {
                if let Some(r) = jobs.waiting.get_mut(key) {
                    *r = rank;
                }
            }
        }
    }

    /// Takes finished tiles the ring still waits for, `max` with polygons at most.
    pub fn take(&mut self, max: usize) -> Vec<(TileKey, ProductTile, Outcome)> {
        let Some(pool) = &self.pool else { return Vec::new() };
        let mut jobs = pool.lock();
        let never = jobs.never.clone();
        let max = if never.is_some() { usize::MAX } else { max };
        let (mut taken, mut left, mut tiles) = (Vec::new(), Vec::new(), 0);
        for (key, outcome) in std::mem::take(&mut jobs.done) {
            if tiles >= max && matches!(outcome, Ok(Outcome::Tile(_))) {
                left.push((key, outcome));
            } else if let Some(tile) = self.wanted.remove(&key) {
                tiles += usize::from(matches!(outcome, Ok(Outcome::Tile(_))));
                taken.push((key, tile, outcome));
            }
        }
        jobs.done = left;
        if let Some(why) = never {
            jobs.waiting.clear();
            self.off = true;
            warn!("nav ring: navmesh tiles the bake left out stay missing this run: {why}");
            taken.extend(std::mem::take(&mut self.wanted).into_iter().map(|(k, t)| (k, t, Ok(Outcome::Nowhere))));
        }
        drop(jobs);
        let logged = &mut self.failed;
        let report = |(key, tile, outcome): (TileKey, ProductTile, Result<Outcome, String>)| {
            let outcome = outcome.unwrap_or_else(|why| {
                if logged.insert(key.clone()) {
                    warn!("nav ring: {TILES} {}: not built: {why}", tile_subject(&key));
                }
                Outcome::Failed
            });
            (key, tile, outcome)
        };
        taken.into_iter().map(report).collect()
    }

    pub fn counts(&self) -> BuildCounts {
        self.pool.as_ref().map_or_else(BuildCounts::default, |p| {
            let jobs = p.lock();
            BuildCounts { waiting: jobs.waiting.len(), running: jobs.running.len(), built: jobs.built }
        })
    }

    /// Threads alive; `None` before the first missing tile.
    #[cfg(test)]
    pub fn threads(&self) -> Option<u32> {
        self.pool.as_ref().map(|p| p.lock().threads)
    }
}

impl Drop for Builds {
    /// Lets the threads end after their job, without waiting for them.
    fn drop(&mut self) {
        if let Some(pool) = &self.pool {
            pool.lock().stop = true;
            pool.wake.notify_all();
        }
    }
}
