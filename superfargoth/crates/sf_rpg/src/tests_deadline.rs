//! DQ-31b: `Deadline` on a pending choice (exact).

use crate::rules::DialogueTick;
use crate::*;

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

/// Every response is accepted; the text shows the choice it was asked with.
struct Echo;

impl DialogueRules for Echo {
    fn accepts(&self, _: &ConversationCtx, _: &RecordId, _: &RecordId) -> bool {
        true
    }

    fn render(&self, ctx: &ConversationCtx, _: &RecordId, response: &RecordId) -> String {
        format!("{}:{:?}", response.as_str(), ctx.choice)
    }
}

fn db() -> DialogueDb {
    let mut db = DialogueDb::new();
    let topic = |kind, rs: &[&str]| TopicEntry { kind, name: "t".into(), responses: rs.iter().map(|r| id(r)).collect() };
    db.insert_topic(id("greet"), topic(TopicKind::Greeting, &["hello"]));
    db.insert_topic(id("deal"), topic(TopicKind::Conversation, &["offer"]));
    db.set_greetings(vec![id("greet")]);
    db
}

fn asked(db: &DialogueDb) -> DialogueSession {
    let ctx = ConversationCtx { player: PlayerId::HOST, speaker: ActorKey(3), speaker_base: id("npc"), choice: None };
    let (mut s, _) = DialogueSession::open(db, &Echo, ctx);
    s.ask(db, &Echo, &id("deal")).unwrap();
    s
}

fn choices() -> Vec<Choice> {
    vec![Choice { label: "yes".into(), value: 1 }, Choice { label: "no".into(), value: 2 }]
}

fn text(out: &[DialogueOutput]) -> Option<&str> {
    out.iter().find_map(|o| match o {
        DialogueOutput::Line { text, .. } => Some(text.as_str()),
        _ => None,
    })
}

const DUE: Deadline = Deadline { at_tick: DialogueTick(100), default: 2 };

#[test]
fn deadline_fires_on_at_tick_not_before() {
    let db = db();
    let mut s = asked(&db);
    s.offer_choices_timed(choices(), DUE).unwrap();
    assert_eq!(s.deadline(), Some(&DUE));
    assert_eq!(DUE.remaining(DialogueTick(40)), 60);
    assert!(s.expire(&db, &Echo, DialogueTick(99)).is_none(), "not before at_tick");
    assert!(matches!(s.state(), SessionState::Choosing(_)));
    let out = s.expire(&db, &Echo, DialogueTick(100)).expect("due on at_tick");
    assert_eq!(text(&out), Some("offer:Some(2)"), "the default is chosen as if the player picked it");
    assert_eq!(*s.state(), SessionState::Talking);
    assert_eq!(s.deadline(), None);
    assert_eq!(s.ctx().choice, None);
    assert!(s.expire(&db, &Echo, DialogueTick(101)).is_none(), "fires once");
    assert_eq!(DUE.remaining(DialogueTick(150)), 0);
}

#[test]
fn late_tick_still_fires_once() {
    let db = db();
    let mut s = asked(&db);
    s.offer_choices_timed(choices(), DUE).unwrap();
    assert!(s.expire(&db, &Echo, DialogueTick(500)).is_some());
    assert!(s.expire(&db, &Echo, DialogueTick(501)).is_none());
}

#[test]
fn player_choice_clears_the_deadline() {
    let db = db();
    let mut s = asked(&db);
    s.offer_choices_timed(choices(), DUE).unwrap();
    let out = s.choose(&db, &Echo, 1).unwrap();
    assert_eq!(text(&out), Some("offer:Some(1)"));
    assert_eq!(s.deadline(), None);
    assert!(s.expire(&db, &Echo, DialogueTick(100)).is_none());
}

#[test]
fn untimed_reoffer_goodbye_and_end_clear_the_deadline() {
    let db = db();
    let mut s = asked(&db);
    s.offer_choices_timed(choices(), DUE).unwrap();
    s.goodbye();
    assert_eq!(s.deadline(), None);
    assert!(s.expire(&db, &Echo, DialogueTick(100)).is_none());

    let mut s = asked(&db);
    s.offer_choices_timed(choices(), DUE).unwrap();
    s.force_goodbye();
    assert_eq!(s.deadline(), None);
    assert_eq!(*s.state(), SessionState::Goodbye);

    // A timed offer, its default picked, then a plain offer: no timer carries over.
    let mut s = asked(&db);
    s.offer_choices_timed(choices(), DUE).unwrap();
    s.expire(&db, &Echo, DialogueTick(100)).unwrap();
    s.offer_choices(choices()).unwrap();
    assert_eq!(s.deadline(), None);
    assert!(s.expire(&db, &Echo, DialogueTick(1000)).is_none());
}

#[test]
fn timed_offer_validates() {
    let db = db();
    let mut s = asked(&db);
    assert_eq!(s.offer_choices_timed(Vec::new(), DUE), Err(DialogueError::NoChoices));
    let bad = Deadline { at_tick: DialogueTick(100), default: 9 };
    assert_eq!(s.offer_choices_timed(choices(), bad), Err(DialogueError::InvalidChoice(9)));
    assert_eq!(*s.state(), SessionState::Talking, "a refused offer changes nothing");
    s.offer_choices_timed(choices(), DUE).unwrap();
    assert_eq!(s.offer_choices_timed(choices(), DUE), Err(DialogueError::ChoicePending));
}

#[test]
fn deadline_postcard_round_trip() {
    let db = db();
    let mut s = asked(&db);
    s.offer_choices_timed(choices(), DUE).unwrap();
    let bytes = postcard::to_allocvec(&s).unwrap();
    let back: DialogueSession = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(back, s);
}
