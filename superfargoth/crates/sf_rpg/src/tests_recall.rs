//! DQ-49b exact tests (dialogue-recall.md "Tests"): per-fact once, `knows_fact` on a fake
//! `RecallSource`, the honest voice (saw vs heard), line arguments and their load check.

use std::collections::HashMap;

use smallvec::SmallVec;

use crate::ids::{ActorKey, PlayerId, PlayerKey};
use crate::recall::{
    FactRef, KnownView, MacroError, RecallNames, RecallSource, RecallVoice, check_text, event_fact, expand, knows_fact,
};
use crate::rules::{
    Concept, DialogueMemory, DialogueTick, FactKey, FactSpec, FactValue, Facts, LineRef, Lock, MemScopeKind, MemoryParams,
    NoResolver, OncePer, Query, QueryCtx, RuleDb, RuleDbBuilder, RuleDef, RuleError, RuleFired, Selection, event,
};
use crate::RecordId;

pub(crate) const WITNESS: ActorKey = ActorKey(0xaa);
const SHOPKEEP: ActorKey = ActorKey(0xbb);
const RAVIS: ActorKey = ActorKey(0xcc);
pub(crate) const HZ: f32 = 60.0;

pub(crate) fn kv(fact: u64, kind: &str, hops: u8, conf: u8) -> KnownView {
    KnownView { fact: FactRef(fact), kind: RecordId::new(kind), hops, conf, age_days: 0, value: 0, teller: None, place: None }
}

/// Per holder, facts in `known_about` order (best first).
#[derive(Default)]
pub(crate) struct Source(pub(crate) HashMap<ActorKey, Vec<KnownView>>);

impl RecallSource for Source {
    fn known_about(&self, holder: ActorKey, _: PlayerKey, out: &mut SmallVec<[KnownView; 8]>) {
        out.extend(self.0.get(&holder).into_iter().flatten().take(8).cloned());
    }
    fn deeds_of(&self, _: PlayerKey, _: &mut SmallVec<[KnownView; 8]>) {}
}

/// A host's `Facts`: nothing but `speaker.knows.*`, through `knows_fact`.
struct Host(Source);

impl Facts for Host {
    fn get(&self, _: &QueryCtx, _: FactKey, _: &FactSpec) -> FactValue {
        FactValue::Missing
    }
    fn knows(&self, ctx: &QueryCtx, key: &crate::recall::KnowsKey, fact: Option<FactRef>) -> FactValue {
        let Some(speaker) = ctx.speaker else { return FactValue::Missing };
        let base = |a: ActorKey| (a == RAVIS).then(|| RecordId::new("ravis"));
        knows_fact(&self.0, speaker, PlayerKey(u128::from(ctx.player.index())), key, fact, &base)
    }
}

pub(crate) fn ctx(speaker: ActorKey) -> QueryCtx {
    QueryCtx { player: PlayerId::new(0).expect("player"), speaker: Some(speaker), speaker_base: None, listener: None }
}

pub(crate) fn def(id: &str, concept: &str) -> RuleDef {
    RuleDef {
        id: RecordId::new(id),
        concept: Concept::Named(RecordId::new(concept)),
        criteria: vec![],
        priority: 0,
        once: None,
        once_per: OncePer::Rule,
        cooldown: None,
        slot: None,
        line: Some(LineRef { topic: RecordId::new("greeting"), response: RecordId::new(id) }),
        then: None,
        replies: None,
        writes: vec![],
        options: None,
        requires: vec![],
        lock: Lock::Show,
        check: None,
        effects: vec![],
        voice: Some(RecallVoice::Any),
    }
}

pub(crate) fn build(defs: &[RuleDef]) -> RuleDb {
    let mut b = RuleDbBuilder::new();
    for d in defs {
        b.insert_def(d, &NoResolver, HZ).expect("rule");
    }
    b.build()
}

fn recall_query(speaker: ActorKey, fact: Option<u64>, tick: u64) -> Query {
    let q = Query::new(Concept::Named(RecordId::new("talk.recall.theft")), ctx(speaker), DialogueTick(tick));
    match fact {
        Some(f) => q.with(event::FACT, FactRef(f).to_value()),
        None => q,
    }
}

fn winner(db: &RuleDb, host: &Host, mem: &DialogueMemory, q: &Query) -> Option<String> {
    match db.select(q, host, mem) {
        Selection::Picked(p) => Some(db.rule(p[0].rule).id.to_string()),
        Selection::None { .. } => None,
    }
}

/// Selects and fires (the host reports picks to memory).
fn say(db: &RuleDb, host: &Host, mem: &mut DialogueMemory, q: &Query) -> Option<String> {
    let Selection::Picked(p) = db.select(q, host, mem) else { return None };
    let pick = &p[0];
    assert_eq!(pick.fact, event_fact(q), "the pick carries the query's event.fact");
    mem.fire(db, &RuleFired { rule: pick.rule, ctx: q.ctx.clone(), tick: q.tick, fact: pick.fact });
    Some(db.rule(pick.rule).id.to_string())
}

pub(crate) fn once_marks(mem: &DialogueMemory) -> Vec<String> {
    let mut marks: Vec<String> = mem.to_save(DialogueTick(0)).once.iter().map(|(_, id)| id.to_string()).collect();
    marks.sort();
    marks
}

fn three_thefts() -> Host {
    let mut s = Source::default();
    s.0.insert(WITNESS, vec![kv(1, "theft", 0, 255), kv(2, "theft", 0, 255), kv(3, "theft", 1, 128)]);
    Host(s)
}

#[test]
fn per_fact_once_mentions_each_fact_once() {
    let host = three_thefts();
    let mut d = def("recall_theft", "talk.recall.theft");
    d.once = Some(MemScopeKind::Speaker);
    d.once_per = OncePer::Fact;
    let db = build(&[d]);
    let mut mem = DialogueMemory::new(MemoryParams::defaults(HZ));
    for f in 1..=3 {
        assert_eq!(say(&db, &host, &mut mem, &recall_query(WITNESS, Some(f), f)).as_deref(), Some("recall_theft"), "fact {f}");
        assert_eq!(say(&db, &host, &mut mem, &recall_query(WITNESS, Some(f), 10 + f)), None, "fact {f} again");
    }
    assert_eq!(once_marks(&mem), ["recall_theft@1", "recall_theft@2", "recall_theft@3"]);
    // Without `event.fact` a per-fact rule never matches.
    assert_eq!(winner(&db, &host, &mem, &recall_query(WITNESS, None, 20)), None);
    let fresh = DialogueMemory::new(MemoryParams::defaults(HZ));
    assert_eq!(winner(&db, &host, &fresh, &recall_query(WITNESS, None, 20)), None);
}

#[test]
fn per_rule_once_keeps_one_mark() {
    let host = three_thefts();
    let mut d = def("recall_theft", "talk.recall.theft");
    d.once = Some(MemScopeKind::Speaker);
    let db = build(&[d]);
    let mut mem = DialogueMemory::new(MemoryParams::defaults(HZ));
    assert_eq!(say(&db, &host, &mut mem, &recall_query(WITNESS, Some(1), 1)).as_deref(), Some("recall_theft"));
    assert_eq!(say(&db, &host, &mut mem, &recall_query(WITNESS, Some(2), 2)), None, "spent for every fact");
    assert_eq!(once_marks(&mem), ["recall_theft"]);
}

#[test]
fn per_fact_once_outside_recall_is_listed() {
    let mut b = RuleDbBuilder::new();
    let mut greet = def("greet_once", "bark.greet");
    greet.once = Some(MemScopeKind::Speaker);
    greet.once_per = OncePer::Fact;
    greet.voice = None;
    let mut gossip = def("gossip_once", "chat.gossip");
    gossip.once = Some(MemScopeKind::Speaker);
    gossip.once_per = OncePer::Fact;
    gossip.voice = None;
    b.insert_def(&greet, &NoResolver, HZ).expect("greet");
    b.insert_def(&gossip, &NoResolver, HZ).expect("gossip");
    assert_eq!(b.fact_once_elsewhere(), [RecordId::new("greet_once")]);
}

#[test]
fn recall_rule_without_voice_fails_the_load() {
    let mut d = def("recall_theft", "talk.recall.theft");
    d.voice = None;
    let err = RuleDbBuilder::new().insert_def(&d, &NoResolver, HZ).expect_err("no voice");
    assert_eq!(err, RuleError::RecallVoice { rule: RecordId::new("recall_theft") });
    let mut bark = def("bark_theft", "bark.recall.theft");
    bark.voice = None;
    assert!(RuleDbBuilder::new().insert_def(&bark, &NoResolver, HZ).is_err());
    // Not a recall concept: no voice needed.
    let mut greet = def("greet", "bark.greet");
    greet.voice = None;
    assert!(RuleDbBuilder::new().insert_def(&greet, &NoResolver, HZ).is_ok());
}

#[test]
fn saw_and_heard_lines_follow_hops() {
    let mut s = Source::default();
    s.0.insert(WITNESS, vec![kv(1, "theft", 0, 255)]);
    s.0.insert(SHOPKEEP, vec![kv(1, "theft", 2, 64)]);
    let host = Host(s);
    let mut saw = def("i_saw_you", "talk.recall.theft");
    saw.voice = Some(RecallVoice::Saw);
    let mut heard = def("they_say", "talk.recall.theft");
    heard.voice = Some(RecallVoice::Heard);
    let db = build(&[saw, heard]);
    let mem = DialogueMemory::new(MemoryParams::defaults(HZ));
    for tick in 0..8 {
        assert_eq!(winner(&db, &host, &mem, &recall_query(WITNESS, Some(1), tick)).as_deref(), Some("i_saw_you"));
        assert_eq!(winner(&db, &host, &mem, &recall_query(SHOPKEEP, Some(1), tick)).as_deref(), Some("they_say"));
    }
    // A speaker who knows nothing of the kind says neither.
    assert_eq!(winner(&db, &host, &mem, &recall_query(RAVIS, Some(1), 0)), None);
}

#[test]
fn knows_fact_reads_the_event_fact_else_the_best() {
    let mut s = Source::default();
    let mut f1 = kv(1, "theft", 0, 255);
    f1.age_days = 2;
    f1.value = 50;
    f1.place = Some(RecordId::new("seyda_neen"));
    let mut f2 = kv(2, "theft", 2, 100);
    f2.teller = Some(RAVIS);
    let mut f4 = kv(4, "theft", 1, 90);
    f4.teller = Some(ActorKey::player(PlayerKey(7)));
    s.0.insert(WITNESS, vec![f1, f2, kv(3, "assault", 0, 255), f4]);
    let host = Host(s);
    let mut b = RuleDbBuilder::new();
    let keys: Vec<FactKey> = [
        "speaker.knows.theft",
        "speaker.knows.theft.hops",
        "speaker.knows.theft.conf",
        "speaker.knows.theft.age_days",
        "speaker.knows.theft.value",
        "speaker.knows.theft.teller",
        "speaker.knows.theft.place",
        "speaker.knows.burglary",
    ]
    .iter()
    .map(|k| b.table().intern(k, &NoResolver).expect("key"))
    .collect();
    let db = b.build();
    let mem = DialogueMemory::new(MemoryParams::defaults(HZ));
    let read = |fact: Option<u64>| -> Vec<FactValue> {
        let q = recall_query(WITNESS, fact, 0);
        keys.iter().map(|&k| db.read_fact(k, &q, &host, &mem)).collect()
    };
    let int = FactValue::Int;
    let id = |s: &str| FactValue::Id(RecordId::new(s));
    // No event.fact: the best theft (first in order).
    assert_eq!(read(None), [int(255), int(0), int(255), int(2), int(50), FactValue::Missing, id("seyda_neen"), FactValue::Missing]);
    // event.fact names the second-hand theft: its details, the teller's base record.
    assert_eq!(read(Some(2)), [int(100), int(2), int(100), int(0), int(0), id("ravis"), FactValue::Missing, FactValue::Missing]);
    // event.fact of another kind: the best theft.
    assert_eq!(read(Some(3))[1], int(0));
    // A player teller has no base record.
    assert_eq!(read(Some(4))[5], FactValue::Missing);
}

#[test]
fn knows_key_keeps_dotted_kinds() {
    let mut b = RuleDbBuilder::new();
    let k = b.table().intern("speaker.knows.my.theft", &NoResolver).expect("key");
    let FactSpec::Speaker(p) = b.table().spec(k).expect("spec").clone() else { panic!("speaker key") };
    let key = crate::recall::KnowsKey::parse(&p, b.table()).expect("knows");
    assert_eq!(key.kind, RecordId::new("my.theft"));
    assert_eq!(key.detail, crate::recall::KnowsDetail::Conf);
}

#[test]
fn fact_ref_round_trips_through_event_fact() {
    for f in [0, 7, u64::MAX] {
        assert_eq!(FactRef::from_value(&FactRef(f).to_value()), Some(FactRef(f)));
    }
    assert_eq!(FactRef::from_value(&FactValue::Float(1.0)), None);
}

struct Names;

impl RecallNames for Names {
    fn place(&self, place: &RecordId) -> String {
        format!("<{place}>")
    }
    fn actor(&self, actor: ActorKey) -> String {
        if actor == RAVIS { "Old Ravis".into() } else { "you".into() }
    }
    fn when(&self, age_days: u32) -> String {
        if age_days == 0 { "today".into() } else { format!("{age_days} days ago") }
    }
    fn someone(&self) -> String {
        "someone".into()
    }
}

#[test]
fn expand_fills_arguments() {
    let mut k = kv(2, "theft", 2, 100);
    k.age_days = 3;
    k.value = 40;
    k.teller = Some(RAVIS);
    k.place = Some(RecordId::new("balmora"));
    let text = "They say you robbed {place} {when}, {value} drakes' worth. {teller} told me.";
    assert_eq!(expand(text, &k, &Names), "They say you robbed <balmora> 3 days ago, 40 drakes' worth. Old Ravis told me.");
    k.teller = None;
    k.place = None;
    assert_eq!(expand("{teller} saw it in {place}", &k, &Names), "someone saw it in someone");
    assert_eq!(expand("no arguments", &k, &Names), "no arguments");
}

#[test]
fn check_text_refuses_bad_arguments() {
    assert_eq!(check_text("I saw you in {place} {when}.", RecallVoice::Saw), Ok(()));
    assert_eq!(check_text("{teller} told me.", RecallVoice::Heard), Ok(()));
    assert_eq!(check_text("Hello {bogus}", RecallVoice::Any), Err(MacroError::Unknown("bogus".into())));
    assert_eq!(check_text("Hello {place", RecallVoice::Any), Err(MacroError::Unclosed));
    assert_eq!(check_text("{teller} told me.", RecallVoice::Saw), Err(MacroError::TellerInSaw));
}
