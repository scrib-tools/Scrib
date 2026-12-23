//! Headless: a witness walks to a guard ([`crate::walk_report`]), and the clock while that is switched off. Bodies are moved by hand; one tick is half a second.

use bevy_app::{App, FixedUpdate};
use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, HostileReason, ModernPolicy, PerceptTarget};
use sf_ai_bevy::body::AiHurry;
use sf_ai_bevy::{AiActor, AiCannotReport, AiDirectives, AiFlight, AiHostilities, AiPerceptClock};
use sf_controller_bevy::{Dormant, Held, Mover};
use sf_coords::WorldPos;
use sf_crime::{Recognition, Report, ReportId, ReportState, ReportTarget};
use sf_ids::{ActorKey, PlayerKey};
use sf_records::RecordId;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::WorldspaceId;

use super::*;
use crate::tests_arrest::{P, app, jur, origin};

const NEAR: ActorKey = ActorKey(21);
const FAR: ActorKey = ActorKey(22);
const GUARD: ActorKey = ActorKey(31);
const OTHER: ActorKey = ActorKey(32);

fn at(x: f32) -> WorldPos {
    WorldPos::ORIGIN.offset(glam::Vec3::new(x, 0.0, 0.0))
}

#[allow(clippy::default_trait_access)] // `MoverParams` is not a dependency
fn body(app: &mut App, key: ActorKey, x: f32, guard: bool) -> Entity {
    let mover = Mover::new(at(x), 0.0, Default::default(), WorldPos::ORIGIN);
    app.world_mut().resource_mut::<AiDirectives>().insert(DirectiveStack::new(key, GameTime::default()));
    let e = app.world_mut().spawn((AiActor(key), mover, CrimeSpace(WorldspaceId::new("hall")))).id();
    if guard {
        app.world_mut().entity_mut(e).insert(LawEnforcer(jur("a")));
    }
    e
}

fn set(app: &mut App, name: &'static str, value: &'static str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
}

/// Witnesses at 10 m and 14 m who walk, no guard; the crime they saw is filed.
fn scene() -> (App, Entity, Entity) {
    let (mut app, near, far) = unswitched();
    set(&mut app, "crime.report.walk", "true");
    (app, near, far)
}

/// [`scene`] at the default of `crime.report.walk`.
fn unswitched() -> (App, Entity, Entity) {
    let mut app = app(0, 0);
    app.init_resource::<AiDirectives>().init_resource::<AiHostilities>();
    let (near, far) = (body(&mut app, NEAR, 10.0, false), body(&mut app, FAR, 14.0, false));
    let mut law = app.world_mut().resource_mut::<CrimeLaw>();
    let crime = law.ledger_mut(P, &jur("a")).open();
    for (id, reporter) in [(1, NEAR), (2, FAR)] {
        let report = Report {
            id: ReportId(id),
            crime,
            offender: P,
            reporter,
            jurisdiction: jur("a"),
            recognition: Recognition::Identified,
            target: ReportTarget::Post(origin()),
            kind: RecordId::new("mischief"),
            arg: 0,
            place: origin(),
            item: None,
            born: 0,
            state: ReportState::Pending,
        };
        law.reports.insert(report.id, report);
    }
    (app, near, far)
}

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn put(app: &mut App, who: Entity, x: f32) {
    app.world_mut().get_mut::<Mover>(who).expect("a body").loco.position = at(x);
}

/// Whether report `id` is still open.
fn open(app: &App, id: u64) -> bool {
    app.world().resource::<CrimeLaw>().report(ReportId(id)).is_some()
}

fn guard_of(app: &App, who: ActorKey) -> Option<ActorKey> {
    app.world().resource::<CrimeReportWalks>().guard_of(who)
}

/// The goals of the walks on `who`'s stack.
fn walk(app: &App, who: ActorKey) -> Vec<WorldPos> {
    let stack = app.world().resource::<AiDirectives>().get(who).expect("a stack");
    stack.iter().filter_map(|d| if let DirectiveKind::Investigate(l) = &d.spec.kind { Some(l.pos) } else { None }).collect()
}

/// How the reports ended since the last call.
fn ends(app: &mut App) -> Vec<(u64, ReportState)> {
    let changed: Vec<_> = app.world_mut().resource_mut::<Messages<ReportStateChanged>>().drain().collect();
    changed.into_iter().map(|c| (c.0.report.0, c.0.state)).filter(|(_, s)| s.is_settled()).collect()
}

#[test]
fn the_nearest_witness_walks_and_nothing_is_reported_before_it_is_there() {
    let (mut app, near, _) = scene();
    body(&mut app, GUARD, 0.0, true);
    for x in [10.0, 8.0, 6.0, 4.0, 2.5] {
        put(&mut app, near, x);
        run(&mut app, 6);
        assert_eq!(ends(&mut app), [], "{x} m off");
    }
    assert_eq!(guard_of(&app, NEAR), Some(GUARD));
    assert_eq!(walk(&app, NEAR), [at(0.0)], "one walk");
    assert_eq!(app.world().get::<AiHurry>(near), Some(&AiHurry(1.5)));
    assert!(walk(&app, FAR).is_empty(), "one witness is enough");
    put(&mut app, near, 1.5);
    run(&mut app, 2);
    assert_eq!(ends(&mut app), [(1, ReportState::Delivered)]);
    assert!(walk(&app, NEAR).is_empty() && app.world().get::<AiHurry>(near).is_none(), "back to its day");
}

#[test]
fn a_killed_witness_reports_nothing_and_the_next_one_goes() {
    let (mut app, near, far) = scene();
    body(&mut app, GUARD, 0.0, true);
    run(&mut app, 2);
    app.world_mut().entity_mut(near).insert(AiCannotReport);
    run(&mut app, 3);
    assert_eq!(ends(&mut app), [(1, ReportState::Cancelled(sf_crime::CancelCause::Dead))]);
    assert_eq!((walk(&app, NEAR), guard_of(&app, FAR)), (vec![], Some(GUARD)));
    put(&mut app, far, 1.0);
    run(&mut app, 2);
    assert_eq!(ends(&mut app), [(2, ReportState::Delivered)]);
}

#[test]
fn someone_busy_does_not_walk_until_that_is_over() {
    let (mut app, near, far) = scene();
    app.world_mut().entity_mut(far).insert(AiCannotReport);
    body(&mut app, GUARD, 0.0, true);
    run(&mut app, 2);
    assert_eq!(walk(&app, NEAR).len(), 1);
    // A fight.
    let quarrel = PerceptTarget::Player(PlayerKey(1));
    let clock = AiPerceptClock::default().clock();
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(NEAR).add(quarrel, HostileReason::Host, clock, &sf_ai::CombatConfig::default());
    run(&mut app, 2);
    assert!(walk(&app, NEAR).is_empty(), "it fights");
    app.world_mut().resource_mut::<AiHostilities>().entry(NEAR).drop_target(quarrel);
    run(&mut app, 2);
    assert_eq!(walk(&app, NEAR).len(), 1, "and goes on");
    // Held by physics in front of the player: neither walking nor "gone".
    app.world_mut().entity_mut(near).insert(Held);
    run(&mut app, 60);
    assert!(walk(&app, NEAR).is_empty() && open(&app, 1));
    app.world_mut().entity_mut(near).remove::<(Held, Dormant)>();
    // A script's order, and company it keeps.
    for (kind, source) in [
        (DirectiveKind::Custom(RecordId::new("a_part")), DirectiveSource::Script),
        (DirectiveKind::Follow(OTHER), DirectiveSource::Record),
    ] {
        let spec = DirectiveSpec::new(kind, source);
        *app.world_mut().resource_mut::<AiDirectives>().get_mut(NEAR).expect("a stack") = DirectiveStack::new(NEAR, GameTime::default());
        let mut stacks = app.world_mut().resource_mut::<AiDirectives>();
        stacks.get_mut(NEAR).expect("a stack").push(spec, GameTime::default(), &ModernPolicy, &mut Vec::new());
        app.world_mut().insert_resource(CrimeReportWalks::default());
        run(&mut app, 4);
        assert!(walk(&app, NEAR).is_empty(), "{source:?}");
    }
    assert!(open(&app, 1));
}

#[test]
fn another_guard_is_tried_when_the_first_dies_or_cannot_be_reached() {
    let (mut app, near, far) = scene();
    app.world_mut().entity_mut(far).insert(AiCannotReport);
    let first = body(&mut app, GUARD, 0.0, true);
    body(&mut app, OTHER, -20.0, true);
    run(&mut app, 2);
    assert_eq!(guard_of(&app, NEAR), Some(GUARD), "the nearer");
    run(&mut app, 18);
    assert_eq!((guard_of(&app, NEAR), walk(&app, NEAR)), (Some(OTHER), vec![at(-20.0)]), "8 s without a step");
    run(&mut app, 18);
    assert_eq!(guard_of(&app, NEAR), Some(GUARD), "neither: from the start");
    put(&mut app, near, 6.0);
    put(&mut app, first, 1.0);
    run(&mut app, 1);
    assert_eq!(walk(&app, NEAR), [at(0.0)], "a step is no reason to plan again");
    put(&mut app, first, 2.0);
    run(&mut app, 1);
    assert_eq!(walk(&app, NEAR), [at(2.0)], "the guard went on");
    app.world_mut().entity_mut(first).insert(AiCannotReport);
    run(&mut app, 1);
    assert_eq!(guard_of(&app, NEAR), Some(OTHER));
    put(&mut app, near, -19.0);
    run(&mut app, 2);
    assert_eq!(ends(&mut app).last(), Some(&(1, ReportState::Delivered)));
}

#[test]
fn without_a_guard_the_word_gets_out_at_the_door_and_outdoors_not_at_all() {
    let (mut app, near, _) = scene();
    run(&mut app, 60);
    assert!(open(&app, 1) && walk(&app, NEAR).is_empty(), "nowhere to go");
    app.world_mut().resource_mut::<ReportExits>().0.insert(WorldspaceId::new("hall"), vec![at(40.0), at(-3.0)]);
    run(&mut app, 2);
    assert_eq!(walk(&app, NEAR), [at(-3.0)], "the nearer door");
    let guard = body(&mut app, GUARD, -30.0, true);
    run(&mut app, 2);
    assert_eq!(guard_of(&app, NEAR), Some(GUARD), "a guard came in");
    app.world_mut().entity_mut(guard).despawn();
    run(&mut app, 2);
    put(&mut app, near, -2.0);
    run(&mut app, 2);
    assert_eq!(ends(&mut app), [(1, ReportState::Delivered)]);
}

#[test]
fn a_walk_nobody_can_see_ends_on_the_clock_and_one_not_begun_never() {
    let (mut app, near, far) = scene();
    app.world_mut().entity_mut(near).insert(Dormant);
    app.world_mut().entity_mut(far).insert(Dormant);
    run(&mut app, 100);
    assert!(open(&app, 1) && open(&app, 2), "nobody had set out");
    app.world_mut().entity_mut(near).remove::<Dormant>();
    body(&mut app, GUARD, 0.0, true);
    app.world_mut().write_message(SetTunable::new("crime.report.away_s", "5", SetBy::Console));
    app.update();
    run(&mut app, 2);
    app.world_mut().entity_mut(near).despawn();
    run(&mut app, 8);
    assert_eq!(ends(&mut app), [], "5 s are 10 ticks");
    run(&mut app, 4);
    assert_eq!(ends(&mut app), [(1, ReportState::Delivered)]);
}

#[test]
fn a_walk_saved_on_the_way_starts_again_after_a_load() {
    let (mut old, ..) = scene();
    body(&mut old, GUARD, 0.0, true);
    run(&mut old, 10);
    old.world_mut().resource_mut::<CrimeLaw>().reports.values_mut().for_each(|r| r.born = 900);
    run(&mut old, 2);
    let save = crime_save(old.world()).expect("open reports");
    let stack = old.world().resource::<AiDirectives>().get(NEAR).expect("a stack").clone();
    assert_eq!(stack.len(), 1, "saved in mid-walk");

    let (mut app, ..) = scene();
    body(&mut app, GUARD, 0.0, true);
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    crime_load(app.world_mut(), save);
    run(&mut app, 2);
    assert_eq!(walk(&app, NEAR), [at(0.0)], "one walk, not two");
    run(&mut app, 340);
    assert!(open(&app, 1) && open(&app, 2), "170 s after the load");
    run(&mut app, 20);
    assert!(!open(&app, 1) && !open(&app, 2), "180 s");

    let (mut again, near_again, _) = scene();
    body(&mut again, GUARD, 0.0, true);
    let save = crime_save(again.world()).expect("open reports");
    crime_load(again.world_mut(), save);
    put(&mut again, near_again, 1.0);
    run(&mut again, 2);
    assert_eq!(ends(&mut again), [(1, ReportState::Delivered)]);
}

/// The robbed smith goes for the thief, who runs.
#[test]
fn a_witness_who_fights_the_offender_tells_once_the_offender_is_gone() {
    let (mut app, near, far) = scene();
    app.world_mut().entity_mut(far).insert(AiCannotReport);
    body(&mut app, GUARD, 0.0, true);
    let clock = AiPerceptClock::default().clock();
    let thief = PerceptTarget::Player(PlayerKey(1));
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(NEAR).add(thief, HostileReason::Host, clock, &sf_ai::CombatConfig::default());
    run(&mut app, 60);
    assert!(open(&app, 1) && walk(&app, NEAR).is_empty(), "half a minute of fighting");
    let _ = ends(&mut app);
    app.world_mut().entity_mut(near).insert(Dormant);
    run(&mut app, 43);
    assert_eq!(ends(&mut app), [(1, ReportState::Delivered)], "20 s after the thief left");
}

/// Sent off in mid-flight it would stand still for the walk, and the guard would count as out of reach.
#[test]
fn a_witness_who_runs_away_tells_once_it_is_over_and_the_guard_is_still_the_one() {
    let (mut app, near, far) = scene();
    app.world_mut().entity_mut(far).insert(AiCannotReport);
    body(&mut app, GUARD, 0.0, true);
    run(&mut app, 2);
    assert_eq!(guard_of(&app, NEAR), Some(GUARD), "on its way");
    app.world_mut().entity_mut(near).insert(AiFlight::begin(PerceptTarget::Player(PlayerKey(1)), at(12.0), (at(10.0), 0.0), 0));
    run(&mut app, 60);
    assert!(open(&app, 1) && walk(&app, NEAR).is_empty() && guard_of(&app, NEAR).is_none(), "half a minute on the run");
    assert!(app.world().get::<AiHurry>(near).is_none());
    app.world_mut().entity_mut(near).remove::<AiFlight>();
    run(&mut app, 1);
    assert_eq!(guard_of(&app, NEAR), Some(GUARD));
    put(&mut app, near, 1.0);
    let _ = ends(&mut app);
    run(&mut app, 2);
    assert_eq!(ends(&mut app), [(1, ReportState::Delivered)]);
}

#[test]
fn the_tunables_reach_the_walk_and_switched_off_nobody_goes() {
    let (mut app, near, _) = scene();
    body(&mut app, GUARD, 0.0, true);
    set(&mut app, "crime.report.hurry", "3");
    set(&mut app, "crime.report.stuck_s", "2");
    set(&mut app, "crime.report.replan_m", "5");
    set(&mut app, "crime.report.reach_m", "6");
    let s = *app.world().resource::<CrimeWalkSettings>();
    assert_eq!(s, CrimeWalkSettings { walk: true, reach_m: 6.0, hurry: 3.0, replan_m: 5.0, stuck_s: 2.0, away_s: 20.0 });
    run(&mut app, 2);
    assert_eq!(app.world().get::<AiHurry>(near), Some(&AiHurry(3.0)));
    set(&mut app, "crime.witness.enabled", "false");
    run(&mut app, 1);
    assert!(walk(&app, NEAR).is_empty() && walk(&app, FAR).is_empty());
    set(&mut app, "crime.witness.enabled", "true");
    put(&mut app, near, 5.0);
    run(&mut app, 2);
    assert_eq!(ends(&mut app), [(1, ReportState::Delivered)], "6 m is close enough");
}

/// The default (`crime.report.walk` off): 20 s are 40 ticks.
#[test]
fn switched_off_the_report_arrives_by_the_clock_and_never_from_the_dead() {
    let (mut app, _, far) = unswitched();
    body(&mut app, GUARD, 0.0, true);
    app.world_mut().entity_mut(far).insert(AiCannotReport);
    run(&mut app, 38);
    assert_eq!(ends(&mut app), [(2, ReportState::Cancelled(sf_crime::CancelCause::Dead))]);
    assert!(open(&app, 1) && walk(&app, NEAR).is_empty() && guard_of(&app, NEAR).is_none(), "nobody moves");
    run(&mut app, 4);
    assert_eq!(ends(&mut app), [(1, ReportState::Delivered)]);
    run(&mut app, 60);
    assert_eq!(ends(&mut app), [], "once");
}

#[test]
fn switched_off_in_mid_walk_the_witness_goes_home_and_the_report_arrives_once() {
    let (mut app, near, far) = scene();
    app.world_mut().entity_mut(far).insert(AiCannotReport);
    body(&mut app, GUARD, 0.0, true);
    run(&mut app, 4);
    assert!(walk(&app, NEAR).len() == 1 && app.world().get::<AiHurry>(near).is_some());
    let state = |app: &App| app.world().resource::<CrimeLaw>().report(ReportId(1)).map(|r| r.state);
    assert_eq!(state(&app), Some(ReportState::Walking(GUARD)));
    let _ = ends(&mut app);
    set(&mut app, "crime.report.walk", "false");
    run(&mut app, 1);
    assert!(walk(&app, NEAR).is_empty() && app.world().get::<AiHurry>(near).is_none() && guard_of(&app, NEAR).is_none());
    // Next to the guard: no longer how it arrives.
    put(&mut app, near, 1.0);
    run(&mut app, 30);
    assert_eq!(ends(&mut app), [], "17.5 s");
    run(&mut app, 60);
    assert_eq!(ends(&mut app), [(1, ReportState::Delivered)]);
}

#[test]
fn switched_on_while_the_clock_runs_the_walk_alone_delivers() {
    let (mut app, near, far) = unswitched();
    app.world_mut().entity_mut(far).insert(AiCannotReport);
    body(&mut app, GUARD, 0.0, true);
    run(&mut app, 30);
    let _ = ends(&mut app);
    set(&mut app, "crime.report.walk", "true");
    for x in [10.0, 8.0, 6.0, 4.0] {
        put(&mut app, near, x);
        run(&mut app, 10);
    }
    assert_eq!(ends(&mut app), [], "35 s: the clock no longer counts");
    assert_eq!(guard_of(&app, NEAR), Some(GUARD));
    put(&mut app, near, 1.0);
    run(&mut app, 60);
    assert_eq!(ends(&mut app), [(1, ReportState::Delivered)]);
}
