//! The call-outs' states and records, on made-up numbers.

use sf_ids::{ActorKey, PlayerKey};
use sf_records::RecordId;
use sf_rpg::barks::BarkUrgency;

use crate::callout::{CallOn, CalloutDef, Watch};
use crate::perception::{AwarenessBand as B, PerceptTarget};

fn def(on: CallOn) -> CalloutDef {
    CalloutDef { on, say: RecordId::new("bark.zorp"), urgency: BarkUrgency::Reaction, after_s: 0.0, again_s: 0.0, chance: 1.0, below: None, within_m: 20.0 }
}

fn said(bands: &[B]) -> Vec<CallOn> {
    let mut watch = Watch::new(PerceptTarget::Player(PlayerKey(1)), 0);
    (1..).zip(bands).filter_map(|(t, b)| if watch.step(*b, t) { watch.call().map(|c| c.0) } else { None }).collect()
}

#[test]
fn a_hunt_from_the_first_noise_to_the_end() {
    use CallOn::{Finds, GivesUp, Loses, Suspects};
    let hunt = [B::Curious, B::Suspicious, B::Searching, B::Alerted, B::Alerted, B::Searching, B::Suspicious, B::Alerted, B::Searching, B::Curious, B::Unaware, B::Unaware];
    assert_eq!(said(&hunt), [Suspects, Loses, Finds, Loses, GivesUp]);
}

#[test]
fn a_glance_a_first_sight_and_a_fight_called_off_say_nothing() {
    assert_eq!(said(&[B::Curious, B::Unaware]), []);
    assert_eq!(said(&[B::Alerted, B::Alerted, B::Unaware]), []);
}

#[test]
fn a_second_hunt_starts_anew() {
    use CallOn::{GivesUp, Suspects};
    assert_eq!(said(&[B::Suspicious, B::Unaware, B::Suspicious, B::Unaware]), [Suspects, GivesUp, Suspects, GivesUp]);
    assert_eq!(said(&[B::Suspicious, B::Unaware, B::Alerted]), [Suspects, GivesUp], "seen for certain the first time since");
}

#[test]
fn below_is_said_by_the_blow_that_crosses_it() {
    let bad = CalloutDef { below: Some(0.25), ..def(CallOn::Hurt) };
    assert!(bad.hurts(0.3, 0.2));
    assert!(!bad.hurts(0.9, 0.5) && !bad.hurts(0.2, 0.1), "not yet, and not again");
    assert!(def(CallOn::Hurt).hurts(0.9, 0.5));
    assert!(!def(CallOn::Hurt).hurts(0.5, 0.0) && !def(CallOn::Hurt).hurts(0.5, 0.5), "the dead and the unharmed are silent");
}

#[test]
fn chance_is_the_same_each_time_and_about_right() {
    let half = CalloutDef { chance: 0.5, ..def(CallOn::Loses) };
    let hits = (0..1000).filter(|t| half.rolls(ActorKey(7), 0, *t)).count();
    assert!((400..600).contains(&hits), "{hits} of 1000");
    assert!((0..50).all(|t| half.rolls(ActorKey(7), 0, t) == half.rolls(ActorKey(7), 0, t)));
    let (never, always) = (CalloutDef { chance: 0.0, ..def(CallOn::Loses) }, def(CallOn::Loses));
    assert!((0..100).all(|t| !never.rolls(ActorKey(7), 0, t) && always.rolls(ActorKey(7), 0, t)));
}

#[test]
fn numbers_that_cannot_be_meant_are_refused() {
    assert_eq!(def(CallOn::Hurt).check(), Ok(()));
    for bad in [
        CalloutDef { chance: 1.5, ..def(CallOn::Hurt) },
        CalloutDef { after_s: f32::NAN, ..def(CallOn::Hurt) },
        CalloutDef { again_s: -1.0, ..def(CallOn::Hurt) },
        CalloutDef { below: Some(0.0), ..def(CallOn::Hurt) },
        CalloutDef { below: Some(0.5), ..def(CallOn::Loses) },
    ] {
        assert!(bad.check().is_err(), "{bad:?}");
    }
}
