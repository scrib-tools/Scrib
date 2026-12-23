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
use sf_ai::{AwarenessBand, NoiseKindId, PerceptTarget};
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

/// Ticks until `e` is Alerted, up to ten seconds.
fn alerted(app: &mut App, e: Entity) -> Option<u16> {
    (1..300u16).find(|_| {
        step(app);
        band(app, e) == AwarenessBand::Alerted
    })
}

/// BG-378: whoever looks for somebody knows them sooner; nobody else notices anything faster.
#[test]
fn a_bounty_hunter_finds_its_quarry_sooner_and_a_villager_notices_as_before() {
    /// The hunter's and the villager's component and the tunable's value -> ticks to Alerted at 8 m.
    fn hunt(seeks: Vec<PerceptTarget>, watchful: bool, value: &'static str) -> Option<u16> {
        let mut app = app(HZ);
        app.add_plugins((MinimalPlugins, ConsolePlugin));
        app.insert_resource(Time::<Fixed>::from_hz(HZ));
        app.world_mut().write_message(SetTunable::new("ai.awareness.sought_alertness", value, SetBy::Console));
        app.update();
        let hunter = villager(&mut app, 1);
        app.world_mut().entity_mut(hunter).insert(AiSeeks(seeks));
        if watchful {
            app.world_mut().entity_mut(hunter).insert(AiWatchful);
        }
        target(&mut app, Vec3::new(0.0, 0.0, 8.0));
        alerted(&mut app, hunter)
    }
    let quarry = || vec![PLAYER];
    let watch = hunt(vec![], true, "2").expect("a sentry");
    let sought = hunt(quarry(), false, "2").expect("its quarry concerns it");
    println!("8 m, lit: a sentry is alerted after {watch} ticks, one who looks for the target after {sought} (30 Hz)");
    assert!(sought < watch);
    assert_eq!(hunt(quarry(), false, "1"), Some(watch), "1 = no faster than a sentry");
    let other = vec![PerceptTarget::Actor(ActorKey(99))];
    assert_eq!(hunt(other.clone(), true, "5"), Some(watch), "looking for somebody else changes nothing");
    assert_eq!(hunt(other, false, "5"), None, "nor makes a lawful player a concern");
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
