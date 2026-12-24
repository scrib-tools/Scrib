//! What does not start while nothing happens: a hundred ticks of a still world, and the cause that wakes each group.

use bevy_ecs::system::RunSystemOnce;
use sf_script_bevy::sf_script::Handle;

use super::*;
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
