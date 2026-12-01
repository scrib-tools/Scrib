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

/// One held tick of the open list with pointer travel `point` (thousandths of a row).
fn point(m: &mut GestureMachine, point: i32, rows: usize) -> Option<Gesture> {
    m.step(&GestureInput { use_btn: Button::HELD, point, ..GestureInput::default() }, &CANDLE, rows, &params())
}

/// BG-105 (IN47h): with the list open (on none), the pointer moves a cursor over the rows: half a
/// row down reaches row 0, one more row row 1, far down stays on the last row (no wrap), far up
/// back to none; release confirms the row under it.
#[test]
fn the_pointer_highlights_the_row_under_its_cursor() {
    let mut m = GestureMachine::default();
    let hold = params().focus_hold_ticks();
    assert!(press_use(&mut m, &CANDLE, hold).is_empty());
    assert!(m.open() && m.highlight().is_none());
    assert_eq!(point(&mut m, 400, 3), None);
    assert_eq!(m.highlight(), None, "still on none: the cursor starts at none's centre");
    point(&mut m, 200, 3);
    assert_eq!(m.highlight(), Some(0));
    point(&mut m, POINT_PER_ROW, 3);
    assert_eq!(m.highlight(), Some(1));
    point(&mut m, 50 * POINT_PER_ROW, 3);
    assert_eq!(m.highlight(), Some(2), "clamped to the last row");
    point(&mut m, -POINT_PER_ROW, 3);
    assert_eq!(m.highlight(), Some(1), "one row up from the bottom edge");
    point(&mut m, -50 * POINT_PER_ROW, 3);
    assert_eq!(m.highlight(), None, "far up: none");
    point(&mut m, POINT_PER_ROW + 1, 3);
    assert_eq!(m.highlight(), Some(0));
    let release = GestureInput { use_btn: Button::RELEASE, ..GestureInput::default() };
    assert_eq!(m.step(&release, &CANDLE, 3, &params()), Some(Gesture::List(0)));
}

/// A list key moves the highlight and the pointer then starts from that row's centre.
#[test]
fn a_list_key_recentres_the_pointer() {
    let mut m = GestureMachine::default();
    press_use(&mut m, &CANDLE, params().focus_hold_ticks());
    point(&mut m, 2 * POINT_PER_ROW, 3);
    assert_eq!(m.highlight(), Some(1));
    m.step(&GestureInput { use_btn: Button::HELD, scroll: 1, ..GestureInput::default() }, &CANDLE, 3, &params());
    assert_eq!(m.highlight(), Some(2));
    point(&mut m, -(POINT_PER_ROW / 2) - 1, 3);
    assert_eq!(m.highlight(), Some(1), "from row 2's centre, just over half a row up");
}

/// The host's units: mouse px over `focus_point_px_per_row`, a stick's tilt at
/// `focus_point_stick_rows_per_s` for the frame's time.
#[test]
fn pointer_travel_converts_to_rows() {
    let p = params();
    assert_eq!(p.focus_point(p.focus_point_px_per_row, 0.0, 0.016), POINT_PER_ROW);
    assert_eq!(p.focus_point(-p.focus_point_px_per_row / 2.0, 0.0, 0.0), -POINT_PER_ROW / 2);
    assert_eq!(p.focus_point(0.0, 1.0, 1.0 / p.focus_point_stick_rows_per_s), POINT_PER_ROW);
    assert_eq!(p.focus_point(0.0, 0.0, 0.016), 0);
    assert_eq!(p.focus_point(f32::MAX, 0.0, 0.0), i32::MAX);
}
