//! DQ-39b unit tests (quick-replies.md "Tests"): rows, keys, bar fraction, confirmation then close.

use sf_rpg::barks::BarkUrgency;
use sf_rpg::replies::{REPLY_IGNORE, ReplyCommand, ReplyEnd, ReplyOffer, ReplyOption, ReplyResolved};
use sf_rpg::rules::{DialogueTick, LineRef};
use sf_rpg::{ActorKey, Deadline, PlayerId, RecordId};

use crate::{REPLY_ACTIONS, ReplyPanel, ReplyPanelState};

const GUARD: ActorKey = ActorKey(7);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn option(value: i32, slot: &str) -> ReplyOption {
    ReplyOption {
        value,
        slot: id(slot),
        rule: id(&format!("reply.guard.{slot}")),
        label: Some(LineRef { topic: id("reply"), response: id(&format!("reply.guard.{slot}")) }),
        too_far: false,
    }
}

fn offer() -> ReplyOffer {
    ReplyOffer {
        id: 9,
        speaker: GUARD,
        player: PlayerId::HOST,
        set: id("guard"),
        urgency: BarkUrgency::Greet,
        options: vec![option(0, "pass"), option(1, "retort"), option(2, "talk")].into_iter().collect(),
        deadline: Deadline { at_tick: DialogueTick(150), default: REPLY_IGNORE },
        opened: DialogueTick(100),
    }
}

/// Labels for two of the three rules; the third has no text yet.
fn label(l: &LineRef) -> Option<String> {
    match l.response.as_str() {
        "reply.guard.pass" => Some("Just passing through.".into()),
        "reply.guard.retort" => Some("Mind your own business.".into()),
        _ => None,
    }
}

fn key(action: &str) -> String {
    action.trim_start_matches("reply_").to_owned()
}

fn panel() -> ReplyPanel {
    ReplyPanel::new(&offer(), &label, &key, 0.4)
}

fn end(end: ReplyEnd) -> ReplyResolved {
    ReplyResolved { speaker: GUARD, player: PlayerId::HOST, set: id("guard"), rule: None, end, tick: DialogueTick(120) }
}

#[test]
fn rows_carry_keys_and_labels_in_offer_order() {
    let p = panel();
    let rows: Vec<(i32, &str, &str, &str)> =
        p.rows().iter().map(|r| (r.value, r.action, r.key.as_str(), r.label.as_str())).collect();
    assert_eq!(
        rows,
        [
            (0, "reply_1", "1", "Just passing through."),
            (1, "reply_2", "2", "Mind your own business."),
            (2, "reply_3", "3", "talk"),
        ],
        "a label the text hook cannot resolve shows the slot id"
    );
    assert!(p.rows().iter().all(|r| !r.picked));
    assert_eq!(p.state(), ReplyPanelState::Open);
    assert_eq!(p.offer(), 9);
    assert_eq!(p.speaker(), GUARD);
    assert_eq!(REPLY_ACTIONS.len(), 4);
}

#[test]
fn bar_runs_from_full_to_empty_over_the_window() {
    let mut p = panel();
    assert_eq!(p.bar(DialogueTick(100)), Some(1.0));
    assert_eq!(p.bar(DialogueTick(125)), Some(0.5));
    assert_eq!(p.bar(DialogueTick(150)), Some(0.0));
    assert_eq!(p.bar(DialogueTick(170)), Some(0.0));
    assert_eq!(p.bar(DialogueTick(90)), Some(1.0), "a late-joining tick never overfills");
    p.press(0);
    assert_eq!(p.bar(DialogueTick(125)), None, "hidden once picked");
}

#[test]
fn a_press_sends_the_pick_highlights_the_row_then_closes() {
    let mut p = panel();
    assert_eq!(p.press(5), None, "no fifth row");
    assert_eq!(p.state(), ReplyPanelState::Open);
    assert_eq!(p.press(1), Some(ReplyCommand::Pick { player: PlayerId::HOST, offer: 9, value: 1 }));
    let picked: Vec<bool> = p.rows().iter().map(|r| r.picked).collect();
    assert_eq!(picked, [false, true, false]);
    assert_eq!(p.state(), ReplyPanelState::Confirming { left_s: 0.4 });
    assert_eq!(p.press(0), None, "one pick per offer");
    assert!((p.alpha() - 1.0).abs() < f32::EPSILON);
    // The host's own end of the same pick keeps the highlight.
    p.resolved(&end(ReplyEnd::Picked(id("retort"))));
    p.update(0.2);
    assert!(matches!(p.state(), ReplyPanelState::Confirming { .. }));
    assert!(!p.is_closed());
    p.update(0.25);
    assert!(p.is_closed());
}

#[test]
fn a_row_out_of_reach_takes_no_press_until_the_offer_allows_it() {
    let mut p = panel();
    let mut far = offer();
    far.options[2].too_far = true;
    assert!(p.refresh(&far));
    assert!(!p.refresh(&far), "nothing new");
    assert_eq!(p.rows().iter().map(|r| r.too_far).collect::<Vec<_>>(), [false, false, true]);
    assert_eq!(p.press(2), None);
    assert_eq!(p.state(), ReplyPanelState::Open);
    let mut other = offer();
    other.id = 10;
    assert!(!p.refresh(&other), "another offer's reach");
    assert!(p.refresh(&offer()));
    assert!(p.press(2).is_some());
}

#[test]
fn host_ends_fade_close_or_highlight() {
    // Ignored: fades over the confirmation time, then closes.
    let mut p = panel();
    p.resolved(&end(ReplyEnd::Ignored));
    assert!(matches!(p.state(), ReplyPanelState::Fading { .. }));
    assert!((p.alpha() - 1.0).abs() < 1e-6);
    p.update(0.2);
    assert!((p.alpha() - 0.5).abs() < 1e-3);
    assert_eq!(p.press(0), None, "no pick while fading");
    p.update(0.25);
    assert!(p.is_closed());
    assert!(p.alpha().abs() < f32::EPSILON);

    // Cancelled: closes at once.
    let mut p = panel();
    p.resolved(&end(ReplyEnd::Cancelled));
    assert!(p.is_closed());

    // A pick the host reports (not pressed here) highlights its row.
    let mut p = panel();
    p.resolved(&end(ReplyEnd::Picked(id("talk"))));
    let picked: Vec<bool> = p.rows().iter().map(|r| r.picked).collect();
    assert_eq!(picked, [false, false, true]);
    assert!(matches!(p.state(), ReplyPanelState::Confirming { .. }));

    // Another speaker's end leaves this panel alone.
    let mut p = panel();
    let mut other = end(ReplyEnd::Cancelled);
    other.speaker = ActorKey(8);
    p.resolved(&other);
    assert_eq!(p.state(), ReplyPanelState::Open);
}
