//! `MA21` approach points, door states and the plugin wiring on synthetic data, plus a real-install
//! measurement (ignored).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use mw_ai::{CellKey, PathGraph, PathGrids};
use mw_world::convert::UNIT_METERS_F64;
use mw_world::ids;
use sf_coords::{WorldPos, WorldTransform};
use sf_nav::DoorState;
use sf_nav_bevy::{NavDoorStates, NavWorldGraph, NavWorldGraphStats};
use sf_vfs::{MemSource, Vfs};
use sf_world::WorldspaceId;
use sf_world_bevy::DoorLinks;
use tes3::esp::{
    Cell, CellFlags, Door, FileType, Header, PathGrid, PathGridPoint, Plugin, Reference, TES3Object, TravelDestination,
};

use super::*;

/// Morrowind units (x east, y north, z up) to an engine position.
fn mw(p: [i32; 3]) -> WorldPos {
    let [x, y, z] = p.map(f64::from);
    WorldPos::from_f64(glam::DVec3::new(x, z, -y) * UNIT_METERS_F64)
}

/// `points` (units) as `key`'s pathgrid, no edges.
fn grids(key: &CellKey, points: &[[i32; 3]]) -> PathGrids {
    let grid = PathGrid {
        points: points.iter().map(|&location| PathGridPoint { location, auto_generated: 0, connection_count: 0 }).collect(),
        ..PathGrid::default()
    };
    let graph = PathGraph::from_record(&grid, key).unwrap();
    PathGrids { grids: HashMap::from([(key.clone(), graph)]), ..PathGrids::default() }
}

/// An end in `ws` whose door stands at `door` and whose arrival is at `arrival`, facing north
/// (Morrowind +y, engine -Z).
fn end(ws: WorldspaceId, door: [i32; 3], arrival: [i32; 3]) -> LinkEnd {
    let at = |p| WorldTransform { pos: mw(p), ..WorldTransform::IDENTITY };
    LinkEnd { worldspace: ws, frame: at(door), arrival: at(arrival), door: None, extent: Vec2::ZERO }
}

// Door at the origin, arrival 70 units (1 m) north of it.
const DOOR: [i32; 3] = [0, 0, 0];
const ARRIVAL: [i32; 3] = [0, 70, 0];
/// In front, 105 units (1.5 m) from the arrival.
const FRONT: [i32; 3] = [0, 175, 0];
/// Behind the door, closer to the arrival (84 units, 1.2 m).
const BEHIND: [i32; 3] = [0, -14, 0];
/// In front, 350 units (5 m) from the arrival: past the 4 m default.
const FAR: [i32; 3] = [0, 420, 0];

#[test]
fn approach_is_the_nearest_front_node_in_range() {
    let room = ids::interior("Room");
    let all = grids(&CellKey::interior("Room"), &[FAR, BEHIND, FRONT]);
    let end = end(room, DOOR, ARRIVAL);
    let max = DOOR_APPROACH_M.default_value();
    assert_eq!(approach_point(&all, &end, max), Some(mw(FRONT)));
    // Nothing in front within range: no node.
    let only_far = grids(&CellKey::interior("room"), &[FAR, BEHIND]);
    assert_eq!(approach_point(&only_far, &end, max), None);
    // A wider range reaches the far node.
    assert_eq!(approach_point(&only_far, &end, 6.0), Some(mw(FAR)));
}

#[test]
fn approach_rule_falls_back_to_the_arrival_and_counts() {
    let room = ids::interior("Room");
    let counts = Arc::new(ApproachCounts::default());
    let with = link_rules(Arc::new(grids(&CellKey::interior("Room"), &[FAR, BEHIND, FRONT])), 4.0, counts.clone());
    let e = end(room.clone(), DOOR, ARRIVAL);
    assert_eq!((with.approach)(&e), Some(Location::new(room.clone(), mw(FRONT))));
    let without = link_rules(Arc::new(grids(&CellKey::interior("Room"), &[FAR, BEHIND])), 4.0, counts.clone());
    assert_eq!((without.approach)(&e), Some(Location::new(room, mw(ARRIVAL))));
    assert_eq!((counts.pathgrid.load(Ordering::Relaxed), counts.fallback.load(Ordering::Relaxed)), (1, 1));
}

#[test]
fn exterior_approach_searches_the_neighbouring_square() {
    // Arrival in square (0, 0) near its west edge; the node belongs to square (-1, 0)'s grid
    // (points relative to that square's south-west corner): absolute (-35, 140, 0).
    let west = grids(&CellKey::Exterior(-1, 0), &[[8192 - 35, 140, 0]]);
    let end = end(ids::exterior(), [35, 0, 0], [35, 70, 0]);
    assert_eq!(approach_point(&west, &end, 4.0), Some(mw([-35, 140, 0])));
}

// --- Door states, from records -------------------------------------------------------------

fn reference(refr_index: u32, id: &str, at: [f32; 3], cell: &str, to: [f32; 3], lock: Option<i32>) -> Reference {
    Reference {
        refr_index,
        id: id.into(),
        translation: at,
        destination: Some(TravelDestination { translation: to, rotation: [0.0; 3], cell: cell.into() }),
        lock_level: lock,
        ..Reference::default()
    }
}

fn cell(name: &str, grid: Option<(i32, i32)>, refs: Vec<Reference>) -> TES3Object {
    let mut cell = Cell { name: name.into(), ..Cell::default() };
    match grid {
        Some(g) => cell.data.grid = g,
        None => cell.data.flags = CellFlags::IS_INTERIOR,
    }
    for r in refs {
        cell.references.insert((r.mast_index, r.refr_index), r);
    }
    cell.into()
}

/// A paired Room <-> exterior link whose interior door is locked (level 50), and a one-way door
/// out of the Closet, unlocked (level 0).
fn content() -> RecordDb {
    let objects = vec![
        Header { file_type: FileType::Esm, ..Header::default() }.into(),
        Door { id: "door".into(), mesh: "d\\door.nif".into(), ..Door::default() }.into(),
        cell("Room", None, vec![reference(1, "door", [0.0; 3], "", [1000.0, 900.0, 0.0], Some(50))]),
        cell("Closet", None, vec![reference(2, "door", [0.0; 3], "", [-3000.0, 0.0, 0.0], Some(0))]),
        cell("", Some((0, 0)), vec![reference(3, "door", [1000.0, 1000.0, 0.0], "Room", [10.0, -100.0, 0.0], None)]),
    ];
    let bytes = Plugin { objects }.save_bytes().unwrap();
    let vfs = Vfs::builder().mount(MemSource::new("data").with("Test.esm", bytes)).build();
    mw_records::load(&vfs, &["Test.esm".to_owned()]).unwrap().db
}

#[test]
fn a_locked_door_reference_locks_its_link() {
    let db = content();
    let links = mw_doors_bevy::WorldLinks::build(&db).links;
    assert_eq!(links.len(), 2, "{links:?}");
    let room = links.iter().find(|l| l.two_way).unwrap();
    let closet = links.iter().find(|l| !l.two_way).unwrap();
    let refused = refused_doors(&db);
    assert_eq!(refused.counts, HashMap::from([(DoorRefusal::Locked, 1)]));
    let states = door_states(&links, &refused.doors);
    assert_eq!(states.0, HashMap::from([(room.id(), DoorState::Locked)]));
    assert_eq!(states.state(closet.id()), DoorState::Closed);
}

/// `AI12c`: one-way doors out of seven rooms to the exterior: plain, locked, trapped, an empty
/// trap, an `OnActivate` script (mixed case), a script without one, locked and trapped.
fn refusal_content() -> RecordDb {
    let out = |n: u32, door: &str, lock: Option<i32>, trap: Option<&str>| Reference {
        trap: trap.map(Into::into),
        ..reference(n, door, [0.0; 3], "", [1000.0, 0.0, 0.0], lock)
    };
    let script = |id: &str, text: &str| Script { id: id.into(), text: text.into(), ..Script::default() };
    let door = |id: &str, script: &str| Door { id: id.into(), mesh: "d\\door.nif".into(), script: script.into(), ..Door::default() };
    let objects = vec![
        Header { file_type: FileType::Esm, ..Header::default() }.into(),
        door("door", "").into(),
        door("door_scripted", "DoorScript").into(),
        door("door_other", "OtherScript").into(),
        script("DoorScript", "Begin DoorScript\nif ( onActivate == 1 )\n\tActivate\nendif\nEnd").into(),
        script("OtherScript", "Begin OtherScript\nshort activated\nEnd").into(),
        cell("Plain", None, vec![out(1, "door", None, None)]),
        cell("Locked", None, vec![out(2, "door", Some(50), None)]),
        cell("Trapped", None, vec![out(3, "door", None, Some("trap_fire00"))]),
        cell("Empty trap", None, vec![out(4, "door", Some(0), Some(" "))]),
        cell("Scripted", None, vec![out(5, "Door_Scripted", None, None)]),
        cell("Other script", None, vec![out(6, "door_other", None, None)]),
        cell("Both", None, vec![out(7, "door", Some(10), Some("trap_fire00"))]),
    ];
    let bytes = Plugin { objects }.save_bytes().unwrap();
    let vfs = Vfs::builder().mount(MemSource::new("data").with("Test.esm", bytes)).build();
    mw_records::load(&vfs, &["Test.esm".to_owned()]).unwrap().db
}

#[test]
fn trapped_and_scripted_doors_are_refused_like_locked_ones() {
    let db = refusal_content();
    let refused = refused_doors(&db);
    let source = db.source(SourceId(0)).name.clone();
    let id = |n| ids::placement_id(&source, n);
    assert_eq!(refused.doors, HashSet::from([id(2), id(3), id(5), id(7)]));
    // Each door once, under its first reason (7 is locked and trapped: locked).
    assert_eq!(
        refused.counts,
        HashMap::from([(DoorRefusal::Locked, 2), (DoorRefusal::Trapped, 1), (DoorRefusal::Scripted, 1)])
    );
    let links = mw_doors_bevy::WorldLinks::build(&db).links;
    assert_eq!(links.len(), 7, "{links:?}");
    let states = door_states(&links, &refused.doors);
    let state_of = |n| {
        let link = links.iter().find(|l| [&l.a, &l.b].iter().any(|e| e.door == Some(id(n)))).unwrap();
        states.state(link.id())
    };
    for (n, want) in [
        (1, DoorState::Closed),
        (2, DoorState::Locked),
        (3, DoorState::Locked),
        (4, DoorState::Closed),
        (5, DoorState::Locked),
        (6, DoorState::Closed),
        (7, DoorState::Locked),
    ] {
        assert_eq!(state_of(n), want, "door {n}");
    }
    assert_eq!(states.0.len(), 4);
}

/// `AI14f2`: swing doors (no destination) in one room: plain, locked, trapped, scripted, a script
/// without `OnActivate`; a locked container; one locked load door out.
fn swing_content() -> RecordDb {
    let swing = |n: u32, id: &str, lock: Option<i32>, trap: Option<&str>| Reference {
        destination: None,
        trap: trap.map(Into::into),
        ..reference(n, id, [0.0; 3], "", [0.0; 3], lock)
    };
    let script = |id: &str, text: &str| Script { id: id.into(), text: text.into(), ..Script::default() };
    let door = |id: &str, script: &str| Door { id: id.into(), mesh: "d\\door.nif".into(), script: script.into(), ..Door::default() };
    let objects = vec![
        Header { file_type: FileType::Esm, ..Header::default() }.into(),
        door("door", "").into(),
        door("door_scripted", "DoorScript").into(),
        door("door_other", "OtherScript").into(),
        tes3::esp::Container { id: "chest".into(), ..tes3::esp::Container::default() }.into(),
        script("DoorScript", "Begin DoorScript\nif ( OnActivate )\n\tActivate\nendif\nEnd").into(),
        script("OtherScript", "Begin OtherScript\nshort activated\nEnd").into(),
        cell(
            "Room",
            None,
            vec![
                swing(1, "door", None, None),
                swing(2, "door", Some(20), None),
                swing(3, "door", Some(0), Some("trap_fire00")),
                swing(4, "door_scripted", None, None),
                swing(5, "door_other", None, None),
                swing(6, "chest", Some(30), None),
                reference(7, "door", [0.0; 3], "", [1000.0, 0.0, 0.0], Some(40)),
            ],
        ),
    ];
    let bytes = Plugin { objects }.save_bytes().unwrap();
    let vfs = Vfs::builder().mount(MemSource::new("data").with("Test.esm", bytes)).build();
    mw_records::load(&vfs, &["Test.esm".to_owned()]).unwrap().db
}

#[test]
fn swing_doors_are_refused_by_the_load_door_rule() {
    let db = swing_content();
    let source = db.source(SourceId(0)).name.clone();
    let id = |n| ids::placement_id(&source, n);
    let swing = refused_swing_doors(&db);
    assert_eq!(swing.doors, HashSet::from([id(2), id(3), id(4)]));
    assert_eq!(
        swing.counts,
        HashMap::from([(DoorRefusal::Locked, 1), (DoorRefusal::Trapped, 1), (DoorRefusal::Scripted, 1)])
    );
    // The load-door set holds only the load door.
    assert_eq!(refused_doors(&db).doors, HashSet::from([id(7)]));
    // The game inserts the swing set for the walkers' door pass.
    let mut app = App::new();
    add(&mut app, Some(&db), &[]);
    assert_eq!(app.world().resource::<NpcRefusedDoors>().0, swing.doors);
}

#[test]
fn the_game_builds_the_graph_with_its_rules() {
    let db = content();
    let links = mw_doors_bevy::WorldLinks::build(&db).links;
    let mut app = App::new();
    add(&mut app, Some(&db), &links);
    app.insert_resource(DoorLinks(links.clone()));
    app.update();
    let graph = &app.world().resource::<NavWorldGraph>().0;
    assert_eq!((graph.len(), graph.skipped()), (2, 0));
    assert_eq!(app.world().resource::<NavWorldGraphStats>().rebuilds, 1);
    let locked = app.world().resource::<NavDoorStates>();
    assert_eq!(locked.0.len(), 1);
    // The report logged the counts (no pathgrids: every end fell back) and reset them.
    let counts = &app.world().resource::<ApproachCounters>().0;
    assert_eq!((counts.pathgrid.load(Ordering::Relaxed), counts.fallback.load(Ordering::Relaxed)), (0, 0));
    // A changed range rebuilds the rules and so the graph.
    app.world_mut().resource_mut::<DoorApproach>().max_m = 8.0;
    app.update();
    assert_eq!(app.world().resource::<NavWorldGraphStats>().rebuilds, 2);
}

/// `MA21b`: one pathgrid build per load. The walkers build first (`walkers::add` runs before
/// `nav_links::add`), the door graph reuses that `Arc`; alone, the door graph builds it once.
#[test]
fn the_door_graph_shares_the_walkers_pathgrids() {
    use mw_walkers_bevy::walkers::{PathgridBuilds, Pathgrids, shared_pathgrids};
    let db = content();
    let links = mw_doors_bevy::WorldLinks::build(&db).links;
    let mut app = App::new();
    let walkers = shared_pathgrids(&mut app, &db);
    add(&mut app, Some(&db), &links);
    assert_eq!(app.world().resource::<PathgridBuilds>().0, 1);
    assert!(Arc::ptr_eq(&walkers, &app.world().resource::<Pathgrids>().0));
    // A rules rebuild reads the same grids, still one build.
    app.insert_resource(DoorLinks(links.clone()));
    app.update();
    app.world_mut().resource_mut::<DoorApproach>().max_m = 8.0;
    app.update();
    assert_eq!(app.world().resource::<PathgridBuilds>().0, 1);

    let mut alone = App::new();
    add(&mut alone, Some(&db), &links);
    assert_eq!(alone.world().resource::<PathgridBuilds>().0, 1);
    let again = shared_pathgrids(&mut alone, &db);
    assert!(Arc::ptr_eq(&again, &alone.world().resource::<Pathgrids>().0));
    assert_eq!(alone.world().resource::<PathgridBuilds>().0, 1);
}

// --- Real install --------------------------------------------------------------------------

#[test]
#[ignore = "needs a Morrowind install"]
#[allow(clippy::cast_precision_loss)]
fn real_install_door_approaches_and_seyda_neen_route() {
    use sf_nav::RouteRules;
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let links = mw_doors_bevy::WorldLinks::build(db).links;

    let start = std::time::Instant::now();
    let grids = Arc::new(PathGrids::build(db));
    let grids_ms = start.elapsed().as_secs_f64() * 1e3;
    let counts = Arc::new(ApproachCounts::default());
    let rules = link_rules(grids.clone(), DOOR_APPROACH_M.default_value(), counts.clone());
    let graph = rules.build(&links);
    let total_ms = start.elapsed().as_secs_f64() * 1e3;
    let locks_start = std::time::Instant::now();
    let refused = refused_doors(db);
    let states = door_states(&links, &refused.doors);
    let locks_ms = locks_start.elapsed().as_secs_f64() * 1e3;
    let (pathgrid, fallback) = (counts.pathgrid.load(Ordering::Relaxed), counts.fallback.load(Ordering::Relaxed));
    eprintln!(
        "{} door links: graph {} links ({} skipped); approach {pathgrid} from pathgrid, {fallback} arrival fallback \
         ({:.0}% pathgrid); {} locked links (doors {} locked, {} trapped, {} scripted); pathgrids {grids_ms:.1} ms + graph {:.1} ms = {total_ms:.1} ms, locks {locks_ms:.1} ms",
        links.len(),
        graph.len(),
        graph.skipped(),
        100.0 * pathgrid as f64 / (pathgrid + fallback).max(1) as f64,
        states.0.len(),
        refused.count(DoorRefusal::Locked),
        refused.count(DoorRefusal::Trapped),
        refused.count(DoorRefusal::Scripted),
        total_ms - grids_ms,
    );
    assert!(graph.len() > 1000, "{}", graph.len());
    assert_eq!(pathgrid + fallback, 2 * graph.len());

    // Seyda Neen, outside, to the census office.
    let office = ids::interior("Seyda Neen, Census and Excise Office");
    let door = links
        .iter()
        .find(|l| [&l.a, &l.b].iter().any(|e| e.worldspace == office) && [&l.a, &l.b].iter().any(|e| e.worldspace == ids::exterior()))
        .expect("an office door to the exterior");
    let (outside, inside) = if door.a.worldspace == office { (&door.b, &door.a) } else { (&door.a, &door.b) };
    let from = Location::new(ids::exterior(), outside.arrival.pos.offset(Vec3::new(15.0, 0.0, 0.0)));
    let to = Location::new(office, inside.arrival.pos);
    let route = graph
        .route(&from, &to, &|id| states.state(id), &RouteRules::walking(1.5))
        .expect("a route into the office");
    eprintln!(
        "Seyda Neen -> census office: {} hop(s), {:.1} s (legs: {:?})",
        route.links.len(),
        route.cost_s,
        route.legs.iter().map(|l| (l.link, l.walk_s, l.traverse_s)).collect::<Vec<_>>()
    );
    assert_eq!(route.links.len(), 1);
}

/// `AI12h` reachability (the owner scene AI-18): on the real graph and door states, `ai.sendto`'s
/// plan from a Balmora street NPC into The Eight Plates routes through one Balmora door: the first
/// leg leaves the exterior near the NPC and arrives inside the tavern. Skips without an install.
#[test]
fn real_install_send_to_routes_a_balmora_npc_through_a_balmora_door() {
    use mw_walkers_bevy::send_to::plan;
    use sf_nav::TraverseTimes;
    use tes3::esp::Npc;
    const TAVERN: &str = "Balmora, Eight Plates";
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let links = mw_doors_bevy::WorldLinks::build(db).links;
    let grids = Arc::new(PathGrids::build(db));
    let graph = link_rules(grids, DOOR_APPROACH_M.default_value(), Arc::new(ApproachCounts::default())).build(&links);
    let states = door_states(&links, &refused_doors(db).doors);

    // The first NPC placed in a Balmora exterior cell (lowest reference).
    let (npc, at) = db
        .iter::<Cell>()
        .filter(|(_, c)| !c.is_interior() && c.name.eq_ignore_ascii_case("Balmora"))
        .flat_map(|(_, c)| c.references.values())
        .filter(|r| db.get::<Npc>(&RecordId::new(&r.id)).is_some())
        .min_by_key(|r| (r.mast_index, r.refr_index))
        .map(|r| (r.id.clone(), mw_world::convert::world_pos(r.translation)))
        .expect("an NPC in Balmora");
    let from = Location::new(ids::exterior(), at);
    let sent = plan(&graph, &|id| states.state(id), TraverseTimes::default(), &from, TAVERN, 1.5)
        .unwrap_or_else(|e| panic!("{npc} into {TAVERN}: {e}"));
    let off = sent.first.depart.pos.delta(at).length();
    eprintln!("{npc} -> {TAVERN}: {} door(s), first door front {off:.0} m away, link {:?}", sent.links, sent.first.link);
    assert_eq!(sent.goal.worldspace, ids::interior(TAVERN));
    assert_eq!(sent.first.depart.worldspace, ids::exterior(), "the first door is an exterior door");
    assert_eq!(sent.first.arrive.worldspace, ids::interior(TAVERN), "the first door opens into the tavern");
    assert_eq!(sent.links, 1);
    // Balmora spans about three exterior squares (~350 m): its doors are within that of any street NPC.
    assert!(off < 400.0, "the tavern door is {off:.0} m from {npc}");
    assert_eq!(states.state(sent.first.link), DoorState::Closed, "the route never takes a refused door");
    // Already inside, or a cell no door leaves: nothing to plan.
    assert!(plan(&graph, &|id| states.state(id), TraverseTimes::default(), &sent.goal, TAVERN, 1.5).is_err());
    assert!(plan(&graph, &|id| states.state(id), TraverseTimes::default(), &from, "no such cell", 1.5).is_err());
}

/// `AI11e`: no package target resolves (the test seeds one NPC alone).
struct NoTargets;

impl mw_ai::packages::PackageResolver for NoTargets {
    fn actor(&self, _: &str) -> Option<sf_ai::ActorKey> {
        None
    }
    fn placement(&self, _: &str) -> Option<PlacementId> {
        None
    }
}

/// `AI11e`: one actor's schedule.
struct OneSchedule(sf_ai::ActorKey, sf_ai::ResolvedSchedule);

impl sf_ai::ScheduleRules for OneSchedule {
    fn schedule_of(&self, actor: sf_ai::ActorKey) -> Option<&sf_ai::ResolvedSchedule> {
        (actor == self.0).then_some(&self.1)
    }
}

/// `AI11e`: `actor` works 08:00-20:00 within 4 m of `work`, every day of `db`'s calendar.
fn work_window(db: &RecordDb, actor: sf_ai::ActorKey, work: &Location) -> sf_ai_bevy::AiSchedules {
    use sf_ai::{DayMinute, PlaceRef, ScheduleDef, WindowAct, WindowDef};
    let cal = sf_calendar::CalendarView::new(&sf_calendar::main_calendar(db)).unwrap();
    let window = WindowDef {
        days: None,
        from: DayMinute::hm(8, 0),
        to: DayMinute::hm(20, 0),
        place: PlaceRef::At(work.clone()),
        occasion: None,
        act: WindowAct::Stay { radius_m: 4.0 },
    };
    let place = |p: &PlaceRef| match p {
        PlaceRef::At(l) => Some(l.clone()),
        PlaceRef::Anchor(_) => None,
    };
    let def = ScheduleDef { windows: vec![window] };
    let sched = sf_ai::schedule::resolve(RecordId::new("test.work"), &def, &cal, place).unwrap().unwrap();
    sf_ai_bevy::AiSchedules::new(OneSchedule(actor, sched), cal)
}

/// `AI11e` reachability: a real Balmora street NPC with a wander package, seeded from its record
/// packages at 07:59 and given a test schedule (work 08:00-20:00 inside The Eight Plates), gets the
/// window's `GoTo` pair at 08:00 from the edges under the game's policy, its record wander still
/// below; the `GoTo`'s route on the real graph leaves through one Balmora door into the tavern.
/// Seeded at 10:00 instead, it gets the pair on seed. Skips without an install.
#[test]
fn real_install_a_balmora_npc_gets_its_work_window_at_eight_and_on_seed() {
    use mw_walkers_bevy::directives::{Renewing, seed_stack};
    use mw_walkers_bevy::schedule_edges::seed_schedule;
    use mw_walkers_bevy::send_to::plan;
    use sf_ai::{ActorKey, DirectiveKind, DirectiveSource, DirectiveStack, GameTime};
    use sf_ai_bevy::{AiDirectives, AiLogical, AiScheduleEdges, apply_schedule_edges};
    use sf_nav::{RouteRules, TraverseTimes};
    use sf_sky_bevy::GameInstant;
    use tes3::esp::{AiPackage, Npc};
    const TAVERN: &str = "Balmora, Eight Plates";
    const KEY: ActorKey = ActorKey(0xB41);
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let links = mw_doors_bevy::WorldLinks::build(db).links;
    let grids = Arc::new(PathGrids::build(db));
    let graph = link_rules(grids, DOOR_APPROACH_M.default_value(), Arc::new(ApproachCounts::default())).build(&links);
    let states = door_states(&links, &refused_doors(db).doors);

    // The first NPC placed in a Balmora exterior cell whose record wanders (lowest reference).
    let (npc, at) = db
        .iter::<Cell>()
        .filter(|(_, c)| !c.is_interior() && c.name.eq_ignore_ascii_case("Balmora"))
        .flat_map(|(_, c)| c.references.values())
        .filter(|r| {
            db.get::<Npc>(&RecordId::new(&r.id)).is_some_and(|n| n.ai_packages.iter().any(|p| matches!(p, AiPackage::Wander(_))))
        })
        .min_by_key(|r| (r.mast_index, r.refr_index))
        .map(|r| (RecordId::new(&r.id), mw_world::convert::world_pos(r.translation)))
        .expect("a wandering NPC in Balmora");
    let from = Location::new(ids::exterior(), at);
    let work = plan(&graph, &|id| states.state(id), TraverseTimes::default(), &from, TAVERN, 1.5)
        .unwrap_or_else(|e| panic!("{npc} into {TAVERN}: {e}"))
        .goal;

    let schedules = work_window(db, KEY, &work);
    // Day 1 (the calendar's days are 24 h).
    let t = |h: u64, m: u64| GameInstant(((24 + h) * 60 + m) * 60_000);
    let seeded = |now: GameInstant| -> DirectiveStack {
        let packages = &db.get::<Npc>(&npc).unwrap().ai_packages;
        let ctx = mw_ai::packages::PackageCtx { actor: npc.clone(), home: from.clone(), resolver: &NoTargets };
        let (mut stack, _) = seed_stack(KEY, GameTime::from(now), mw_ai::packages::directives(packages, &ctx));
        seed_schedule(&mut stack, Some(&schedules), now, &Renewing::default(), &mut Vec::new());
        stack
    };
    let sources = |s: &DirectiveStack| s.iter().map(|d| (d.spec.kind.name(), d.spec.source)).collect::<Vec<_>>();

    // 07:59: the record packages alone; the edge at 08:00 pushes the pair.
    let mut directives = AiDirectives::default();
    directives.insert(seeded(t(7, 59)));
    assert!(sources(directives.get(KEY).unwrap()).iter().all(|(_, s)| *s == DirectiveSource::Record));
    let (mut edges, mut store, policy, mut events) = (AiScheduleEdges::default(), AiLogical::default(), Renewing::default(), Vec::new());
    for now in [t(7, 59), t(8, 0)] {
        apply_schedule_edges(&mut edges, &mut directives, &mut store, Some(&schedules), false, now, &policy, &mut events);
    }
    let s = directives.get(KEY).unwrap();
    let got = sources(s);
    eprintln!("{npc} at 08:00: {got:?}");
    assert_eq!(got[..2], [("go_to", DirectiveSource::Schedule), ("stay_near", DirectiveSource::Schedule)]);
    assert!(got[2..].contains(&("stay_near", DirectiveSource::Record)), "the record wander stays below: {got:?}");
    let DirectiveKind::GoTo(goal) = &s.top().unwrap().spec.kind else { panic!("the top is the GoTo") };
    assert_eq!(goal, &work);
    let unlock = |_: sf_world::LinkId| false;
    let rules = RouteRules { speed_mps: 1.5, traverse: TraverseTimes::default(), unlock: &unlock };
    let route = graph.route(&from, goal, &|id| states.state(id), &rules).expect("a route to work");
    let first = route.legs.first().expect("a door leg");
    eprintln!("{npc} -> work: {} door(s), first link {:?}", route.legs.len(), first.link);
    assert_eq!(route.legs.len(), 1);
    assert_eq!(first.depart.worldspace, ids::exterior(), "the first door is a Balmora street door");
    assert_eq!(first.arrive.worldspace, ids::interior(TAVERN));

    // First loaded at 10:00: the pair on seed.
    let late = sources(&seeded(t(10, 0)));
    assert_eq!(late[..2], [("go_to", DirectiveSource::Schedule), ("stay_near", DirectiveSource::Schedule)], "{late:?}");
    assert!(late[2..].contains(&("stay_near", DirectiveSource::Record)));
}

/// `AI14f2` over the real content: the swing doors NPCs refuse in Balmora and Seyda Neen (the
/// towns' exterior cells and their interiors), counts printed; a locked swing door there is in
/// the set, a plain one (unlocked, untrapped, unscripted) is not. Skips without an install.
#[test]
fn real_install_balmora_and_seyda_neen_swing_doors_npcs_refuse() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let start = std::time::Instant::now();
    let refused = refused_swing_doors(db);
    let ms = start.elapsed().as_secs_f64() * 1e3;
    eprintln!(
        "all: NPCs refuse {} swing doors ({} locked, {} trapped, {} scripted) in {ms:.1} ms",
        refused.doors.len(),
        refused.count(DoorRefusal::Locked),
        refused.count(DoorRefusal::Trapped),
        refused.count(DoorRefusal::Scripted)
    );
    assert!(refused.doors.is_disjoint(&refused_doors(db).doors), "a swing door is no load door");
    for town in ["Balmora", "Seyda Neen"] {
        let in_town = |c: &Cell| {
            let name = c.name.to_ascii_lowercase();
            let town = town.to_ascii_lowercase();
            name == town || name.starts_with(&format!("{town},"))
        };
        // (placement, locked, plain) of each swing door in town.
        let mut swing = Vec::new();
        for (_, cell) in db.iter::<Cell>().filter(|(_, c)| in_town(c)) {
            for (&(source, refr_index), r) in &cell.references {
                let Some(door) = db.get::<Door>(&RecordId::new(&r.id)) else { continue };
                if r.destination.is_some() {
                    continue;
                }
                let locked = r.lock_level.is_some_and(|l| l > 0);
                let plain = !locked && r.trap.as_deref().is_none_or(|t| t.trim().is_empty()) && door.script.trim().is_empty();
                swing.push((ids::placement_id(&db.source(SourceId(source)).name, refr_index), locked, plain));
            }
        }
        let refused_here = swing.iter().filter(|(p, ..)| refused.doors.contains(p)).count();
        let locked = swing.iter().filter(|(_, l, _)| *l).count();
        eprintln!("{town}: {} swing doors, {locked} locked, NPCs refuse {refused_here}", swing.len());
        assert!(swing.iter().all(|(p, l, _)| !l || refused.doors.contains(p)), "{town}: every locked swing door is refused");
        assert!(swing.iter().all(|(p, _, plain)| !plain || !refused.doors.contains(p)), "{town}: plain swing doors are not");
        if town == "Balmora" {
            assert!(locked > 0, "Balmora has locked swing doors");
            assert!(swing.iter().any(|(.., plain)| *plain), "Balmora has plain swing doors");
        }
    }
}
