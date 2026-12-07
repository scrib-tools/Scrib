//! The performer's rules: who gets a channel, at which strength, what can be lent.

use crate::performer::{Ask, Channel, Channels, Performer, Strength};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Filler,
    Use,
    Seat,
    Greeting,
    Danger,
}

fn ask(strength: Strength, needs: Channels, keeps: Channels) -> Ask {
    Ask { strength, needs, keeps }
}

#[test]
fn the_highest_part_moves_a_channel_and_hands_it_back() {
    let mut body = Performer::default();
    assert!(body.free(Channel::Pose) && body.held(Channel::Pose).is_none());
    body.ask(Part::Seat, ask(Strength::Displace, Channels::POSE, Channels::NONE));
    body.ask(Part::Filler, ask(Strength::Borrow, Channels::POSE.and(Channels::HAND_L), Channels::NONE));
    assert_eq!(body.driver(Channel::Pose), Some(Part::Seat));
    assert_eq!(body.taken(Part::Filler, Channel::Pose), Some(Strength::Displace));
    assert_eq!(body.driver(Channel::HandL), Some(Part::Filler), "a channel nobody above needs");
    body.ask(Part::Danger, ask(Strength::Abort, Channels::POSE, Channels::NONE));
    assert_eq!(body.taken(Part::Seat, Channel::Pose), Some(Strength::Abort));
    assert!(body.taken(Part::Danger, Channel::Pose).is_none() && body.below(Part::Danger, Channels::POSE));
    body.release(Part::Danger);
    body.release(Part::Seat);
    assert_eq!(body.driver(Channel::Pose), Some(Part::Filler));
}

#[test]
fn a_borrower_gets_only_what_nobody_keeps_and_an_abort_gets_all() {
    let all = Channels::POSE.and(Channels::MOUTH).and(Channels::GAZE);
    let mut body = Performer::default();
    // A hand on a cup: the body stays put under it, the head may be lent.
    body.ask(Part::Use, ask(Strength::Displace, Channels::HAND_R.and(Channels::GAZE), Channels::HAND_R.and(Channels::POSE)));
    assert!(body.free(Channel::Pose), "kept, not moved");
    assert!(!body.lends(Channels::POSE) && body.lends(all_but_pose()) && !body.lends(Channels::HANDS));
    body.ask(Part::Greeting, ask(Strength::Borrow, all, Channels::NONE));
    assert_eq!(body.driver(Channel::Gaze), Some(Part::Greeting));
    assert_eq!(body.taken(Part::Use, Channel::Gaze), Some(Strength::Borrow));
    assert!(body.free(Channel::Pose), "the greeting does not turn it");
    assert_eq!(body.taken(Part::Greeting, Channel::Pose), Some(Strength::Displace), "and reads that it is refused");
    assert_eq!(body.taken(Part::Greeting, Channel::Gaze), None);
    body.ask(Part::Danger, ask(Strength::Abort, all, Channels::NONE));
    assert_eq!(body.driver(Channel::Pose), Some(Part::Danger));
    body.set(Part::Danger, None);
    body.set(Part::Use, None);
    assert_eq!(body.held(Channel::Pose), Some(Strength::Borrow), "nothing keeps it any more");
}

/// A gesture is the lowest part: what the parts above it keep is refused to it as well, whether or not they move it.
#[test]
fn the_lowest_borrower_gets_nothing_that_is_kept_above_it() {
    let gesture = ask(Strength::Borrow, Channels::POSE.and(Channels::HANDS).and(Channels::GAZE), Channels::NONE);
    let carry = ask(Strength::Displace, Channels::NONE, Channels::HAND_R);
    let reach = ask(Strength::Displace, Channels::HAND_R, Channels::HAND_R.and(Channels::POSE));
    let all = [Channel::Pose, Channel::HandL, Channel::HandR, Channel::Gaze];
    for (name, hands, refused) in [
        ("a plain carry", carry, &[Channel::HandR][..]),
        ("a use", reach, &[Channel::HandR, Channel::Pose][..]),
    ] {
        // The gesture first, so the keep arrives in the middle of it; then the other way round.
        for gesture_first in [true, false] {
            let mut body = Performer::default();
            if gesture_first {
                body.ask(Part::Filler, gesture);
                assert!(all.iter().all(|c| body.driver(*c) == Some(Part::Filler) && body.taken(Part::Filler, *c).is_none()));
            }
            body.ask(Part::Use, hands);
            body.ask(Part::Filler, gesture);
            for c in all {
                let no = refused.contains(&c);
                assert_eq!(body.taken(Part::Filler, c), no.then_some(Strength::Displace), "{name}: {c:?}");
                assert_eq!(body.driver(c) == Some(Part::Filler), !no, "{name}: {c:?}");
            }
            body.release(Part::Use);
            assert!(all.iter().all(|c| body.driver(*c) == Some(Part::Filler) && body.taken(Part::Filler, *c).is_none()), "{name}: given back");
        }
    }
}

/// What waits for the parts below it to unwind never waits for a borrower, and takes the channels from it at once.
#[test]
fn nothing_waits_for_a_borrower() {
    let mut body = Performer::default();
    body.ask(Part::Filler, ask(Strength::Borrow, Channels::HANDS, Channels::NONE));
    assert!(!body.below(Part::Seat, Channels::HANDS));
    body.ask(Part::Seat, ask(Strength::Displace, Channels::HANDS, Channels::NONE));
    assert_eq!(body.taken(Part::Filler, Channel::HandL), Some(Strength::Displace));
    body.ask(Part::Use, ask(Strength::Displace, Channels::HAND_R, Channels::NONE));
    assert!(body.below(Part::Seat, Channels::HANDS), "a use has to end first");
}

fn all_but_pose() -> Channels {
    Channels::MOUTH.and(Channels::GAZE).and(Channels::HAND_L)
}

#[test]
fn a_part_has_one_ask() {
    let mut body = Performer::default();
    body.ask(Part::Use, ask(Strength::Displace, Channels::HANDS, Channels::HANDS));
    let last = ask(Strength::Displace, Channels::NONE, Channels::HAND_R);
    body.ask(Part::Use, last);
    assert_eq!(body.asked(Part::Use), Some(last));
    assert!(body.lends(Channels::HAND_L) && !body.below(Part::Seat, Channels::HANDS));
    body.release(Part::Use);
    assert_eq!(body, Performer::default());
}
