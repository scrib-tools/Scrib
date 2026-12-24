//! Ground too deep to walk to is left out of the tiles: the shore, the swim surface and what stands on the seabed are as they
//! were with it. A made-up coast: hills that go under water at x 0 and down past the limit, a slab sunk below it, and a pier.

use sf_bake::Store;
use sf_nav::{Goal, NavBackend, PathQuery, PathResult, PathStatus, QueryFilter, TileGeometry, TileKey};
use sf_nav_bake::{TILES, tile_subject as nav_tile_subject};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_terrain::{BlockBounds, EncodedHeights, HeightTile, TileProduct};

use super::tests::{FLOOR, FakeCollision, NoInputs, WALL, bounds_of, meshes, placed, rule_files, ws};
use super::*;

/// The swim level of a body 1.8 m high under water at 0 (1.71 m under it), and the depth from which ground is left out.
const SWIM: f32 = -0.5 * 1.8 * (0.9 + 1.0);
const LIMIT: f32 = SWIM - 1.8;
/// The sunken slab, 20 m square: its place and the height of its top.
const DECK: Vec3 = Vec3::new(50.0, -7.0, 10.0);
/// Tiles of 19.2 m, from the hills to the open sea.
const TILES_X: std::ops::Range<i32> = -2..5;
const TILES_Z: std::ops::Range<i32> = 0..2;

/// Falls 1 m in 5 with bumps of up to 1.2 m, so the limit's line winds and has islands: +8 m at x -40, -19 at 95.
fn height(x: f32, z: f32) -> f32 {
    -0.2 * x + 0.8 * (0.45 * x).sin() * (0.3 * z).cos() + 0.4 * (1.3 * x + 0.9 * z).sin()
}

fn ground() -> HeightTile {
    let mut tile = HeightTile::flat(TileCoord::new(0, 0, 0), 0.0);
    let origin = WorldPos::ORIGIN.delta_f32(tile.coord.origin());
    #[allow(clippy::cast_precision_loss, reason = "513 samples")]
    for j in 0..sf_terrain::TILE_SAMPLES {
        for i in 0..sf_terrain::TILE_SAMPLES {
            tile.set(i, j, height(origin.x + i as f32 * TERRAIN_SPACING, origin.z + j as f32 * TERRAIN_SPACING));
        }
    }
    tile
}

struct Coast;

impl Step for Coast {
    fn id(&self) -> &'static str {
        TILE_STEP
    }
    fn version(&self) -> u32 {
        1
    }
    fn run(&self, _: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let tile = ground();
        let product = TileProduct {
            coord: tile.coord,
            bounds: BlockBounds::of(&tile),
            heights: EncodedHeights::F32(tile.heights),
            layers: None,
            tint: None,
        };
        Ok(product.to_bytes())
    }
}

/// The slab under water and a pier across the shore.
fn things() -> [Placement; 3] {
    [
        placed(1, FLOOR, PlacementClass::Static, DECK),
        // On the slab: a wall with a doorway.
        placed(2, WALL, PlacementClass::Static, DECK),
        placed(3, FLOOR, PlacementClass::Static, Vec3::new(-6.0, 0.6, 12.0)),
    ]
}

fn world() -> Arc<NavWorld> {
    let placements = things();
    let size = base_classes()[0].tile_size();
    #[allow(clippy::cast_precision_loss, reason = "a few tiles")]
    let at = |x: i32, z: i32| Vec2::new(x as f32, z as f32) * size;
    let input = SpaceInput {
        extent: Some((at(TILES_X.start, TILES_Z.start) + 0.1, at(TILES_X.end, TILES_Z.end) - 0.1)),
        water: Some(0.0),
        placements: placements.iter().collect(),
        terrain: &BTreeSet::from([(0, 0)]),
        nodes: Vec::new(),
    };
    let space = NavSpace::build(&ws(), input, &bounds_of).unwrap();
    Arc::new(NavWorld::new(BTreeMap::from([(ws(), space)]), 0.9))
}

fn keys() -> Vec<TileKey> {
    TILES_X.flat_map(|x| TILES_Z.map(move |z| TileKey { ws: ws(), class: HUMANOID, region: REGION, x, z })).collect()
}

/// The tile's input with the ground under `seabed` left out: [`MwNavSource::tile_input`] without its reads.
fn input(ground: &HeightTile, key: &TileKey, cfg: &BuildConfig, seabed: f32) -> TileInput {
    let b = NavTileBounds::of(key, cfg);
    let mut input = TileInput { tile_x: key.x, tile_z: key.z, ..TileInput::default() };
    for p in things() {
        let model = p.model.as_ref().unwrap().as_str();
        push_mesh(&mut input, &meshes()[model], &NavObject::of(&p, model, bounds_of(model).unwrap()), &b);
    }
    assert!(push_terrain(&mut input, ground, &b, seabed));
    push_water(&mut input, &b, SWIM);
    input
}

fn loaded(cfg: &BuildConfig, seabed: f32) -> RecastBackend {
    let mut b = RecastBackend::new(RecastConfig::new(vec![cfg.clone()])).unwrap();
    let ground = ground();
    for key in keys() {
        let blob = b.build_tile(&input(&ground, &key, cfg, seabed), cfg, &areas()).unwrap();
        b.add_tile(key, &blob).unwrap();
    }
    b
}

/// The area and corners of every polygon with a corner over `floor`, in no particular order.
fn over(b: &RecastBackend, floor: f32) -> Vec<(u8, Vec<[i32; 3]>)> {
    #[allow(clippy::cast_possible_truncation, reason = "millimeters of a few tiles")]
    let mm = |v: Vec3| (v * 1000.0).round().to_array().map(|f| f as i32);
    let of = |g: TileGeometry| -> Vec<_> {
        let polys = g.polys.iter().map(|p| (p.state.area.0, p.verts.iter().map(|&i| g.verts[i as usize]).collect::<Vec<_>>()));
        polys.filter(|(_, v)| v.iter().any(|v| v.y > floor)).map(|(a, v)| (a, v.into_iter().map(mm).collect())).collect()
    };
    let mut all: Vec<(u8, Vec<[i32; 3]>)> = keys().iter().flat_map(|k| of(b.tile_geometry(k).unwrap())).collect();
    for (_, corners) in &mut all {
        let first = (0..corners.len()).min_by_key(|&i| corners[i]).unwrap();
        corners.rotate_left(first);
    }
    all.sort();
    all
}

fn path(b: &RecastBackend, from: Vec3, to: Vec3) -> PathResult {
    let at = |p: Vec3| Location::new(ws(), WorldPos::from_f64(p.as_dvec3()));
    b.find_path_now(PathQuery::new(HUMANOID, at(from), Goal::Point(at(to)), QueryFilter::for_class(&areas(), HUMANOID))).unwrap()
}

fn on_ground(x: f32, z: f32) -> Vec3 {
    Vec3::new(x, height(x, z), z)
}

#[test]
fn the_shore_and_the_swim_surface_are_as_they_were_with_the_seabed() {
    let mut t = Tunables::default();
    t.register_all(sf_nav_bake::links::TUNABLES).unwrap();
    let moves = LinkMoves::new(&rule_files(&sf_action::TRAVERSAL_RULES), &t).unwrap();
    for moves in [None, Some(&moves)] {
        let cfg = &build_configs(&agents(None).list, moves)[0];
        let (with, without) = (loaded(cfg, f32::NEG_INFINITY), loaded(cfg, LIMIT));
        let (a, b) = (over(&with, LIMIT + 0.2), over(&without, LIMIT + 0.2));
        assert!([GROUND, WATER].iter().all(|w| a.iter().filter(|p| p.0 == w.0).count() > 20), "{}", a.len());
        assert_eq!(a, b);

        // From the hills into the water, along the shore, and from the pier out to sea.
        for (from, to) in [
            (on_ground(-30.0, 5.0), Vec3::new(40.0, SWIM, 30.0)),
            (Vec3::new(20.0, SWIM, 4.0), on_ground(-20.0, 34.0)),
            (Vec3::new(0.0, 0.6, 20.0), Vec3::new(80.0, SWIM, 8.0)),
        ] {
            let (a, b) = (path(&with, from, to), path(&without, from, to));
            assert_eq!((a.status, b.status), (PathStatus::Complete, PathStatus::Complete), "{from} to {to}");
            assert_eq!((a.waypoints, a.cost.to_bits()), (b.waypoints, b.cost.to_bits()), "{from} to {to}");
        }
        // The links too: none of those over the limit led to the seabed.
        let ground = ground();
        let links = |key: &TileKey, seabed| {
            let found = with.link_report(&input(&ground, key, cfg, seabed), cfg, &areas()).unwrap().links;
            found.into_iter().filter(|l| l.a.y > LIMIT || l.b.y > LIMIT).collect::<Vec<_>>()
        };
        let mut n = 0;
        for key in keys() {
            let kept = links(&key, LIMIT);
            assert_eq!(links(&key, f32::NEG_INFINITY), kept, "{key:?}");
            n += kept.len();
        }
        assert_eq!(n > 0, moves.is_some(), "{n} links");
    }
}

#[test]
fn nothing_is_walkable_below_the_limit_but_what_stands_there() {
    let cfg = &base_classes()[0];
    let deep = |b: &RecastBackend| -> Vec<Vec3> {
        let of = |g: TileGeometry| {
            let ground = g.polys.iter().filter(|p| p.state.area != WATER);
            let middle = |v: &[u32]| {
                #[allow(clippy::cast_precision_loss, reason = "at most 6 corners")]
                let n = v.len() as f32;
                v.iter().map(|&i| g.verts[i as usize]).sum::<Vec3>() / n
            };
            ground.map(|p| middle(&p.verts)).filter(|m| m.y < LIMIT).collect::<Vec<_>>()
        };
        keys().iter().flat_map(|k| of(b.tile_geometry(k).unwrap())).collect()
    };
    let on_deck = |p: &Vec3| {
        let q = *p - DECK;
        (0.0..=20.0).contains(&q.x) && (0.0..=20.0).contains(&q.z) && (-0.1..=0.3).contains(&q.y)
    };
    let (with, without) = (deep(&loaded(cfg, f32::NEG_INFINITY)), deep(&loaded(cfg, LIMIT)));
    assert!(with.iter().filter(|p| !on_deck(p)).count() > 10, "there was a seabed to leave out: {with:?}");
    assert!(!without.is_empty() && without.iter().all(on_deck), "{without:?}");
}

/// The bake's own tiles, read through its cells: the same as above, and the sea is swum in where all of its ground is gone.
#[test]
fn the_open_sea_is_swum_in_and_a_sunken_deck_walked_on() {
    let dir = tempfile::tempdir().unwrap();
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(NoInputs));
    baker.register(FakeCollision).register(Coast);
    let mut db = RecordDb::new();
    assert_eq!(base_agents(&mut db), Vec::<String>::new());
    let setup = NavSetup { moves: None, routes: route_build_rules(&Tunables::default()), start_radius: None };
    let report = bake_nav_of(&mut baker, &db, world(), setup, Instant::now());
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let cfg = &base_classes()[0];
    let mut b = RecastBackend::new(RecastConfig::new(vec![cfg.clone()])).unwrap();
    let ground = ground();
    for key in keys() {
        let bytes = baker.store().get(&baker.product(&ProductKey::new(TILES, nav_tile_subject(&key))).unwrap()).unwrap();
        let blob = sf_nav::BakedTile::decode(&bytes).unwrap().expect("no tile is empty").blob;
        assert!(blob == b.build_tile(&input(&ground, &key, cfg, LIMIT), cfg, &areas()).unwrap(), "{key:?} as gathered here");
        b.add_tile(key, &blob).unwrap();
    }

    // The outermost tile has no ground left: one sheet of water.
    let sea = TileKey { ws: ws(), class: HUMANOID, region: REGION, x: TILES_X.end - 1, z: 0 };
    let bounds = NavTileBounds::of(&sea, cfg);
    let mut left = TileInput::default();
    assert!(push_terrain(&mut left, &ground, &bounds, LIMIT) && left.tris.is_empty(), "ground, and all of it left out");
    let geo = b.tile_geometry(&sea).unwrap();
    assert!(geo.polys.iter().all(|p| p.state.area == WATER));
    let area: f32 = geo.polys.iter().flat_map(|p| p.verts.windows(2).map(|e| (p.verts[0], e[0], e[1]))).map(|(a, u, v)| {
        let at = |i: u32| geo.verts[i as usize].xz();
        0.5 * (at(u) - at(a)).perp_dot(at(v) - at(a)).abs()
    }).sum();
    assert!((area - cfg.tile_size().powi(2)).abs() < 1.0, "{area} m² of water");
    let across = path(&b, Vec3::new(40.0, SWIM, 4.0), Vec3::new(92.0, SWIM, 34.0));
    assert_eq!(across.status, PathStatus::Complete);

    // Along the slab and through its doorway, 7 m down.
    let r = path(&b, DECK + Vec3::new(3.0, 0.0, 4.0), DECK + Vec3::new(16.0, 0.0, 16.0));
    assert_eq!(r.status, PathStatus::Complete);
    let down = |l: &Location| WorldPos::ORIGIN.delta_f32(l.pos).y;
    assert!(r.waypoints.iter().all(|w| (down(w) - DECK.y).abs() < 0.3), "{r:?}");
}

/// The other value, in a record a mod writes: rough ground gets a coarser, smaller tile.
#[test]
fn a_records_height_error_changes_the_tiles() {
    let bytes = |more: &str| {
        let mut db = RecordDb::new();
        assert_eq!(base_agents(&mut db), Vec::<String>::new());
        let source = db.add_source("made up", &[]);
        let outcome = sf_records::apply_record_file(&mut db, source, more, sf_records::RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        let cfg = &build_configs(&agents(Some(&db)).list, None)[0];
        let b = RecastBackend::new(RecastConfig::new(vec![cfg.clone()])).unwrap();
        let ground = ground();
        let tile = |k: &TileKey| b.build_tile(&input(&ground, k, cfg, LIMIT), cfg, &areas()).unwrap().len();
        keys().iter().map(tile).sum::<usize>()
    };
    let shipped = bytes("[]");
    let coarse = bytes(r#"[patch(kind: "sf.nav.agent", id: "humanoid", set: { "detail_error": 0.6 })]"#);
    let sparse = bytes(r#"[patch(kind: "sf.nav.agent", id: "humanoid", set: { "detail_spacing": 3.0 })]"#);
    assert!(coarse < shipped && sparse < shipped, "{shipped} bytes, {coarse} with 0.6 m, {sparse} every 3 m");
}
