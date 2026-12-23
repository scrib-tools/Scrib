//! The sneak eye's clock: opens at once, closes late, and its lid tells the three states apart. Its nodes: `tests.rs`.

use super::*;

fn eye(state: EyeState, level: f32) -> StealthEye {
    StealthEye { state, level }
}

/// Seconds until the eye, open, shows shut after everybody lost the player.
fn closes_after(settings: &StealthEyeSettings) -> f32 {
    let mut clock = EyeClock::new(eye(EyeState::Open, 1.0));
    let mut t = 0.0;
    while clock.shown != EyeState::Shut && t < 10.0 {
        clock.step(eye(EyeState::Shut, 0.0), 0.01, settings);
        t += 0.01;
    }
    t
}

#[test]
fn going_down_waits_going_up_does_not() {
    let settings = StealthEyeSettings::default();
    let mut clock = EyeClock::new(eye(EyeState::Shut, 0.0));
    clock.step(eye(EyeState::Open, 1.0), 0.01, &settings);
    assert_eq!(clock.shown, EyeState::Open);
    // Lost for less than the hold, again and again: it stays open.
    for _ in 0..10 {
        clock.step(eye(EyeState::Shut, 0.0), settings.hold_s * 0.6, &settings);
        assert_eq!(clock.shown, EyeState::Open);
        clock.step(eye(EyeState::Open, 1.0), 0.01, &settings);
    }
    let after = closes_after(&settings);
    assert!((after - settings.hold_s).abs() < 0.03, "{after}");
}

#[test]
fn a_changed_hold_time_changes_the_wait() {
    let after = closes_after(&StealthEyeSettings { hold_s: 2.0, ..StealthEyeSettings::default() });
    assert!((after - 2.0).abs() < 0.03, "{after}");
}

#[test]
fn the_lid_tells_the_states_apart_at_any_level() {
    let lid = |state, level| EyeClock::new(eye(state, level)).lid;
    assert_eq!((lid(EyeState::Shut, 1.0), lid(EyeState::Open, 0.0)), (0.0, 1.0));
    let (low, high) = (lid(EyeState::Half, 0.0), lid(EyeState::Half, 1.0));
    assert!(0.0 < low && low < high && high < 1.0);
}

#[test]
fn the_lid_takes_its_time() {
    let settings = StealthEyeSettings { ease_s: 1.0, ..StealthEyeSettings::default() };
    let mut clock = EyeClock::new(eye(EyeState::Shut, 0.0));
    clock.step(eye(EyeState::Open, 1.0), 0.25, &settings);
    assert!((clock.lid - 0.25).abs() < 1.0e-5);
    clock.step(eye(EyeState::Open, 1.0), 5.0, &settings);
    assert!((clock.lid - 1.0).abs() < 1.0e-5);
}
