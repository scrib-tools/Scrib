//! DQ-41a exact tests (dialogue-checks.md "Tests"): `requires` -> `Locked` with have/need or
//! `Open`; `lock: Hide` -> `Hidden`; `CmpFact` against a memory fact; `Missing` per `on_missing`;
//! the `@` text form; `pick_option` refusals; script choices hide set options; asking a topic
//! drops them; the set from `response.options`, else the attach query; the cap in rank order with
//! a locked high-rank option keeping its slot; the answer through `then` with `event.choice`.

use std::collections::HashMap;

use crate::dialogue::{
    Choice, ConversationCtx, DialogueDb, DialogueError, DialogueOutput, DialogueRules, DialogueSession, TopicEntry,
    TopicKind,
};
use crate::ids::{ActorKey, PlayerId};
use crate::options::{self, OptionEnv, OptionRow, OptionState};
use crate::rules::{
    CmpOp, Concept, Criterion, DialogueTick, FactKey, FactSpec, FactTable, FactValue, Facts, FollowUpDef, FollowWho,
    LineRef, Lock, MemScope, MemScopeKind, MemoryView, NoResolver, QueryCtx, RuleDb, RuleDbBuilder, RuleDef, RuleError,
    RuleIdx, Test,
};
use crate::RecordId;

const HZ: f32 = 10.0;
const NOW: DialogueTick = DialogueTick(100);
const STAT: &str = "player.stat.persuasion";

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn def(rule: &str, concept: Concept) -> RuleDef {
    RuleDef {
        id: id(rule),
        concept,
        criteria: vec![],
        priority: 0,
        once: None,
        once_per: crate::rules::OncePer::Rule,
        voice: None,
        cooldown: None,
        slot: None,
        line: None,
        then: None,
        replies: None,
        writes: vec![],
        options: None,
        requires: vec![],
        lock: Lock::Show,
        check: None,
        effects: vec![],
    }
}

fn opt(set: &str, rule: &str, slot: &str, priority: i32, requires: &[&str]) -> RuleDef {
    let mut d = def(rule, Concept::Named(id(&format!("option.{set}"))));
    d.slot = Some(id(slot));
    d.priority = priority;
    d.line = Some(LineRef { topic: id("opts"), response: id(rule) });
    d.requires = requires.iter().map(|s| (*s).to_owned()).collect();
    d
}

fn answer(rule: &str, criteria: &[&str]) -> RuleDef {
    let mut d = def(rule, Concept::Named(id(rule)));
    d.line = Some(LineRef { topic: id("opts"), response: id(rule) });
    d.criteria = criteria.iter().map(|s| (*s).to_owned()).collect();
    d
}

fn then(d: &mut RuleDef, concept: &str) {
    d.then = Some(FollowUpDef { concept: id(concept), delay_s: 2.0, who: FollowWho::Speaker });
}

fn db() -> RuleDb {
    let mut attach = def("attach.prices", Concept::Named(id("options.topic.prices")));
    attach.options = Some(id("trade"));
    let mut haggle = def("haggle.r1", Concept::Topic(id("haggle")));
    haggle.options = Some(id("misc"));
    let mut persuade = opt("trade", "opt.persuade", "persuade", 10, &[&format!("{STAT} >= 40")]);
    then(&mut persuade, "answer.persuade");
    let mut secret = opt("trade", "opt.secret", "secret", 8, &[&format!("{STAT} >= 90")]);
    secret.lock = Lock::Hide;
    let retry = opt("trade", "opt.retry", "retry", 6, &[&format!("{STAT} > @memory.player.refused_at")]);
    let mut leave = opt("trade", "opt.leave", "leave", 4, &[]);
    leave.once = Some(MemScopeKind::Player);
    then(&mut leave, "answer.leave");
    let mut b = RuleDbBuilder::new();
    for d in [
        attach,
        haggle,
        persuade,
        opt("trade", "opt.persuade_alt", "persuade", 1, &[]),
        secret,
        retry,
        leave,
        opt("trade", "opt.extra", "extra", 2, &[]),
        opt("misc", "opt.missing_pass", "a", 2, &[&format!("{STAT} > @memory.player.never_set ?pass")]),
        opt("misc", "opt.missing_fail", "b", 1, &[&format!("{STAT} > @memory.player.never_set")]),
        answer("answer.persuade", &[]),
        answer("answer.leave", &["event.choice == 4"]),
    ] {
        b.insert_def(&d, &NoResolver, HZ).expect("rule");
    }
    b.build()
}

/// The player's facts by key.
#[derive(Default)]
struct Stats(HashMap<FactKey, FactValue>);

impl Stats {
    fn persuasion(db: &RuleDb, v: i64) -> Self {
        Self(HashMap::from([(db.table().key(STAT).expect("interned"), FactValue::Int(v))]))
    }
}

impl Facts for Stats {
    fn get(&self, _: &QueryCtx, key: FactKey, _: &FactSpec) -> FactValue {
        self.0.get(&key).cloned().unwrap_or_default()
    }
}

/// Memory with only `memory.player.*` facts.
#[derive(Default)]
struct Mem(HashMap<&'static str, i64>);

impl MemoryView for Mem {
    fn once_spent(&self, _: &RecordId, _: MemScope) -> bool {
        false
    }
    fn cooling(&self, _: &RecordId, _: MemScope, _: u32, _: DialogueTick) -> bool {
        false
    }
    fn fired_ago(&self, _: &RecordId, _: MemScope, _: DialogueTick) -> Option<u64> {
        None
    }
    fn fact(&self, scope: MemScope, name: &str, _: DialogueTick) -> FactValue {
        match scope {
            MemScope::Player(_) => self.0.get(name).map_or(FactValue::Missing, |v| FactValue::Int(*v)),
            _ => FactValue::Missing,
        }
    }
}

fn refused_at(v: i64) -> Mem {
    Mem(HashMap::from([("refused_at", v)]))
}

fn ctx() -> ConversationCtx {
    ConversationCtx { player: PlayerId::HOST, speaker: ActorKey(7), speaker_base: id("trader"), choice: None }
}

fn rows(db: &RuleDb, set: &str, stat: i64, mem: &Mem, max: u8) -> Vec<OptionRow> {
    let facts = Stats::persuasion(db, stat);
    let env = OptionEnv { max, ..OptionEnv::new(db, &facts, mem, NOW) };
    options::rows(&id(set), QueryCtx::from(&ctx()), &env)
}

fn summary(rows: &[OptionRow]) -> Vec<(i32, &str, &'static str)> {
    rows.iter()
        .map(|r| {
            let state = match r.state {
                OptionState::Open => "open",
                OptionState::Locked { .. } => "locked",
                OptionState::Hidden => "hidden",
            };
            (r.value, r.rule.as_str(), state)
        })
        .collect()
}

#[test]
fn requires_lock_and_open_with_have_and_need() {
    let db = db();
    let r = rows(&db, "trade", 35, &refused_at(35), 4);
    assert_eq!(
        summary(&r),
        [(1, "opt.persuade", "locked"), (2, "opt.secret", "hidden"), (3, "opt.retry", "locked"), (4, "opt.leave", "open")]
    );
    let OptionState::Locked { reqs, failed } = &r[0].state else { panic!("locked") };
    assert!(!failed);
    assert_eq!(reqs.len(), 1);
    assert_eq!(db.table().text(reqs[0].key), STAT);
    assert_eq!(reqs[0].test, Test::Cmp(CmpOp::Ge, 40.0));
    assert_eq!((reqs[0].need(), reqs[0].have()), (Some(40.0), Some(35.0)));
    assert_eq!(r[0].label, Some(LineRef { topic: id("opts"), response: id("opt.persuade") }));

    let r = rows(&db, "trade", 40, &refused_at(35), 4);
    assert_eq!(r[0].state, OptionState::Open);
    let r = rows(&db, "trade", 95, &refused_at(35), 4);
    assert_eq!(r[1].state, OptionState::Open, "a met hidden option is listed");
}

#[test]
fn cmp_fact_against_a_memory_fact() {
    let db = db();
    let r = rows(&db, "trade", 36, &refused_at(35), 4);
    assert_eq!(r[2].state, OptionState::Open);
    let r = rows(&db, "trade", 35, &refused_at(35), 4);
    let OptionState::Locked { reqs, .. } = &r[2].state else { panic!("locked") };
    assert_eq!((reqs[0].need(), reqs[0].have()), (Some(35.0), Some(35.0)));
    assert_eq!(reqs[0].other, Some(FactValue::Int(35)));
}

#[test]
fn missing_on_either_side_follows_on_missing() {
    let db = db();
    let r = rows(&db, "misc", 50, &Mem::default(), 4);
    assert_eq!(summary(&r), [(1, "opt.missing_pass", "open"), (2, "opt.missing_fail", "locked")]);
    // The stat itself missing: `?fail` by default, so the gate stays locked with no "have".
    let env_facts = Stats::default();
    let mem = refused_at(35);
    let env = OptionEnv::new(&db, &env_facts, &mem, NOW);
    let r = options::rows(&id("trade"), QueryCtx::from(&ctx()), &env);
    let OptionState::Locked { reqs, .. } = &r[0].state else { panic!("locked") };
    assert_eq!((reqs[0].need(), reqs[0].have()), (Some(40.0), None));
    let OptionState::Locked { reqs, .. } = &r[2].state else { panic!("locked") };
    assert_eq!(reqs[0].have, FactValue::Missing);
}

#[test]
fn cap_in_rank_order_and_a_locked_option_keeps_its_slot() {
    let db = db();
    let r = rows(&db, "trade", 35, &refused_at(35), 5);
    assert_eq!(r.len(), 5);
    assert_eq!(r[4].rule.as_str(), "opt.extra");
    assert!(r.iter().all(|row| row.rule.as_str() != "opt.persuade_alt"), "the locked persuade keeps the slot");
    assert_eq!(rows(&db, "trade", 35, &refused_at(35), 4).len(), 4);
    assert_eq!(options::max_options(options::MAX.default_value()), 4);
}

#[test]
fn text_form_at_parses_and_bad_keys_are_refused() {
    let mut t = FactTable::new();
    let c = Criterion::parse("player.stat.x >= @memory.player.y ?pass", &mut t, &NoResolver).expect("parse");
    let other = t.key("memory.player.y").expect("other interned");
    assert_eq!(c.test, Test::CmpFact(CmpOp::Ge, other));
    assert!(matches!(Criterion::parse("player.stat.x > @", &mut t, &NoResolver), Err(RuleError::Key(_))));
    assert!(matches!(Criterion::parse("player.stat.x > @nodot", &mut t, &NoResolver), Err(RuleError::Key(_))));
}

/// One greeting, topics `prices` (attach set), `haggle` (its rule names a set), `silent` (no
/// response) and the answers' topic.
fn dialogue_db() -> DialogueDb {
    let mut d = DialogueDb::new();
    let topic = |kind, name: &str, responses: &[&str]| TopicEntry {
        kind,
        name: name.to_owned(),
        responses: responses.iter().map(|r| id(r)).collect(),
    };
    d.insert_topic(id("greet"), topic(TopicKind::Greeting, "greet", &["greet.r1"]));
    d.insert_topic(id("prices"), topic(TopicKind::Conversation, "prices", &["prices.r1"]));
    d.insert_topic(id("haggle"), topic(TopicKind::Conversation, "haggle", &["haggle.r1"]));
    d.insert_topic(id("silent"), topic(TopicKind::Conversation, "silent", &[]));
    d.insert_topic(id("opts"), topic(TopicKind::Service, "opts", &["answer.persuade", "answer.leave"]));
    d.set_greetings(vec![id("greet")]);
    d
}

/// An adapter on the rule database: every response passes; the set via [`options::line_set`].
struct Adapter<'a> {
    db: &'a RuleDb,
    facts: &'a Stats,
    mem: &'a Mem,
}

impl DialogueRules for Adapter<'_> {
    fn accepts(&self, _: &ConversationCtx, _: &RecordId, _: &RecordId) -> bool {
        true
    }
    fn render(&self, _: &ConversationCtx, _: &RecordId, response: &RecordId) -> String {
        response.as_str().to_owned()
    }
    fn option_set(&self, ctx: &ConversationCtx, topic: &RecordId, response: &RecordId) -> Option<RecordId> {
        let picked = (0..self.db.len())
            .map(|i| RuleIdx(u32::try_from(i).expect("small")))
            .find(|&i| self.db.rule(i).id == *response);
        options::line_set(self.db, picked, &Concept::Topic(topic.clone()), QueryCtx::from(ctx), self.facts, self.mem, NOW)
    }
}

#[test]
fn session_offers_picks_and_refuses() {
    let db = db();
    let facts = Stats::persuasion(&db, 35);
    let mem = refused_at(35);
    let env = OptionEnv::new(&db, &facts, &mem, NOW);
    let talk = Adapter { db: &db, facts: &facts, mem: &mem };
    let dlg = dialogue_db();
    let (mut s, _) = DialogueSession::open(&dlg, &talk, ctx());
    assert!(s.options(&env).is_empty(), "the greeting carries no set");

    s.ask(&dlg, &talk, &id("prices")).expect("ask");
    assert_eq!(s.option_set(), Some(&id("trade")), "attach query");
    assert_eq!(s.options(&env).len(), 4);
    assert_eq!(s.pick_option(&dlg, &talk, &env, 1), Err(DialogueError::Locked(1)));
    assert_eq!(s.pick_option(&dlg, &talk, &env, 2), Err(DialogueError::Locked(2)), "hidden");
    assert_eq!(s.pick_option(&dlg, &talk, &env, 9), Err(DialogueError::InvalidChoice(9)));

    let picked = s.pick_option(&dlg, &talk, &env, 4).expect("open");
    assert_eq!(
        picked.out[0],
        DialogueOutput::Line { topic: id("opts"), response: id("answer.leave"), text: "answer.leave".to_owned() }
    );
    let leave = (0..db.len()).map(|i| RuleIdx(u32::try_from(i).expect("small"))).find(|&i| db.rule(i).id == id("opt.leave"));
    assert_eq!(picked.fired.as_slice(), [leave.expect("rule")], "the option's once is reported");
    assert!(s.options(&env).is_empty(), "the answer carries no set");

    s.ask(&dlg, &talk, &id("haggle")).expect("ask");
    assert_eq!(s.option_set(), Some(&id("misc")), "the picked rule's response.options");
    s.ask(&dlg, &talk, &id("silent")).expect("ask");
    assert_eq!(s.option_set(), None, "asking a topic drops the list");
}

#[test]
fn script_choices_win_over_set_options() {
    let db = db();
    let facts = Stats::persuasion(&db, 40);
    let mem = refused_at(35);
    let env = OptionEnv::new(&db, &facts, &mem, NOW);
    let talk = Adapter { db: &db, facts: &facts, mem: &mem };
    let dlg = dialogue_db();
    let (mut s, _) = DialogueSession::open(&dlg, &talk, ctx());
    s.ask(&dlg, &talk, &id("prices")).expect("ask");
    s.offer_choices(vec![Choice { label: "yes".into(), value: 1 }]).expect("offer");
    assert!(s.options(&env).is_empty());
    assert_eq!(s.pick_option(&dlg, &talk, &env, 1), Err(DialogueError::ChoicePending));
}

#[test]
fn an_answer_without_a_passing_rule_is_no_response() {
    let db = db();
    let facts = Stats::persuasion(&db, 40);
    let mem = refused_at(35);
    let env = OptionEnv::new(&db, &facts, &mem, NOW);
    let talk = Adapter { db: &db, facts: &facts, mem: &mem };
    let dlg = dialogue_db();
    let (mut s, _) = DialogueSession::open(&dlg, &talk, ctx());
    s.ask(&dlg, &talk, &id("prices")).expect("ask");
    // `opt.persuade` (value 1) is open at 40; its answer passes; `answer.leave` needs choice 4.
    let picked = s.pick_option(&dlg, &talk, &env, 1).expect("open");
    assert!(matches!(&picked.out[0], DialogueOutput::Line { response, .. } if response.as_str() == "answer.persuade"));
    assert!(picked.fired.is_empty());
    s.ask(&dlg, &talk, &id("prices")).expect("ask");
    let r = s.options(&env);
    assert_eq!(r[3].rule.as_str(), "opt.leave");
    // A rule `then` with no passing answer: `opt.extra` has none at all.
    let extra = rows(&db, "trade", 40, &mem, 5);
    assert_eq!(extra[4].rule.as_str(), "opt.extra");
    let env5 = OptionEnv { max: 5, ..OptionEnv::new(&db, &facts, &mem, NOW) };
    let picked = s.pick_option(&dlg, &talk, &env5, 5).expect("open");
    assert_eq!(picked.out, [DialogueOutput::NoResponse { topic: Some(id("prices")) }]);
}
