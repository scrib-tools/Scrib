//! `AI27d2a`: the game's shelter seam ([`nearest_public`]) on a hand-built door graph, and a
//! storm on the drive harness (a flat 40 m room with one fade door into `inside`, a public
//! interior): an awake shelterer and a tier-0 one get the shelter pair under Morrowind's rules, the
//! awake one walks to the door, a guard keeps its routine, and the clear sends each out at its own
//! leave minute.

use std::collections::{BTreeSet, HashMap};

use bevy_app::App;
use bevy_math::{Vec2, Vec3};
use mw_ai::MorrowindAmbientRules;
use sf_ai::{AmbientConfig, AmbientInput, DirectiveKind, DirectiveSource, NightEdges};
use sf_ai_bevy::{AiAmbient, AiLogical};
use sf_calendar::{Calendar, CalendarView};
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::{ActorKey, GameInstant};
use sf_nav::{DoorState, LinkFlags, TraverseTimes, WorldGraph};
use sf_nav_bevy::{NavDoorStates, NavWorldGraph};
use sf_sky_bevy::GameClock;
use sf_world::{DoorLink, LinkEnd, LinkId, Location, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;

use super::cross_goto_tests::inside;
use super::directive_drive_tests::{HZ, spawn, stack};
use super::drive_tests::{SPEED, app_with, home, nav_ws};
use crate::ambient::{AmbientShelters, nearest_public};
use crate::directive_drive::DirectiveDrive;

const MIN: u64 = 60_000;
const AWAKE: u128 = 1;
const TIER0: u128 = 2;
const GUARD: u128 = 3;

fn t(h: u64, m: u64) -> GameInstant {
    GameInstant((h * 60 + m) * MIN)
}

fn far() -> WorldspaceId {
    WorldspaceId::new("far")
}

fn end(l: &Location) -> LinkEnd {
    let frame = WorldTransform::from_pos(l.pos);
    LinkEnd { worldspace: l.worldspace.clone(), frame, arrival: frame, door: None, extent: Vec2::ZERO }
}

fn front(x_m: f32) -> Location {
    Location::new(nav_ws(), home().offset(Vec3::new(x_m, 0.0, 0.0)))
}

fn origin(ws: WorldspaceId) -> Location {
    Location::new(ws, WorldPos::ORIGIN)
}

/// `inside` behind a door 6 m east of home, `far` behind one 15 m west.
fn two_doors() -> (WorldGraph, LinkId, LinkId) {
    let near = DoorLink { a: end(&front(6.0)), b: end(&origin(inside())), two_way: true };
    let away = DoorLink { a: end(&front(-15.0)), b: end(&origin(far())), two_way: true };
    let (n, a) = (near.id(), away.id());
    let approach = |e: &LinkEnd| Some(Location::new(e.worldspace.clone(), e.frame.pos));
    (WorldGraph::build(&[near, away], approach, |_: &DoorLink| LinkFlags::empty()), n, a)
}

#[test]
fn the_nearest_public_interior_by_route_time_through_open_doors() {
    let (graph, near, _) = two_doors();
    let public = BTreeSet::from([inside(), far()]);
    let at = Location::new(nav_ws(), home());
    let open = |_: LinkId| DoorState::Closed;
    let locked = |id: LinkId| if id == near { DoorState::Locked } else { DoorState::Closed };
    let tr = TraverseTimes::default();
    let pick = |door: &dyn Fn(LinkId) -> DoorState, max_s: f32| nearest_public(&graph, &public, door, tr, &at, SPEED, max_s);

    let (ws, goal, cost) = pick(&open, 60.0).expect("inside");
    assert_eq!(ws, inside());
    assert_eq!(goal, origin(inside()), "the door front inside");
    assert!((cost - (6.0 / f64::from(SPEED) + tr.fade_s)).abs() < 1e-6, "{cost}");
    // The near door locked: the far one, 15 m away.
    let (ws, _, cost) = pick(&locked, 60.0).expect("far");
    assert_eq!(ws, far());
    assert!((cost - (15.0 / f64::from(SPEED) + tr.fade_s)).abs() < 1e-6, "{cost}");
    // Too far to be worth it: none.
    assert_eq!(pick(&locked, 8.0), None);
    // Only `far` public: none within 3 s.
    let only_far = BTreeSet::from([far()]);
    assert_eq!(nearest_public(&graph, &only_far, &open, tr, &at, SPEED, 3.0), None);
    // From inside: the interior the actor stands in is skipped, `far` has no door out into it.
    let indoors = origin(inside());
    assert_eq!(nearest_public(&graph, &public, &open, tr, &indoors, SPEED, 600.0), None);
    // No walk speed: none.
    assert_eq!(nearest_public(&graph, &public, &open, tr, &at, 0.0, 60.0), None);
}

fn ambient_of(app: &App, key: u128) -> Vec<&'static str> {
    stack(app, key).iter().filter(|d| d.spec.source == DirectiveSource::Ambient).map(|d| d.spec.kind.name()).collect()
}

fn read(app: &mut App, storm: f32, now: GameInstant) {
    let hour = 13.0;
    let mut amb = app.world_mut().resource_mut::<AiAmbient>();
    amb.read(AmbientInput { storm, rain: 0.0, hour }, &AmbientConfig::default(), now);
}

fn set_clock(app: &mut App, now: GameInstant) {
    app.world_mut().resource_mut::<GameClock>().now = now;
}

/// The room with the door graph, `inside` public, the rules over the awake and tier-0
/// shelterers (the guard is not one), at 13:00 with clear keys.
fn town() -> (App, bevy_ecs::entity::Entity, bevy_ecs::entity::Entity) {
    let (graph, id) = super::cross_goto_tests::graph();
    let mut app = app_with(|app| {
        app.insert_resource(GameClock::new(t(13, 0), 0.0))
            .insert_resource(NavWorldGraph(graph))
            .insert_resource(NavDoorStates(HashMap::from([(id, DoorState::Closed)])))
            .insert_resource(ActiveWorldspace(Some(nav_ws())))
            .init_resource::<AiLogical>();
    });
    let (awake, _) = spawn(&mut app, AWAKE, vec![]);
    let (guard, _) = spawn(&mut app, GUARD, vec![]);
    let (tier0, _) = spawn(&mut app, TIER0, vec![]);
    app.update();
    // The tier-0 actor: out of the processing range, demoted by the tier-0 Enter (its body kept,
    // as `slot_use_tests` does).
    app.world_mut().entity_mut(tier0).insert(Dormant);
    app.update();
    assert!(app.world().resource::<AiLogical>().contains(ActorKey(TIER0)), "demoted");

    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let night = NightEdges { dusk_h: 19.0, dawn_h: 6.0 };
    let rules = MorrowindAmbientRules::new(night, BTreeSet::from([ActorKey(AWAKE), ActorKey(TIER0)]));
    app.insert_resource(AmbientShelters { exterior: nav_ws(), public: BTreeSet::from([inside()]) })
        .insert_resource(AiAmbient::new(rules, cal));
    read(&mut app, 0.0, t(13, 0));
    for _ in 0..3 {
        app.update();
    }
    (app, awake, guard)
}

#[test]
fn a_storm_sends_shelterers_into_the_public_interior_and_the_clear_lets_them_out() {
    let (mut app, awake, guard) = town();
    for key in [AWAKE, TIER0, GUARD] {
        assert!(ambient_of(&app, key).is_empty(), "clear: nothing for {key}");
    }

    // 13:00 the storm.
    read(&mut app, 1.0, t(13, 0));
    app.update();
    for key in [AWAKE, TIER0] {
        assert_eq!(ambient_of(&app, key), ["go_to", "stay_near"], "{key}: the shelter pair on top");
        let top = stack(&app, key).top().unwrap();
        assert_eq!(top.spec.source, DirectiveSource::Ambient);
        assert_eq!(top.spec.kind, DirectiveKind::GoTo(origin(inside())), "{key}: to the door front inside");
    }
    assert!(ambient_of(&app, GUARD).is_empty(), "the guard keeps its post");
    assert_eq!(stack(&app, GUARD).top().unwrap().spec.source, DirectiveSource::Record);
    let saved: Vec<_> = app.world().resource::<AiLogical>().to_saved().collect();
    assert_eq!(saved.len(), 1);
    assert!(saved[0].1.due.is_some_and(|d| d <= t(13, 0)), "the tier-0 state was woken: {:?}", saved[0].1.due);
    assert_eq!(app.world().get::<DirectiveDrive>(awake).unwrap().stats.goto_started, 1, "the drive walks it this tick");

    // The awake shelterer walks to the door (6 m east); the guard stays around its home.
    let door = front(6.0).pos;
    let start = app.world().get::<Mover>(awake).unwrap().loco.position.delta_f32(door).with_y(0.0).length();
    for _ in 0..(6 * HZ) {
        app.update();
    }
    let at = app.world().get::<Mover>(awake).unwrap().loco.position;
    let left = at.delta_f32(door).with_y(0.0).length();
    assert!(at.delta_f32(home()).is_finite() && at.delta_f32(home()).y.abs() < 0.5, "on the floor");
    assert!(left < start - 2.0, "walked toward the door: {start} m -> {left} m");
    let g = app.world().get::<Mover>(guard).unwrap().loco.position;
    assert!(g.delta_f32(home()).is_finite());
    assert!(ambient_of(&app, GUARD).is_empty());

    // 14:00 the clear: everyone stays until their own leave minute, all out by 14:12
    // (`ai.shelter.leave_jitter_s` 600 game s, then the next minute).
    read(&mut app, 0.0, t(14, 0));
    set_clock(&mut app, t(14, 0));
    app.update();
    assert_eq!(ambient_of(&app, TIER0), ["go_to", "stay_near"], "14:00: the tier-0 pair stays");
    set_clock(&mut app, t(14, 12));
    for _ in 0..3 {
        app.update();
    }
    for key in [AWAKE, TIER0] {
        assert!(ambient_of(&app, key).is_empty(), "14:12: {key} left cover: {:?}", ambient_of(&app, key));
        assert_eq!(stack(&app, key).top().unwrap().spec.source, DirectiveSource::Record, "{key}: the routine again");
    }
}
