//! DQ-31a: interrupts, resume records, the `talk.interrupted` cue, the save gate (exact).

use crate::interrupt::{
    InterruptReason, Interrupted, ResumeParams, ResumeRecords, TALK_INTERRUPTED, interrupt,
};
use crate::rules::{DialogueTick, FactTable, FactValue, event, frame};
use crate::*;
use crate::barks::BarkUrgency;

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

/// Every response is accepted; the text is the response id.
struct All;

impl DialogueRules for All {
    fn accepts(&self, _: &ConversationCtx, _: &RecordId, _: &RecordId) -> bool {
        true
    }

    fn render(&self, _: &ConversationCtx, _: &RecordId, response: &RecordId) -> String {
        response.as_str().to_owned()
    }
}

fn db() -> DialogueDb {
    let mut db = DialogueDb::new();
    let topic = |kind, rs: &[&str]| TopicEntry { kind, name: "t".into(), responses: rs.iter().map(|r| id(r)).collect() };
    db.insert_topic(id("greet"), topic(TopicKind::Greeting, &["hello"]));
    for (t, r) in [("a", "ra"), ("b", "rb"), ("c", "rc")] {
        db.insert_topic(id(t), topic(TopicKind::Conversation, &[r]));
    }
    db.set_greetings(vec![id("greet")]);
    db
}

const SPEAKER: ActorKey = ActorKey(7);

/// An open session (greeting + topics a, b, c asked) with its claim.
fn talking() -> (DialogueSession, Conversations) {
    let db = db();
    let ctx = ConversationCtx { player: PlayerId::HOST, speaker: SPEAKER, speaker_base: id("npc"), choice: None };
    let (mut s, _) = DialogueSession::open(&db, &All, ctx);
    for t in ["a", "b", "c"] {
        s.ask(&db, &All, &id(t)).unwrap();
    }
    let mut claims = Conversations::default();
    claims.claim(SPEAKER, PlayerId::HOST).unwrap();
    (s, claims)
}

fn params(window_ticks: u64, history_lines: usize) -> ResumeParams {
    ResumeParams { window_ticks, history_lines }
}

fn responses(lines: &[ShownLine]) -> Vec<&str> {
    lines.iter().map(|l| l.response.as_str()).collect()
}

#[test]
fn interrupt_ends_releases_and_cues() {
    let (mut s, mut claims) = talking();
    let mut resume = ResumeRecords::default();
    assert!(claims.blocks_save());
    let out = interrupt(&mut s, &mut claims, &mut resume, InterruptReason::Crime, false, DialogueTick(50), &params(100, 8))
        .expect("an open session breaks off");
    assert_eq!(*s.state(), SessionState::Ended);
    assert_eq!(claims.holder(SPEAKER), None);
    assert!(!claims.blocks_save(), "the save gate opens once the conversation ends");
    assert_eq!(out.event, Interrupted { speaker: SPEAKER, player: PlayerId::HOST, reason: InterruptReason::Crime });
    let cue = out.cue.expect("a crime interrupt cues the speaker");
    assert_eq!(cue.speaker, SPEAKER);
    assert_eq!(cue.concept, id(TALK_INTERRUPTED));
    assert_eq!(cue.urgency, BarkUrgency::Reaction);
    assert_eq!(cue.tick, DialogueTick(50));
    assert_eq!(cue.context.as_slice(), &[(event::REASON, FactValue::Id(id("crime")))]);
    assert_eq!(out.finish_as_bark, None);
    // A second interrupt the same tick (combat and damage together) does nothing.
    assert_eq!(interrupt(&mut s, &mut claims, &mut resume, InterruptReason::Damage, false, DialogueTick(50), &params(100, 8)), None);
}

#[test]
fn reason_ids_and_cues_per_reason() {
    for (reason, rid, cued) in [
        (InterruptReason::Combat, "combat", true),
        (InterruptReason::Damage, "damage", true),
        (InterruptReason::Crime, "crime", true),
        (InterruptReason::Left, "left", false),
    ] {
        assert_eq!(reason.id(), id(rid));
        let (mut s, mut claims) = talking();
        let out = interrupt(&mut s, &mut claims, &mut ResumeRecords::default(), reason, false, DialogueTick(0), &params(10, 8)).unwrap();
        assert_eq!(out.cue.is_some(), cued, "{reason:?}");
        assert_eq!(out.event.reason, reason);
    }
}

#[test]
fn self_started_fight_finishes_the_line_without_a_cue() {
    let (mut s, mut claims) = talking();
    let out = interrupt(&mut s, &mut claims, &mut ResumeRecords::default(), InterruptReason::Combat, true, DialogueTick(3), &params(10, 8))
        .unwrap();
    assert_eq!(out.cue, None);
    assert_eq!(out.finish_as_bark.map(|l| l.response), Some(id("rc")));
    assert_eq!(*s.state(), SessionState::Ended);
    assert_eq!(claims.holder(SPEAKER), None);
    // `self_started` only matters for a fight: damage from elsewhere still cues.
    let (mut s, mut claims) = talking();
    let out = interrupt(&mut s, &mut claims, &mut ResumeRecords::default(), InterruptReason::Damage, true, DialogueTick(3), &params(10, 8))
        .unwrap();
    assert!(out.cue.is_some());
    assert_eq!(out.finish_as_bark, None);
}

#[test]
fn claim_of_another_player_is_kept() {
    let (mut s, mut claims) = talking();
    claims.release(SPEAKER);
    let other = PlayerId::new(1).unwrap();
    claims.claim(SPEAKER, other).unwrap();
    interrupt(&mut s, &mut claims, &mut ResumeRecords::default(), InterruptReason::Left, false, DialogueTick(0), &params(10, 8)).unwrap();
    assert_eq!(claims.holder(SPEAKER), Some(other));
}

#[test]
fn resume_window_and_cap() {
    let (mut s, mut claims) = talking();
    let mut resume = ResumeRecords::default();
    let p = params(100, 2);
    interrupt(&mut s, &mut claims, &mut resume, InterruptReason::Combat, false, DialogueTick(1000), &p).unwrap();
    assert_eq!(resume.len(), 1);
    let rec = resume.get(SPEAKER, PlayerId::HOST, DialogueTick(1099), &p).expect("live within the window");
    assert_eq!(rec.topic, Some(id("c")));
    assert_eq!(responses(&rec.history), ["rb", "rc"], "the last two lines, oldest first");
    assert_eq!(rec.ended_tick, DialogueTick(1000));
    assert!(resume.get(SPEAKER, PlayerId::HOST, DialogueTick(1100), &p).is_none(), "expired at the window");
    assert!(resume.get(SPEAKER, PlayerId::new(1).unwrap(), DialogueTick(1001), &p).is_none(), "per player");
    // `take` hands it over once.
    assert!(resume.take(SPEAKER, PlayerId::HOST, DialogueTick(1050), &p).is_some());
    assert!(resume.take(SPEAKER, PlayerId::HOST, DialogueTick(1050), &p).is_none());
    assert!(resume.is_empty());
}

#[test]
fn resume_expired_take_and_prune_drop() {
    let p = params(10, 8);
    let mut resume = ResumeRecords::default();
    let (mut s, mut claims) = talking();
    interrupt(&mut s, &mut claims, &mut resume, InterruptReason::Damage, false, DialogueTick(0), &p).unwrap();
    assert_eq!(responses(&resume.get(SPEAKER, PlayerId::HOST, DialogueTick(0), &p).unwrap().history), ["hello", "ra", "rb", "rc"]);
    assert!(resume.take(SPEAKER, PlayerId::HOST, DialogueTick(10), &p).is_none());
    assert!(resume.is_empty(), "an expired take drops the record");
    let (mut s, mut claims) = talking();
    interrupt(&mut s, &mut claims, &mut resume, InterruptReason::Damage, false, DialogueTick(0), &p).unwrap();
    resume.prune(DialogueTick(9), &p);
    assert_eq!(resume.len(), 1);
    resume.prune(DialogueTick(10), &p);
    assert!(resume.is_empty());
}

#[test]
fn resume_off_keeps_nothing() {
    let (mut s, mut claims) = talking();
    let mut resume = ResumeRecords::default();
    interrupt(&mut s, &mut claims, &mut resume, InterruptReason::Combat, false, DialogueTick(0), &params(0, 8)).unwrap();
    assert!(resume.is_empty());
}

#[test]
fn resume_params_from_tunables() {
    // 600 s at 30 Hz, 8 lines (dialogue-presentation.md "Tunables"); 0 s is off.
    assert_eq!(ResumeParams::defaults(30.0), params(18_000, 8));
    assert_eq!(ResumeParams::new(0.0, 8, 30.0).window_ticks, 0);
}

#[test]
fn resumed_and_frame_keys_are_pre_interned() {
    let t = FactTable::new();
    assert_eq!(t.key("event.resumed"), Some(event::RESUMED));
    assert_eq!(t.key("speaker.can_speak"), Some(frame::SPEAKER_CAN_SPEAK));
    assert_eq!(t.text(event::RESUMED), "event.resumed");
}
