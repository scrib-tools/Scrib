//! `MA2d2`: the directive stack's serving directive drives the routine
//! ([`crate::directive_drive`]), on the wander drive's harness ([`super::drive_tests`]: the real
//! systems on the fixed tick over a flat 40 m navmesh room). The stacks are seeded as
//! `seed_directives` does (record order through `MorrowindPolicy`, the wander's idle table as the
//! `StayNear`'s extra). `MA2d4`: the wander's home at its first serve, repeats keeping extras and
//! home, one duration count, a walker for an actor spawned without one, standing on an empty
//! stack.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemChangeTick;
use bevy_math::Vec3;
use mw_ai::MorrowindPolicy;
use mw_ai::packages::PackageExtra;
use mw_world::convert::UNIT_METERS_F64;
use sf_ai::{
    DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, DirectiveStatus, GameTime, Limit,
    ModernPolicy,
};
use sf_ai_bevy::body::AiHurry;
use sf_ai_bevy::{AiActor, AiDirectives};
use sf_controller_bevy::{MoveIntent, Mover, MoverParams};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{ClassTiling, QueryFilter, RegionFrame, RingLayout, TileKey, TileState};
use sf_nav_bevy::{BakedNavRing, NavCorridor, NavMeshes};
use sf_sky_bevy::GameClock;
use sf_world::Location;
use tes3::esp::{AiPackage, AiTravelPackage, AiWanderPackage};

use super::drive_tests::{SPEED, app_with, home, nav_ws, spawn_wanderer};
use super::{ActorSpace, Walker};
use crate::directive_drive::{DirectiveDrive, TravelSettings};
use sf_people_bevy::directive_drive::{TRAVEL_END_TOLERANCE_M, drive_directives};
use crate::directives::AiPackageExtras;
use crate::greeting::GreetSystems;
use sf_people_bevy::performer::HostSystems;
use crate::reaction::Reaction;
use crate::script_ai::{AiRuns, ScriptAiPush};

/// Fixed ticks per second (the harness's 60 Hz).
pub(super) const HZ: usize = 60;
/// The `AI_T` point: 8 m east of home.
pub(super) const TRAVEL: Vec3 = Vec3::new(8.0, 0.0, 0.0);

fn planar(a: WorldPos, b: WorldPos) -> f32 {
    a.delta_f32(b).with_y(0.0).length()
}

/// A wanderer as `attach` makes it (its `AI_W` radius and idle table), an [`AiActor`] whose stack
/// holds `before` (e.g. an `AI_T` listed first) and then the record wander, as `seed_directives`
/// seeds it. Returns the entity and the directive ids in push order (the wander last).
pub(super) fn spawn(app: &mut App, key: u128, before: Vec<DirectiveKind>) -> (Entity, Vec<DirectiveId>) {
    spawn_with(app, key, before, DirectiveSpec::repeating)
}

/// [`spawn`] with the wander's spec shaped by `stay` (a limit, no repeat), its stack started at
/// the [`GameClock`]'s instant if the app has one.
pub(super) fn spawn_with(
    app: &mut App,
    key: u128,
    before: Vec<DirectiveKind>,
    stay: impl FnOnce(DirectiveSpec) -> DirectiveSpec,
) -> (Entity, Vec<DirectiveId>) {
    let e = spawn_wanderer(app, &nav_ws(), home(), key, 11);
    let wander = app.world().get::<Walker>(e).unwrap().driver.planner.wander;
    let now = app.world().get_resource::<GameClock>().map_or_else(GameTime::default, |c| GameTime::from(c.now));
    let mut stack = DirectiveStack::new(ActorKey(key), now);
    let mut events = Vec::new();
    let mut ids: Vec<_> = before
        .into_iter()
        .map(|k| stack.push(DirectiveSpec::new(k, DirectiveSource::Record), now, &MorrowindPolicy, &mut events))
        .collect();
    let kind = DirectiveKind::StayNear { home: Location::new(nav_ws(), home()), radius: wander.distance };
    let stay_id = stack.push(stay(DirectiveSpec::new(kind, DirectiveSource::Record)), now, &MorrowindPolicy, &mut events);
    ids.push(stay_id);
    assert!(events.is_empty());
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    app.world_mut().entity_mut(e).insert((
        AiActor(ActorKey(key)),
        AiPackageExtras(vec![(stay_id, PackageExtra::Wander(wander))]),
        DirectiveDrive::default(),
    ));
    (e, ids)
}

pub(super) fn stack(app: &App, key: u128) -> &DirectiveStack {
    app.world().resource::<AiDirectives>().get(ActorKey(key)).expect("a stack")
}

/// `AI_T` above `AI_W`: the wander pauses while the actor walks to the point; the `GoTo` finishes
/// there (it leaves the stack) and the wander takes over around the arrival point, its home at
/// its first serve (`MA2d4`, `OpenMW` `mInitialActorPosition`), not the spawn point.
#[test]
fn a_go_to_walks_to_its_point_finishes_then_the_wander_resumes_around_it() {
    let mut app = app_with(|_| {});
    let point = home().offset(TRAVEL);
    let (e, ids) = spawn(&mut app, 1, vec![DirectiveKind::GoTo(Location::new(nav_ws(), point))]);
    let (go_to, stay) = (ids[0], ids[1]);
    let radius = app.world().get::<Walker>(e).unwrap().driver.planner.wander.distance;
    let mut finished = None;
    for tick in 0..(20 * HZ) {
        app.update();
        let world = app.world();
        let pos = world.get::<Mover>(e).unwrap().loco.position;
        assert!(home().delta_f32(pos).is_finite(), "tick {tick}: NaN position");
        assert!(home().delta_f32(pos).y.abs() < 0.5, "tick {tick}: left the floor");
        if stack(&app, 1).status(go_to) == DirectiveStatus::Ended {
            finished = Some((tick, pos));
            break;
        }
        assert_eq!(stack(&app, 1).status(go_to), DirectiveStatus::Serving);
        assert!(world.get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().moved(), "tick {tick}: the go_to does not own the actor");
        let walker = world.get::<Walker>(e).unwrap();
        assert_eq!(walker.driver.arrival_count(), 0, "tick {tick}: the wander ran during the go_to");
    }
    let (tick, at) = finished.expect("the go_to never finished");
    assert!(planar(at, point) <= 2.0, "finished {} m from the point", planar(at, point));
    assert!(tick > 3 * HZ, "8 m at 1.5 m/s took {tick} ticks");
    let s = stack(&app, 1);
    assert_eq!(s.len(), 1, "the finished go_to left the stack");
    assert_eq!(s.status(stay), DirectiveStatus::Serving, "the wander is the next top");
    let drive = app.world().get::<DirectiveDrive>(e).unwrap();
    assert!(!app.world().get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().moved());
    assert_eq!((drive.stats.goto_started, drive.stats.goto_finished, drive.stats.goto_failed_walks), (1, 1, 0));

    // The wander's home is where it first served: the arrival point.
    app.update();
    let drive = app.world().get::<DirectiveDrive>(e).unwrap();
    let wander_home = drive.home(stay).expect("the wander served");
    assert!(planar(wander_home, at) <= 0.1, "home {} m from the arrival", planar(wander_home, at));
    assert_eq!(drive.stats.wander_retargets, 1, "the wander moved its home to the arrival point");
    assert_eq!(app.world().get::<Walker>(e).unwrap().driver.planner.home, wander_home);
    let mut far_late = 0.0_f32;
    for t in 0..(60 * HZ) {
        app.update();
        let pos = app.world().get::<Mover>(e).unwrap().loco.position;
        if t >= 20 * HZ {
            far_late = far_late.max(planar(pos, wander_home));
        }
    }
    let walker = app.world().get::<Walker>(e).unwrap();
    assert!(walker.driver.arrival_count() >= 2, "{} wander arrivals after the go_to", walker.driver.arrival_count());
    assert!(far_late <= radius + 1.0, "wandered {far_late} m from the arrival (radius {radius})");
}

/// A record wander alone: the `StayNear` agrees with the walker, so the drive changes nothing
/// (no re-target, never owns) and the wander walks its disc as before.
#[test]
fn a_record_wander_alone_runs_unchanged() {
    let mut app = app_with(|_| {});
    let (e, ids) = spawn(&mut app, 1, Vec::new());
    let planner0 = app.world().get::<Walker>(e).unwrap().driver.planner.clone();
    let mut farthest = 0.0_f32;
    for tick in 0..(60 * HZ) {
        app.update();
        let world = app.world();
        assert!(!world.get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().moved(), "tick {tick}: the wander was paused");
        farthest = farthest.max(planar(world.get::<Mover>(e).unwrap().loco.position, home()));
    }
    assert_eq!(stack(&app, 1).status(ids[0]), DirectiveStatus::Serving);
    let world = app.world();
    let walker = world.get::<Walker>(e).unwrap();
    assert_eq!(walker.driver.planner.home, planner0.home);
    assert_eq!(walker.driver.planner.wander, planner0.wander);
    assert_eq!(world.get::<DirectiveDrive>(e).unwrap().stats, crate::directive_drive::DirectiveDriveStats::default());
    assert!(walker.driver.arrival_count() >= 3, "{} arrivals", walker.driver.arrival_count());
    assert!(farthest > 1.0 && farthest <= planner0.wander.distance + 1.0, "farthest {farthest} m");
}

/// The engine position `at` in Morrowind units (engine `(x, y, z)` is units `(x, -z, y)`).
#[allow(clippy::cast_possible_truncation)]
pub(super) fn units(at: WorldPos) -> [f32; 3] {
    let p = at.to_f64();
    [(p.x / UNIT_METERS_F64) as f32, (-p.z / UNIT_METERS_F64) as f32, (p.y / UNIT_METERS_F64) as f32]
}

fn position(app: &App, e: Entity) -> WorldPos {
    app.world().get::<Mover>(e).unwrap().loco.position
}

/// Runs until `key`'s stack is empty (a pushed travel arrived); returns where the actor stands.
fn walk_until_empty(app: &mut App, e: Entity, key: u128) -> WorldPos {
    for _ in 0..(20 * HZ) {
        app.update();
        if stack(app, key).is_empty() {
            return position(app, e);
        }
    }
    panic!("the travel never finished");
}

/// `MA2d4` (`OpenMW`: an empty `AiSequence` runs nothing): a script travel arrives, the stack is
/// empty, and the actor stays where it arrived instead of resuming the record wander at spawn.
#[test]
fn an_empty_stack_after_a_travel_stands_where_it_arrived() {
    let mut app = app_with(|_| {});
    let (e, _) = spawn(&mut app, 1, Vec::new());
    let point = home().offset(Vec3::new(8.0, 0.0, 0.0));
    let package = AiPackage::Travel(AiTravelPackage { location: units(point), reset: 0 });
    app.world_mut().write_message(ScriptAiPush { actor: ActorKey(1), package });
    let arrived = walk_until_empty(&mut app, e, 1);
    assert!(planar(arrived, point) <= 2.0, "arrived {} m from the point", planar(arrived, point));
    let arrivals = app.world().get::<Walker>(e).unwrap().driver.arrival_count();
    let mut farthest = 0.0_f32;
    for tick in 0..(10 * HZ) {
        app.update();
        assert!(app.world().get::<DirectiveDrive>(e).unwrap().stands(), "tick {tick}: the empty stack does not stand");
        farthest = farthest.max(planar(position(&app, e), arrived));
    }
    let tolerance = TRAVEL_END_TOLERANCE_M.default_value();
    assert!(farthest <= tolerance, "moved {farthest} m off the arrival (tolerance {tolerance} m)");
    assert_eq!(app.world().get::<Walker>(e).unwrap().driver.arrival_count(), arrivals, "the wander ran");
}

/// `MA2d4`: a script `AIWander` pushed after a walk wanders around where it first serves (the
/// arrival point), not around the spawn point.
#[test]
fn a_wander_pushed_after_a_walk_stays_near_the_arrival_point() {
    let mut app = app_with(|_| {});
    let (e, _) = spawn(&mut app, 1, Vec::new());
    let point = home().offset(Vec3::new(8.0, 0.0, 0.0));
    let package = AiPackage::Travel(AiTravelPackage { location: units(point), reset: 0 });
    app.world_mut().write_message(ScriptAiPush { actor: ActorKey(1), package });
    walk_until_empty(&mut app, e, 1);
    // 3 m around the arrival (the spawn point is 8 m away, outside it).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let distance = (3.0 / UNIT_METERS_F64) as u16;
    let package = AiPackage::Wander(AiWanderPackage { distance, idle2: 40, ..AiWanderPackage::default() });
    app.world_mut().write_message(ScriptAiPush { actor: ActorKey(1), package });
    let before = position(&app, e);
    app.update();
    let id = stack(&app, 1).top().expect("the pushed wander").id;
    let drive = app.world().get::<DirectiveDrive>(e).unwrap();
    let wander_home = drive.home(id).expect("the wander served");
    assert!(planar(wander_home, before) <= 0.05, "home {} m from where it stood", planar(wander_home, before));
    assert!(!drive.stands());
    let planner = &app.world().get::<Walker>(e).unwrap().driver.planner;
    assert_eq!(planner.home, wander_home);
    assert_eq!(planner.wander.idle_chances[0], 40, "the pushed package's idle table");
    let radius = planner.wander.distance;
    let mut farthest = 0.0_f32;
    for _ in 0..(40 * HZ) {
        app.update();
        farthest = farthest.max(planar(position(&app, e), wander_home));
    }
    assert!(farthest > 0.5, "the wander never walked ({farthest} m)");
    assert!(farthest <= radius + 1.0, "wandered {farthest} m from the arrival (radius {radius})");
    assert!(app.world().get::<Walker>(e).unwrap().driver.arrival_count() >= 2);
}

/// `MA2d4`: a repeating wander whose `Limit` runs out comes back under a new id with its idle
/// table and its home (`OpenMW` clones the package, `mInitialActorPosition` included).
#[test]
fn a_repeat_keeps_its_extras_and_home_under_the_new_id() {
    let mut app = app_with(|app| {
        app.insert_resource(GameClock::default());
    });
    let (e, ids) = spawn_with(&mut app, 1, Vec::new(), |s| s.repeating().limit(Limit::For { minutes: 60 }));
    let old = ids[0];
    app.update();
    let home0 = app.world().get::<DirectiveDrive>(e).unwrap().home(old).expect("served");
    let idle_table = app.world().get::<AiPackageExtras>(e).unwrap().get(old).cloned().expect("the idle table");
    app.world_mut().resource_mut::<GameClock>().skip(61 * 60_000);
    app.update();
    let s = stack(&app, 1);
    assert_eq!(s.status(old), DirectiveStatus::Ended);
    assert_eq!(s.len(), 1, "the repeat came back");
    let new = s.top().unwrap().id;
    assert!(new > old);
    let world = app.world();
    let extras = world.get::<AiPackageExtras>(e).unwrap();
    assert_eq!(extras.get(new), Some(&idle_table), "the idle table follows the new id");
    assert_eq!(extras.get(old), None);
    let drive = world.get::<DirectiveDrive>(e).unwrap();
    assert_eq!(drive.home(new), Some(home0), "the home follows the new id");
    assert_eq!(drive.home(old), None);
    assert_eq!(drive.stats.wander_retargets, 0, "the same wander, the same home");
}

/// `MA2d4`: an `AI_W` with a duration ends once, when the stack's `Limit` runs out (the wander
/// driver counts none): served up to it, then the empty stack stands.
#[test]
fn a_wander_duration_ends_once_at_its_limit() {
    let mut app = app_with(|app| {
        app.insert_resource(GameClock::default());
    });
    let (e, ids) = spawn_with(&mut app, 1, Vec::new(), |s| s.limit(Limit::For { minutes: 120 }));
    let stay = ids[0];
    for _ in 0..(5 * HZ) {
        app.update();
    }
    app.world_mut().resource_mut::<GameClock>().skip(119 * 60_000);
    app.update();
    assert_eq!(stack(&app, 1).status(stay), DirectiveStatus::Serving, "a minute is left");
    assert!(!app.world().get::<DirectiveDrive>(e).unwrap().stands());
    app.world_mut().resource_mut::<GameClock>().skip(2 * 60_000);
    app.update();
    assert_eq!(stack(&app, 1).status(stay), DirectiveStatus::Ended);
    assert!(stack(&app, 1).is_empty(), "no repeat");
    assert!(app.world().resource::<AiRuns>().get(ActorKey(1)).done, "GetAIPackageDone after the limit");
    let at = position(&app, e);
    let arrivals = app.world().get::<Walker>(e).unwrap().driver.arrival_count();
    let mut farthest = 0.0_f32;
    for _ in 0..(10 * HZ) {
        app.update();
        farthest = farthest.max(planar(position(&app, e), at));
    }
    assert!(app.world().get::<DirectiveDrive>(e).unwrap().stands());
    assert!(farthest <= TRAVEL_END_TOLERANCE_M.default_value(), "moved {farthest} m after the limit");
    assert_eq!(app.world().get::<Walker>(e).unwrap().driver.arrival_count(), arrivals, "the wander ran on");
}

/// `MA2d4`: a `StayNear` served by an actor spawned without a wander (a guard on post) gives it
/// the walker `attach` builds, around where it stands, and it wanders.
#[test]
fn a_stay_near_gives_an_actor_without_a_walker_one() {
    let mut app = app_with(|_| {});
    let filter = QueryFilter::for_class(&mw_bake::nav::areas(), mw_bake::nav::HUMANOID);
    let e = app
        .world_mut()
        .spawn((
            Mover::new(home(), 0.0, MoverParams::default(), WorldPos::ORIGIN),
            MoveIntent::default(),
            ActorSpace(nav_ws()),
            NavCorridor::new(ActorKey(1), mw_bake::nav::HUMANOID, nav_ws(), SPEED).with_filter(filter),
            Reaction::new(SPEED),
            AiActor(ActorKey(1)),
            DirectiveDrive::default(),
        ))
        .id();
    let radius = 4.0;
    let mut s = DirectiveStack::new(ActorKey(1), GameTime::default());
    let kind = DirectiveKind::StayNear { home: Location::new(nav_ws(), home()), radius };
    let _ = s.push(DirectiveSpec::new(kind, DirectiveSource::Script), GameTime::default(), &MorrowindPolicy, &mut Vec::new());
    app.world_mut().resource_mut::<AiDirectives>().insert(s);
    app.update();
    app.update();
    let world = app.world();
    let walker = world.get::<Walker>(e).expect("a walker was given");
    assert_eq!(walker.driver.planner.home, home());
    assert!((walker.driver.planner.wander.distance - radius).abs() < 1e-6);
    assert!((walker.driver.walk_speed - SPEED).abs() < 1e-6, "the reaction's walk speed");
    assert_eq!(world.get::<DirectiveDrive>(e).unwrap().stats.walkers_given, 1);
    let mut farthest = 0.0_f32;
    for _ in 0..(40 * HZ) {
        app.update();
        farthest = farthest.max(planar(position(&app, e), home()));
    }
    let world = app.world();
    assert_eq!(world.get::<DirectiveDrive>(e).unwrap().stats.walkers_given, 1, "given once");
    assert!(world.get::<Walker>(e).unwrap().driver.arrival_count() >= 2, "it never wandered");
    assert!(farthest > 0.5 && farthest <= radius + 1.0, "farthest {farthest} m (radius {radius})");
}

/// BG-582: how far a script's walk goes is Morrowind's rule, so the game's file says it; the framework sets no limit of its own.
#[test]
fn the_games_file_gives_a_walk_morrowinds_distances() {
    use sf_tunables_bevy::sf_tunables::presets;
    let framework = TravelSettings::default();
    assert!(framework.max_range_m > 1000.0, "{framework:?}");
    let mut app = app_with(|_| {});
    let mut db = sf_records::RecordDb::default();
    db.register_serde::<presets::TunableRecord>(presets::TUNABLE_KIND).expect("the kind");
    let src = db.add_source("mw", &[]);
    let read = sf_records::apply_record_file(&mut db, src, &mw_base::GAME.text("records/tunables.ron"), sf_records::RecordFormat::Ron);
    assert!(read.expect("tunables.ron parses").errors.is_empty());
    let values = sf_tunables_bevy::presets::mod_values(&db);
    let mut store = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
    let refused = presets::apply_mod_values(&mut store, values.iter().map(|(n, r, m)| (n.as_str(), r, m.clone())));
    assert!(!refused.iter().any(|r| r.contains("ai.travel.")), "{refused:?}");
    app.update();
    let game = app.world().resource::<TravelSettings>();
    assert!((f64::from(game.max_range_m) - 7168.0 * UNIT_METERS_F64).abs() < 0.05, "{game:?}");
    assert!((f64::from(game.end_tolerance_m) - 64.0 * UNIT_METERS_F64).abs() < 0.001, "{game:?}");
}

/// `AI11f`: a `GoTo` pushed with `source` toward the 8 m point, the travel range lowered to 5 m
/// after the first frame (the tunable's binding copies its default then). Returns how far the
/// actor got in 3 s and whether the `GoTo` still serves.
fn walk_past_the_range(source: DirectiveSource) -> (f32, bool) {
    let mut app = app_with(|_| {});
    let (e, _) = spawn(&mut app, 1, vec![]);
    app.update();
    app.world_mut().resource_mut::<TravelSettings>().max_range_m = 5.0;
    let point = Location::new(nav_ws(), home().offset(TRAVEL));
    {
        let mut dirs = app.world_mut().resource_mut::<AiDirectives>();
        let stack = dirs.get_mut(ActorKey(1)).unwrap();
        let now = stack.clock();
        stack.push(DirectiveSpec::new(DirectiveKind::GoTo(point.clone()), source), now, &MorrowindPolicy, &mut Vec::new());
    }
    let start = position(&app, e);
    for _ in 0..(3 * HZ) {
        app.update();
    }
    let serving = stack(&app, 1).serving().is_some_and(|d| matches!(d.spec.kind, DirectiveKind::GoTo(_)));
    (planar(position(&app, e), start), serving)
}

#[test]
fn a_schedule_go_to_past_the_travel_range_walks_a_script_one_stands() {
    let (script_m, script_serving) = walk_past_the_range(DirectiveSource::Script);
    assert!(script_serving, "the out-of-range script travel stays on the stack");
    assert!(script_m < 0.5, "the script travel stood (moved {script_m} m)");
    let (sched_m, sched_serving) = walk_past_the_range(DirectiveSource::Schedule);
    assert!(sched_serving, "the schedule walk is still under way");
    assert!(sched_m > 2.0, "the schedule walk moved only {sched_m} m in 3 s");
}

/// `AI21b`: an `Investigate` above the wander walks to its place like a `GoTo`, then stands there serving
/// (it never finishes on arrival: its `Limit` ends it), and the wander stays paused.
#[test]
fn an_investigation_walks_to_its_place_and_stands_there() {
    let mut app = app_with(|_| {});
    let point = home().offset(TRAVEL);
    let (e, ids) = spawn(&mut app, 1, vec![DirectiveKind::Investigate(Location::new(nav_ws(), point))]);
    let look = ids[0];
    for _ in 0..(20 * HZ) {
        app.update();
    }
    let at = position(&app, e);
    assert!(planar(at, point) <= 2.0, "stands {} m from the place", planar(at, point));
    assert_eq!(stack(&app, 1).status(look), DirectiveStatus::Serving, "arriving does not finish an investigation");
    let drive = app.world().get::<DirectiveDrive>(e).unwrap();
    assert_eq!((drive.stats.goto_started, drive.stats.goto_finished), (1, 0));
    assert!(app.world().get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().moved(), "the investigation owns the actor");
    assert_eq!(app.world().get::<Walker>(e).unwrap().driver.arrival_count(), 0, "the wander stayed paused");
}

/// A witness's walk to a guard as `sf_crime_bevy::walk_report` gives it (an `Investigate` of source `Reaction` and origin
/// `crime.report`, and an [`AiHurry`]), in the middle of the actor's wander: its body gets within reach faster than it
/// walks and stands there; taken back, it wanders on around its old home.
#[test]
fn a_crime_report_is_walked_in_a_hurry_and_then_the_wander_goes_on() {
    let mut app = app_with(|_| {});
    let (e, ids) = spawn(&mut app, 1, Vec::new());
    let stay = ids[0];
    for _ in 0..(5 * HZ) {
        app.update();
    }
    let wanders = |app: &App| app.world().get::<Walker>(e).unwrap().driver.arrival_count();
    let (from, before) = (position(&app, e), wanders(&app));
    let guard = from.offset(TRAVEL);
    let report = {
        let mut stacks = app.world_mut().resource_mut::<AiDirectives>();
        let stack = stacks.get_mut(ActorKey(1)).unwrap();
        let to = DirectiveKind::Investigate(Location::new(nav_ws(), guard));
        let spec = DirectiveSpec::new(to, DirectiveSource::Reaction).origin("crime.report");
        let clock = stack.clock();
        stack.push(spec, clock, &ModernPolicy, &mut Vec::new())
    };
    app.world_mut().entity_mut(e).insert(AiHurry(1.5));
    let mut arrived = None;
    for tick in 0..(20 * HZ) {
        app.update();
        assert_eq!(stack(&app, 1).status(report), DirectiveStatus::Serving, "tick {tick}");
        // The report arrives within 2 m of the guard (`crime.report.reach_m`).
        if planar(position(&app, e), guard) <= 2.0 {
            arrived = Some(tick);
            break;
        }
    }
    let ticks = arrived.expect("the witness never got to the guard");
    #[allow(clippy::cast_precision_loss)] // a few hundred ticks
    let walked = SPEED * ticks as f32 / HZ as f32;
    assert!(walked < planar(from, guard) - 2.0, "no faster than its walk: {ticks} ticks");

    // It comes to rest and stays while the directive serves.
    for _ in 0..(5 * HZ) {
        app.update();
    }
    let at = position(&app, e);
    for _ in 0..(5 * HZ) {
        app.update();
    }
    assert!(planar(at, guard) <= 2.0 && planar(position(&app, e), at) < 0.1, "it does not stand");
    assert_eq!((stack(&app, 1).status(report), wanders(&app)), (DirectiveStatus::Serving, before));

    // The walk is over: the directive and the hurry go.
    {
        let mut stacks = app.world_mut().resource_mut::<AiDirectives>();
        let stack = stacks.get_mut(ActorKey(1)).unwrap();
        let clock = stack.clock();
        stack.cancel(report, clock, &ModernPolicy, &mut Vec::new());
    }
    app.world_mut().entity_mut(e).remove::<AiHurry>();
    let mut far_late = 0.0_f32;
    for tick in 0..(60 * HZ) {
        app.update();
        if tick >= 20 * HZ {
            far_late = far_late.max(planar(position(&app, e), home()));
        }
    }
    assert_eq!(stack(&app, 1).status(stay), DirectiveStatus::Serving);
    assert!(wanders(&app) >= before + 2, "{} wander arrivals after the report, {before} before", wanders(&app));
    let radius = app.world().get::<Walker>(e).unwrap().driver.planner.wander.distance;
    assert!(far_late <= radius + 1.0, "wanders {far_late} m from its home (radius {radius})");
}

/// The tick before the counted system runs, and how many bodies it wrote since the start ([`count_body_writes`]).
#[derive(Resource)]
struct BodyWrites {
    before: Tick,
    writes: usize,
}

/// Counts how many bodies `system` writes, which runs after `from` and before `to` ([`body_writes`]).
pub(super) fn count_body_writes<A, B, C>(app: &mut App, from: impl IntoSystemSet<A>, system: impl IntoSystemSet<B> + Copy, to: impl IntoSystemSet<C>) {
    app.insert_resource(BodyWrites { before: Tick::new(0), writes: 0 }).add_systems(
        FixedUpdate,
        (
            (|now: SystemChangeTick, mut seen: ResMut<BodyWrites>| seen.before = now.this_run()).after(from).before(system),
            (|now: SystemChangeTick, bodies: Query<Ref<sf_people_bevy::performer::WalkerBody>>, mut seen: ResMut<BodyWrites>| {
                let written = bodies.iter().filter(|b| b.last_changed().is_newer_than(seen.before, now.this_run())).count();
                seen.writes += written;
            })
                .after(system)
                .before(to),
        ),
    );
}

pub(super) fn body_writes(app: &App) -> usize {
    app.world().resource::<BodyWrites>().writes
}

/// Who stands where its investigation led asked the navmesh when it came to stand, not every tick; and no body is written
/// while what its directive asks of it stays, neither the stander's nor a wanderer's.
#[test]
fn who_stands_at_an_investigation_asks_and_writes_nothing() {
    let mut app = app_with(|app| count_body_writes(app, GreetSystems::Apply, drive_directives::<crate::directive_drive::MwRoutines>, HostSystems::Activity));
    let asked = |app: &App, e| app.world().get::<DirectiveDrive>(e).unwrap().stats.navmesh_asked;
    let (wanderer, _) = spawn(&mut app, 2, vec![]);
    let (e, _) = spawn(&mut app, 1, vec![DirectiveKind::Investigate(Location::new(nav_ws(), home().offset(TRAVEL)))]);
    for _ in 0..(20 * HZ) {
        app.update();
    }
    assert!(body_writes(&app) > 0 && asked(&app, e) > 60, "its walk is a write and asks as it goes: {} asked", asked(&app, e));
    let (writes_0, asked_0, at) = (body_writes(&app), asked(&app, e), position(&app, e));
    for _ in 0..100 {
        app.update();
    }
    assert!(planar(position(&app, e), at) < 0.01, "it stands");
    assert_eq!((asked(&app, e) - asked_0, body_writes(&app) - writes_0), (0, 0), "asked and written while it stands");
    assert_eq!(asked(&app, wanderer), 0, "who goes nowhere asks nothing here");

    app.world_mut().resource_mut::<NavMeshes>().set_changed();
    app.update();
    assert_eq!(asked(&app, e) - asked_0, 1, "the tiles changed: asked again");
}

/// The room's tiles, 4 m each: there up to `x` = 24 m, 4 m east of home, `east` from there on.
fn tiles_east(app: &mut App, east: TileState) {
    let class = mw_bake::nav::HUMANOID;
    if !app.world().contains_resource::<BakedNavRing>() {
        let dir = tempfile::tempdir().unwrap();
        let layout = RingLayout {
            classes: vec![ClassTiling { class, tile_size: 4.0 }],
            regions: std::collections::BTreeMap::new(),
            default_regions: vec![RegionFrame { region: 0, origin: WorldPos::ORIGIN }],
        };
        let store = sf_bake::Store::open(dir.path()).unwrap();
        app.insert_resource(BakedNavRing::new(store, std::sync::Arc::default(), layout, None));
    }
    let mut ring = app.world_mut().resource_mut::<BakedNavRing>();
    for x in 0..10 {
        for z in 0..10 {
            let state = if x < 6 { TileState::Resident } else { east };
            ring.ring_mut().settle(TileKey { ws: nav_ws(), class, region: 0, x, z }, state);
        }
    }
}

/// The game's own walks, a directive's and a wander's, stand at a walking tile still being built far longer than a stuck walk
/// may, without giving up and asking again, and go on once it is there.
#[test]
fn a_go_to_and_a_wander_stand_at_a_tile_being_built_and_walk_on() {
    for goes in [true, false] {
        let mut app = app_with(|_| {});
        tiles_east(&mut app, TileState::Building);
        let to = DirectiveKind::GoTo(Location::new(nav_ws(), home().offset(TRAVEL)));
        let (e, ids) = spawn(&mut app, 1, if goes { vec![to] } else { Vec::new() });
        let failed = |app: &App| {
            let walker = app.world().get::<Walker>(e).unwrap();
            app.world().get::<DirectiveDrive>(e).unwrap().stats.goto_failed_walks + walker.driver.stuck_count()
        };
        let (mut stood, mut longest) = (0, 0);
        for tick in 0..(90 * HZ) {
            app.update();
            assert_eq!(failed(&app), 0, "tick {tick}: gave up");
            stood = if app.world().get::<NavCorridor>(e).unwrap().stands_for_tiles() { stood + 1 } else { 0 };
            longest = longest.max(stood);
            assert!(position(&app, e).to_f64().x < 25.0, "tick {tick}: past the edge");
            if stood > 20 * HZ {
                break;
            }
        }
        assert!(longest > 20 * HZ, "never stood at the edge: {longest} ticks at most");
        tiles_east(&mut app, TileState::Resident);
        let before = app.world().get::<Walker>(e).unwrap().driver.arrival_count();
        let goes_on = (0..(20 * HZ)).any(|_| {
            app.update();
            if goes {
                stack(&app, 1).status(ids[0]) == DirectiveStatus::Ended
            } else {
                app.world().get::<Walker>(e).unwrap().driver.arrival_count() > before
            }
        });
        assert!(goes_on && failed(&app) == 0, "go-to {goes}: never walked on");
    }
}

/// Three people with one goal beyond a tile being built, `queue_m` for `ai.nav.corridor.wait_queue_m`: who gave up in 30 s.
fn people_at_a_tile_being_built(queue_m: f32) -> (App, Vec<(u128, DirectiveId)>, Vec<u128>) {
    let mut app = app_with(|_| {});
    {
        let mut t = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
        let id = t.0.id_of(&sf_nav_bevy::corridor::CORRIDOR_WAIT_QUEUE_M).expect("registered");
        t.0.write(id, queue_m, sf_tunables_bevy::SetBy::Console).expect("in range");
    }
    tiles_east(&mut app, TileState::Building);
    let to = Location::new(nav_ws(), home().offset(TRAVEL));
    let people: Vec<_> = (1..=3_u8)
        .map(|n| {
            let (e, ids) = spawn(&mut app, u128::from(n), vec![DirectiveKind::GoTo(to.clone())]);
            app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = home().offset(Vec3::X * -1.5 * f32::from(n - 1));
            (e, u128::from(n), ids[0])
        })
        .collect();
    for _ in 0..(30 * HZ) {
        app.update();
    }
    let gave_up = |e: Entity| app.world().get::<DirectiveDrive>(e).unwrap().stats.goto_failed_walks > 0;
    let failed = people.iter().filter(|(e, ..)| gave_up(*e)).map(|(_, n, _)| *n).collect();
    (app, people.into_iter().map(|(_, n, go)| (n, go)).collect(), failed)
}

/// Who stands behind the first at the edge waits as they do, and everybody gets there once the tile is there. With no room
/// for a queue some give up.
#[test]
fn people_behind_the_first_at_a_tile_being_built_wait_too() {
    let (mut app, people, failed) = people_at_a_tile_being_built(4.0);
    assert_eq!(failed, [0; 0], "gave up");
    tiles_east(&mut app, TileState::Resident);
    let there = (0..(30 * HZ)).any(|_| {
        app.update();
        people.iter().all(|(n, go)| stack(&app, *n).status(*go) == DirectiveStatus::Ended)
    });
    assert!(there, "not everybody walked on");

    let (.., failed) = people_at_a_tile_being_built(0.0);
    assert!(!failed.is_empty(), "the setting changes nothing");
}

/// The tile under somebody who stands where its investigation led goes and comes back: it asks each time, stops being
/// served without a floor, and is served again on the new one.
#[test]
fn a_tile_that_goes_and_comes_back_under_a_stander_is_asked_for() {
    use sf_nav::{AgentClass, BuildConfig, LinkRules, TileInput};

    let mut app = app_with(|_| {});
    let (e, _) = spawn(&mut app, 1, vec![DirectiveKind::Investigate(Location::new(nav_ws(), home().offset(TRAVEL)))]);
    for _ in 0..(20 * HZ) {
        app.update();
    }
    let asked = |app: &App| app.world().get::<DirectiveDrive>(e).unwrap().stats.navmesh_asked;
    let walks = |app: &App| app.world().get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().asked(sf_people_bevy::performer::Part::Walk).is_some();
    let before = asked(&app);
    app.update();
    assert_eq!((asked(&app), walks(&app)), (before, true), "it stands");

    let meshes = &mut app.world_mut().resource_mut::<NavMeshes>().0;
    let key = meshes.tile_summaries()[0].key.clone();
    assert!(meshes.remove_tile(&key));
    app.update();
    assert_eq!((asked(&app), walks(&app)), (before + 1, false), "the floor is gone");

    let class = AgentClass { id: key.class, radius: 0.3, height: 1.8, max_climb: 0.5, max_slope_deg: 45.0, can_swim: false, links: LinkRules::NONE };
    let floor = TileInput {
        tile_x: key.x,
        tile_z: key.z,
        verts: vec![Vec3::ZERO, Vec3::Z * 40.0, Vec3::new(40.0, 0.0, 40.0), Vec3::X * 40.0],
        tris: vec![[0, 1, 2], [0, 2, 3]],
        tri_areas: vec![mw_bake::nav::GROUND; 2],
        volumes: Vec::new(),
    };
    let meshes = &mut app.world_mut().resource_mut::<NavMeshes>().0;
    let cfg = BuildConfig { class, cell_size: 1.0, cell_height: 0.1, tile_cells: 40, detail_spacing: 6.0, detail_error: 0.1 };
    let blob = meshes.build_tile(&floor, &cfg, &mw_bake::nav::areas()).unwrap();
    meshes.add_tile(key, &blob).unwrap();
    let gone = asked(&app);
    app.update();
    assert_eq!((asked(&app), walks(&app)), (gone + 1, true), "the floor is back");
}
