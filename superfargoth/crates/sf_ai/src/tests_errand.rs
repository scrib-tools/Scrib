//! `AI31` errand stages (`errand.rs` module docs): fetch, carry, deliver over one held prop; a dropped prop steps
//! back to the fetch; a gone prop is `Missing`; a `Give` waits `give_wait_s` and is then refused and placed.

use crate::errand::{Errand, ErrandGoal, ErrandInput, ErrandResult, ErrandStage, ErrandTo, PropState, Recipient};

const WAIT: f64 = 60.0;

fn at(now_s: f64, prop: PropState) -> ErrandInput {
    ErrandInput { now_s, prop, ..ErrandInput::default() }
}

#[test]
fn a_place_errand_walks_picks_carries_and_places() {
    let mut e: Errand<u8> = Errand::new(ErrandTo::Place);
    assert_eq!(e.step(&at(0.0, PropState::Loose), WAIT), ErrandGoal::WalkToProp);
    assert_eq!(e.step(&ErrandInput { at_prop: true, ..at(1.0, PropState::Loose) }, WAIT), ErrandGoal::Pick);
    // The link holds it a step later: carry, slower (the host's class gate).
    assert_eq!(e.step(&at(2.0, PropState::Held), WAIT), ErrandGoal::WalkToPlace);
    assert_eq!(e.stage(), ErrandStage::Carry);
    assert_eq!(e.step(&ErrandInput { at_place: true, ..at(3.0, PropState::Held) }, WAIT), ErrandGoal::Place);
    // Still in the hands while the host releases it: Place again.
    assert_eq!(e.step(&ErrandInput { at_place: true, ..at(3.1, PropState::Held) }, WAIT), ErrandGoal::Place);
    assert_eq!(e.step(&at(3.2, PropState::Loose), WAIT), ErrandGoal::None);
    assert_eq!(e.stage(), ErrandStage::Done(ErrandResult::Delivered));
}

#[test]
fn a_gone_or_taken_prop_is_missing_and_a_refused_pick_is_blocked() {
    for prop in [PropState::Gone, PropState::HeldByOther] {
        let mut e: Errand<u8> = Errand::new(ErrandTo::Place);
        e.step(&at(0.0, prop), WAIT);
        assert_eq!(e.stage(), ErrandStage::Done(ErrandResult::Missing));
    }
    let mut e: Errand<u8> = Errand::new(ErrandTo::Place);
    e.step(&ErrandInput { at_prop: true, pick_refused: true, ..at(0.0, PropState::Loose) }, WAIT);
    assert_eq!(e.stage(), ErrandStage::Done(ErrandResult::Blocked));
    let mut e: Errand<u8> = Errand::new(ErrandTo::Place);
    e.step(&ErrandInput { walk_failed: true, ..at(0.0, PropState::Loose) }, WAIT);
    assert_eq!(e.stage(), ErrandStage::Done(ErrandResult::Blocked));
}

#[test]
fn a_dropped_prop_steps_back_to_the_fetch_and_a_pause_does_nothing() {
    let mut e: Errand<u8> = Errand::new(ErrandTo::Place);
    e.step(&at(0.0, PropState::Held), WAIT);
    assert_eq!(e.stage(), ErrandStage::Carry);
    // A fight: paused, nothing asked.
    assert_eq!(e.step(&ErrandInput { paused: true, ..at(1.0, PropState::Held) }, WAIT), ErrandGoal::None);
    assert_eq!(e.stage(), ErrandStage::Carry);
    // Its use dropped the prop on the interrupt: back to the fetch.
    assert_eq!(e.step(&at(2.0, PropState::Loose), WAIT), ErrandGoal::WalkToProp);
    assert_eq!(e.stage(), ErrandStage::Fetch);
    // Someone took it meanwhile: missing.
    e.step(&at(3.0, PropState::HeldByOther), WAIT);
    assert_eq!(e.stage(), ErrandStage::Done(ErrandResult::Missing));
}

#[test]
fn a_give_walks_to_the_recipient_and_hands_over() {
    let mut e = Errand::new(ErrandTo::Give(7u8));
    let held = |now, recipient| ErrandInput { recipient, ..at(now, PropState::Held) };
    assert_eq!(e.step(&held(0.0, Recipient::Away), WAIT), ErrandGoal::WalkToRecipient(7));
    assert_eq!(e.step(&held(1.0, Recipient::Busy), WAIT), ErrandGoal::Wait);
    assert_eq!(e.step(&held(2.0, Recipient::Ready), WAIT), ErrandGoal::Give(7));
    assert_eq!(e.stage(), ErrandStage::Deliver);
    e.step(&ErrandInput { recipient: Recipient::Ready, ..at(2.1, PropState::HeldByOther) }, WAIT);
    assert_eq!(e.stage(), ErrandStage::Done(ErrandResult::Delivered));
}

#[test]
fn a_give_past_the_wait_is_refused_and_placed_where_the_giver_stands() {
    let mut e = Errand::new(ErrandTo::Give(7u8));
    let held = |now, recipient| ErrandInput { recipient, ..at(now, PropState::Held) };
    assert_eq!(e.step(&held(0.0, Recipient::Gone), WAIT), ErrandGoal::Wait);
    assert_eq!(e.step(&held(WAIT, Recipient::Busy), WAIT), ErrandGoal::Wait, "at the limit still waits");
    assert!(!e.placing_here());
    assert_eq!(e.step(&held(WAIT + 0.5, Recipient::Busy), WAIT), ErrandGoal::Place);
    assert!(e.placing_here() && e.places());
    // Placing now, even if the recipient turns up.
    assert_eq!(e.step(&held(WAIT + 1.0, Recipient::Ready), WAIT), ErrandGoal::Place);
    e.step(&at(WAIT + 1.5, PropState::Loose), WAIT);
    assert_eq!(e.stage(), ErrandStage::Done(ErrandResult::Refused));
}

#[test]
fn the_give_wait_is_the_callers_value() {
    // A shorter `ai.errand.give_wait_s` refuses sooner.
    let run = |wait: f64| {
        let mut e = Errand::new(ErrandTo::Give(1u8));
        (0..200).map(f64::from).find(|&t| e.step(&ErrandInput { recipient: Recipient::Gone, ..at(t, PropState::Held) }, wait) == ErrandGoal::Place)
    };
    assert_eq!((run(10.0), run(60.0)), (Some(11.0), Some(61.0)));
}

#[test]
fn no_path_to_the_spot_places_it_here_and_ends_blocked() {
    let mut e: Errand<u8> = Errand::new(ErrandTo::Place);
    e.step(&at(0.0, PropState::Held), WAIT);
    assert_eq!(e.step(&ErrandInput { walk_failed: true, ..at(1.0, PropState::Held) }, WAIT), ErrandGoal::Place);
    assert!(e.placing_here());
    e.step(&at(2.0, PropState::Loose), WAIT);
    assert_eq!(e.stage(), ErrandStage::Done(ErrandResult::Blocked));
}
