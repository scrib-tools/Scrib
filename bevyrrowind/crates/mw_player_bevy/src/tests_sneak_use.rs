//! The Sneak use from the awareness the game runs: real `sf_ai` meters fed sight and damage stimuli; the timer's
//! `OpenMW` structure; the contact window tunable.

#![allow(clippy::float_cmp)]

use bevy_math::{IVec3, Vec3};
use sf_ai::{AwarenessConfig, PerceptClock, Stimulus};
use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_coords::WorldPos;

use super::*;

/// 60 Hz perception ticks.
// tunables: const (test fixture)
const TICK_S: f32 = 1.0 / 60.0;

fn clock(tick: u64) -> PerceptClock {
    PerceptClock::new(tick, TICK_S)
}

/// A meter that saw the player at `tick`, `concerned` or not.
fn seen_at(tick: u64, concerned: bool) -> AwarenessMeter {
    let mut m = AwarenessMeter::new();
    let pos = WorldPos::new(IVec3::ZERO, Vec3::ZERO);
    m.apply(&AwarenessConfig::default(), &Stimulus::Sight { target: HOST, gain: 0.01, pos, velocity: Vec3::ZERO, concerned }, clock(tick));
    m
}

#[test]
fn a_concerned_observer_below_alerted_is_avoided_notice_an_alerted_one_or_a_plain_onlooker_noticed() {
    let window = 30;
    assert_eq!(observer_notice(&AwarenessMeter::new(), true, 100, window), Notice::Unseen, "never saw the player");
    let watcher = seen_at(100, true);
    assert_ne!(watcher.band(HOST), AwarenessBand::Alerted);
    assert_eq!(observer_notice(&watcher, true, 110, window), Notice::Avoided);
    assert_eq!(observer_notice(&watcher, true, 200, window), Notice::Unseen, "the contact is old");
    assert_eq!(observer_notice(&seen_at(100, false), false, 110, window), Notice::Noticed, "an unconcerned onlooker's sight is notice");
    let mut hurt = AwarenessMeter::new();
    hurt.apply(&AwarenessConfig::default(), &Stimulus::Damage { by: Some(HOST), at: WorldPos::new(IVec3::ZERO, Vec3::ZERO) }, clock(100));
    assert_eq!(hurt.band(HOST), AwarenessBand::Alerted);
    assert_eq!(observer_notice(&hurt, true, 500, window), Notice::Noticed, "Alerted is the sneak eye's Detected");
}

#[test]
fn the_timer_pays_one_use_per_delay_of_avoided_notice_and_resets_when_noticed() {
    let (dt, delay) = (0.25, 1.0);
    let mut c = SneakClock::default();
    let uses = (0..12).filter(|_| c.step(true, Notice::Avoided, dt, delay)).count();
    assert_eq!(uses, 2, "3 s of avoided notice: a use past each whole second (OpenMW's strict >)");
    assert!(!c.step(true, Notice::Noticed, dt, delay));
    assert_eq!(c.timer_s, 0.0, "noticed resets");
    // A minute alone banks one delay at most: the first observer pays one use, not sixty.
    for _ in 0..240 {
        assert!(!c.step(true, Notice::Unseen, dt, delay));
    }
    let burst = (0..4).filter(|_| c.step(true, Notice::Avoided, dt, delay)).count();
    assert_eq!(burst, 1);
    c.step(false, Notice::Avoided, dt, delay);
    assert_eq!(c.timer_s, 0.0, "standing up resets");
}

#[test]
fn the_contact_window_tunable_reaches_the_rule() {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    add_settings(&mut app);
    app.update();
    let ticks = |app: &App| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // the system's conversion
        let t = (app.world().resource::<SneakUseSettings>().contact_window_s / TICK_S).ceil() as u64;
        t
    };
    let watcher = seen_at(100, true);
    // One second after the contact: outside the default half second.
    assert_eq!(observer_notice(&watcher, true, 160, ticks(&app)), Notice::Unseen);
    app.world_mut().write_message(SetTunable::new("skill_use.sneak_contact_s", "2.0", SetBy::Console));
    app.update();
    assert_eq!(app.world().resource::<SneakUseSettings>().contact_window_s, 2.0);
    assert_eq!(observer_notice(&watcher, true, 160, ticks(&app)), Notice::Avoided);
}
