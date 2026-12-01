//! `MA4g` (ai.md "Who sight concerns"): an observer that has no concern about a target (not
//! [`AiWatchful`], the target not [`AiConcerning`]) sees it, so contact refreshes, but its sight and
//! footsteps never raise the meter past `ai.awareness.unconcerned_cap`; a concern restores the full
//! ladder; the cap is read live from the tunables store.

// Exact assertions on purpose (same inputs, same maths, same bits).
#![allow(clippy::float_cmp)]

use bevy::prelude::MinimalPlugins;
use bevy::time::{Fixed, Time};
use bevy_app::App;
use glam::Vec3;
use sf_ai::{AwarenessBand, NoiseKindId};
use sf_console_bevy::ConsolePlugin;
use sf_ids::ActorKey;
use sf_tunables_bevy::{SetBy, SetTunable};

use super::*;
use crate::sight_tests::{EYE, PLAYER, Walls, app, every_tick, level, mover, step, target, wpos};

const HZ: f64 = 30.0;
/// Two seconds of checks every tick: a watchful observer at 5 m is Alerted long before.
const TICKS: usize = 60;

/// An observer at the origin facing +Z with no concern of its own (a villager).
fn villager(app: &mut App, key: u128) -> Entity {
    app.world_mut()
        .spawn((
            AiActor(ActorKey(key)),
            AiObserver { eye_m: EYE },
            mover(Vec3::ZERO, 0.0),
        ))
        .id()
}

fn band(app: &App, e: Entity) -> AwarenessBand {
    app.world().get::<AiAwareness>(e).unwrap().0.band(PLAYER)
}

fn last_contact(app: &App, e: Entity) -> Option<u64> {
    app.world()
        .get::<AiAwareness>(e)
        .unwrap()
        .0
        .get(PLAYER)
        .and_then(|a| a.last_contact)
}

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        step(app);
    }
}

#[test]
fn a_villager_sees_a_lawful_player_and_stays_unaware_until_the_player_concerns_it() {
    let mut app = app(HZ);
    every_tick(&mut app, HZ);
    let calm = villager(&mut app, 1);
    let player = target(&mut app, Vec3::new(0.0, 0.0, 5.0));
    run(&mut app, TICKS);
    assert_eq!(
        (level(&app, calm), band(&app, calm)),
        (Some(0.0), AwarenessBand::Unaware)
    );
    let tick = app.world().resource::<AiPerceptClock>().tick;
    assert_eq!(
        last_contact(&app, calm),
        Some(tick),
        "it sees the player (greetings read contact)"
    );

    // Wanted now: the same sight climbs the whole ladder.
    app.world_mut().entity_mut(player).insert(AiConcerning);
    run(&mut app, TICKS);
    assert_eq!(band(&app, calm), AwarenessBand::Alerted);
}

#[test]
fn a_watchful_observer_climbs_where_a_villager_does_not() {
    let mut app = app(HZ);
    every_tick(&mut app, HZ);
    let calm = villager(&mut app, 1);
    let sentry = app
        .world_mut()
        .spawn((
            AiActor(ActorKey(2)),
            AiObserver { eye_m: EYE },
            mover(Vec3::ZERO, 0.0),
            AiWatchful,
        ))
        .id();
    target(&mut app, Vec3::new(0.0, 0.0, 5.0));
    run(&mut app, TICKS);
    assert_eq!(band(&app, calm), AwarenessBand::Unaware);
    assert_eq!(band(&app, sentry), AwarenessBand::Alerted);
}

#[test]
fn footsteps_of_an_unconcerning_player_stay_under_the_cap() {
    let mut app = app(HZ);
    let calm = villager(&mut app, 1);
    let step_at = |d: f32| NoiseEvent {
        tick: 0,
        at: wpos(Vec3::new(0.0, EYE, d)),
        space: None,
        kind: NoiseKindId(0),
        loudness_m: 12.0,
        source: Some(PLAYER),
        reveals_source: true,
        notify: None,
    };
    for _ in 0..10 {
        app.world_mut().write_message(step_at(1.0));
        step(&mut app);
    }
    assert_eq!(level(&app, calm), Some(0.0));
    // The player concerns everyone now (a Perceivable with the marker): the same step is heard.
    app.world_mut().spawn((
        Perceivable {
            target: PLAYER,
            chest_m: 1.2,
            head_m: 1.7,
        },
        AiConcerning,
    ));
    app.world_mut().write_message(step_at(1.0));
    step(&mut app);
    assert!(
        level(&app, calm).is_some_and(|l| l > 0.0),
        "{:?}",
        level(&app, calm)
    );
}

#[test]
fn the_unconcerned_cap_is_read_from_the_tunables_store() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ConsolePlugin));
    app.insert_resource(Time::<Fixed>::from_hz(HZ));
    app.init_resource::<Walls>();
    app.add_plugins(AiSightPlugin::<Walls>::default());
    every_tick(&mut app, HZ);
    let calm = villager(&mut app, 1);
    target(&mut app, Vec3::new(0.0, 0.0, 5.0));
    assert_eq!(
        app.world()
            .resource::<AiPerceptionSettings>()
            .awareness
            .unconcerned_cap,
        0.0
    );

    app.world_mut().write_message(SetTunable::new(
        "ai.awareness.unconcerned_cap",
        "0.25",
        SetBy::Console,
    ));
    app.update();
    assert_eq!(
        app.world()
            .resource::<AiPerceptionSettings>()
            .awareness
            .unconcerned_cap,
        0.25
    );
    run(&mut app, TICKS);
    assert_eq!(
        (level(&app, calm), band(&app, calm)),
        (Some(0.25), AwarenessBand::Curious)
    );
}
