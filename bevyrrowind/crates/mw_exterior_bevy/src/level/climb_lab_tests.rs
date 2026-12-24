//! The climb lab (`levels/climb-lab.ron`, owner check AI-CLIMB) is what its brief says, on its own tiles with the game's move rules:
//! who gets onto which top, over which links, and who has no way.

use bevy::prelude::*;
use mw_ai::lab::AiLabData;
use mw_ai::schedules::{QuestSafety, ScheduleIndex, register_schedule_kinds};
use mw_bake::nav::{HUMANOID, areas, base_classes};
use sf_ai::{PlaceRef, ScheduleDef};
use sf_bake::Store;
use sf_coords::WorldPos;
use sf_level::Level;
use sf_nav::{BuildConfig, DEFAULT_EXTENT, Goal, LinkRefusal, NavBackend, PathQuery, PathResult, PathStatus, QueryFilter, TraverseKind as Kind};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_world::{Location, WorldspaceId};

use super::ai_lab_data::LabCx;
use super::nav::{LevelGeometry, LevelNav, LevelNavClasses, build_with, insert, link_reports, with_links};

const LEVEL: &str = "climb-lab";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the climb lab").1
}

/// The level's navmesh as the game builds it.
struct Lab {
    ws: WorldspaceId,
    built_with: Vec<BuildConfig>,
    nav: LevelNav,
    backend: RecastBackend,
}

impl Lab {
    fn build() -> Self {
        let rules = sf_vfs::MemSource::new("rules").with(sf_action::BASE_RULES_PATH, sf_action::BASE_RULES.as_str());
        let vfs = sf_vfs::Vfs::builder().mount(rules.with(sf_action::TRAVERSAL_RULES_PATH, sf_action::TRAVERSAL_RULES.as_str())).build();
        let mut app = App::new();
        with_links(&mut app, &vfs, &[], None);
        let built_with = app.world().resource::<LevelNavClasses>().0.clone();
        let ws = crate::level::worldspace(LEVEL);
        let dir = tempfile::tempdir().unwrap();
        let nav = build_with(&level(), &[], &ws, Store::open(dir.path()).unwrap(), built_with.clone()).unwrap();
        let mut backend = RecastBackend::new(RecastConfig::new(base_classes())).unwrap();
        assert_eq!(insert(&mut backend, &nav), 0);
        Self { ws, built_with, nav, backend }
    }

    fn at(&self, p: [f64; 3]) -> Location {
        Location::new(self.ws.clone(), WorldPos::from_f64(p.into()))
    }

    /// The way of a body that takes links (`climbs`) or of one that has only its legs, and the kinds of link on it.
    fn way(&self, from: &Location, to: &Location, climbs: bool) -> (PathResult, Vec<Kind>) {
        let filter = QueryFilter::for_class(&areas(), HUMANOID);
        let filter = if climbs { filter.with_links() } else { filter };
        let r = self.backend.find_path_now(PathQuery::new(HUMANOID, from.clone(), Goal::Point(to.clone()), filter)).unwrap();
        let kinds = r.polys.iter().filter_map(|&p| self.backend.poly_link(p)).map(|l| l.kind).collect();
        (r, kinds)
    }

    /// A way to the very spot `to`, not to one near it.
    fn arrives(&self, from: [f64; 3], to: [f64; 3], climbs: bool) -> Option<Vec<Kind>> {
        let (from, to) = (self.at(from), self.at(to));
        let (r, kinds) = self.way(&from, &to, climbs);
        let last = r.waypoints.last()?;
        (r.status == PathStatus::Complete && last.pos.delta_f32(to.pos).length() < 0.3).then_some(kinds)
    }
}

/// Green 1 m: a climber mantles up and drops off, legs alone have no way. Yellow 2 m: a climber mantles, legs take the ramp.
/// Orange 3 m: no link leads up, everybody takes the ramp, a climber drops off. Red 5 m: nobody.
#[test]
fn each_top_takes_who_the_check_says() {
    let lab = Lab::build();
    let (green, yellow, orange, red) = ([-12.0, 1.0, 0.0], [-2.0, 2.0, 0.0], [9.0, 3.0, 0.0], [17.0, 5.0, 0.0]);
    let south = |top: [f64; 3]| [top[0], 0.0, 8.0];

    let up = lab.arrives(south(green), green, true).expect("a climber gets onto the green top");
    assert!(up.contains(&Kind::Mantle), "{up:?}");
    let down = lab.arrives(green, south(green), true).expect("and off it");
    assert!(down.contains(&Kind::Drop), "{down:?}");
    assert_eq!(lab.arrives(south(green), green, false), None, "legs alone have no way onto the green top");

    let up = lab.arrives(south(yellow), yellow, true).expect("a climber gets onto the yellow top");
    assert!(up.contains(&Kind::Mantle), "it climbs the near side and leaves the ramp: {up:?}");
    assert_eq!(lab.arrives(south(yellow), yellow, false), Some(vec![]), "legs take the yellow ramp");

    let up = lab.arrives(south(orange), orange, true).expect("a climber gets onto the orange top");
    println!("orange top, on the climber's way: {up:?}");
    assert_eq!(lab.arrives(south(orange), orange, false), Some(vec![]), "legs take the orange ramp");
    let down = lab.arrives(orange, south(orange), true).expect("and off it");
    assert!(down.contains(&Kind::Drop), "{down:?}");

    for climbs in [true, false] {
        assert_eq!(lab.arrives(south(red), red, climbs), None, "nobody gets onto the red pillar (climbs: {climbs})");
    }
}

/// No climb ends on the orange or the red top, and the link view says why at the red one: too high from below, too deep from above.
#[test]
fn the_link_view_says_why_the_pillar_has_no_way() {
    let lab = Lab::build();
    let reports = link_reports(LevelGeometry::of(&level(), &[]), &lab.ws, lab.built_with.clone()).unwrap().0;
    let (mut links, mut refused) = (Vec::new(), Vec::new());
    for (key, _) in &lab.nav.tiles {
        let r = reports(key).expect("the level's own tile").unwrap();
        links.extend(r.links);
        refused.extend(r.refused);
    }
    assert!(links.iter().filter(|l| l.kind == Kind::Mantle).all(|l| l.b.y < 2.6), "a climb onto the orange or the red top");
    assert!(links.iter().all(|l| l.kind != Kind::Jump), "nobody jumps from top to top");
    let near = |why, y: f32| refused.iter().any(|(p, w)| *w == why && (p.x - 17.0).abs() < 3.0 && p.z.abs() < 3.0 && (p.y - y).abs() < 0.3);
    assert!(near(LinkRefusal::TooHigh, 0.0) && near(LinkRefusal::TooDeep, 5.0));
}

/// Everybody starts on the mesh, so it can set off.
#[test]
fn every_start_is_on_the_mesh() {
    let lab = Lab::build();
    let filter = QueryFilter::for_class(&areas(), HUMANOID);
    for s in &level().spawns {
        let at = Location::new(lab.ws.clone(), WorldPos::from_f64(s.at.as_dvec3()));
        let near = lab.backend.nearest(&at, HUMANOID, DEFAULT_EXTENT, &filter).unwrap_or_else(|| panic!("{}: off the mesh", s.name));
        assert!(near.loc.pos.delta_f32(at.pos).length() < 0.3, "{}: {near:?}", s.name);
    }
}

/// Where the two enemies stand makes the difference plain with the player on a top: the one who climbs has its climb as the shortest way
/// and never meets a ramp, the one with legs only takes the yellow ramp and has no way onto the green top. Each sees the yellow top.
#[test]
fn the_enemies_come_as_the_check_says() {
    let (lab, level) = (Lab::build(), level());
    let start = |spawn: &str| level.spawn(spawn).expect(spawn).at.as_dvec3().to_array();
    let (hostile, creature) = (start("hostile"), start("creature"));
    let (green, yellow) = ([-12.0, 1.0, 0.0], [-2.0, 2.0, 0.0]);
    assert_eq!(lab.arrives(hostile, yellow, true), Some(vec![Kind::Mantle]));
    assert_eq!(lab.arrives(hostile, green, true), Some(vec![Kind::Mantle]));
    assert_eq!(lab.arrives(creature, yellow, false), Some(vec![]));
    for from in [creature, yellow] {
        assert_eq!(lab.arrives(from, green, false), None);
    }

    let solids = level.objects.iter().filter_map(|o| if let sf_level::Shape::Box { size, .. } = o.shape { Some((o, size)) } else { None });
    let blocks: Vec<_> = solids.filter(|(o, _)| o.name.as_deref() != Some("top-2m")).collect();
    let chest = Vec3::new(-2.0, 3.0, 0.0);
    for from in ["hostile", "creature"] {
        let eye = level.spawn(from).unwrap().at + Vec3::Y * 0.6;
        // A box is hit when any of the points along the view is in it.
        let hit = blocks.iter().find(|(o, size)| {
            (0..=400_u16).map(|i| eye.lerp(chest, f32::from(i) / 400.0) - o.at).any(|p| p.x.abs() <= size.x / 2.0 && p.z.abs() <= size.z / 2.0 && p.y <= size.y)
        });
        assert!(hit.is_none(), "{from} cannot see the yellow top for {:?}", hit.unwrap().0.name);
        assert!(eye.distance(chest) < 0.85 * sf_ai_bevy::perception::SIGHT_RANGE_M.default_value(), "{from}: too far off");
    }
}

/// The records of the shipped file under test and nothing else.
fn hours() -> RecordDb {
    let mut db = RecordDb::new();
    register_schedule_kinds(&mut db).unwrap();
    let src = db.add_source("lab", &[]);
    let out = apply_record_file(&mut db, src, &mw_base::GAME.text("records/climb_lab.ron"), RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    db
}

/// The climber's hours fill the day, every stop is on the middle of a top, and a climber gets from each to the next; the lab's data
/// gives them to an actor of the level.
#[test]
fn the_climber_gets_from_each_stop_of_its_hours_to_the_next() {
    let (lab, level) = (Lab::build(), level());
    let data = AiLabData::builtin(LEVEL).unwrap();
    let [climber] = data.schedules.as_slice() else { panic!("one climber: {:?}", data.schedules) };
    assert!(level.actors.iter().any(|a| a.id == climber.actor && a.ai && !a.hostile), "{} is in the level, its hours its own", climber.actor);

    let db = hours();
    let day = db.get::<ScheduleDef>(&RecordId::new(&climber.pattern)).expect("the climber's hours");
    let stops: Vec<Location> = (day.windows.iter().zip(day.windows.iter().cycle().skip(1)))
        .map(|(w, next)| {
            assert_eq!(w.to, next.from, "no gap in the day");
            let PlaceRef::At(at) = &w.place else { panic!("{:?} is no fixed place", w.place) };
            at.clone()
        })
        .collect();
    let mut heights = std::collections::BTreeSet::new();
    for (a, b) in stops.iter().zip(stops.iter().cycle().skip(1)) {
        assert_eq!(a.worldspace, lab.ws);
        let ([x, y, z], [bx, by, bz]) = (a.pos.to_f64().to_array(), b.pos.to_f64().to_array());
        let way = lab.arrives([x, y, z], [bx, by, bz], true).unwrap_or_else(|| panic!("no way from {a:?} to {b:?}"));
        if heights.insert(y.to_bits()) {
            println!("from {x} {y} {z} to {bx} {by} {bz}: {way:?}");
        }
        assert!(way.contains(&Kind::Drop), "{a:?} to {b:?} drops off the top: {way:?}");
    }
    assert_eq!(heights.len(), 3, "all three tops");
}

/// Reach of AI-CLIMB: the panel binds what the game has and no key, and the scene names the level, its camera and the check. In the level
/// there is one who climbs, one with legs only and one who climbs after the player.
#[test]
fn the_climb_lab_panel_and_scene_reach_the_check() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/climb-lab.kit.ron")).expect("the kit parses");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    // `nav.draw.links` is a console variable of the nav view, `fill_pools` an action of every level.
    kit.check_bindings(|t| catalog.id(t).is_some() || t == sf_nav_bevy::link_view::LINK_VIEW, |a| a == "fill_pools").expect("every row does something");
    assert!(kit.quick_keys().is_empty());
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["AI-CLIMB"]);
    assert!(super::kit::find(LEVEL).is_ok_and(|k| k.is_some()), "found by its level's name");

    let level = level();
    assert_eq!(level.cameras[0].name, "overview");
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("(\n").find(|s| s.contains("level: \"climb-lab\"")).expect("a scene opens the level");
    assert!(scene.contains("camera: \"overview\"") && scene.contains("checks: [\"AI-CLIMB\"]"), "{scene}");
    assert_eq!(level.actors.iter().filter(|a| a.hostile).count(), 2);
    assert!(level.actors.iter().all(|a| a.ai), "the game's own AI drives them");
}

/// The cast in the real records: the climber's record lets the hours have it, people may climb and the animal may not.
#[test]
#[ignore = "needs a Morrowind install: the cast's record ids, kinds and moves"]
fn the_cast_is_real_and_climbs_or_not_as_the_check_says() {
    use mw_walkers_bevy::moves::of_record;
    use tes3::esp::Creature;
    let mut db = mw_testkit::fresh_records().expect("a Morrowind install");
    register_schedule_kinds(&mut db).unwrap();
    sf_ai::register_move_kinds(&mut db).unwrap();
    let src = db.add_source("lab", &[]);
    for file in ["records/climb_lab.ron", "records/moves.ron"] {
        assert!(apply_record_file(&mut db, src, &mw_base::GAME.text(file), RecordFormat::Ron).unwrap().errors.is_empty(), "{file}");
    }
    let level = level();
    let setups = super::actors::resolve(&level, &db);
    assert_eq!(setups.len(), level.actors.len(), "every id is a record");

    let cal = sf_calendar::CalendarView::new(&sf_calendar::Calendar::default()).unwrap();
    let ws = crate::level::worldspace(LEVEL);
    let cx = LabCx { db: &db, cal: &cal, safety: &QuestSafety::build(&db), level: &level, worldspace: &ws, actors: &setups };
    let mut index = ScheduleIndex::default();
    let report = super::ai_lab_data::feed_schedules(&AiLabData::builtin(LEVEL).unwrap(), &cx, &mut index);
    assert!(report.is_empty() && index.schedules.len() == 1, "{report:?}");

    let (moves, errors) = sf_ai::MovesOf::from_db(&db);
    assert!(errors.is_empty());
    for a in &level.actors {
        let id = RecordId::new(&a.id);
        let may = of_record(&moves, &db, &id);
        println!("{}: {may:?}", a.id);
        if let Some(c) = db.get::<Creature>(&id) {
            assert_eq!(may, sf_nav::LinkLimits::NONE, "{}: legs only", a.id);
            let off = tes3::esp::CreatureFlags::FLIES | tes3::esp::CreatureFlags::SWIMS;
            assert!(!c.creature_flags.intersects(off), "{}: walks", a.id);
        } else {
            assert!(may.mantle_m >= 2.0 && may.drop_m >= 3.0, "{}: climbs and drops", a.id);
        }
    }
}
