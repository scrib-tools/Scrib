//! Tiles built one by one over a finished bake are the bake's own: a made-up room, and a made-up shore with a house, a door,
//! ground, water and open sea. The later process has the store and nothing else: no steps for what the tiles read.

use std::path::{Path, PathBuf};
use std::time::Instant;

use sf_bake::{Digest, Manifest, NoInputs, Store};
use sf_nav::TileKey;
use sf_nav_bake::{TILES, TileBuilder, TileStatus, tile_subject as nav_tile_subject};
use sf_terrain::{BlockBounds, EncodedHeights, HeightTile, TileProduct};

use super::live::{CannotBuild, tile_builder};
use super::tests::{DOOR_MODEL, FLOOR, FakeCollision, WALL, bounds_of, placed, rule_files, world, ws};
use super::*;

pub(super) fn shore() -> WorldspaceId {
    WorldspaceId::new("Test Shore")
}

/// A fake `terrain.tile`: ground that falls from +2 m to -2 m over its 256 m along X, so it goes under water at 0.
pub(super) struct FakeTerrain;

impl Step for FakeTerrain {
    fn id(&self) -> &'static str {
        TILE_STEP
    }
    fn version(&self) -> u32 {
        1
    }
    fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let (_, coord) = parse_tile_subject(subject).unwrap();
        let mut tile = HeightTile::flat(coord, 0.0);
        #[allow(clippy::cast_precision_loss, reason = "513 samples")]
        for j in 0..sf_terrain::TILE_SAMPLES {
            for i in 0..sf_terrain::TILE_SAMPLES {
                tile.set(i, j, 2.0 - 4.0 * i as f32 / sf_terrain::TILE_QUADS as f32);
            }
        }
        let product = TileProduct { coord, bounds: BlockBounds::of(&tile), heights: EncodedHeights::F32(tile.heights), layers: None, tint: None };
        Ok(product.to_bytes())
    }
}

/// Where the shore's made-up things stand.
pub(super) struct Shore {
    pub water: f32,
    /// The house's distance along Z: moved by a mod.
    pub house: f32,
}

pub(super) const SHORE: Shore = Shore { water: 0.0, house: 0.0 };

/// The room and the shore. The ground ends at x 128 m; the extent goes on over open sea.
pub(super) fn both(s: &Shore) -> Arc<NavWorld> {
    let mut out = world();
    let at = Vec3::new(-20.0, 1.0, s.house);
    let placements = [
        placed(11, FLOOR, PlacementClass::Static, at),
        placed(12, WALL, PlacementClass::Static, at),
        placed(13, DOOR_MODEL, PlacementClass::Door, at + Vec3::new(10.0, 0.0, 10.0)),
    ];
    let terrain = BTreeSet::from([(0, 0)]);
    let input = SpaceInput {
        extent: Some((Vec2::new(-40.0, -15.0), Vec2::new(200.0, 50.0))),
        water: Some(s.water),
        placements: placements.iter().collect(),
        terrain: &terrain,
        nodes: Vec::new(),
    };
    out.spaces.insert(shore(), NavSpace::build(&shore(), input, &bounds_of).unwrap());
    Arc::new(out)
}

struct Dirs(tempfile::TempDir);

impl Dirs {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn bake(&self) -> PathBuf {
        self.0.path().join("bake")
    }
    fn live(&self) -> PathBuf {
        self.bake().join(live::LIVE_DIR)
    }
}

/// The game's navmesh pass over `world`, as the bake runs it; its products and what it did.
fn bake(dir: &Path, world: Arc<NavWorld>) -> (Arc<Manifest>, NavReport) {
    bake_with(dir, world, None)
}

fn bake_with(dir: &Path, world: Arc<NavWorld>, moves: Option<LinkMoves>) -> (Arc<Manifest>, NavReport) {
    let mut baker = Baker::new(Store::open(dir).unwrap(), Arc::new(NoInputs));
    baker.register(FakeCollision).register(FakeTerrain);
    let mut db = RecordDb::new();
    assert_eq!(base_agents(&mut db), Vec::<String>::new());
    let setup = NavSetup { moves, routes: route_build_rules(&Tunables::default()), start_radius: None };
    let report = bake_nav_of(&mut baker, &db, world, setup, Instant::now());
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    (Arc::new(baker.manifest()), report)
}

/// The bake as it is once it prepares no tile ahead.
fn without_tiles(products: &Manifest) -> Arc<Manifest> {
    let mut products = products.clone();
    products.products.retain(|k, _| k.step != TILES);
    Arc::new(products)
}

fn open(dirs: &Dirs, products: &Arc<Manifest>) -> TileBuilder {
    tile_builder(products.clone(), Store::open(dirs.bake()).unwrap(), Store::open(dirs.live()).unwrap()).unwrap()
}

/// Every tile, both worldspaces.
fn keys(builder: &TileBuilder) -> Vec<TileKey> {
    let of = |ws| builder.bake().tile_keys(&ws, HUMANOID);
    let (room, shore) = (of(ws()), of(shore()));
    assert!(room.len() >= 4 && shore.len() >= 40, "{} and {}", room.len(), shore.len());
    [room, shore].concat()
}

fn offline(products: &Manifest, key: &TileKey) -> Digest {
    products.get(TILES, &nav_tile_subject(key)).unwrap_or_else(|| panic!("the bake has {key:?}"))
}

#[test]
fn every_tile_built_later_is_the_bakes_and_the_second_time_a_hit() {
    let dirs = Dirs::new();
    let (whole, _) = bake(&dirs.bake(), both(&SHORE));
    let products = without_tiles(&whole);
    let t = Instant::now();
    let builder = open(&dirs, &products);
    println!("opening the builder: {:.2} ms", ms(t.elapsed()));
    let mut keys = keys(&builder);
    // Any order: the last first.
    keys.reverse();
    let (mut empty, mut spent, mut slowest) = (0, Duration::ZERO, Duration::ZERO);
    for key in &keys {
        assert_eq!(builder.status(key), TileStatus::Unbuilt);
        let t = Instant::now();
        let tile = builder.tile(key).unwrap();
        let took = t.elapsed();
        (spent, slowest) = (spent + took, slowest.max(took));
        assert!(tile.built);
        assert_eq!(tile.digest, offline(&whole, key), "{key:?}");
        assert_eq!(Digest::of(&tile.bytes), tile.digest);
        let status = if tile.bytes.is_empty() { TileStatus::Empty } else { TileStatus::Ready };
        assert_eq!(builder.status(key), status);
        empty += usize::from(tile.bytes.is_empty());
    }
    let n = u32::try_from(keys.len()).unwrap();
    println!("{n} tiles, {empty} empty: {:.2} ms a tile on one thread, the slowest {:.2} ms", ms(spent / n), ms(slowest));
    assert!(empty > 0 && empty < keys.len(), "some of the shore is open sea");
    let doors = |k: &TileKey| sf_nav::BakedTile::decode(&builder.tile(k).unwrap().bytes).unwrap().is_some_and(|t| !t.doors.is_empty());
    for place in [ws(), shore()] {
        assert!(keys.iter().filter(|k| k.ws == place).any(doors), "{place:?} has its doorway");
    }

    let again = open(&dirs, &products);
    let t = Instant::now();
    for key in &keys {
        assert_ne!(again.status(key), TileStatus::Unbuilt);
        let tile = again.tile(key).unwrap();
        assert_eq!((tile.built, tile.digest), (false, offline(&whole, key)));
    }
    println!("a tile already built: {:.2} ms", ms(t.elapsed() / n));
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

#[test]
fn four_threads_at_once_build_the_same_tiles() {
    let dirs = Dirs::new();
    let (whole, _) = bake(&dirs.bake(), both(&SHORE));
    let builder = open(&dirs, &without_tiles(&whole));
    let keys = keys(&builder);
    let (builder, whole, keys) = (&builder, &whole, &keys);
    std::thread::scope(|s| {
        for first in 0..4 {
            s.spawn(move || {
                // Each starts elsewhere and does them all, so the same tile is asked for at once too.
                for key in keys.iter().cycle().skip(first * keys.len() / 4).take(keys.len()) {
                    assert_eq!(builder.tile(key).unwrap().digest, offline(whole, key), "{key:?}");
                }
            });
        }
    });
}

#[test]
fn a_changed_cell_or_other_water_gives_new_tiles() {
    let dirs = Dirs::new();
    let (first, _) = bake(&dirs.bake(), both(&SHORE));
    let builder = open(&dirs, &without_tiles(&first));
    let keys = keys(&builder);
    for key in &keys {
        builder.tile(key).unwrap();
    }

    // The house 10 m further: its cells are others, the room and the tiles far along the shore are not.
    let (moved, _) = bake(&dirs.bake(), both(&Shore { house: 10.0, ..SHORE }));
    let builder = open(&dirs, &without_tiles(&moved));
    let built: Vec<bool> = keys
        .iter()
        .map(|k| {
            let tile = builder.tile(k).unwrap();
            assert_eq!(tile.digest, offline(&moved, k), "{k:?}");
            tile.built
        })
        .collect();
    assert!(built.iter().any(|b| *b) && built.iter().any(|b| !*b), "{built:?}");
    assert!(keys.iter().any(|k| offline(&first, k) != offline(&moved, k)));
    assert!(keys.iter().zip(&built).all(|(k, b)| k.ws == shore() || !b), "the room is as it was");

    // Deeper water, in a bake of its own (the finished one's tiles do not follow the water: their step does not record it).
    let deep = Dirs::new();
    let (deeper, _) = bake(&deep.bake(), both(&Shore { water: 1.5, ..SHORE }));
    let live = Store::open(dirs.live()).unwrap();
    let builder = tile_builder(without_tiles(&deeper), Store::open(deep.bake()).unwrap(), live).unwrap();
    for key in &keys {
        let tile = builder.tile(key).unwrap();
        assert_eq!((tile.built, tile.digest), (key.ws == shore(), offline(&deeper, key)), "{key:?}");
    }
}

#[test]
fn stopped_half_way_only_the_rest_is_built() {
    let dirs = Dirs::new();
    let (whole, _) = bake(&dirs.bake(), both(&SHORE));
    let products = without_tiles(&whole);
    let builder = open(&dirs, &products);
    let keys = keys(&builder);
    let half = keys.len() / 2;
    for key in &keys[..half] {
        builder.tile(key).unwrap();
    }
    // Dead in the middle of the next one: half a record at the log's end, half a file beside the objects.
    drop(builder);
    let log = dirs.live().join("traces.log");
    let mut bytes = std::fs::read(&log).unwrap();
    let whole_log = bytes.len();
    bytes.extend_from_within(8..60);
    std::fs::write(&log, bytes).unwrap();
    std::fs::create_dir_all(dirs.live().join("objects/00")).unwrap();
    std::fs::write(dirs.live().join("objects/00/half.1-1.tmp"), b"half").unwrap();

    let builder = open(&dirs, &products);
    let built: Vec<bool> = keys.iter().map(|k| builder.tile(k).unwrap().built).collect();
    assert_eq!(built, (0..keys.len()).map(|i| i >= half).collect::<Vec<_>>());
    assert!(std::fs::metadata(&log).unwrap().len() > whole_log as u64);
    assert!(keys.iter().all(|k| builder.tile(k).unwrap().digest == offline(&whole, k)));
}

/// The bake's settings are the bake's: links switched on for it alone are in the tiles built later.
#[test]
fn a_bake_with_links_gives_tiles_with_links() {
    let dirs = Dirs::new();
    let mut t = Tunables::default();
    t.register_all(sf_nav_bake::links::TUNABLES).unwrap();
    let moves = LinkMoves::new(&rule_files(&sf_action::TRAVERSAL_RULES), &t).unwrap();
    let (plain, _) = bake(&dirs.bake(), both(&SHORE));
    let (linked, _) = bake_with(&dirs.bake(), both(&SHORE), Some(moves));
    let builder = open(&dirs, &without_tiles(&linked));
    let keys = keys(&builder);
    assert!(keys.iter().all(|k| builder.tile(k).unwrap().digest == offline(&linked, k)));
    assert!(keys.iter().any(|k| offline(&plain, k) != offline(&linked, k)), "some tile has a link");
}

#[test]
fn a_bake_with_its_tiles_builds_nothing_and_every_cell_is_in_it() {
    let dirs = Dirs::new();
    let land = both(&SHORE);
    let (whole, _) = bake(&dirs.bake(), land.clone());
    let builder = open(&dirs, &whole);
    assert!(keys(&builder).iter().all(|k| !builder.tile(k).unwrap().built));
    for key in land.cell_keys() {
        assert!(whole.products.contains_key(&key), "{key}");
    }
    for (ws, space) in &land.spaces {
        assert!(space.cells.keys().all(|c| whole.get(CELL_STEP, &cell_subject(ws, *c)).is_some()));
    }
}

/// What a bake of the build before this one stored: the same tiles, no `mw.nav.space`, only the cells a tile read.
fn older_bake(dir: &Path, world: Arc<NavWorld>) -> Arc<Manifest> {
    let mut baker = Baker::new(Store::open(dir).unwrap(), Arc::new(NoInputs));
    baker.register(FakeCollision).register(FakeTerrain);
    let source = Arc::new(MwNavSource::new(world));
    source.register(&mut baker);
    let backend = sf_nav_recast::RecastBackend::new(sf_nav_recast::RecastConfig::new(base_classes())).unwrap();
    let cfg = NavBakeConfig { classes: base_classes(), areas: areas(), backend_tag: sf_nav_recast::BAKE_TAG.into() };
    let bake = NavBake::new(source, Arc::new(backend), cfg).unwrap();
    bake.register(&mut baker);
    assert_eq!(baker.bake(&bake.products(&[ws(), shore()])).failures().count(), 0);
    Arc::new(baker.manifest())
}

#[test]
fn an_older_bake_is_refused_by_name_and_its_tiles_stay_hits() {
    let dirs = Dirs::new();
    let old = older_bake(&dirs.bake(), both(&SHORE));
    let refused = |products: &Arc<Manifest>| {
        tile_builder(products.clone(), Store::open(dirs.bake()).unwrap(), Store::open(dirs.live()).unwrap()).err().expect("refused")
    };
    let error = refused(&old);
    assert!(matches!(error, CannotBuild::OlderBake { missing: SPACE_STEP }));
    assert!(error.to_string().contains("cannot build") && error.to_string().contains(SPACE_STEP), "{error}");

    // The next bake over it makes no tile again, and then it can.
    let (new, report) = bake(&dirs.bake(), both(&SHORE));
    let [humanoid] = &report.classes[..] else { panic!("{:?}", report.classes) };
    assert_eq!((humanoid.stats.built, humanoid.stats.hits as usize), (0, humanoid.tiles));
    let builder = open(&dirs, &new);
    assert!(keys(&builder).iter().all(|k| offline(&old, k) == offline(&new, k)));

    // Damaged, or of another version: also named.
    let with = |step: &str, subject: &str, bytes: &[u8]| {
        let mut products = (*new).clone();
        let digest = Store::open(dirs.bake()).unwrap().put(bytes, true).unwrap();
        products.products.insert(ProductKey::new(step, subject), digest);
        refused(&Arc::new(products))
    };
    assert!(matches!(with(SPACE_STEP, "Test Shore", &[99, 0]), CannotBuild::OtherVersion { .. }));
    // The layout before this one, with this very navmesh's name: not read as if it were of now.
    let before = postcard::to_stdvec(&(live::FORMAT - 1, sf_nav_recast::BAKE_TAG, base_classes())).unwrap();
    assert!(matches!(with(AGENTS_STEP, AGENTS_SUBJECT, &before), CannotBuild::OtherVersion { bake } if bake.contains("another layout")));
    let other = postcard::to_stdvec(&(live::FORMAT, "another navmesh", Vec::<BuildConfig>::new())).unwrap();
    assert!(matches!(with(AGENTS_STEP, AGENTS_SUBJECT, &other), CannotBuild::OtherVersion { bake } if bake == "another navmesh"));
    let mut none = (*new).clone();
    none.products.retain(|k, _| k.step != AGENTS_STEP);
    assert!(matches!(refused(&Arc::new(none)), CannotBuild::OlderBake { missing: AGENTS_STEP }));
}

#[test]
fn a_damaged_worldspace_loses_its_own_tiles_only_and_one_that_does_not_read_passes() {
    let dirs = Dirs::new();
    let (whole, _) = bake(&dirs.bake(), both(&SHORE));
    let key = ProductKey::new(SPACE_STEP, shore().as_str());
    let store = Store::open(dirs.bake()).unwrap();
    let hex = whole.products[&key].hex();
    let file = dirs.bake().join("objects").join(&hex[..2]).join(&hex[2..]);
    let good = std::fs::read(&file).unwrap();
    let products = without_tiles(&whole);

    for bytes in [None, Some(&b"?"[..]), Some(&[0][..])] {
        std::fs::remove_file(&file).unwrap();
        if let Some(b) = bytes {
            std::fs::write(&file, b).unwrap();
        }
        let why = live::space_of(&products, &store, &shore()).unwrap_err();
        assert!(matches!(why, CannotBuild::Damaged { .. }) && !why.passes(), "{why}");
        let builder = open(&dirs, &products);
        let rooms = builder.bake().tile_keys(&ws(), HUMANOID);
        assert!(builder.bake().tile_keys(&shore(), HUMANOID).is_empty() && !rooms.is_empty());
        assert_eq!(builder.tile(&rooms[0]).unwrap().digest, offline(&whole, &rooms[0]));
        std::fs::write(&file, b"").unwrap();
    }
    // A folder in its place opens as no file does: not gone, not other bytes.
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    let opened = |live: Store| tile_builder(products.clone(), store.clone(), live);
    assert!(opened(Store::open(dirs.live()).unwrap()).err().is_some_and(|e| e.passes()));
    std::fs::remove_dir(&file).unwrap();
    std::fs::write(&file, good).unwrap();
    assert!(opened(Store::open(dirs.live()).unwrap()).is_ok());
}
