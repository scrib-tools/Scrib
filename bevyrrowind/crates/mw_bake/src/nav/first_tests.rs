//! The start's walking tiles before the others, over the made-up shore and room of `live_tests`: the exterior and an attic.

use std::path::Path;
use std::sync::LazyLock;

use sf_bake::{Manifest, NoInputs, Store};
use sf_nav_bake::TILES;
use sf_nav_bake::area::{START_FIRST, START_M, TUNABLES};
use sf_records::RecordFormat;
use tes3::esp::CellFlags;

use super::live::{LIVE_DIR, tile_builder};
use super::live_tests::{FakeTerrain, SHORE, Shore, both, shore};
use super::tests::{FLOOR, FakeCollision, WALL, rule_files, ws};
use super::*;

/// On the shore, 100 m east of the house, a few metres inland.
const OUTSIDE: &str = r#"[define(kind: "mw.start_place", id: "beach", value: (at: Cell(pos: (100.0, -10.0, 0.0)), new_game: true))]"#;
const INSIDE: &str = r#"[define(kind: "mw.start_place", id: "bed", value: (at: Cell(name: "Attic", pos: (1.0, 1.0, 0.0)), new_game: true))]"#;
const NOWHERE: &str = r#"[define(kind: "mw.start_place", id: "lost", value: (at: Cell(name: "Cellar", pos: (0.0, 0.0, 0.0)), new_game: true))]"#;

fn attic() -> WorldspaceId {
    ids::interior("Attic")
}

/// The made-up shore as the exterior, the room as an attic.
fn land(s: &Shore) -> Arc<NavWorld> {
    let mut world = Arc::unwrap_or_clone(both(s));
    for (from, to) in [(ws(), attic()), (shore(), ids::exterior())] {
        let space = world.spaces.remove(&from).unwrap();
        world.spaces.insert(to, space);
    }
    Arc::new(world)
}

fn records(starts: &str) -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    assert_eq!(base_agents(&mut db), Vec::<String>::new());
    mw_world::start::register_kinds(&mut db).unwrap();
    let source = db.add_source("made up", &[]);
    let mut attic = Cell { name: "Attic".into(), ..Cell::default() };
    attic.data.flags = CellFlags::IS_INTERIOR;
    db.define(source, RecordId::new("Attic"), attic).unwrap();
    let outcome = sf_records::apply_record_file(&mut db, source, starts, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    db
}

/// The part before the point.
fn begin(dir: &Path, world: Arc<NavWorld>, starts: &str, start_radius: Option<f32>) -> (Baker, NavReport) {
    let mut baker = Baker::new(Store::open(dir).unwrap(), Arc::new(NoInputs));
    baker.register(FakeCollision).register(FakeTerrain);
    // As the bake does before its navmesh: every model's collision and all of the ground.
    let ground = ProductKey::new(TILE_STEP, tile_subject(&ids::exterior(), TileCoord::new(0, 0, 0)));
    let solid = [FLOOR, WALL].map(|m| ProductKey::new(COLLISION_COOK, m));
    assert_eq!(baker.bake(&[&solid[..], &[ground]].concat()).failures().count(), 0);
    let setup = NavSetup { moves: None, routes: route_build_rules(&Tunables::default()), start_radius };
    let report = bake_nav_of(&mut baker, &records(starts), world, setup, Instant::now());
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    (baker, report)
}

/// The part behind it: the finished bake's products.
fn finish(baker: &Baker, report: &mut NavReport) -> Manifest {
    if let Some(rest) = &report.rest {
        let done = rest.bake(baker);
        report.add(done);
    }
    assert!(report.failures.is_empty() && report.to_come().is_none(), "{report:?}");
    baker.manifest()
}

fn tiles(m: &Manifest) -> BTreeMap<String, sf_bake::Digest> {
    m.products.iter().filter(|(k, _)| k.step == TILES).map(|(k, d)| (k.subject.clone(), *d)).collect()
}

/// An ordinary bake of the shore as it stands, in a store of its own.
static WHOLE: LazyLock<Manifest> = LazyLock::new(|| {
    let dir = tempfile::tempdir().unwrap();
    let (baker, mut report) = begin(dir.path(), land(&SHORE), OUTSIDE, None);
    assert!(report.rest.is_none() && report.classes.iter().all(|c| c.ahead.is_none()), "off: one part, as ever");
    let at_once = baker.manifest();
    assert_eq!(finish(&baker, &mut report), at_once);
    assert_eq!(tiles(&at_once).len(), report.classes.iter().map(|c| c.tiles).sum::<usize>());
    assert!(!report.to_string().contains("before the game may start"), "{report}");
    at_once
});

fn ahead(report: &NavReport) -> (usize, usize) {
    let a = report.classes[0].ahead.expect("the start first");
    (a.near, a.kept)
}

#[test]
fn only_the_starts_tiles_come_first_and_the_end_is_the_ordinary_bake() {
    let all = tiles(&WHOLE).len();
    let mut last = 0;
    for radius in [0.0, 30.0, 60.0] {
        let dir = tempfile::tempdir().unwrap();
        let (baker, mut report) = begin(dir.path(), land(&SHORE), OUTSIDE, Some(radius));
        let first = tiles(&baker.manifest());
        let size = agents(None).list[0].build.tile_size();
        for subject in tiles(&WHOLE).keys() {
            let k = sf_nav_bake::parse_tile_subject(subject).unwrap();
            let near = k.ws == ids::exterior() && sf_nav::ring::tile_distance(Vec2::new(100.0, 10.0), k.x, k.z, size) <= radius;
            assert_eq!(first.contains_key(subject), near, "{subject} at {radius} m");
        }
        assert!(first.len() > last && first.len() < all, "{} of {all} at {radius} m", first.len());
        last = first.len();
        assert_eq!(ahead(&report), (last, 0));
        assert_eq!(report.to_come().unwrap(), format!("{} of {all} walking tiles", all - last));
        // All a tile reads is there, and the routes: only tiles are missing.
        let rest = |m: &Manifest| m.products.iter().filter(|(k, _)| k.step != TILES).map(|(k, d)| (k.clone(), *d)).collect::<Vec<_>>();
        assert_eq!(rest(&baker.manifest()), rest(&WHOLE));

        assert_eq!(finish(&baker, &mut report), *WHOLE);
        assert_eq!((report.classes[0].tiles, report.classes[0].stats.built as usize), (all, all));
        assert!(report.to_string().contains(&format!("{last} of {all} tiles before the game may start")), "{report}");
    }
}

#[test]
fn a_start_indoors_has_its_whole_room_first() {
    let dir = tempfile::tempdir().unwrap();
    let (baker, mut report) = begin(dir.path(), land(&SHORE), INSIDE, Some(0.0));
    let room = |k: &String| k.ends_with(attic().as_str());
    let first: Vec<String> = tiles(&baker.manifest()).into_keys().collect();
    assert!(first.len() >= 4);
    assert_eq!(first, tiles(&WHOLE).into_keys().filter(room).collect::<Vec<_>>());
    assert_eq!(finish(&baker, &mut report), *WHOLE);
}

#[test]
fn no_start_or_one_that_is_nowhere_puts_no_tile_first_and_fails_nothing() {
    for (starts, lost) in [("[]", 0), (NOWHERE, 1)] {
        let dir = tempfile::tempdir().unwrap();
        let (baker, mut report) = begin(dir.path(), land(&SHORE), starts, Some(1000.0));
        assert!(tiles(&baker.manifest()).is_empty());
        assert_eq!((ahead(&report), report.lost_starts.len()), ((0, 0), lost));
        assert_eq!(finish(&baker, &mut report), *WHOLE);
        assert_eq!(report.to_string().contains("Cellar"), lost == 1, "{report}");
    }
}

/// A second bake over a full one: what holds is there at once; what a mod moved is not, and is never offered as it was.
#[test]
fn an_earlier_bake_keeps_its_tiles_but_those_of_a_moved_house() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let (_, full) = begin(dir.path(), land(&SHORE), OUTSIDE, None);
    assert!(full.rest.is_none());
    store.save_manifest("p", &WHOLE).unwrap();
    let all = tiles(&WHOLE);

    let (baker, mut report) = begin(dir.path(), land(&SHORE), OUTSIDE, Some(0.0));
    assert_eq!((baker.manifest(), ahead(&report), report.to_come()), (WHOLE.clone(), (1, all.len() - 1), None));
    assert_eq!((finish(&baker, &mut report), report.classes[0].stats.built), (WHOLE.clone(), 0));

    // The house 10 m on; the start is far from it.
    let moved = Shore { house: 10.0, ..SHORE };
    let (baker, mut report) = begin(dir.path(), land(&moved), OUTSIDE, Some(0.0));
    assert_eq!(report.classes[0].stats.built, 0, "nothing is built to find out what holds");
    store.save_early("p", &baker.manifest(), &crate::early::LATER).unwrap();
    let first = tiles(&store.load_manifest("p").unwrap());
    let now = tiles(&finish(&baker, &mut report));
    let changed = all.keys().filter(|k| all[*k] != now[*k]).count();
    assert!(changed > 0 && first.len() < all.len() && first.len() > all.len() / 4, "{changed} changed, {} kept of {}", first.len(), all.len());
    assert!(first.iter().all(|(k, d)| now[k] == *d), "no old tile hides the change");
    assert!(all.keys().filter(|k| k.ends_with(attic().as_str())).all(|k| first.contains_key(k)), "the room is as it was");
    assert_eq!((now.len(), report.classes[0].stats.built as usize), (all.len(), all.len() - first.len()));
}

/// The game over the products saved at the point, while the bake goes on: each tile it lacks it can build, as the bake will.
#[test]
fn what_is_still_to_come_the_running_game_builds_from_what_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let (baker, mut report) = begin(dir.path(), land(&SHORE), OUTSIDE, Some(30.0));
    let store = baker.store().clone();
    store.save_early("p", &baker.manifest(), &crate::early::LATER).unwrap();
    let saved = Arc::new(store.load_manifest("p").unwrap());
    let builder = tile_builder(saved.clone(), store.clone(), Store::open(dir.path().join(LIVE_DIR)).unwrap()).unwrap();
    for (subject, digest) in tiles(&WHOLE) {
        let tile = builder.tile(&sf_nav_bake::parse_tile_subject(&subject).unwrap()).unwrap_or_else(|e| panic!("{subject}: {e}"));
        assert_eq!((tile.digest, tile.built), (digest, saved.get(TILES, &subject).is_none()), "{subject}");
    }
    assert_eq!(finish(&baker, &mut report), *WHOLE);
}

#[test]
fn the_tunables_decide_how_much_comes_first() {
    let vfs = rule_files(&sf_action::TRAVERSAL_RULES);
    let mut t = Tunables::default();
    t.register_all(TUNABLES).unwrap();
    let mut first = |changes: &[(&str, &str)]| {
        for (name, value) in changes {
            t.set_text(t.id(name).unwrap(), value).unwrap();
        }
        let radius = NavSetup::new(&vfs, &t).unwrap().start_radius;
        let dir = tempfile::tempdir().unwrap();
        tiles(&begin(dir.path(), land(&SHORE), OUTSIDE, radius).0.manifest()).len()
    };
    let all = tiles(&WHOLE).len();
    assert_eq!(first(&[]), all, "off until looked at");
    let outdoors = first(&[(START_FIRST.name(), "true")]);
    let few = first(&[(START_M.name(), "20")]);
    assert!(0 < few && few < outdoors && outdoors < all, "{few}, {outdoors}, {all}");
}
