//! `IN47b` gesture machine (interaction-actions.md "The model" rules 4-7): tap, hold list,
//! scroll, release on none, back, commit hold, toggle modes.

use crate::*;

/// 60 Hz: list at 21 ticks (0.35 s), commit at 60 ticks (1 s).
fn params() -> InteractParams {
    InteractParams::default()
}

/// A lit candle: Take primary (0), Snuff secondary (1), a list.
const CANDLE: PromptSlots = PromptSlots { primary: Some(0), secondary: Some(1), secondary_commit: false, list: true };
/// An owned candle: Snuff primary (1), Take secondary held (0).
const OWNED: PromptSlots = PromptSlots { primary: Some(1), secondary: Some(0), secondary_commit: true, list: true };
/// One verb, no list.
const ONE: PromptSlots = PromptSlots { primary: Some(0), secondary: None, secondary_commit: false, list: false };

fn input(use_btn: Button, secondary_btn: Button) -> GestureInput {
    GestureInput { use_btn, secondary_btn, ..GestureInput::default() }
}

fn press_use(m: &mut GestureMachine, slots: &PromptSlots, held_ticks: u64) -> Vec<Gesture> {
    let p = params();
    let mut out = Vec::new();
    out.extend(m.step(&input(Button::PRESS, Button::IDLE), slots, 2, &p));
    for _ in 1..held_ticks {
        out.extend(m.step(&input(Button::HELD, Button::IDLE), slots, 2, &p));
    }
    out
}

#[test]
fn a_tap_inside_one_tick_runs_the_primary() {
    let mut m = GestureMachine::default();
    assert_eq!(m.step(&input(Button::TAP, Button::IDLE), &CANDLE, 2, &params()), Some(Gesture::Primary));
    assert!(!m.open());
}

#[test]
fn a_short_press_runs_the_primary_on_release() {
    let mut m = GestureMachine::default();
    assert!(press_use(&mut m, &CANDLE, 10).is_empty(), "nothing before the release");
    assert!(!m.open());
    assert_eq!(m.step(&input(Button::RELEASE, Button::IDLE), &CANDLE, 2, &params()), Some(Gesture::Primary));
}

#[test]
fn a_hold_opens_the_list_on_none_and_release_there_cancels() {
    let mut m = GestureMachine::default();
    assert!(press_use(&mut m, &CANDLE, 20).is_empty());
    assert!(!m.open(), "20 ticks is under 0.35 s");
    assert!(press_use_more(&mut m, &CANDLE, 1).is_empty());
    assert!(m.open(), "open at 21 ticks");
    assert_eq!(m.highlight(), None);
    assert_eq!(m.step(&input(Button::RELEASE, Button::IDLE), &CANDLE, 2, &params()), Some(Gesture::Cancelled));
    assert!(!m.open());
}

fn press_use_more(m: &mut GestureMachine, slots: &PromptSlots, ticks: u64) -> Vec<Gesture> {
    (0..ticks).filter_map(|_| m.step(&input(Button::HELD, Button::IDLE), slots, 2, &params())).collect()
}

#[test]
fn scrolling_then_release_confirms_the_row_and_wraps_through_none() {
    let p = params();
    let mut m = GestureMachine::default();
    press_use(&mut m, &CANDLE, 30);
    let scroll = |by| GestureInput { use_btn: Button::HELD, scroll: by, ..GestureInput::default() };
    m.step(&scroll(1), &CANDLE, 2, &p);
    assert_eq!(m.highlight(), Some(0));
    m.step(&scroll(2), &CANDLE, 2, &p);
    assert_eq!(m.highlight(), None, "row 1, then none");
    m.step(&scroll(-1), &CANDLE, 2, &p);
    assert_eq!(m.highlight(), Some(1), "back from none to the last row");
    assert_eq!(m.step(&input(Button::RELEASE, Button::IDLE), &CANDLE, 2, &p), Some(Gesture::List(1)));
}

#[test]
fn back_closes_the_list_without_a_choice() {
    let p = params();
    let mut m = GestureMachine::default();
    press_use(&mut m, &CANDLE, 30);
    m.step(&GestureInput { use_btn: Button::HELD, scroll: 1, ..GestureInput::default() }, &CANDLE, 2, &p);
    let back = GestureInput { use_btn: Button::HELD, back: true, ..GestureInput::default() };
    assert_eq!(m.step(&back, &CANDLE, 2, &p), Some(Gesture::Cancelled));
    assert!(!m.open());
    assert_eq!(m.step(&input(Button::RELEASE, Button::IDLE), &CANDLE, 2, &p), None, "the release after back does nothing");
}

#[test]
fn a_hold_on_one_verb_never_lists_and_runs_it_on_release() {
    let mut m = GestureMachine::default();
    press_use(&mut m, &ONE, 40);
    assert!(!m.open());
    assert_eq!(m.step(&input(Button::RELEASE, Button::IDLE), &ONE, 1, &params()), Some(Gesture::Primary));
}

#[test]
fn a_plain_secondary_runs_on_press() {
    let mut m = GestureMachine::default();
    assert_eq!(m.step(&input(Button::IDLE, Button::PRESS), &CANDLE, 2, &params()), Some(Gesture::Secondary));
    assert_eq!(m.step(&input(Button::IDLE, Button::HELD), &CANDLE, 2, &params()), None, "once per press");
    assert_eq!(m.step(&input(Button::IDLE, Button::IDLE), &ONE, 1, &params()), None);
    assert_eq!(m.step(&input(Button::IDLE, Button::PRESS), &ONE, 1, &params()), None, "no secondary, nothing");
}

#[test]
fn a_commit_secondary_needs_the_full_hold_and_fires_once() {
    let p = params();
    let mut m = GestureMachine::default();
    assert_eq!(m.step(&input(Button::IDLE, Button::PRESS), &OWNED, 2, &p), None);
    for _ in 1..30 {
        assert_eq!(m.step(&input(Button::IDLE, Button::HELD), &OWNED, 2, &p), None);
    }
    assert_eq!(m.commit_progress(&p), Some(0.5));
    assert_eq!(m.step(&input(Button::IDLE, Button::RELEASE), &OWNED, 2, &p), None, "released at 0.5 s: nothing");
    assert_eq!(m.commit_progress(&p), None);

    m.step(&input(Button::IDLE, Button::PRESS), &OWNED, 2, &p);
    let fired: Vec<_> = (1..90).filter_map(|_| m.step(&input(Button::IDLE, Button::HELD), &OWNED, 2, &p)).collect();
    assert_eq!(fired, [Gesture::Secondary], "once, at 1 s");
    assert_eq!(m.step(&input(Button::IDLE, Button::TAP), &OWNED, 2, &p), None, "a tap never commits");
}

#[test]
fn toggle_modes_open_on_a_press_and_commit_on_a_press() {
    let p = params();
    let modes = GestureModes { list: ListMode::Toggle, commit: CommitMode::Press };
    let tog = |use_btn, secondary_btn| GestureInput { use_btn, secondary_btn, modes, ..GestureInput::default() };
    let mut m = GestureMachine::default();
    assert_eq!(m.step(&tog(Button::TAP, Button::IDLE), &OWNED, 2, &p), None);
    assert!(m.open());
    assert_eq!(m.highlight(), Some(1), "the primary is highlighted");
    assert_eq!(m.step(&tog(Button::IDLE, Button::IDLE), &OWNED, 2, &p), None, "stays open with the key up");
    assert_eq!(m.step(&tog(Button::TAP, Button::IDLE), &OWNED, 2, &p), Some(Gesture::List(1)));
    assert_eq!(m.step(&tog(Button::TAP, Button::IDLE), &ONE, 1, &p), Some(Gesture::Primary), "no list: a press runs it");
    assert_eq!(m.step(&tog(Button::IDLE, Button::PRESS), &OWNED, 2, &p), Some(Gesture::Secondary), "one press commits");
}

#[test]
fn reset_drops_a_running_hold() {
    let mut m = GestureMachine::default();
    press_use(&mut m, &CANDLE, 30);
    m.reset();
    assert!(!m.open());
    assert_eq!(m.step(&input(Button::RELEASE, Button::IDLE), &CANDLE, 2, &params()), None, "a release with no press");
}
