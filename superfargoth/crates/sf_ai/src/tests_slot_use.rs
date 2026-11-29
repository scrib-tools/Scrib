//! `AI14b` slot use steps (ai-slots.md section 3): exact phase and output sequences for a grant on a
//! later answer, a refusal re-pick, a queue promoted and a queue that times out, no slot, no
//! entrance, `until` -> exit -> release, a pre-emption, a claim lost in use and while approaching.

use crate::slot_use::{
    BodyEvent, ClaimAnswer, ClaimAsk, PickKind, SlotFail, SlotGoal, SlotInput, SlotOutputs, SlotPhase, SlotPick, SlotStop, SlotUse,
};

const REPICK: f64 = 30.0;
const A: u32 = 1;
const B: u32 = 2;

#[expect(clippy::unnecessary_wraps, reason = "the pick closures return an Option")]
fn claim(slot: u32) -> Option<SlotPick<u32>> {
    Some(SlotPick { slot, kind: PickKind::Claim })
}

fn at(now_s: f64) -> SlotInput {
    SlotInput { now_s, held: true, ..SlotInput::default() }
}

fn outs(ask: Option<ClaimAsk<u32>>, goal: SlotGoal<u32>, failed: Option<SlotFail>) -> SlotOutputs<u32> {
    SlotOutputs { ask, goal, failed }
}

/// Steps once with a pick that must not be asked for.
fn step(u: &mut SlotUse<u32>, input: &SlotInput) -> SlotOutputs<u32> {
    u.step(input, REPICK, || panic!("no pick expected"))
}

/// A use already sitting on `A` at t = 10 s.
fn seated() -> SlotUse<u32> {
    let mut u = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, || claim(A));
    step(&mut u, &SlotInput { answer: Some(ClaimAnswer::Claimed), ..at(1.0) });
    step(&mut u, &SlotInput { body: BodyEvent::Arrived, ..at(5.0) });
    step(&mut u, &SlotInput { body: BodyEvent::Entered, ..at(6.0) });
    assert_eq!(u.phase(), SlotPhase::Using(A));
    u
}

#[test]
fn grant_on_a_later_answer_then_approach_enter_use() {
    let mut u = SlotUse::new(0.0);
    assert_eq!(u.step(&at(0.0), REPICK, || claim(A)), outs(Some(ClaimAsk::Claim(A)), SlotGoal::Routine, None));
    // No answer yet: the routine keeps the actor.
    assert_eq!(step(&mut u, &at(0.1)), outs(None, SlotGoal::Routine, None));
    assert_eq!(u.phase(), SlotPhase::Claiming { slot: A, repicked: false });
    let granted = SlotInput { answer: Some(ClaimAnswer::Claimed), ..at(0.2) };
    assert_eq!(step(&mut u, &granted), outs(None, SlotGoal::Approach(A), None));
    assert_eq!(step(&mut u, &SlotInput { body: BodyEvent::Progressed, ..at(1.0) }), outs(Some(ClaimAsk::Renew), SlotGoal::Approach(A), None));
    assert_eq!(step(&mut u, &at(2.0)), outs(None, SlotGoal::Approach(A), None));
    assert_eq!(step(&mut u, &SlotInput { body: BodyEvent::Arrived, ..at(3.0) }), outs(Some(ClaimAsk::Occupy(A)), SlotGoal::Enter(A), None));
    assert_eq!(step(&mut u, &at(3.5)), outs(None, SlotGoal::Enter(A), None));
    assert_eq!(step(&mut u, &SlotInput { body: BodyEvent::Entered, ..at(4.0) }), outs(None, SlotGoal::Hold(A), None));
    assert_eq!(step(&mut u, &at(500.0)), outs(None, SlotGoal::Hold(A), None));
    assert_eq!(u.phase(), SlotPhase::Using(A));
}

#[test]
fn a_refusal_repicks_once_then_seeks_after_repick_s() {
    let mut u = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, || claim(A));
    let refused = |t| SlotInput { answer: Some(ClaimAnswer::Refused), ..at(t) };
    assert_eq!(u.step(&refused(1.0), REPICK, || claim(B)), outs(Some(ClaimAsk::Claim(B)), SlotGoal::Routine, None));
    assert_eq!(u.phase(), SlotPhase::Claiming { slot: B, repicked: true });
    // The re-pick refused too: no third pick, seek again 30 s on.
    assert_eq!(step(&mut u, &refused(2.0)), outs(None, SlotGoal::Routine, Some(SlotFail::Refused)));
    assert_eq!(u.phase(), SlotPhase::Seeking { retry_at: 32.0 });
    assert_eq!(step(&mut u, &at(31.9)), outs(None, SlotGoal::Routine, None));
    assert_eq!(u.step(&at(32.0), REPICK, || claim(A)), outs(Some(ClaimAsk::Claim(A)), SlotGoal::Routine, None));
    // A refusal with nothing left to re-pick seeks again at once.
    let mut u = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, || claim(A));
    assert_eq!(u.step(&refused(1.0), REPICK, || None), outs(None, SlotGoal::Routine, Some(SlotFail::Refused)));
    assert_eq!(u.phase(), SlotPhase::Seeking { retry_at: 31.0 });
}

#[test]
fn no_slot_retries_after_repick_s() {
    let mut u: SlotUse<u32> = SlotUse::new(0.0);
    assert_eq!(u.step(&at(0.0), REPICK, || None), outs(None, SlotGoal::Routine, Some(SlotFail::NoSlot)));
    assert_eq!(u.phase(), SlotPhase::Seeking { retry_at: 30.0 });
    assert_eq!(step(&mut u, &at(29.0)), outs(None, SlotGoal::Routine, None));
    assert_eq!(u.step(&at(30.0), REPICK, || claim(B)).ask, Some(ClaimAsk::Claim(B)));
}

#[test]
fn a_ticket_waits_for_its_promotion_or_times_out() {
    let enq = || Some(SlotPick { slot: A, kind: PickKind::Enqueue });
    let mut u = SlotUse::new(0.0);
    assert_eq!(u.step(&at(0.0), REPICK, enq).ask, Some(ClaimAsk::Enqueue(A)));
    assert_eq!(step(&mut u, &SlotInput { answer: Some(ClaimAnswer::Queued), ..at(1.0) }), outs(None, SlotGoal::Routine, None));
    assert_eq!(u.phase(), SlotPhase::Queued { slot: A, until: 31.0 });
    assert_eq!(step(&mut u, &at(10.0)), outs(None, SlotGoal::Routine, None));
    // Promoted: the claim comes as a later `Claimed`.
    let promoted = SlotInput { answer: Some(ClaimAnswer::Claimed), ..at(20.0) };
    assert_eq!(step(&mut u, &promoted), outs(None, SlotGoal::Approach(A), None));

    let mut u = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, enq);
    step(&mut u, &SlotInput { answer: Some(ClaimAnswer::Queued), ..at(1.0) });
    assert_eq!(step(&mut u, &at(31.0)), outs(Some(ClaimAsk::Release), SlotGoal::Routine, Some(SlotFail::QueueTimeout)));
    assert_eq!(u.phase(), SlotPhase::Seeking { retry_at: 31.0 });
    // A ticket dropped under us seeks again at once, nothing to release.
    let mut u = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, enq);
    step(&mut u, &SlotInput { answer: Some(ClaimAnswer::Queued), ..at(1.0) });
    assert_eq!(step(&mut u, &SlotInput { held: false, ..at(5.0) }), outs(None, SlotGoal::Routine, Some(SlotFail::ClaimLost)));
    assert_eq!(u.phase(), SlotPhase::Seeking { retry_at: 5.0 });
}

#[test]
fn no_entrance_releases_and_seeks_later() {
    let mut u = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, || claim(A));
    step(&mut u, &SlotInput { answer: Some(ClaimAnswer::Claimed), ..at(1.0) });
    let blocked = SlotInput { body: BodyEvent::NoEntrance, ..at(2.0) };
    assert_eq!(step(&mut u, &blocked), outs(Some(ClaimAsk::Release), SlotGoal::Routine, Some(SlotFail::NoEntrance)));
    assert_eq!(u.phase(), SlotPhase::Seeking { retry_at: 32.0 });
}

#[test]
fn until_ends_the_use_through_the_exit_then_release() {
    let mut u = seated();
    let ended = |t| SlotInput { stop: Some(SlotStop::Ended), ..at(t) };
    assert_eq!(step(&mut u, &ended(100.0)), outs(None, SlotGoal::Exit { slot: A, urgent: false }, None));
    assert_eq!(step(&mut u, &ended(100.5)), outs(None, SlotGoal::Exit { slot: A, urgent: false }, None));
    let out = SlotInput { body: BodyEvent::Exited, ..at(101.0) };
    assert_eq!(step(&mut u, &out), outs(Some(ClaimAsk::Release), SlotGoal::None, None));
    assert!(u.is_done());
    assert_eq!(step(&mut u, &at(102.0)), outs(None, SlotGoal::None, None));
}

/// `AI14d`: the stop holds on every step after the directive ends (the host keeps seeing it gone),
/// so the body's `Exited` must still end the use under it.
#[test]
fn an_exit_under_a_held_stop_ends_on_exited() {
    let mut u = seated();
    let ended = |t| SlotInput { stop: Some(SlotStop::Ended), ..at(t) };
    assert_eq!(step(&mut u, &ended(100.0)), outs(None, SlotGoal::Exit { slot: A, urgent: false }, None));
    let exited = SlotInput { body: BodyEvent::Exited, ..ended(100.5) };
    assert_eq!(step(&mut u, &exited), outs(Some(ClaimAsk::Release), SlotGoal::None, None));
    assert!(u.is_done());
    assert_eq!(step(&mut u, &ended(101.0)), outs(None, SlotGoal::None, None));
}

#[test]
fn a_preemption_exits_at_once_and_before_the_seat_releases() {
    let mut u = seated();
    let pushed = SlotInput { stop: Some(SlotStop::Preempted), ..at(50.0) };
    assert_eq!(step(&mut u, &pushed), outs(None, SlotGoal::Exit { slot: A, urgent: true }, None));
    // An exit already under way turns urgent.
    let mut u = seated();
    step(&mut u, &SlotInput { stop: Some(SlotStop::Ended), ..at(50.0) });
    assert_eq!(step(&mut u, &pushed), outs(None, SlotGoal::Exit { slot: A, urgent: true }, None));
    // Before the body is in the slot: release and done, no exit.
    let mut u = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, || claim(A));
    step(&mut u, &SlotInput { answer: Some(ClaimAnswer::Claimed), ..at(1.0) });
    assert_eq!(step(&mut u, &pushed), outs(Some(ClaimAsk::Release), SlotGoal::None, None));
    assert!(u.is_done());
    // While claiming (the answer may be a grant in flight): release too.
    let mut u = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, || claim(A));
    assert_eq!(step(&mut u, &pushed).ask, Some(ClaimAsk::Release));
    // While seeking: nothing held, nothing to release.
    let mut u: SlotUse<u32> = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, || None);
    assert_eq!(step(&mut u, &pushed), outs(None, SlotGoal::None, None));
    assert!(u.is_done());
}

#[test]
fn a_claim_lost_in_use_exits_then_seeks_again() {
    let mut u = seated();
    let lost = SlotInput { held: false, ..at(40.0) };
    assert_eq!(step(&mut u, &lost), outs(None, SlotGoal::Exit { slot: A, urgent: false }, Some(SlotFail::ClaimLost)));
    let out = SlotInput { held: false, body: BodyEvent::Exited, ..at(41.0) };
    assert_eq!(step(&mut u, &out), outs(Some(ClaimAsk::Release), SlotGoal::Routine, None));
    assert_eq!(u.phase(), SlotPhase::Seeking { retry_at: 41.0 });
    assert_eq!(u.step(&at(41.0), REPICK, || claim(B)).ask, Some(ClaimAsk::Claim(B)));
    // Lost while approaching: seek again at once, the body never sat.
    let mut u = SlotUse::new(0.0);
    u.step(&at(0.0), REPICK, || claim(A));
    step(&mut u, &SlotInput { answer: Some(ClaimAnswer::Claimed), ..at(1.0) });
    assert_eq!(step(&mut u, &SlotInput { held: false, ..at(3.0) }), outs(None, SlotGoal::Routine, Some(SlotFail::ClaimLost)));
    assert_eq!(u.phase(), SlotPhase::Seeking { retry_at: 3.0 });
}
