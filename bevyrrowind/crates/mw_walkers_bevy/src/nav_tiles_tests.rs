//! The game's navmesh over made-up bakes with and without their tiles: a room and a yard of a slab each, baked by the game's
//! own navmesh pass, streamed by the scheduler the test ticks by hand.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy_app::App;
use bevy_math::{Quat, Vec3};
use mw_bake::nav::live::{AGENTS_STEP, AGENTS_SUBJECT, CannotBuild, LIVE_DIR, SPACE_STEP, other_tiles};
use mw_bake::nav::{CELL_STEP, HUMANOID, NavSetup, NavSpace, NavWorld, SpaceInput, bake_nav_of, build_configs};
use sf_bake::{BakeError, Baker, Manifest, NoInputs, ProductKey, RunCx, Step, Store};
use sf_controller::steps::COLLISION_COOK;
use sf_controller::{CollisionMesh, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_nav::agents::AgentDef;
use sf_nav::{BuildConfig, TileKey, TileState};
use sf_nav_bake::{TILES, route_build_rules, tile_subject};
use sf_nav_bevy::rebuild::{LiveTiles, NoTile};
use sf_nav_bevy::residency::RING_LOAD_M;
use sf_nav_bevy::{BakedNavRing, NavMeshes, RingStats};
use sf_records::{RecordDb, RecordId};
use sf_tunables_bevy::{SetBy, Tunables};
use sf_vfs::VfsPath;
use sf_world::{
    Anchor, AnchorId, AnchorRole, Budgets, Location, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, TickInput, WorldspaceId,
};
use sf_world_bevy::{Streaming, StreamingConfig};

use crate::nav_tiles::GameTiles;

const SLAB: &str = "meshes/slab.nif";
const SIDE: f32 = 30.0;
/// Longer than any of this takes, on any machine.
const PATIENCE: Duration = Duration::from_secs(120);

fn room() -> WorldspaceId {
    WorldspaceId::new("Made Up Room")
}

fn yard() -> WorldspaceId {
    WorldspaceId::new("Made Up Yard")
}

/// A flat slab, as `collision.cook` gives it.
struct Slab;

impl Step for Slab {
    fn id(&self) -> &'static str {
        COLLISION_COOK
    }
    fn version(&self) -> u32 {
        1
    }
    fn run(&self, _: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let positions = vec![[0.0, 0.0, 0.0], [0.0, 0.0, SIDE], [SIDE, 0.0, SIDE], [SIDE, 0.0, 0.0]];
        Ok(CollisionMesh { positions, triangles: vec![[0, 1, 2], [0, 2, 3]], surfaces: vec![SurfaceId::default(); 2] }.to_bytes())
    }
}

fn space(ws: &WorldspaceId) -> NavSpace {
    let slab = Placement {
        id: PlacementId(1),
        base: RecordRef::new("STAT", "slab"),
        model: Some(VfsPath::new(SLAB).unwrap()),
        transform: WorldTransform { pos: WorldPos::ORIGIN, rotation: Quat::IDENTITY, scale: Vec3::ONE },
        class: PlacementClass::Static,
        flags: PlacementFlags::empty(),
    };
    let terrain = BTreeSet::new();
    let input = SpaceInput { extent: None, water: None, placements: vec![&slab], terrain: &terrain, nodes: Vec::new() };
    NavSpace::build(ws, input, &|_| Some((Vec3::ZERO, Vec3::new(SIDE, 0.0, SIDE)))).unwrap()
}

/// The records of the bake and the game: one walking agent with 12 m tiles.
fn records() -> RecordDb {
    records_with(40)
}

/// Those with `tile_cells` to a tile.
fn records_with(tile_cells: u16) -> RecordDb {
    records_of(&[(HUMANOID, tile_cells)])
}

/// One agent each, with its cells to a tile.
fn records_of(agents: &[(sf_nav::AgentClassId, u16)]) -> RecordDb {
    let mut db = RecordDb::new();
    sf_nav::agents::register_kinds(&mut db).unwrap();
    let source = db.add_source("made up", &[]);
    let (radius, height, max_climb) = (0.3, 1.8, 0.4);
    let (cell_size, cell_height) = (0.3, 0.1);
    for &(sf_nav::AgentClassId(class), tile_cells) in agents {
        let def = AgentDef { class, radius, height, max_climb, max_slope_deg: None, can_swim: false, links: false, cell_size, cell_height, tile_cells, detail_spacing: 1.8, detail_error: 0.1 };
        db.define(source, RecordId::new(&format!("walker{class}")), def).unwrap();
    }
    db
}

fn agents_now() -> Vec<BuildConfig> {
    build_configs(&mw_bake::nav::agents(Some(&records())).list, None)
}

struct Bake {
    dir: tempfile::TempDir,
    whole: Arc<Manifest>,
}

impl Bake {
    fn new() -> Self {
        Self::of(&records())
    }

    fn of(records: &RecordDb) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(NoInputs));
        baker.register(Slab);
        let world = NavWorld::new(BTreeMap::from([(room(), space(&room())), (yard(), space(&yard()))]), 0.9);
        let routes = route_build_rules(&sf_tunables_bevy::sf_tunables::Tunables::default());
        let setup = NavSetup { moves: None, routes, start_radius: None };
        let report = bake_nav_of(&mut baker, records, Arc::new(world), setup, Instant::now());
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        Self { dir, whole: Arc::new(baker.manifest()) }
    }

    fn store(&self) -> Store {
        Store::open(self.dir.path()).unwrap()
    }

    /// The bake without what `gone` says.
    fn without(&self, gone: impl Fn(&ProductKey) -> bool) -> Arc<Manifest> {
        let mut m = (*self.whole).clone();
        m.products.retain(|k, _| !gone(k));
        Arc::new(m)
    }

    fn live(&self) -> std::path::PathBuf {
        self.dir.path().join(LIVE_DIR)
    }
}

fn is_tile(k: &ProductKey) -> bool {
    k.step == TILES
}

/// The game's navmesh, with a player in the middle of `ws`.
struct Game {
    app: App,
    now: f64,
    player: Location,
}

impl Game {
    fn new(bake: &Bake, products: &Arc<Manifest>, ws: WorldspaceId) -> Self {
        Self::with(bake, products, ws, &records())
    }

    /// With the records `now`.
    fn with(bake: &Bake, products: &Arc<Manifest>, ws: WorldspaceId, now: &RecordDb) -> Self {
        let mut app = App::new();
        app.add_plugins((
            bevy_app::TaskPoolPlugin::default(),
            bevy_time::TimePlugin,
            sf_tunables_bevy::TunablesPlugin,
            sf_console_bevy::ConsolePlugin,
        ));
        crate::nav::add(&mut app, bake.store(), products.clone(), Some(now));
        let mut config = StreamingConfig::default();
        // A debug build's timings split no frame.
        config.scheduler.budgets = Budgets { activate_ms: 1e6, deactivate_ms: 1e6, ..Budgets::default() };
        app.insert_resource(Streaming::new(config));
        let mut game = Self { app, now: 0.0, player: Location::new(ws, WorldPos::from_f64(bevy_math::DVec3::new(15.0, 0.0, 15.0))) };
        if game.has_navmesh() {
            let mut t = game.app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&RING_LOAD_M).unwrap();
            t.write(id, 60.0, SetBy::CommandLine).unwrap();
        }
        game
    }

    fn has_navmesh(&self) -> bool {
        self.app.world().contains_resource::<NavMeshes>()
    }

    fn stats(&self) -> RingStats {
        self.app.world().resource::<BakedNavRing>().stats()
    }

    fn frame(&mut self) {
        self.now += 1.0 / 60.0;
        let anchors = [Anchor::new(AnchorId(0), AnchorRole::Gameplay, self.player.clone())];
        self.app.world_mut().resource_mut::<Streaming>().scheduler_mut().update(&TickInput { now: self.now, anchors: &anchors });
        self.app.update();
        std::thread::yield_now();
    }

    /// Frames until every tile around the player is settled.
    fn settle(&mut self) -> RingStats {
        let started = Instant::now();
        loop {
            self.frame();
            let s = self.stats();
            if s.resident + s.empty + s.unbaked + s.failed > 0 && s.pending + s.waiting + s.building == 0 && self.building() == 0 {
                return s;
            }
            assert!(started.elapsed() < PATIENCE, "never settled: {s:?}");
        }
    }

    fn building(&self) -> usize {
        self.app.world().resource::<BakedNavRing>().ring().counts(None).building
    }

    fn resident(&self) -> Vec<TileKey> {
        let mut keys: Vec<_> = self.app.world().resource::<NavMeshes>().0.tile_summaries().into_iter().map(|t| t.key).collect();
        keys.sort();
        keys
    }
}

#[test]
fn over_a_whole_bake_nothing_is_built_and_nothing_opened() {
    let bake = Bake::new();
    for ws in [room(), yard()] {
        let mut game = Game::new(&bake, &bake.whole, ws);
        let s = game.settle();
        assert!(s.resident >= 4 && s.unbaked > 0 && s.failed == 0 && s.built == 0, "holes outside the room, no tile of it: {s:?}");
    }
    assert!(!bake.live().exists());

    // The same asked directly: every place outside the room is no tile, and that takes no builder.
    let tiles = GameTiles::new(bake.whole.clone(), bake.store(), &agents_now()).unwrap();
    let at = |ws: &WorldspaceId, x, z| TileKey { ws: ws.clone(), class: HUMANOID, region: 0, x, z };
    for x in -9..9 {
        for z in -9..9 {
            let baked = bake.whole.get(TILES, &tile_subject(&at(&room(), x, z))).is_some();
            assert_eq!(tiles.exists(&at(&room(), x, z)), baked, "{x} {z}");
            assert!(!tiles.exists(&at(&WorldspaceId::new("Nowhere"), x, z)));
        }
    }
    assert!(!tiles.exists(&TileKey { class: sf_nav::AgentClassId(6), ..at(&room(), 0, 0) }), "an agent the bake never had");
    assert!(!tiles.opened());
}

#[test]
fn a_bake_without_tiles_gets_its_navmesh_while_the_game_runs() {
    let bake = Bake::new();
    let mut whole = Game::new(&bake, &bake.whole, room());
    let offline = whole.settle();
    let products = bake.without(is_tile);
    let mut game = Game::new(&bake, &products, room());
    assert!(game.has_navmesh());
    let s = game.settle();
    assert_eq!((s.resident, s.empty, s.unbaked, s.failed), (offline.resident, offline.empty, offline.unbaked, 0));
    assert_eq!(s.built, (s.resident + s.empty) as u64);
    assert_eq!(game.resident(), whole.resident());

    // The next run has them.
    let mut again = Game::new(&bake, &products, room());
    let s = again.settle();
    assert_eq!((s.resident, s.built), (offline.resident, 0));
}

#[test]
fn a_bake_that_cannot_be_built_on_runs_as_before() {
    let bake = Bake::new();
    let refused = |m: &Arc<Manifest>| GameTiles::new(m.clone(), bake.store(), &agents_now()).err().expect("refused").to_string();

    // An older one with holes: they stay. Without any tile: no navmesh.
    let hole = tile_subject(&TileKey { ws: room(), class: HUMANOID, region: 0, x: 0, z: 0 });
    for step in [SPACE_STEP, AGENTS_STEP] {
        let old = bake.without(|k| k.step == step || k.subject == hole);
        assert!(refused(&old).contains(step), "{}", refused(&old));
        let mut game = Game::new(&bake, &old, room());
        let s = game.settle();
        assert!(s.resident >= 3 && s.built == 0 && s.failed == 0, "{s:?}");
        let ring = game.app.world().resource::<BakedNavRing>().ring();
        assert_eq!(ring.state(&TileKey { ws: room(), class: HUMANOID, region: 0, x: 0, z: 0 }), Some(TileState::Unbaked));
        assert!(!Game::new(&bake, &bake.without(|k| k.step == step || is_tile(k)), room()).has_navmesh());
    }
    assert!(!Game::new(&bake, &bake.without(|k| is_tile(k) || k.step == SPACE_STEP || k.step == CELL_STEP), room()).has_navmesh());
    assert!(!bake.live().exists());
}

#[test]
fn a_damaged_worldspace_keeps_its_holes_and_the_others_are_built() {
    let bake = Bake::new();
    let mut m = (*bake.without(is_tile)).clone();
    let space = ProductKey::new(SPACE_STEP, room().as_str());
    // Its layout's number and nothing after it.
    let stored = bake.store().get(&m.products[&space]).unwrap();
    let garbage = bake.store().put(&stored[..1], true).unwrap();
    m.products.insert(space, garbage);
    let m = Arc::new(m);
    let mut game = Game::new(&bake, &m, room());
    let s = game.settle();
    assert!(s.unbaked > 0 && s.resident + s.failed == 0 && s.built == 0, "{s:?}");
    let tiles = GameTiles::new(m.clone(), bake.store(), &agents_now()).unwrap();
    let key = TileKey { ws: room(), class: HUMANOID, region: 0, x: 0, z: 0 };
    assert!(!tiles.exists(&key));
    assert_eq!(tiles.make(&key), Err(NoTile::Nowhere));
    let s = Game::new(&bake, &m, yard()).settle();
    assert!(s.resident >= 4 && s.built >= 4, "{s:?}");
}

/// The bake's disk doesn't answer when the first tile is asked for: later it does, and nothing is lost.
#[test]
fn a_builder_that_does_not_open_at_first_opens_later() {
    let bake = Bake::new();
    let m = bake.without(is_tile);
    let key = TileKey { ws: room(), class: HUMANOID, region: 0, x: 0, z: 0 };
    // Of the room itself and of another worldspace; and the folder the tiles are kept in.
    let file_of = |ws: WorldspaceId| {
        let hex = m.products[&ProductKey::new(SPACE_STEP, ws.as_str())].hex();
        bake.dir.path().join("objects").join(&hex[..2]).join(&hex[2..])
    };
    for (n, file) in [file_of(room()), file_of(yard()), bake.live()].into_iter().enumerate() {
        let tiles = GameTiles::new(m.clone(), bake.store(), &agents_now()).unwrap();
        let away = bake.dir.path().join("away");
        let is_live = n == 2;
        if is_live {
            let _ = std::fs::remove_dir_all(&file);
            std::fs::write(&file, b"a file where the folder goes").unwrap();
        } else {
            std::fs::rename(&file, &away).unwrap();
            std::fs::create_dir(&file).unwrap();
        }
        assert!(tiles.exists(&key), "{n}: who knows");
        for _ in 0..2 {
            assert!(matches!(tiles.make(&key), Err(NoTile::Later(_))), "{n}: {:?}", tiles.make(&key));
        }
        assert!(!tiles.opened());
        if is_live {
            std::fs::remove_file(&file).unwrap();
        } else {
            std::fs::remove_dir(&file).unwrap();
            std::fs::rename(&away, &file).unwrap();
        }
        assert!(tiles.make(&key).is_ok_and(|t| !t.bytes.is_empty()), "{n}");
    }
}

#[test]
fn agents_with_other_tiles_than_the_bake_build_nothing() {
    let bake = Bake::new();
    let mut now = agents_now();
    assert!(other_tiles(&bake.whole, &bake.store(), &now).is_empty());
    now[0].tile_cells /= 2;
    let others = other_tiles(&bake.whole, &bake.store(), &now);
    assert!(others.len() == 1 && others[0].agent == HUMANOID && others[0].to_string().contains("bake again"), "{others:?}");

    // Nor are the bake's own tiles read into a mesh of the other size.
    for products in [bake.whole.clone(), bake.without(is_tile)] {
        assert!(!Game::with(&bake, &products, room(), &records_with(20)).has_navmesh());
    }
    assert!(Game::with(&bake, &bake.whole, room(), &records_with(40)).has_navmesh());
}

/// Two agents, one of them cut otherwise since the bake: the other keeps its navmesh, tiles built later included.
#[test]
fn an_agent_with_other_tiles_loses_its_own_navmesh_only() {
    let small = sf_nav::AgentClassId(HUMANOID.0 + 1);
    let bake = Bake::of(&records_of(&[(HUMANOID, 40), (small, 40)]));
    for products in [bake.whole.clone(), bake.without(is_tile)] {
        let classes = |now: &RecordDb| {
            let mut game = Game::with(&bake, &products, room(), now);
            let s = game.settle();
            assert_eq!(s.failed, 0);
            game.resident().iter().map(|k| k.class).collect::<BTreeSet<_>>()
        };
        assert_eq!(classes(&records_of(&[(HUMANOID, 40), (small, 40)])), BTreeSet::from([HUMANOID, small]));
        assert_eq!(classes(&records_of(&[(HUMANOID, 20), (small, 40)])), BTreeSet::from([small]));
        assert_eq!(classes(&records_of(&[(HUMANOID, 40), (small, 20)])), BTreeSet::from([HUMANOID]));
        assert!(!Game::with(&bake, &products, room(), &records_of(&[(HUMANOID, 20), (small, 20)])).has_navmesh());
    }
}

#[test]
fn a_bake_of_another_navmesh_version_is_refused_and_its_own_tiles_are_read() {
    let bake = Bake::new();
    let hole = tile_subject(&TileKey { ws: room(), class: HUMANOID, region: 0, x: 0, z: 0 });
    let mut m = (*bake.without(|k| k.subject == hole)).clone();
    // The product as it is stored, but for the version's name.
    let agents = ProductKey::new(AGENTS_STEP, AGENTS_SUBJECT);
    let mut stored = bake.store().get(&m.products[&agents]).unwrap();
    let version = sf_nav_recast::BAKE_TAG.as_bytes();
    let at = stored.windows(version.len()).position(|w| w == version).expect("the version is in it");
    stored[at] = b'X';
    m.products.insert(agents, bake.store().put(&stored, true).unwrap());
    let m = Arc::new(m);

    let refused = |now: &[BuildConfig]| GameTiles::new(m.clone(), bake.store(), now).err().expect("refused");
    let mut now = agents_now();
    let why = refused(&now);
    assert!(matches!(&why, CannotBuild::OtherVersion { bake } if bake.starts_with('X')), "{why}");
    let s = Game::new(&bake, &m, room()).settle();
    assert!(s.resident >= 3 && s.built == 0 && s.failed == 0, "{s:?}");
    // Its size is looked at all the same: such tiles are of no use at all.
    now[0].tile_cells /= 2;
    assert_eq!(other_tiles(&m, &bake.store(), &now).len(), 1);
    assert!(!Game::with(&bake, &m, room(), &records_with(20)).has_navmesh());
}
