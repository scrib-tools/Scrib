//! `AI27d2a`: the game's shelter seam ([`nearest_public`]) on a hand-built door graph, and a
//! storm on the drive harness (a flat 40 m room with one fade door into `inside`, a public
//! interior): an awake shelterer and a tier-0 one get the shelter pair under Morrowind's rules, the
//! awake one walks to the door, a guard keeps its routine, and the clear sends each out at its own
//! leave minute.
//!
//! `AI27d2b`: covered spots. The ring layout and the roof ray exactly; then the same room on a
//! physics ground with a roof slab and no public interior: two shelterers take the nearest roofed
//! points at least `cover_spacing_m` apart and walk there, one already under the slab gets no
//! push, and with 3 rays a tick the second and third wait and their searches resume.

use std::collections::{BTreeSet, HashMap};

use bevy_app::App;
use bevy_math::{Vec2, Vec3};
use mw_ai::MorrowindAmbientRules;
use sf_ai::{AmbientConfig, AmbientInput, DirectiveKind, DirectiveSource, NightEdges};
use sf_ai_bevy::{AiAmbient, AiLogical, AiPerceptionSettings};
use sf_physics::{BodyDesc, Layer, PhysicsParams, PhysicsWorlds, ShapeRef};
use sf_physics_bevy::Physics;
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
use super::GroundOnPhysics;
use crate::ambient::{AmbientShelters, CoverSearches, CoverSettings, nearest_public, ring_offsets, roof_query};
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
    app.insert_resource(AmbientShelters { exterior: nav_ws(), public: BTreeSet::from([inside()]), also_outdoors: BTreeSet::new() })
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

// --- Covered spots (AI27d2b) ------------------------------------------------------------------

#[test]
fn ring_offsets_split_the_rays_over_the_rings_by_radius() {
    let cfg = CoverSettings::default();
    let rings = ring_offsets(&cfg);
    assert_eq!(rings.len(), 24, "exactly cover_rays samples");
    // 20 m / 4 m = 5 rings at 4, 8, 12, 16, 20 m; cumulative floor(24 * i(i+1)/2 / 15) = 1, 4, 9,
    // 16, 24: 1, 3, 5, 7, 8 per ring.
    let mut per_ring = [0usize; 5];
    for o in &rings {
        assert!(o.y.abs() < 1e-6);
        let r = o.length();
        let ring = [4.0, 8.0, 12.0, 16.0, 20.0].iter().position(|ring: &f32| (r - ring).abs() < 1e-4).expect("on a ring");
        per_ring[ring] += 1;
    }
    assert_eq!(per_ring, [1, 3, 5, 7, 8]);
    // Ring 1 at angle 0, ring 2 turned half a step (60 degrees), ring 3 at 0 again.
    assert!(rings[0].distance(Vec3::new(4.0, 0.0, 0.0)) < 1e-4);
    assert!(rings[1].distance(Vec3::new(4.0, 0.0, 8.0 * 60f32.to_radians().sin())) < 1e-4, "{:?}", rings[1]);
    assert!(rings[4].distance(Vec3::new(12.0, 0.0, 0.0)) < 1e-4);
    assert_eq!(ring_offsets(&cfg), rings, "deterministic");
    // One ring when the search is shorter than two steps; the 64-sample cap; nothing to search.
    let one = ring_offsets(&CoverSettings { search_m: 6.0, rays: 5, ..cfg });
    assert_eq!(one.len(), 5);
    assert!(one.iter().all(|o| (o.length() - 4.0).abs() < 1e-4));
    assert_eq!(ring_offsets(&CoverSettings { rays: 500, ..cfg }).len(), 64);
    assert!(ring_offsets(&CoverSettings { search_m: 2.0, ..cfg }).is_empty());
}

#[test]
fn the_roof_ray_starts_at_the_head_and_reaches_the_roof_height() {
    let ground = home();
    let q = roof_query(ground, 1.8, 6.0).expect("a ray");
    assert_eq!(q.dir, Vec3::Y);
    assert!((ground.delta_f32(q.origin).y - 1.8).abs() < 1e-5);
    assert!((q.max - 4.2).abs() < 1e-5);
    assert_eq!(roof_query(ground, 6.0, 6.0), None, "as tall as the roof height");
    assert_eq!(roof_query(ground, f32::NAN, 6.0), None);
}

const A: u128 = 11;
const B: u128 = 12;
const UNDER: u128 = 13;

fn at_transform(p: WorldPos) -> WorldTransform {
    WorldTransform { pos: p, ..WorldTransform::IDENTITY }
}

/// The drive harness on a physics ground (a floor under the room, top at y = 0) with a roof slab
/// 3 m up over x = home + 2.5 .. 15.5, z = home -1.5 .. 1.5 (under it: ring 1's sample at +4 m and
/// ring 3's at +12 m), no public interior, the three keys shelterers, `max_rays` rays a tick.
fn awning(max_rays: u32) -> (App, [bevy_ecs::entity::Entity; 3]) {
    let ws = nav_ws();
    let mut app = app_with(|app| {
        let mut physics = Physics { worlds: PhysicsWorlds::default(), params: PhysicsParams::default(), terrain: None };
        let floor = BodyDesc::fixed(at_transform(home().offset(Vec3::new(0.0, -0.5, 0.0))), ShapeRef::Box(Vec3::new(30.0, 0.5, 30.0)), Layer::STATIC);
        let roof = BodyDesc::fixed(at_transform(home().offset(Vec3::new(9.0, 3.25, 0.0))), ShapeRef::Box(Vec3::new(6.5, 0.25, 1.5)), Layer::STATIC);
        physics.insert(&ws, &floor);
        physics.insert(&ws, &roof);
        physics.worlds.set_active(Some(ws.clone()));
        physics.worlds.active_world_mut().expect("active world").refresh_queries();
        let mut perception = AiPerceptionSettings::default();
        perception.budget.max_rays_per_tick = max_rays;
        app.insert_resource(physics)
            .insert_resource(GroundOnPhysics(true))
            .insert_resource(perception)
            .insert_resource(GameClock::new(t(13, 0), 0.0))
            .insert_resource(ActiveWorldspace(Some(ws.clone())))
            .init_resource::<AiLogical>();
    });
    let a = spawn(&mut app, A, vec![]).0;
    let b = spawn(&mut app, B, vec![]).0;
    let under = spawn(&mut app, UNDER, vec![]).0;
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let night = NightEdges { dusk_h: 19.0, dawn_h: 6.0 };
    let rules = MorrowindAmbientRules::new(night, BTreeSet::from([ActorKey(A), ActorKey(B), ActorKey(UNDER)]));
    app.insert_resource(AmbientShelters { exterior: ws, public: BTreeSet::new(), also_outdoors: BTreeSet::new() }).insert_resource(AiAmbient::new(rules, cal));
    read(&mut app, 0.0, t(13, 0));
    app.update();
    (app, [a, b, under])
}

/// Puts every actor's body back where the test wants it (the wander moves them between ticks).
fn place(app: &mut App, bodies: [bevy_ecs::entity::Entity; 3]) {
    for (e, x) in bodies.into_iter().zip([0.0, 0.3, 8.0]) {
        app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = home().offset(Vec3::new(x, 0.0, 0.0));
    }
}

fn shelter_of(app: &App, key: u128) -> Option<Location> {
    let top = stack(app, key).top()?;
    match (&top.spec.source, &top.spec.kind) {
        (DirectiveSource::Ambient, DirectiveKind::GoTo(at)) => Some(at.clone()),
        _ => None,
    }
}

fn roofed(l: &Location) -> bool {
    let d = home().delta_f32(l.pos);
    (2.5..=15.5).contains(&d.x) && d.z.abs() <= 1.5
}

#[test]
fn a_storm_with_no_public_interior_sends_shelterers_under_the_nearest_roof() {
    let (mut app, bodies) = awning(64);
    place(&mut app, bodies);
    read(&mut app, 1.0, t(13, 0));
    app.update();

    let a = shelter_of(&app, A).expect("A takes a covered spot");
    let b = shelter_of(&app, B).expect("B takes a covered spot");
    assert!(roofed(&a) && roofed(&b), "under the slab: {a:?} {b:?}");
    assert!(home().delta_f32(a.pos).x < 6.0, "A: the nearest, ring 1's sample at +4 m: {a:?}");
    let apart = a.pos.delta(b.pos).length();
    assert!(apart >= f64::from(CoverSettings::default().spacing_m), "one shelterer per spot: {apart} m");
    assert_eq!(ambient_of(&app, A), ["go_to", "stay_near"]);
    match &stack(&app, A).iter().find(|d| matches!(d.spec.kind, DirectiveKind::StayNear { .. }) && d.spec.source == DirectiveSource::Ambient).unwrap().spec.kind {
        DirectiveKind::StayNear { home, .. } => assert_eq!(*home, a, "the stay is at the spot"),
        _ => unreachable!(),
    }
    assert!(ambient_of(&app, UNDER).is_empty(), "already under the roof: no push");
    assert!(app.world().resource::<CoverSearches>().0.is_empty(), "no search left");

    // A walks under the slab.
    for _ in 0..(6 * HZ) {
        app.update();
    }
    let p = app.world().get::<Mover>(bodies[0]).unwrap().loco.position;
    assert!(p.delta_f32(home()).y.abs() < 0.5, "on the floor");
    assert!(p.delta_f32(a.pos).with_y(0.0).length() < 2.0, "walked to its spot: {:?}", p.delta_f32(a.pos));
}

#[test]
fn picks_past_the_tick_ray_budget_wait_and_resume() {
    // 3 rays a tick: A casts its covered ray and ring 1 (a roof); B has none left and waits; B's
    // second tick casts its covered ray and two of ring 2 (no roof); its third the last of ring 2
    // and ring 3's +12 m sample (a roof; ring 1's is A's).
    let (mut app, bodies) = awning(3);
    place(&mut app, bodies);
    read(&mut app, 1.0, t(13, 0));
    app.update();
    let a = shelter_of(&app, A).expect("A in the first tick");
    assert!(roofed(&a) && home().delta_f32(a.pos).x < 6.0, "{a:?}");
    assert_eq!(shelter_of(&app, B), None, "B waits for rays");
    assert!(ambient_of(&app, UNDER).is_empty());

    place(&mut app, bodies);
    app.update();
    assert_eq!(shelter_of(&app, B), None, "ring 2 has no roof");
    let mask = app.world().resource::<CoverSearches>().0.get(&ActorKey(B)).copied();
    assert_eq!(mask.map(u64::count_ones), Some(2), "two samples cast, kept: {mask:?}");

    place(&mut app, bodies);
    app.update();
    let b = shelter_of(&app, B).expect("B in the third tick");
    assert!(roofed(&b) && home().delta_f32(b.pos).x > 10.0, "ring 3's sample: {b:?}");
    assert!(app.world().resource::<CoverSearches>().0.is_empty());
    assert!(ambient_of(&app, UNDER).is_empty(), "UNDER still waits (B took every ray)");

    // The fourth tick: UNDER's covered ray finds the slab: no push, no more retries.
    place(&mut app, bodies);
    app.update();
    place(&mut app, bodies);
    app.update();
    assert!(ambient_of(&app, UNDER).is_empty(), "already under the roof");
    assert_eq!(app.world().resource::<CoverSearches>().0.len(), 0);
}

/// The held spots are gathered only in weather that sends people for cover: none in a hundred calm ticks with two still
/// held, both on every tick of the storm.
#[test]
fn held_spots_are_gathered_only_while_the_weather_shelters() {
    let (mut app, bodies) = awning(64);
    place(&mut app, bodies);
    let gathered = |app: &App| crate::ambient::held_spots(app.world().get_resource::<AiAmbient>(), app.world().resource::<sf_ai_bevy::AiDirectives>()).len();
    read(&mut app, 1.0, t(13, 0));
    app.update();
    let mut stormy = 0;
    for _ in 0..100 {
        app.update();
        stormy += gathered(&app);
    }
    assert_eq!(stormy, 200, "two spots a tick");
    read(&mut app, 0.0, t(13, 0));
    let mut calm = 0;
    for _ in 0..100 {
        app.update();
        calm += gathered(&app);
    }
    assert!(ambient_of(&app, A).contains(&"stay_near"), "the clock stands: A has not left its cover yet");
    assert_eq!(calm, 0, "gathered in calm weather");
}
