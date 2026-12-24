//! The walking agents as records: the shipped file builds what is written out here (its bytes are in the tiles' keys), a made-up
//! agent is one more navmesh, and a record that can't be used is named while the others bake.

use sf_bake::Store;
use sf_nav::{Goal, LinkRules, NavBackend, PathQuery, PathStatus, QueryFilter};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_records::{RecordFormat, apply_record_file};

use super::tests::{FakeCollision, NoInputs, world, ws};
use super::*;

/// The shipped agent written out, and one more: these bytes are in the tiles' keys, so another value here is every tile of
/// that agent made again.
fn written_out() -> Vec<BuildConfig> {
    let class = |id, radius, height, max_climb, can_swim| AgentClass {
        id: AgentClassId(id),
        radius,
        height,
        max_climb,
        max_slope_deg: 46.0,
        can_swim,
        links: LinkRules::NONE,
    };
    vec![
        BuildConfig { class: class(0, 0.3, 1.8, 0.4, true), cell_size: 0.15, cell_height: 0.1, tile_cells: 128, detail_spacing: 0.9, detail_error: 0.2 },
        BuildConfig { class: class(1, 1.0, 3.0, 0.6, false), cell_size: 0.5, cell_height: 0.2, tile_cells: 64, detail_spacing: 3.0, detail_error: 0.2 },
    ]
}

/// The shipped agents and `more` records on top.
fn db_with(more: &str) -> RecordDb {
    let mut db = RecordDb::new();
    assert_eq!(base_agents(&mut db), Vec::<String>::new());
    let source = db.add_source("made up", &[]);
    let outcome = apply_record_file(&mut db, source, more, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    db
}

fn baker(dir: &std::path::Path) -> Baker {
    let mut baker = Baker::new(Store::open(dir).unwrap(), Arc::new(NoInputs));
    baker.register(FakeCollision);
    baker
}

/// The game's own navmesh pass over the synthetic room.
fn bake(baker: &mut Baker, db: &RecordDb) -> NavReport {
    let setup = NavSetup { moves: None, routes: route_build_rules(&Tunables::default()), start_radius: None };
    bake_nav_of(baker, db, Arc::new(world()), setup, Instant::now())
}

fn failures(report: &NavReport) -> Vec<(String, String)> {
    report.failures.iter().map(|(k, e)| (format!("{} {}", k.step, k.subject), e.to_string())).collect()
}

/// The room's floor from one side of the wall to the other, through the 1.2 m doorway, or along one side of it.
fn walks(baker: &Baker, db: &RecordDb, class: AgentClassId, to: Vec3) -> PathStatus {
    let classes = build_configs(&agents(Some(db)).list, None);
    let mut backend = RecastBackend::new(RecastConfig::new(classes)).unwrap();
    for key in baker.manifest().products.keys().filter(|k| k.step == sf_nav_bake::TILES) {
        let tile = sf_nav_bake::parse_tile_subject(&key.subject).unwrap();
        let bytes = baker.store().get(&baker.product(key).unwrap()).unwrap();
        if let Some(baked) = sf_nav::BakedTile::decode(&bytes).unwrap() {
            backend.add_tile(tile, &baked.blob).unwrap();
        }
    }
    let at = |p: Vec3| Location::new(ws(), WorldPos::from_f64(p.as_dvec3()));
    let q = PathQuery::new(class, at(Vec3::new(10.0, 0.0, 5.0)), Goal::Point(at(to)), QueryFilter::for_class(&areas(), class));
    backend.find_path_now(q).unwrap().status
}

const ACROSS: Vec3 = Vec3::new(10.0, 0.0, 15.0);
const ASIDE: Vec3 = Vec3::new(4.0, 0.0, 5.0);

const OX: &str = r#"define(kind: "sf.nav.agent", id: "ox", value: (class: 4, radius: 1.0, height: 2.0, max_climb: 0.4,
    cell_size: 0.25, cell_height: 0.1, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),"#;

#[test]
fn the_shipped_agent_is_the_one_written_out() {
    let shipped = agents(None);
    assert_eq!(shipped.refused, Vec::new());
    assert_eq!(shipped.list.iter().map(|a| (a.name.as_str(), a.links)).collect::<Vec<_>>(), [("humanoid", true)]);
    assert_eq!(shipped.list[0].build.class.id, HUMANOID);
    let bytes = |c: &BuildConfig| postcard::to_stdvec(c).unwrap();
    assert_eq!(bytes(&base_classes()[0]), bytes(&written_out()[0]));
}

#[test]
fn a_bake_with_the_agents_written_out_is_all_hits() {
    let dir = tempfile::tempdir().unwrap();
    let mut old = baker(dir.path());
    let source = Arc::new(MwNavSource::new(Arc::new(world())));
    source.register(&mut old);
    let backend = RecastBackend::new(RecastConfig::new(written_out())).unwrap();
    let cfg = NavBakeConfig { classes: written_out(), areas: areas(), backend_tag: sf_nav_recast::BAKE_TAG.into() };
    let made = NavBake::new(source, Arc::new(backend), cfg).unwrap();
    made.register(&mut old);
    assert_eq!(old.bake(&made.products(&[ws()])).failures().count(), 0);

    let report = bake(&mut baker(dir.path()), &db_with("[]"));
    assert_eq!(failures(&report), []);
    let [humanoid] = &report.classes[..] else { panic!("{:?}", report.classes) };
    assert!(humanoid.tiles > 0);
    assert_eq!((humanoid.stats.built, humanoid.stats.hits as usize), (0, humanoid.tiles));
}

#[test]
fn one_more_record_is_one_more_navmesh_and_leaves_the_others() {
    let dir = tempfile::tempdir().unwrap();
    bake(&mut baker(dir.path()), &db_with("[]"));
    let (mut baker, db) = (baker(dir.path()), db_with(&format!("[{OX}]")));
    let report = bake(&mut baker, &db);
    assert_eq!(failures(&report), []);
    let built: Vec<_> = report.classes.iter().map(|c| (c.name.as_str(), c.stats.built > 0)).collect();
    assert_eq!(built, [("humanoid", false), ("ox", true)]);

    let ox = AgentClassId(4);
    assert_eq!(walks(&baker, &db, HUMANOID, ACROSS), PathStatus::Complete);
    assert_eq!(walks(&baker, &db, ox, ASIDE), PathStatus::Complete);
    assert_ne!(walks(&baker, &db, ox, ACROSS), PathStatus::Complete, "a 2 m wide body in a 1.2 m doorway");
}

#[test]
fn no_agent_is_a_named_failure_and_the_rest_of_the_pass_runs() {
    let dir = tempfile::tempdir().unwrap();
    for db in [RecordDb::new(), db_with(r#"[delete(kind: "sf.nav.agent", id: "humanoid")]"#)] {
        let mut baker = baker(dir.path());
        let report = bake(&mut baker, &db);
        let failed = failures(&report);
        assert!(matches!(&failed[..], [(k, why)] if k.starts_with(KIND) && why.contains("no walking agent")), "{failed:?}");
        assert!(report.classes.is_empty());
        let links = ProductKey::new(sf_nav_bake::LINKS, ws().as_str());
        assert!(baker.manifest().products.contains_key(&links), "the door approaches bake");
    }
}

#[test]
fn a_bad_record_and_a_number_used_twice_are_named_and_the_rest_bakes() {
    let dir = tempfile::tempdir().unwrap();
    let bad = r#"
        define(kind: "sf.nav.agent", id: "flat", value: (class: 2, radius: 0.3, height: 0.0, max_climb: 0.4,
            cell_size: 0.25, cell_height: 0.1, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),
        define(kind: "sf.nav.agent", id: "second", value: (class: 0, radius: 0.5, height: 1.0, max_climb: 0.4,
            cell_size: 0.25, cell_height: 0.1, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),"#;
    let db = db_with(&format!("[{bad}{OX}]"));
    let mut baker = baker(dir.path());
    let report = bake(&mut baker, &db);
    let failed = failures(&report);
    assert!(
        matches!(&failed[..], [(flat, a), (second, b)]
            if flat == "sf.nav.agent flat" && a.contains("height 0") && second == "sf.nav.agent second" && b.contains("humanoid")),
        "{failed:?}"
    );
    assert_eq!(report.classes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["humanoid", "ox"]);
    assert_eq!(walks(&baker, &db, HUMANOID, ACROSS), PathStatus::Complete);
    assert_eq!(walks(&baker, &db, AgentClassId(4), ASIDE), PathStatus::Complete);
}
