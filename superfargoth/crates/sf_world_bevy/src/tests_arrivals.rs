//! What streaming brings in, spread over frames: counts per frame, no clock.

use std::time::Duration;

use bevy::prelude::*;
use sf_arrivals_bevy::ArrivalGate;
use sf_tunables_bevy::{Tunables, Value};

use super::*;
use crate::tests_pending::{AWAY_X, IN_A_X, PLATE, SPILL, Spilled, at_x, cell_of, item};

const THINGS: usize = 12;

fn set(app: &mut App, name: &str, v: Value) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.id(name).unwrap();
    t.set(id, v).unwrap();
}

/// Walks the anchors into a cell of [`THINGS`] one-thing batches; the things shown after each frame, from the first
/// frame that shows any until `frames` later.
fn shown_per_frame(app: &mut App, anchors: [Entity; 2], frames: usize) -> Vec<usize> {
    let (cell, transform) = to_grid(at_x(IN_A_X));
    for a in anchors {
        app.world_mut().entity_mut(a).insert((cell, transform));
    }
    let mut shown = Vec::new();
    for _ in 0..5000 {
        app.update();
        let batches: Vec<Entity> = app.world_mut().query_filtered::<&ChildOf, With<Spilled>>().iter(app.world()).map(ChildOf::parent).collect();
        let world = app.world();
        let is_shown = |e: Entity| {
            let group = world.get::<ChildOf>(e).unwrap().parent();
            [e, group].iter().all(|e| *world.get::<Visibility>(*e).unwrap() != Visibility::Hidden)
        };
        let n = batches.into_iter().filter(|b| is_shown(*b)).count();
        if n > 0 || !shown.is_empty() {
            shown.push(n);
            if shown.len() == frames {
                return shown;
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the cell was never shown");
}

fn walk_in(spread: bool) -> Vec<usize> {
    let dir = tempfile::tempdir().unwrap();
    let config = StreamingConfig { placements_per_item: 1, ..StreamingConfig::default() };
    let things = (0..THINGS).map(|i| item(&format!("thing{i}"), IN_A_X, None).placement).collect();
    let (mut app, visual, gameplay) = cell_of(dir.path(), config, things, AWAY_X, AWAY_X);
    set(&mut app, "stream.reveal.spread", Value::Bool(spread));
    set(&mut app, "stream.reveal.batches_per_frame", Value::Int(5));
    let shown = shown_per_frame(&mut app, [visual, gameplay], 4);
    assert_eq!(app.world().resource::<Streaming>().batches_to_show(), 0);
    shown
}

#[test]
fn a_cell_is_shown_at_once_or_a_few_batches_a_frame() {
    assert_eq!(walk_in(false), [12, 12, 12, 12]);
    assert_eq!(walk_in(true), [5, 10, 12, 12]);
}

/// Two models finish together: with the smallest budget no frame lets in more than one, and both arrive.
#[test]
fn paced_models_arrive_one_a_frame() {
    let dir = tempfile::tempdir().unwrap();
    let things = [PLATE, SPILL].iter().map(|m| item(m, IN_A_X, Some(m)).placement).collect();
    let (mut app, visual, gameplay) = cell_of(dir.path(), StreamingConfig::default(), things, AWAY_X, AWAY_X);
    // No room at all, until both files are read and wait.
    app.insert_resource(ArrivalPacing { paced: true, bytes_per_frame: 0 });
    app.update();
    let (cell, transform) = to_grid(at_x(IN_A_X));
    for a in [visual, gameplay] {
        app.world_mut().entity_mut(a).insert((cell, transform));
    }
    let gate = app.world().resource::<ArrivalGate>().clone();
    let run = |app: &mut App, done: &dyn Fn(&mut App) -> bool| {
        for _ in 0..5000 {
            app.update();
            if done(app) {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("never came");
    };
    let spawned = |app: &mut App| app.world_mut().query::<&Spilled>().iter(app.world()).count();
    run(&mut app, &|_| gate.stats().waiting == 2);
    for _ in 0..5 {
        app.update();
    }
    assert_eq!((gate.stats().waiting, spawned(&mut app)), (2, 0), "the cell waits as for any load");
    app.world_mut().resource_mut::<ArrivalPacing>().bytes_per_frame = 1;
    app.update();
    assert_eq!(gate.stats().waiting, 1);
    app.update();
    assert_eq!(gate.stats().waiting, 0);
    run(&mut app, &|app| spawned(app) == 2);
}

#[test]
fn an_override_changes_the_pacing_live() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _, _) = cell_of(dir.path(), StreamingConfig::default(), Vec::new(), AWAY_X, AWAY_X);
    let waits = |app: &mut App| {
        app.update();
        app.update();
        let gate = app.world().resource::<ArrivalGate>().clone();
        let mut first = Box::pin(gate.admit(2 << 20));
        let mut second = Box::pin(gate.admit(1));
        let poll = |a: std::pin::Pin<&mut sf_arrivals_bevy::Admission>| a.poll(&mut std::task::Context::from_waker(std::task::Waker::noop())).is_pending();
        assert!(!poll(first.as_mut()));
        poll(second.as_mut())
    };
    assert!(!waits(&mut app), "off as shipped");
    set(&mut app, "stream.arrivals.paced", Value::Bool(true));
    assert!(!waits(&mut app), "8 MiB hold both");
    set(&mut app, "stream.arrivals.mib_per_frame", Value::Int(1));
    assert!(waits(&mut app));
    set(&mut app, "stream.arrivals.paced", Value::Bool(false));
    assert!(!waits(&mut app));
}
