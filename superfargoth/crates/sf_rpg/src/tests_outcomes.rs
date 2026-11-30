//! DQ-41c exact tests (dialogue-checks.md "Tests"): a failed check answers through
//! `check.x.fail` once with `event.margin` and exactly one effect; a pass through `.pass`; effects
//! follow the line in order; passive interjections fire only at the threshold, once (and a
//! `cooldown` one honours it), at most 2 per line, as an `Interjection` naming the skill.

use std::collections::HashMap;

use crate::checks::{self, CheckDb, CheckDef, CheckMode, D20Rules, Retry};
use crate::dialogue::{
    ConversationCtx, DialogueDb, DialogueError, DialogueOutput, DialogueRules, DialogueSession, TopicEntry, TopicKind,
};
use crate::ids::{ActorKey, PlayerId};
use crate::options::{self, OptionEnv, OptionState};
use crate::rules::{
    Concept, CooldownDef, DialogueEffect, DialogueMemory, DialogueTick, FactKey, FactSpec, FactValue, Facts, FollowUpDef,
    FollowWho, LineRef, Lock, MemScopeKind, MemoryParams, MemoryView, NoResolver, QueryCtx, RuleDb, RuleDbBuilder,
    RuleDef, RuleFired, RuleIdx,
};
use crate::RecordId;

const HZ: f32 = 10.0;
const NOW: DialogueTick = DialogueTick(100);
const STAT: &str = "player.stat.persuasion";
const INSIGHT: &str = "player.stat.insight";

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn def(rule: &str, concept: &str) -> RuleDef {
    RuleDef {
        id: id(rule),
        concept: Concept::Named(id(concept)),
        criteria: vec![],
        priority: 0,
        once: None,
        once_per: crate::rules::OncePer::Rule,
        voice: None,
        cooldown: None,
        slot: None,
        line: Some(LineRef { topic: id("opts"), response: id(rule) }),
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

fn world() -> (RuleDb, CheckDb) {
    let mut b = RuleDbBuilder::new();
    let mut checks = CheckDb::new();
    let x = CheckDef { id: id("x"), stat: STAT.to_owned(), dc: 40, mode: CheckMode::Score, retry: Retry::Always, critical: false };
    checks.insert_def(&x, b.table(), &NoResolver).expect("check");

    let mut attach = def("attach.talk", "options.topic.talk");
    attach.line = None;
    attach.options = Some(id("s"));
    let mut check = def("opt.check", "option.s");
    check.slot = Some(id("a"));
    check.priority = 10;
    check.check = Some(id("x"));
    let mut plain = def("opt.plain", "option.s");
    plain.slot = Some(id("b"));
    plain.priority = 5;
    plain.then = Some(FollowUpDef { concept: id("answer.plain"), delay_s: 2.0, who: FollowWho::Speaker });
    let mut fail = def("x.fail", "check.x.fail");
    fail.criteria = vec!["event.margin == -5".to_owned(), "event.choice == 1".to_owned()];
    fail.effects = vec![DialogueEffect::Fact { key: "world.var.x_refused".to_owned(), value: 1 }];
    let pass = def("x.pass", "check.x.pass");
    let mut answer = def("answer.plain", "answer.plain");
    answer.effects = vec![
        DialogueEffect::Disposition(5),
        DialogueEffect::Stat { stat: "speechcraft".to_owned(), delta: 1 },
        DialogueEffect::Gold(-10),
    ];

    let mut speech = def("passive.speech", "passive.topic.talk");
    speech.slot = Some(id("speechcraft"));
    speech.priority = 10;
    speech.criteria = vec![format!("{STAT} >= 60")];
    speech.once = Some(MemScopeKind::Player);
    let mut insight = def("passive.insight", "passive.topic.talk");
    insight.slot = Some(id("insight"));
    insight.priority = 5;
    insight.criteria = vec![format!("{INSIGHT} >= 1")];
    insight.cooldown = Some(CooldownDef { scope: MemScopeKind::Player, seconds: 10.0 });
    let mut third = def("passive.third", "passive.topic.talk");
    third.slot = Some(id("third"));
    third.priority = 1;

    for d in [attach, check, plain, fail, pass, answer, speech, insight, third] {
        b.insert_def(&d, &NoResolver, HZ).expect("rule");
    }
    (b.build(), checks)
}

#[derive(Default)]
struct Stats(HashMap<FactKey, FactValue>);

impl Stats {
    fn new(db: &RuleDb, persuasion: i64, insight: i64) -> Self {
        let key = |k: &str| db.table().key(k).expect("interned");
        Self(HashMap::from([(key(STAT), FactValue::Int(persuasion)), (key(INSIGHT), FactValue::Int(insight))]))
    }
}

impl Facts for Stats {
    fn get(&self, _: &QueryCtx, key: FactKey, _: &FactSpec) -> FactValue {
        self.0.get(&key).cloned().unwrap_or_default()
    }
}

fn ctx() -> ConversationCtx {
    ConversationCtx { player: PlayerId::HOST, speaker: ActorKey(7), speaker_base: id("trader"), choice: None }
}

fn dialogue_db() -> DialogueDb {
    let mut d = DialogueDb::new();
    let topic = |kind, name: &str, responses: &[&str]| TopicEntry {
        kind,
        name: name.to_owned(),
        responses: responses.iter().map(|r| id(r)).collect(),
    };
    d.insert_topic(id("greet"), topic(TopicKind::Greeting, "greet", &["greet.r1"]));
    d.insert_topic(id("talk"), topic(TopicKind::Conversation, "talk", &["talk.r1"]));
    d.insert_topic(id("opts"), topic(TopicKind::Service, "opts", &["x.fail", "x.pass", "answer.plain"]));
    d.set_greetings(vec![id("greet")]);
    d
}

/// Every response passes, renders as its id; the set comes from the attach query.
struct Adapter<'a> {
    db: &'a RuleDb,
    facts: &'a Stats,
    mem: &'a dyn MemoryView,
}

impl DialogueRules for Adapter<'_> {
    fn accepts(&self, _: &ConversationCtx, _: &RecordId, _: &RecordId) -> bool {
        true
    }
    fn render(&self, _: &ConversationCtx, _: &RecordId, response: &RecordId) -> String {
        response.as_str().to_owned()
    }
    fn option_set(&self, ctx: &ConversationCtx, topic: &RecordId, _: &RecordId) -> Option<RecordId> {
        options::line_set(self.db, None, &Concept::Topic(topic.clone()), QueryCtx::from(ctx), self.facts, self.mem, NOW)
    }
}

fn mem() -> DialogueMemory {
    DialogueMemory::new(MemoryParams::defaults(HZ))
}

/// Opens a session and asks `talk`, which carries set `s`.
fn talking(db: &RuleDb, facts: &Stats, mem: &DialogueMemory, dlg: &DialogueDb) -> DialogueSession {
    let talk = Adapter { db, facts, mem };
    let (mut s, _) = DialogueSession::open(dlg, &talk, ctx());
    s.ask(dlg, &talk, &id("talk")).expect("ask");
    s
}

fn lines(out: &[DialogueOutput]) -> Vec<&str> {
    out.iter()
        .filter_map(|o| match o {
            DialogueOutput::Line { response, .. } => Some(response.as_str()),
            _ => None,
        })
        .collect()
}

fn effects(out: &[DialogueOutput]) -> Vec<&DialogueEffect> {
    out.iter()
        .filter_map(|o| match o {
            DialogueOutput::Effect(e) => Some(e),
            _ => None,
        })
        .collect()
}

/// Picks the check option, tries it on the host, answers it.
fn try_check(persuasion: i64) -> (crate::OptionPicked, checks::CheckTry, Result<crate::OptionPicked, DialogueError>) {
    let (db, checks) = world();
    let facts = Stats::new(&db, persuasion, 0);
    let dlg = dialogue_db();
    let mut m = mem();
    let mut s = talking(&db, &facts, &m, &dlg);
    let picked = {
        let env = OptionEnv::new(&db, &facts, &m, NOW).with_checks(&checks);
        assert_eq!(s.options(&env).iter().map(|r| r.state.clone()).collect::<Vec<_>>(), [OptionState::Open, OptionState::Open]);
        s.pick_option(&dlg, &Adapter { db: &db, facts: &facts, mem: &m }, &env, 1).expect("open")
    };
    assert_eq!(picked.check, Some(id("x")));
    assert!(picked.out.is_empty() && picked.fired.is_empty(), "nothing is answered before the try");
    let tried = checks::resolve(checks.get(&id("x")).expect("x"), &D20Rules, &db, &facts, &mut m, &QueryCtx::from(&ctx()), NOW)
        .expect("try");
    let env = OptionEnv::new(&db, &facts, &m, NOW).with_checks(&checks);
    let talk = Adapter { db: &db, facts: &facts, mem: &m };
    let answered = s.answer_check(&dlg, &talk, &env, &tried).expect("pending");
    let again = s.answer_check(&dlg, &talk, &env, &tried);
    (answered, tried, again)
}

#[test]
fn a_fail_answers_through_check_fail_with_its_margin_and_one_effect() {
    let (answered, tried, again) = try_check(35);
    assert_eq!((tried.passed, tried.margin), (false, -5));
    assert_eq!(lines(&answered.out), ["x.fail"], "one query, one answer");
    assert_eq!(effects(&answered.out), [&DialogueEffect::Fact { key: "world.var.x_refused".to_owned(), value: 1 }]);
    assert_eq!(answered.answered, Some(Concept::Named(id("check.x.fail"))));
    assert_eq!(again, Err(DialogueError::NoCheckPending(id("x"))), "a try answers once");
}

#[test]
fn a_pass_answers_through_check_pass() {
    let (answered, tried, _) = try_check(45);
    assert_eq!((tried.passed, tried.margin), (true, 5));
    assert_eq!(lines(&answered.out), ["x.pass"]);
    assert!(effects(&answered.out).is_empty());
    assert_eq!(answered.answered, Some(Concept::Named(id("check.x.pass"))));
}

#[test]
fn effects_follow_the_line_in_order() {
    let (db, checks) = world();
    let facts = Stats::new(&db, 35, 0);
    let dlg = dialogue_db();
    let m = mem();
    let mut s = talking(&db, &facts, &m, &dlg);
    let env = OptionEnv::new(&db, &facts, &m, NOW).with_checks(&checks);
    let picked = s.pick_option(&dlg, &Adapter { db: &db, facts: &facts, mem: &m }, &env, 2).expect("open");
    assert_eq!(picked.check, None);
    let line = picked.out.iter().position(|o| matches!(o, DialogueOutput::Line { .. })).expect("line");
    let first = picked.out.iter().position(|o| matches!(o, DialogueOutput::Effect(_))).expect("effect");
    assert!(line < first);
    assert_eq!(
        effects(&picked.out),
        [
            &DialogueEffect::Disposition(5),
            &DialogueEffect::Stat { stat: "speechcraft".to_owned(), delta: 1 },
            &DialogueEffect::Gold(-10)
        ]
    );
    assert_eq!(picked.answered, Some(Concept::Named(id("answer.plain"))));
}

/// The interjections after a `talk` line at `tick`, reported to memory.
fn passives(db: &RuleDb, facts: &Stats, m: &mut DialogueMemory, tick: DialogueTick) -> Vec<(String, String)> {
    let env = OptionEnv::new(db, facts, &*m, tick);
    let got = options::passives(&env, &Adapter { db, facts, mem: &*m }, &ctx(), &Concept::Topic(id("talk")));
    let fired: Vec<RuleIdx> = got.fired.to_vec();
    for rule in fired {
        m.fire(db, &RuleFired { rule, ctx: QueryCtx::from(&ctx()), tick, fact: None });
    }
    got.out
        .into_iter()
        .map(|o| match o {
            DialogueOutput::Interjection { skill, response, text, .. } => {
                assert_eq!(response.as_str(), text, "rendered by the adapter");
                (skill.as_str().to_owned(), text)
            }
            other => panic!("not an interjection: {other:?}"),
        })
        .collect()
}

fn skills(v: &[(String, String)]) -> Vec<&str> {
    v.iter().map(|(s, _)| s.as_str()).collect()
}

#[test]
fn passives_fire_at_the_threshold_once_with_cooldown_at_most_two() {
    let (db, _) = world();
    let mut m = mem();
    assert_eq!(skills(&passives(&db, &Stats::new(&db, 59, 1), &mut m, NOW)), ["insight", "third"], "below 60: no speechcraft");
    let mut m = mem();
    let high = Stats::new(&db, 60, 1);
    let first = passives(&db, &high, &mut m, NOW);
    assert_eq!(skills(&first), ["speechcraft", "insight"], "at most 2, rank order");
    assert_eq!(first[0].1, "passive.speech");
    assert_eq!(skills(&passives(&db, &high, &mut m, NOW)), ["third"], "speechcraft spent, insight cooling");
    assert_eq!(skills(&passives(&db, &high, &mut m, DialogueTick(NOW.0 + 99))), ["third"], "still cooling");
    assert_eq!(skills(&passives(&db, &high, &mut m, DialogueTick(NOW.0 + 100))), ["insight", "third"], "cooled; speechcraft once");
}

#[test]
fn no_passives_at_zero() {
    let (db, _) = world();
    let m = mem();
    let facts = Stats::new(&db, 60, 1);
    let env = OptionEnv { passive_max: 0, ..OptionEnv::new(&db, &facts, &m, NOW) };
    let got = options::passives(&env, &Adapter { db: &db, facts: &facts, mem: &m }, &ctx(), &Concept::Topic(id("talk")));
    assert!(got.out.is_empty() && got.fired.is_empty());
}
