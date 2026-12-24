//! What does not start while nothing happens: a hundred ticks of a still world, and the cause that wakes each group.

use bevy_ecs::system::RunSystemOnce;
use bevy_transform::components::Transform;
use glam::Vec3;
use sf_coords::{WorldPos, WorldTransform};
use sf_script_bevy::sf_script::Handle;
use sf_world::WorldspaceId;

use super::*;
use crate::tests_door::{door, insert};
use crate::tests_impact::{app, frame};

/// How often each group's condition let its systems start.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Starts {
    uses: usize,
    seats: usize,
    holds: usize,
    impacts: usize,
}

fn counted() -> App {
    let mut app = app();
    app.init_resource::<Starts>()
        .add_systems(Update, (|mut s: ResMut<Starts>| s.uses += 1).in_set(UseReaders).after(ActivationSystems::Default))
        .add_systems(FixedUpdate, (|mut s: ResMut<Starts>| s.seats += 1).in_set(SeatedRun).after(InteractionSystems::Apply))
        .add_systems(FixedUpdate, (|mut s: ResMut<Starts>| s.holds += 1).in_set(held::HoldsRun))
        .add_systems(FixedUpdate, (|mut s: ResMut<Starts>| s.impacts += 1).in_set(ImpactSystems));
    app
}

fn starts(app: &App) -> Starts {
    *app.world().resource::<Starts>()
}

#[test]
fn a_still_world_starts_none_of_them() {
    let mut app = counted();
    for _ in 0..100 {
        app.update();
        frame(&mut app, 1);
    }
    assert_eq!(starts(&app), Starts::default());
    let asks = |name: &str, runs: bool| assert!(!runs, "{name}");
    asks("rules", app.world_mut().run_system_once(rules::any_cause).unwrap());
    asks("furniture asked", app.world_mut().run_system_once(furniture::any_ask).unwrap());
    asks("furniture moved", app.world_mut().run_system_once(furniture::any_moved).unwrap());
}

#[test]
fn an_approved_use_starts_its_readers_once() {
    let mut app = counted();
    app.update();
    let activation = Activated { target: Handle(5), actor: Handle(6), verb: None };
    app.world_mut().write_message(UseApproved { activation, verb: None, slot: None });
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(starts(&app), Starts { uses: 1, ..Starts::default() });
}

#[test]
fn a_cause_wakes_the_rules() {
    let mut app = counted();
    app.world_mut().write_message(RuleCause { placement: PlacementId(5), source: smallvec::smallvec![], culprit: None });
    assert!(app.world_mut().run_system_once(rules::any_cause).unwrap());
}

const DOORS: u64 = 100;

fn door_id(i: u64) -> PlacementId {
    PlacementId((1000 + i).into())
}

fn place(i: u64) -> Vec3 {
    #[allow(clippy::cast_precision_loss)] // small whole metres
    Vec3::new(i as f32 * 3.0, 0.0, 0.0)
}

/// How often the systems of the swing doors, and those of the registers, started.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct DoorStarts(usize);

/// A hundred closed doors, each listed for its body and drawn under a pivot, a few ticks after they came.
fn hundred_doors() -> App {
    let mut app = app();
    app.init_resource::<DoorStarts>()
        .add_systems(FixedUpdate, (|mut s: ResMut<DoorStarts>| s.0 += 1).in_set(door::DoorsRun).after(DoorSystems::Plan));
    for i in 0..DOORS {
        let id = door_id(i);
        let ws = WorldspaceId::new("test");
        let closed = WorldTransform { pos: WorldPos::ORIGIN.offset(place(i)), ..WorldTransform::IDENTITY };
        app.world_mut().resource_mut::<DoorBodies>().insert(id, DoorBody::streamed(ws.clone(), closed));
        app.world_mut().spawn((
            DoorPivot { worldspace: ws, id, origin: WorldPos::ORIGIN, doorway: Vec3::ZERO },
            Transform::default(),
        ));
        insert(&mut app, id, door(false), Frame { translation: place(i), ..Frame::default() });
    }
    for _ in 0..5 {
        app.update();
        frame(&mut app, 1);
    }
    app.update();
    app.world_mut().resource_mut::<DoorStarts>().0 = 0;
    app
}

fn pivot(app: &App, i: u64) -> Transform {
    let entity = app.world().resource::<DoorPivots>().get(door_id(i)).expect("a pivot");
    *app.world().get::<Transform>(entity).expect("its transform")
}

fn followed(app: &App) -> Vec<PlacementId> {
    app.world().resource::<door_body::Following>().0.keys().copied().collect()
}

#[test]
fn a_hundred_doors_at_rest_are_not_looked_at() {
    let mut app = hundred_doors();
    for i in 0..DOORS {
        assert_eq!(pivot(&app, i).translation, place(i), "each pivot found its door once");
    }
    let seen = app.world().resource_ref::<Doors>().last_changed();
    for _ in 0..100 {
        app.update();
        assert!(followed(&app).is_empty(), "no pivot is followed");
        frame(&mut app, 1);
    }
    assert_eq!(app.world().resource::<DoorStarts>().0, 0, "Plan, Commit and the bodies' systems");
    assert_eq!(app.world().resource_ref::<Doors>().last_changed(), seen, "the doors were not written");
    assert!(!app.world_mut().run_system_once(any_registered).unwrap(), "nor the registers");
}

#[test]
fn one_door_that_swings_is_the_only_one_worked_on_until_it_rests() {
    let mut app = hundred_doors();
    let id = PlacementId(1007);
    let activation = Activated { target: Handle(id.0), actor: Handle(6), verb: None };
    app.world_mut().write_message(UseApproved { activation, verb: None, slot: None });
    app.update();
    let mut steps = 0;
    for _ in 0..200 {
        frame(&mut app, 1);
        let sweeps: Vec<_> = app.world().resource::<DoorSweeps>().iter().map(|(p, _)| p).collect();
        assert!(sweeps.is_empty() || sweeps == [id], "{sweeps:?}");
        steps += sweeps.len();
        app.update();
        let leaf = app.world().resource::<Doors>().get(id).expect("a door").leaf();
        let at = pivot(&app, 7);
        assert!(at.translation.distance(leaf.translation) < 1e-4 && at.rotation.dot(leaf.rotation).abs() > 0.9999, "the pivot stands at the leaf each frame");
        let now = followed(&app);
        assert!(now.is_empty() || now == [id], "{now:?}");
    }
    assert!(app.world().resource::<Doors>().get(id).is_some_and(|d| d.state.open && !d.state.is_moving()));
    assert!(steps > 1, "it swung over several ticks");
    // One tick more, in which the last sweep is cleared.
    let starts = app.world().resource::<DoorStarts>().0;
    assert!((steps..=steps + 2).contains(&starts), "{starts} starts for {steps} steps");
    assert!(followed(&app).is_empty(), "it rests");
    assert_eq!(pivot(&app, 8).translation, place(8));
}

#[test]
fn a_pivot_that_comes_after_its_door_opened_finds_the_leaf() {
    let mut app = hundred_doors();
    let id = PlacementId(1003);
    let old = app.world().resource::<DoorPivots>().get(id).expect("a pivot");
    app.world_mut().despawn(old);
    app.world_mut().write_message(DoorRest { placement: id, open: true, sign: 1 });
    for _ in 0..10 {
        frame(&mut app, 1);
        app.update();
    }
    assert!(followed(&app).is_empty());
    let ws = WorldspaceId::new("test");
    app.world_mut().spawn((DoorPivot { worldspace: ws, id, origin: WorldPos::ORIGIN, doorway: Vec3::ZERO }, Transform::default()));
    app.update();
    let leaf = app.world().resource::<Doors>().get(id).expect("a door").leaf();
    assert!(leaf.rotation.w < 0.9, "open");
    assert!(pivot(&app, 3).translation.distance(leaf.translation) < 1e-4);
}

/// Its cell goes in the middle of the swing and comes back: at rest as the host kept it, and it swings again.
#[test]
fn a_door_that_left_in_the_middle_of_its_swing_comes_back_whole() {
    let mut app = hundred_doors();
    let id = PlacementId(1005);
    let ws = WorldspaceId::new("test");
    for open in [true, false] {
        let toggle = UseApproved { activation: Activated { target: Handle(id.0), actor: Handle(6), verb: None }, verb: None, slot: None };
        app.world_mut().write_message(toggle);
        app.update();
        for _ in 0..10 {
            frame(&mut app, 1);
            app.update();
        }
        assert!(app.world().resource::<Doors>().get(id).is_some_and(|d| d.state.is_moving()), "in the middle of it");
        app.world_mut().resource_mut::<DoorBodies>().remove(id);
        let old = app.world().resource::<DoorPivots>().get(id).expect("a pivot");
        app.world_mut().despawn(old);
        app.world_mut().write_message(IndexChange::Remove { placement: id, reason: sf_interaction::InvalidReason::OwnerUnloaded });
        for _ in 0..5 {
            frame(&mut app, 1);
            app.update();
        }
        assert!(app.world().resource::<Doors>().get(id).is_none());
        assert_eq!(app.world().resource::<DoorSweeps>().iter().count(), 0, "nothing of it is left to swing");
        assert!(followed(&app).is_empty());
        app.world_mut().resource_mut::<DoorStarts>().0 = 0;
        for _ in 0..5 {
            frame(&mut app, 1);
            app.update();
        }
        assert_eq!(app.world().resource::<DoorStarts>().0, 0, "nor keeps the doors' systems awake");

        let closed = WorldTransform { pos: WorldPos::ORIGIN.offset(place(5)), ..WorldTransform::IDENTITY };
        app.world_mut().resource_mut::<DoorBodies>().insert(id, DoorBody::streamed(ws.clone(), closed));
        app.world_mut().spawn((DoorPivot { worldspace: ws.clone(), id, origin: WorldPos::ORIGIN, doorway: Vec3::ZERO }, Transform::default()));
        app.world_mut().write_message(DoorRest { placement: id, open, sign: 1 });
        insert(&mut app, id, door(false), Frame { translation: place(5), ..Frame::default() });
        for _ in 0..5 {
            app.update();
            frame(&mut app, 1);
        }
        app.update();
        let back = app.world().resource::<Doors>().get(id).expect("it came back").clone();
        assert!(back.state.open == open && !back.state.is_moving());
        let at = pivot(&app, 5);
        assert!(at.translation.distance(back.leaf().translation) < 1e-4 && at.rotation.dot(back.leaf().rotation).abs() > 0.9999);
        assert!(followed(&app).is_empty(), "it rests");
    }
}
