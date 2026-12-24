//! Tiles the bake left out, built while the app runs (nav.md "Runtime rebuild", `NV10c`): the ring
//! over a made-up bake with holes, the real builder ([`TileBuilder`]) on real threads. The world is a
//! flat strip of seven 8 m tiles along X. [`Shop`] stands between the ring and the builder: it holds
//! tiles back until a test lets them go, and notes who was asked for when, so no test counts on time.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use bevy::MinimalPlugins;
use bevy::time::{Fixed, Time, TimeUpdateStrategy};
use glam::{Vec2, Vec3};
use sf_bake::{BakeError, Baker, Manifest, NoInputs, ProductKey, RunCx, Store};
use sf_console_bevy::ConsolePlugin;
use sf_controller::{MoverParams, StaticWorld, TerrainProbe};
use sf_controller_bevy::{MoveIntent, Mover, SfControllerPlugin};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{
    AgentClass, BuildConfig, ClassTiling, Goal, LinkRules, NavLinks, PathQuery, PathStatus, RegionFrame, RingLayout, TileKey, TileState,
};
use sf_nav_bake::{
    NavBake, NavBakeConfig, NavGeometrySource, NavRegion, NavTileBounds, NavTileSource, TILES, TileBuilder, tile_subject,
};
use sf_nav_recast::{BAKE_TAG, RecastBackend, RecastConfig};
use sf_tunables::Def;
use sf_tunables_bevy::{SetBy, Tunables};
use sf_world::{Anchor, AnchorId, AnchorRole, Budgets, Location, TickInput, WorldspaceId};
use sf_world_bevy::{Streaming, StreamingConfig};

use crate::corridor::CORRIDOR_FAR_RETRY_S;
use crate::corridor_tests::{FlatFloor, GROUND, H, RoomGround, filter, loc, table, ws, wpos, xyz};
use crate::rebuild::{
    REBUILD_BUSY, REBUILD_ENABLED, REBUILD_MAX_SWAPS, REBUILD_RETRIES, REBUILD_RETRY_S, REBUILD_WORKERS, REBUILD_WORKERS_LOADING,
};
use crate::residency::{RING_LOAD_M, RING_READS_IN_FLIGHT, RING_UNLOAD_M};
use crate::*;

pub(crate) const TILE: f32 = 8.0;
pub(crate) const TILES_X: i32 = 7;
/// Longer than any of this takes, on any machine.
pub(crate) const PATIENCE: Duration = Duration::from_secs(60);

struct Strip;

impl NavGeometrySource for Strip {
    fn regions(&self, at: &WorldspaceId) -> Vec<NavRegion> {
        #[allow(clippy::cast_precision_loss, reason = "a few tiles")]
        let max = Vec2::new(TILES_X as f32 * TILE - 0.1, TILE - 0.1);
        let region = NavRegion { region: 0, origin: WorldPos::ORIGIN, min: Vec2::ZERO, max };
        if *at == ws() { vec![region] } else { Vec::new() }
    }

    fn tile_input(&self, _: &mut RunCx<'_>, _: &WorldspaceId, _: &AgentClass, _: &NavTileBounds) -> Result<NavTileSource, BakeError> {
        #[allow(clippy::cast_precision_loss, reason = "a few tiles")]
        let end = TILES_X as f32 * TILE;
        let mut src = NavTileSource::default();
        src.input.verts = vec![Vec3::ZERO, Vec3::new(0.0, 0.0, TILE), Vec3::new(end, 0.0, TILE), Vec3::new(end, 0.0, 0.0)];
        src.input.tris = vec![[0, 1, 2], [0, 2, 3]];
        src.input.tri_areas = vec![GROUND; 2];
        Ok(src)
    }

    fn links(&self, _: &mut RunCx<'_>, _: &WorldspaceId) -> Result<NavLinks, BakeError> {
        Ok(NavLinks::default())
    }
}

/// 0.2 m voxels, 40 per tile: 8 m tiles.
pub(crate) fn cfg() -> BuildConfig {
    let class = AgentClass { id: H, radius: 0.3, height: 1.8, max_climb: 0.4, max_slope_deg: 45.0, can_swim: false, links: LinkRules::NONE };
    BuildConfig { class, cell_size: 0.2, cell_height: 0.1, tile_cells: 40, detail_spacing: 1.2, detail_error: 0.1 }
}

pub(crate) fn nav() -> NavBake {
    let backend = RecastBackend::new(RecastConfig::new(vec![cfg()])).unwrap();
    NavBake::new(Arc::new(Strip), Arc::new(backend), NavBakeConfig { classes: vec![cfg()], areas: table(), backend_tag: BAKE_TAG.into() }).unwrap()
}

pub(crate) fn layout() -> RingLayout {
    RingLayout {
        classes: vec![ClassTiling::of(&cfg())],
        regions: BTreeMap::default(),
        default_regions: vec![RegionFrame { region: 0, origin: WorldPos::ORIGIN }],
    }
}

pub(crate) fn key(x: i32) -> TileKey {
    TileKey { ws: ws(), class: H, region: 0, x, z: 0 }
}

/// A bake in a temporary folder that made only the tiles `xs`.
pub(crate) struct Bake {
    dir: tempfile::TempDir,
    pub manifest: Arc<Manifest>,
}

impl Bake {
    pub fn of(xs: impl IntoIterator<Item = i32>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut baker = Baker::new(Store::open(dir.path().join("bake")).unwrap(), Arc::new(NoInputs));
        nav().register(&mut baker);
        let keys: Vec<_> = xs.into_iter().map(|x| ProductKey::new(TILES, tile_subject(&key(x)))).collect();
        assert_eq!(baker.bake(&keys).failures().count(), 0);
        Self { manifest: Arc::new(baker.manifest()), dir }
    }

    pub fn store(&self) -> Store {
        Store::open(self.dir.path().join("bake")).unwrap()
    }

    /// A builder of the rest, on the live store every one of this bake's shares.
    pub fn shop(&self) -> Arc<Shop> {
        let baker = Baker::new(Store::open(self.dir.path().join("live")).unwrap(), Arc::new(NoInputs));
        let builder = TileBuilder::new(baker, nav(), (self.manifest.clone(), self.store()));
        Arc::new(Shop { builder, desk: Mutex::default(), wake: Condvar::new() })
    }
}

#[derive(Default)]
pub(crate) struct Desk {
    /// Tiles whose build doesn't go on until they are taken out.
    pub held: BTreeSet<i32>,
    /// Tiles that fail, and tiles that panic.
    pub broken: BTreeSet<i32>,
    cursed: BTreeSet<i32>,
    pub never: bool,
    /// The disk doesn't answer.
    pub deaf: bool,
    /// Tiles that take a tenth of a second.
    slow: BTreeSet<i32>,
    pub asked: Vec<i32>,
    pub built: Vec<i32>,
    under_way: usize,
    /// The most under way at once.
    pub most: usize,
}

pub(crate) struct Shop {
    builder: TileBuilder,
    desk: Mutex<Desk>,
    wake: Condvar,
}

impl Shop {
    pub fn set<R>(&self, f: impl FnOnce(&mut Desk) -> R) -> R {
        let r = f(&mut self.desk.lock().unwrap());
        self.wake.notify_all();
        r
    }

    pub fn hold(&self, xs: impl IntoIterator<Item = i32>) {
        self.set(|d| d.held.extend(xs));
    }

    pub fn release(&self) {
        self.set(|d| d.held.clear());
    }

    /// Waits, apart from any frame, until the desk is so.
    fn wait(&self, what: &str, so: impl Fn(&Desk) -> bool) {
        let desk = self.desk.lock().unwrap();
        let (_desk, late) = self.wake.wait_timeout_while(desk, PATIENCE, |d| !so(d)).unwrap();
        assert!(!late.timed_out(), "never: {what}");
    }
}

impl LiveTiles for Shop {
    fn exists(&self, key: &TileKey) -> bool {
        self.builder.exists(key)
    }

    fn make(&self, key: &TileKey) -> Result<MadeTile, NoTile> {
        self.set(|d| {
            d.asked.push(key.x);
            d.under_way += 1;
            d.most = d.most.max(d.under_way);
        });
        let desk = self.desk.lock().unwrap();
        let desk = self.wake.wait_while(desk, |d| d.held.contains(&key.x)).unwrap();
        let (broken, cursed, slow) = (desk.broken.contains(&key.x), desk.cursed.contains(&key.x), desk.slow.contains(&key.x));
        let (never, deaf) = (desk.never, desk.deaf);
        drop(desk);
        if slow {
            std::thread::sleep(Duration::from_millis(100));
        }
        let made = if never {
            Err(NoTile::Never("another version".into()))
        } else if deaf {
            Err(NoTile::Later("no answer".into()))
        } else if broken {
            Err(NoTile::Failed("made to fail".into()))
        } else {
            self.builder.make(key)
        };
        self.set(|d| {
            d.under_way -= 1;
            if made.as_ref().is_ok_and(|m| m.built) {
                d.built.push(key.x);
            }
        });
        assert!(!cursed, "made to panic");
        made
    }
}

/// An app with the ring over `bake`, a `shop` for the rest, and a player at `player`.
pub(crate) struct Rig {
    pub app: App,
    now: f64,
    pub player: Location,
    /// Every frame is one of a loading screen.
    pub loading: bool,
}

impl Rig {
    pub fn new(bake: &Bake, shop: &Arc<Shop>, player: Location) -> Self {
        let mut app = App::new();
        let frame = Duration::from_secs_f64(1.0 / 60.0);
        app.add_plugins((MinimalPlugins, ConsolePlugin, SfControllerPlugin::<RoomGround>::default(), NavPlugin, NavQueryPlugin, NavCorridorPlugin))
            .add_plugins(NavRingPlugin {
                store: bake.store(),
                manifest: bake.manifest.clone(),
                layout: layout(),
                live: Some(shop.clone()),
            })
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
            .insert_resource(RoomGround { terrain: TerrainProbe(FlatFloor), statics: StaticWorld::new(WorldPos::ORIGIN) })
            .insert_resource(NavMeshes(Box::new(RecastBackend::new(RecastConfig::new(vec![cfg()])).unwrap())));
        // A debug build's timings split no frame.
        let mut config = StreamingConfig::default();
        config.scheduler.budgets = Budgets { activate_ms: 1e6, deactivate_ms: 1e6, ..Budgets::default() };
        app.insert_resource(Streaming::new(config));
        let mut rig = Self { app, now: 0.0, player, loading: false };
        rig.tune(&RING_LOAD_M, 64.0);
        rig.tune(&RING_UNLOAD_M, 72.0);
        rig
    }

    pub fn tune<T: sf_tunables::Type + Sync>(&mut self, def: &Def<T>, value: T) {
        let mut t = self.app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(def).unwrap();
        t.write(id, value, SetBy::CommandLine).unwrap();
    }

    pub fn frame(&mut self) {
        self.now += 1.0 / 60.0;
        let anchors = [Anchor::new(AnchorId(0), AnchorRole::Gameplay, self.player.clone())];
        let mut streaming = self.app.world_mut().resource_mut::<Streaming>();
        let scheduler = streaming.scheduler_mut();
        scheduler.update(&TickInput { now: self.now, anchors: &anchors });
        if self.loading {
            scheduler.begin_burst();
        }
        self.app.update();
    }

    /// Frames until `so`.
    pub fn until(&mut self, what: &str, so: impl Fn(&App) -> bool) {
        let started = Instant::now();
        while !so(&self.app) {
            assert!(started.elapsed() < PATIENCE, "never: {what}; {:?}", self.stats());
            self.frame();
            // Lets the other threads on: on one core a busy loop would starve them.
            std::thread::yield_now();
        }
    }

    pub fn stats(&self) -> RingStats {
        self.app.world().resource::<BakedNavRing>().stats()
    }

    pub fn threads(&self) -> Option<u32> {
        self.app.world().resource::<BakedNavRing>().build_threads()
    }

    /// Every tile the player's ring wants was read, and `held` of the missing ones are left.
    pub fn queued(&mut self, held: usize) {
        self.until("the queue", |app| {
            let ring = app.world().resource::<BakedNavRing>();
            let s = ring.stats();
            s.pending == 0 && s.waiting + s.building == held && ring.ring().counts(None).unbaked > 0
        });
    }
}

pub(crate) fn resident(app: &App) -> Vec<i32> {
    let tiles = app.world().resource::<NavMeshes>().0.tile_summaries();
    tiles.iter().map(|t| t.key.x).collect::<BTreeSet<_>>().into_iter().collect()
}

pub(crate) fn all_resident(app: &App) -> bool {
    resident(app).len() == usize::try_from(TILES_X).unwrap()
}

pub(crate) fn state(app: &App, x: i32) -> Option<TileState> {
    app.world().resource::<BakedNavRing>().ring().state(&key(x))
}

#[test]
fn a_person_stands_at_the_last_tile_until_the_rest_is_built_and_then_arrives() {
    let bake = Bake::of(0..2);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.queued(5);
    let mut nav = NavCorridor::new(ActorKey(1), H, ws(), 2.2).with_filter(filter());
    nav.set_goal(loc(50.0, 0.0, 4.0));
    let body = Mover::new(wpos(4.0, 0.0, 4.0), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let person = rig.app.world_mut().spawn((body, MoveIntent::default(), nav)).id();
    let x = move |app: &App| xyz(app.world().get::<Mover>(person).unwrap().loco.position).x;
    let nav = move |app: &App| app.world().get::<NavCorridor>(person).unwrap().clone();

    rig.until("a path to the edge of the built tiles", |app| nav(app).falls_short().is_some());
    // It ends within `ai.nav.query.edge_radius_m` (4 m) of the last tile's border at x = 16.
    rig.until("the edge", |app| x(app) > 11.5);
    let mut stood = Vec::new();
    for _ in 0..4 {
        for _ in 0..60 {
            rig.frame();
        }
        stood.push(x(&rig.app));
    }
    assert!(stood[3] < 16.0 && stood[3] - stood[2] < 0.05, "stands at the edge, second by second: {stood:?}");
    assert!(!nav(&rig.app).is_arrived());

    shop.release();
    rig.until("the goal", |app| nav(app).is_arrived());
    assert!((x(&rig.app) - 50.0).abs() < 1.0, "x {}", x(&rig.app));
}

/// A walker at `from` on its way to `to`.
fn walker(rig: &mut Rig, from: f32, to: f32) -> Entity {
    let mut nav = NavCorridor::new(ActorKey(1), H, ws(), 2.2).with_filter(filter());
    nav.set_goal(loc(to, 0.0, 4.0));
    let body = Mover::new(wpos(from, 0.0, 4.0), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    rig.app.world_mut().spawn((body, MoveIntent::default(), nav)).id()
}

fn nav_of(app: &App, walker: Entity) -> &NavCorridor {
    app.world().get::<NavCorridor>(walker).unwrap()
}

/// Path searches asked for so far.
fn searches(app: &mut App) -> u64 {
    app.world_mut().resource_mut::<NavQueries>().totals().requests
}

#[test]
fn a_way_that_ends_at_a_tile_being_built_is_not_yet_until_the_build_ends() {
    let bake = Bake::of([0, 3]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.queued(5);
    let person = walker(&mut rig, 4.0, 28.0);
    rig.until("a path to the hole", |app| nav_of(app, person).falls_short().is_some());
    for _ in 0..300 {
        rig.frame();
        let nav = nav_of(&rig.app, person);
        assert!(nav.awaits_tiles() && nav.failed.is_none());
    }
    // The next tiles can't be built: no way after all.
    shop.set(|d| {
        d.broken.extend([1, 2]);
        d.held.retain(|x| *x > 2);
    });
    rig.until("the failed builds", |app| [1, 2].iter().all(|x| state(app, *x) == Some(TileState::Failed)));
    rig.until("the answer", |app| !nav_of(app, person).awaits_tiles());
    assert!(nav_of(&rig.app, person).falls_short().is_some(), "it falls short for good");
}

#[test]
fn a_body_on_a_tile_being_built_has_not_failed_yet() {
    for fails in [false, true] {
        let bake = Bake::of([1]);
        let shop = bake.shop();
        shop.hold(0..TILES_X);
        shop.set(|d| d.broken.extend(fails.then_some(0)));
        let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
        rig.queued(6);
        let person = walker(&mut rig, 4.0, 12.0);
        rig.until("the answer", |app| nav_of(app, person).awaits_tiles());
        let asked = searches(&mut rig.app);
        for _ in 0..100 {
            rig.frame();
            assert_eq!(nav_of(&rig.app, person).failed, None);
        }
        assert_eq!(searches(&mut rig.app), asked, "it waits, it doesn't ask");
        shop.release();
        if fails {
            rig.until("the refusal", |app| nav_of(app, person).failed.is_some() && !nav_of(app, person).awaits_tiles());
        } else {
            rig.until("the goal", |app| nav_of(app, person).is_arrived());
        }
    }
}

#[test]
fn a_tile_that_never_comes_is_not_waited_for() {
    let bake = Bake::of(0..TILES_X);
    let shop = bake.shop();
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.until("every tile", all_resident);
    // Past the end of the world, and past the ring.
    for goal in [60.0, 500.0] {
        let person = walker(&mut rig, 50.0, goal);
        rig.until("a path to the end of the world", |app| nav_of(app, person).falls_short().is_some());
        assert!(!nav_of(&rig.app, person).awaits_tiles());
        rig.app.world_mut().despawn(person);
    }
}

#[test]
fn a_tile_that_comes_in_far_from_the_end_of_a_short_way_asks_for_no_path() {
    let bake = Bake::of([0, 3]);
    let shop = bake.shop();
    shop.hold([1, 4, 5, 6]);
    shop.set(|d| d.broken.insert(2));
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    // Its turn to ask for a far change comes in none of these frames.
    rig.tune(&CORRIDOR_FAR_RETRY_S, 600.0);
    // The queue's first thread stays at tile 1.
    rig.tune(&REBUILD_WORKERS, 2);
    rig.until("the refused tile", |app| state(app, 2) == Some(TileState::Failed));
    let person = walker(&mut rig, 7.0, 28.0);
    rig.until("a path to the hole", |app| nav_of(app, person).falls_short().is_some());
    for _ in 0..60 {
        rig.frame();
    }
    let asked = searches(&mut rig.app);
    shop.set(|d| d.held.retain(|x| *x == 1));
    rig.until("the far tiles", |app| resident(app) == [0, 3, 4, 5, 6]);
    for _ in 0..60 {
        rig.frame();
    }
    assert_eq!(searches(&mut rig.app), asked, "no search for a far tile");
    shop.release();
    rig.until("the near tile", |app| state(app, 1) == Some(TileState::Resident));
    for _ in 0..60 {
        rig.frame();
    }
    assert!(searches(&mut rig.app) > asked, "one for a near one");
}

#[test]
fn the_nearest_tile_is_built_first_where_the_player_is_now() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.queued(7);
    // Whatever was read first is under way; the player goes to the other end meanwhile.
    rig.player = loc(52.0, 0.0, 4.0);
    for _ in 0..3 {
        rig.frame();
    }
    shop.release();
    rig.until("every tile", all_resident);
    let asked = shop.set(|d| d.asked.clone());
    let rest: Vec<i32> = (0..TILES_X).rev().filter(|x| *x != asked[0]).collect();
    assert_eq!(asked[1..], rest[..], "after tile {}", asked[0]);
}

#[test]
fn two_neighbours_join_whichever_comes_first() {
    for (first, second) in [(2, 3), (3, 2)] {
        let bake = Bake::of([0, 1, 4, 5, 6]);
        let shop = bake.shop();
        shop.hold([2, 3]);
        let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
        rig.tune(&REBUILD_WORKERS, 2);
        rig.queued(2);
        shop.set(|d| d.held.remove(&first));
        rig.until("the first", |app| state(app, first) == Some(TileState::Resident));
        assert_eq!(state(&rig.app, second), Some(TileState::Building));
        shop.release();
        rig.until("the second", all_resident);
        for (from, to) in [(4.0, 50.0), (50.0, 4.0)] {
            let q = PathQuery::new(H, loc(from, 0.0, 4.0), Goal::Point(loc(to, 0.0, 4.0)), filter());
            let path = rig.app.world().resource::<NavMeshes>().0.find_path_now(q).unwrap();
            assert_eq!(path.status, PathStatus::Complete, "{from} to {to}, {first} first");
        }
    }
}

#[test]
fn an_app_that_ends_in_the_middle_waits_for_nobody_and_the_next_builds_the_rest() {
    let bake = Bake::of([0]);
    let shop = bake.shop();
    shop.hold(4..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.until("the first ones", |app| resident(app) == [0, 1, 2, 3]);
    rig.queued(3);
    shop.wait("the next under way", |d| d.under_way == 1);
    // Its build can't end before the app has: this returns only if nobody waits for it.
    drop(rig);
    assert_eq!(shop.set(|d| d.under_way), 1);
    shop.release();
    shop.wait("the build under way is finished and kept", |d| d.under_way == 0);
    let before: BTreeSet<i32> = shop.set(|d| d.built.iter().copied().collect());
    assert_eq!(before, BTreeSet::from([1, 2, 3, 4]), "none after the app's end");

    let shop = bake.shop();
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.until("every tile", all_resident);
    let after: BTreeSet<i32> = shop.set(|d| d.built.iter().copied().collect());
    assert_eq!((after, rig.stats().built), (BTreeSet::from([5, 6]), 2));

    // And a third builds none.
    let shop = bake.shop();
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.until("every tile", all_resident);
    assert_eq!((shop.set(|d| d.built.len()), rig.stats().built), (0, 0));
}

#[test]
fn a_slow_build_holds_neither_the_frame_nor_the_reads() {
    let bake = Bake::of([5, 6]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    // One read at a time: a build that kept its slot would keep the far tiles out.
    rig.tune(&RING_READS_IN_FLIGHT, 1);
    rig.until("the far tiles", |app| resident(app) == [5, 6]);
    rig.queued(5);
    for _ in 0..200 {
        rig.frame();
    }
    let s = rig.stats();
    assert_eq!((s.building, s.waiting, s.built, s.resident), (1, 4, 0, 2), "{s:?}");
    assert_eq!(state(&rig.app, 0), Some(TileState::Building));
    let line = NavStats::of(rig.app.world()).line();
    assert!(line.contains(" 4 waiting, 1 building, 0 built, 0 failed,"), "{line}");
    shop.release();
    rig.until("every tile", all_resident);
}

#[test]
fn a_tile_that_fails_is_left_and_the_others_are_built() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.set(|d| (d.broken, d.cursed) = (BTreeSet::from([2]), BTreeSet::from([3])));
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.until("all but two", |app| resident(app) == [0, 1, 4, 5, 6] && app.world().resource::<BakedNavRing>().stats().failed == 2);
    for _ in 0..100 {
        rig.frame();
    }
    rig.until("the thread's end", |app| app.world().resource::<BakedNavRing>().build_threads() == Some(0));
    assert_eq!(shop.set(|d| d.asked.len()), 7, "no tile is asked for twice");
    assert_eq!([2, 3].map(|x| state(&rig.app, x)), [Some(TileState::Failed); 2]);
}

#[test]
fn a_bake_nothing_can_be_built_over_is_as_one_without_a_builder() {
    let bake = Bake::of([0]);
    let shop = bake.shop();
    shop.set(|d| d.never = true);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.until("the answer", |app| (1..TILES_X).all(|x| state(app, x) == Some(TileState::Unbaked)));
    assert_eq!(resident(&rig.app), [0]);
    let asked = shop.set(|d| d.asked.len());
    // Away and back: the holes are holes at once.
    rig.player = loc(1000.0, 0.0, 4.0);
    rig.until("away", |app| resident(app).is_empty());
    rig.player = loc(4.0, 0.0, 4.0);
    rig.until("back", |app| (1..TILES_X).all(|x| state(app, x) == Some(TileState::Unbaked)));
    assert_eq!(shop.set(|d| d.asked.len()), asked);
}

#[test]
fn a_tile_dropped_while_it_waits_is_not_built() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.queued(7);
    rig.player = loc(1000.0, 0.0, 4.0);
    rig.until("an empty queue", |app| app.world().resource::<BakedNavRing>().stats().waiting == 0);
    shop.release();
    rig.until("the thread's end", |app| app.world().resource::<BakedNavRing>().build_threads() == Some(0));
    assert_eq!(shop.set(|d| (d.asked.len(), d.built.len())), (1, 1), "the one under way is finished and kept");
    for _ in 0..10 {
        rig.frame();
    }
    assert!(resident(&rig.app).is_empty(), "and not added");
    // Back again: that one is there already.
    rig.player = loc(4.0, 0.0, 4.0);
    rig.until("every tile", all_resident);
    assert_eq!(shop.set(|d| d.built.len()), 7);
}

#[test]
fn a_complete_bake_starts_no_thread() {
    let bake = Bake::of(0..TILES_X);
    let shop = bake.shop();
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.until("every tile", all_resident);
    rig.queued(0);
    assert_eq!((rig.threads(), shop.set(|d| d.asked.len())), (None, 0));
}

#[test]
fn the_number_of_builders_is_a_tunable_and_another_one_while_loading() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    let running = |n: usize| move |app: &App| app.world().resource::<BakedNavRing>().stats().building == n;
    rig.queued(7);
    assert_eq!((rig.stats().building, rig.threads()), (1, Some(1)), "the default");
    rig.tune(&REBUILD_WORKERS, 3);
    rig.until("three", running(3));
    rig.tune(&REBUILD_WORKERS_LOADING, 5);
    rig.loading = true;
    rig.until("five while loading", running(5));
    rig.loading = false;
    rig.tune(&REBUILD_WORKERS, 1);
    rig.frame();
    shop.set(|d| d.most = 0);
    shop.release();
    rig.until("every tile", all_resident);
    rig.until("the threads' end", |app| app.world().resource::<BakedNavRing>().build_threads() == Some(0));
    assert_eq!(shop.set(|d| d.asked.len()), 7);
}

#[test]
fn the_rest_after_a_build_is_a_tunable() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.set(|d| d.slow = (0..TILES_X).collect());
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    // A hundredth of the time: ten seconds of rest after a tenth of a second.
    rig.tune(&REBUILD_BUSY, 10);
    rig.until("one tile", |app| resident(app).len() == 1);
    for _ in 0..20 {
        rig.frame();
    }
    let s = rig.stats();
    assert_eq!((shop.set(|d| d.asked.len()), s.waiting, s.building), (1, 6, 0), "it rests");
    let woken = Instant::now();
    rig.tune(&REBUILD_BUSY, 1000);
    rig.until("every tile", all_resident);
    assert!(woken.elapsed() < Duration::from_secs(30), "six rests of ten seconds are not slept through");
}

#[test]
fn the_tiles_added_per_frame_are_a_tunable() {
    for (set, per_frame) in [(None, vec![4, 7]), (Some(1), (1..=7).collect()), (Some(32), vec![7])] {
        let bake = Bake::of([]);
        let shop = bake.shop();
        shop.hold(0..TILES_X);
        let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
        rig.tune(&REBUILD_BUSY, 1000);
        if let Some(n) = set {
            rig.tune(&REBUILD_MAX_SWAPS, n);
        }
        rig.queued(7);
        // Every tile is built while no frame runs; the thread ends once it handed over the last.
        shop.release();
        let started = Instant::now();
        while rig.threads() != Some(0) {
            assert!(started.elapsed() < PATIENCE);
            std::thread::yield_now();
        }
        let mut seen = Vec::new();
        let mut worst = 0.0_f32;
        while !all_resident(&rig.app) {
            let before = resident(&rig.app).len();
            rig.frame();
            let now = resident(&rig.app).len();
            seen.push(now);
            #[allow(clippy::cast_precision_loss, reason = "a few tiles")]
            let each = rig.stats().last_ms / (now - before).max(1) as f32;
            worst = worst.max(each);
        }
        assert_eq!(seen, per_frame, "ai.nav.rebuild.max_swaps {set:?}");
        println!("the frame's share per added tile: {worst:.3} ms at most ({set:?} per frame)");
    }
}

#[test]
fn a_question_taken_back_on_its_way_is_asked_again() {
    let bake = Bake::of([1]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.queued(6);
    let person = walker(&mut rig, 4.0, 12.0);
    rig.until("the answer", |app| nav_of(app, person).awaits_tiles());
    // The next tick no other tile comes in: only this one's news counts.
    shop.set(|d| d.held.remove(&0));
    let asked = searches(&mut rig.app);
    while searches(&mut rig.app) == asked {
        rig.frame();
        std::thread::yield_now();
    }
    // Before the reply the body sleeps for a moment.
    rig.app.world_mut().entity_mut(person).insert(sf_controller_bevy::Dormant);
    rig.frame();
    rig.app.world_mut().entity_mut(person).remove::<sf_controller_bevy::Dormant>();
    rig.until("the goal", |app| nav_of(app, person).is_arrived());
}

fn all_are(app: &App, xs: impl IntoIterator<Item = i32>, what: TileState) -> bool {
    xs.into_iter().all(|x| state(app, x) == Some(what))
}

#[test]
fn the_switch_makes_missing_tiles_holes_and_has_them_built_when_it_is_on_again() {
    let bake = Bake::of([0, 6]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    // Off before anything was read: no thread at all.
    rig.tune(&REBUILD_ENABLED, false);
    rig.until("holes", |app| all_are(app, 1..6, TileState::Unbaked));
    assert_eq!((rig.threads(), shop.set(|d| d.asked.len())), (None, 0));
    let person = walker(&mut rig, 4.0, 50.0);
    rig.until("a path to the hole", |app| nav_of(app, person).falls_short().is_some());
    assert!(!nav_of(&rig.app, person).awaits_tiles(), "nobody waits at a hole");

    rig.tune(&REBUILD_ENABLED, true);
    rig.until("a build", |app| all_are(app, 1..6, TileState::Building));
    rig.until("the wait", |app| nav_of(app, person).awaits_tiles());
    shop.wait("one under way", |d| d.under_way == 1);

    // Off in the middle: the one under way is finished and kept, not added; nobody waits.
    rig.tune(&REBUILD_ENABLED, false);
    rig.until("holes again", |app| all_are(app, 1..6, TileState::Unbaked));
    rig.until("no wait", |app| !nav_of(app, person).awaits_tiles());
    shop.release();
    rig.until("the thread's end", |app| app.world().resource::<BakedNavRing>().build_threads() == Some(0));
    for _ in 0..10 {
        rig.frame();
    }
    assert_eq!((resident(&rig.app), shop.set(|d| d.asked.len())), (vec![0, 6], 1));

    rig.tune(&REBUILD_ENABLED, true);
    rig.until("every tile", all_resident);
    rig.until("the goal", |app| nav_of(app, person).is_arrived());
    assert_eq!(shop.set(|d| d.asked.len()), 5, "each once");
}

#[test]
fn a_hole_the_player_left_while_the_switch_was_off_is_not_built() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.tune(&REBUILD_ENABLED, false);
    rig.until("holes", |app| all_are(app, 0..TILES_X, TileState::Unbaked));
    rig.player = loc(1000.0, 0.0, 4.0);
    rig.until("away", |app| state(app, 0).is_none());
    rig.tune(&REBUILD_ENABLED, true);
    for _ in 0..60 {
        rig.frame();
    }
    assert_eq!((rig.threads(), shop.set(|d| d.asked.len())), (None, 0));
}

#[test]
fn a_disk_that_does_not_answer_for_a_while_costs_no_tile() {
    let bake = Bake::of([0]);
    let shop = bake.shop();
    shop.set(|d| d.deaf = true);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.tune(&REBUILD_RETRY_S, 0.1);
    rig.until("three tries", |_| shop.set(|d| d.asked.len()) >= 3);
    assert!(all_are(&rig.app, 1..TILES_X, TileState::Building), "still to come");
    shop.set(|d| d.deaf = false);
    rig.until("every tile", all_resident);
}

#[test]
fn the_rest_after_a_fault_is_a_tunable_and_everybodys() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.set(|d| d.deaf = true);
    shop.hold(0..TILES_X);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.tune(&REBUILD_WORKERS, 3);
    // Those under way together are one fault: a limit of one doesn't end it.
    rig.tune(&REBUILD_RETRIES, 1);
    rig.tune(&REBUILD_RETRY_S, 60.0);
    rig.until("three under way", |app| app.world().resource::<BakedNavRing>().stats().building == 3);
    shop.release();
    shop.wait("three faults", |d| d.under_way == 0);
    for _ in 0..200 {
        rig.frame();
        std::thread::sleep(Duration::from_millis(1));
    }
    let s = rig.stats();
    assert_eq!((shop.set(|d| d.asked.len()), s.building, s.waiting), (3, 0, 7), "all rest, all wait");
    shop.set(|d| d.deaf = false);
    rig.tune(&REBUILD_RETRY_S, 0.1);
    let woken = Instant::now();
    rig.until("every tile", all_resident);
    assert!(woken.elapsed() < Duration::from_secs(30), "the minute is not slept through");
}

#[test]
fn faults_in_a_row_are_lasting_in_the_end() {
    let bake = Bake::of([0]);
    let shop = bake.shop();
    shop.set(|d| d.deaf = true);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.tune(&REBUILD_RETRY_S, 0.1);
    rig.tune(&REBUILD_RETRIES, 2);
    rig.until("holes", |app| all_are(app, 1..TILES_X, TileState::Unbaked));
    assert_eq!(shop.set(|d| d.asked.len()), 3, "one try and two more");
}

#[test]
fn a_tile_left_behind_during_a_fault_is_not_asked_for_again() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.set(|d| d.deaf = true);
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    rig.tune(&REBUILD_RETRY_S, 0.5);
    rig.until("a fault", |_| shop.set(|d| !d.asked.is_empty() && d.under_way == 0));
    rig.player = loc(1000.0, 0.0, 4.0);
    rig.until("away", |app| state(app, 0).is_none() && app.world().resource::<BakedNavRing>().stats().waiting == 0);
    rig.until("the thread's end", |app| app.world().resource::<BakedNavRing>().build_threads() == Some(0));
    let asked = shop.set(|d| d.asked.len());
    for _ in 0..100 {
        rig.frame();
    }
    assert_eq!((shop.set(|d| d.asked.len()), rig.stats().waiting), (asked, 0));
}

#[test]
fn a_build_that_fails_is_rested_from_too() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.set(|d| (d.slow, d.broken) = ((0..TILES_X).collect(), (0..TILES_X).collect()));
    let mut rig = Rig::new(&bake, &shop, loc(4.0, 0.0, 4.0));
    // A hundredth of the time: ten seconds of rest after a tenth of a second.
    rig.tune(&REBUILD_BUSY, 10);
    rig.until("one refusal", |app| app.world().resource::<BakedNavRing>().stats().failed == 1);
    for _ in 0..20 {
        rig.frame();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((shop.set(|d| d.asked.len()), rig.stats().waiting), (1, 6), "it rests");
}
