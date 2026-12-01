//! DQ-50 exact tests (dialogue-recall.md "Tests"): each deed once over meetings, band variants,
//! quest and functional greetings before recall, one recall per meeting across bark and greeting,
//! no query without knowledge or with recall off, `max_candidates` and the bark budget bound the
//! queries, `validate`, `open_recall` text.

use std::collections::BTreeSet;

use crate::barks::{BarkBudget, BarkCue, BarkHost, BarkParams, BarkQueue, BarkUrgency};
use crate::ids::{ActorKey, PlayerId, PlayerKey};
use crate::recall::{
    FactRef, GREET_CONCEPT, Greeting, KnownView, RecallEnv, RecallIssue, RecallParams, RecallTry, RecallVoice, TALK_RECALL, greeting,
    knows_fact, pick, validate,
};
use crate::rules::{
    Concept, DialogueEffect, DialogueMemory, DialogueTick, FactKey, FactSpec, FactValue, Facts, MemScopeKind, MemoryParams, OncePer,
    PRIORITY_FALLBACK, Query, QueryCtx, RuleDb, RuleDef, Selection, sym,
};
use crate::tests_recall::{HZ, Source, WITNESS, build, ctx, def, kv, once_marks};
use crate::RecordId;

/// A town host: known facts, the player's band here (`player.rep.here`; `None` = Missing, before
/// AI44), the player's crime level, every quest at stage 20.
struct Town {
    source: Source,
    rep: Option<i64>,
    crime: i64,
}

impl Facts for Town {
    fn get(&self, _: &QueryCtx, _: FactKey, spec: &FactSpec) -> FactValue {
        match spec {
            FactSpec::Player(p) if p.head == sym::REP => self.rep.map_or(FactValue::Missing, FactValue::Int),
            FactSpec::Player(p) if p.head == sym::CRIME => FactValue::Int(self.crime),
            FactSpec::Quest(_) => FactValue::Int(20),
            _ => FactValue::Missing,
        }
    }
    fn knows(&self, ctx: &QueryCtx, key: &crate::recall::KnowsKey, fact: Option<FactRef>) -> FactValue {
        let Some(speaker) = ctx.speaker else { return FactValue::Missing };
        knows_fact(&self.source, speaker, PlayerKey(u128::from(ctx.player.index())), key, fact, &|_| None)
    }
}

fn town(facts: &[(ActorKey, Vec<KnownView>)], rep: Option<i64>) -> Town {
    let mut source = Source::default();
    for (who, known) in facts {
        source.0.insert(*who, known.clone());
    }
    Town { source, rep, crime: 0 }
}

fn greet_def(id: &str) -> RuleDef {
    let mut d = def(id, "unused");
    d.concept = Concept::Greeting;
    d.priority = PRIORITY_FALLBACK;
    d
}

fn recall_def(id: &str, criteria: &[&str], priority: i32) -> RuleDef {
    let mut d = def(id, "talk.recall.theft");
    d.criteria = criteria.iter().map(|c| (*c).to_owned()).collect();
    d.priority = priority;
    d.once = Some(MemScopeKind::Speaker);
    d.once_per = OncePer::Fact;
    d
}

/// Gap 10 s = 600 ticks.
fn params(on: bool, max_candidates: u32) -> RecallParams {
    RecallParams::new(on, 10.0, max_candidates, HZ)
}

/// One greeting as a host runs it: the winner, the plain-greeting rule, then recall. The shown
/// rule id and the recall queries run.
fn meet(db: &RuleDb, town: &Town, mem: &mut DialogueMemory, p: RecallParams, speaker: ActorKey, tick: u64) -> (Option<String>, u32) {
    let q = Query::new(Concept::Greeting, ctx(speaker), DialogueTick(tick));
    let winner = match db.select(&q, town, mem) {
        Selection::Picked(p) => p.into_iter().next(),
        Selection::None { .. } => None,
    };
    let yields = winner.as_ref().is_none_or(|w| db.yields_to_recall(w.rule));
    let env = RecallEnv { source: &town.source, params: p, db, facts: town };
    let mut queries = 0;
    let shown = greeting(winner, yields, || {
        let t: RecallTry = pick(TALK_RECALL, &ctx(speaker), DialogueTick(tick), &[], &env, mem, &mut || true);
        queries = t.queries;
        t
    });
    let id = shown.map(|g| match g {
        Greeting::Rule(p) => db.rule(p.rule).id.to_string(),
        Greeting::Recall(r) => db.rule(r.pick.rule).id.to_string(),
    });
    (id, queries)
}

fn thefts(n: u64) -> Vec<KnownView> {
    (1..=n).map(|f| kv(f, "theft", 0, 255)).collect()
}

#[test]
fn each_fact_once_over_five_meetings() {
    let town = town(&[(WITNESS, thefts(3))], None);
    let db = build(&[greet_def("hello"), recall_def("recall_theft", &[], 0)]);
    let mut mem = DialogueMemory::new(MemoryParams::defaults(HZ));
    let shown: Vec<String> =
        (0..5).map(|m| meet(&db, &town, &mut mem, params(true, 4), WITNESS, 1_000 * m).0.expect("a greeting")).collect();
    assert_eq!(shown, ["recall_theft", "recall_theft", "recall_theft", "hello", "hello"]);
    assert_eq!(once_marks(&mem), ["recall_theft@1", "recall_theft@2", "recall_theft@3"]);
}

#[test]
fn bands_pick_different_lines_for_the_same_fact() {
    let db = build(&[
        greet_def("hello"),
        recall_def("cold", &["player.rep.here <= -1"], 1),
        recall_def("warm", &["player.rep.here >= 1"], 1),
        recall_def("plain", &[], 0),
    ]);
    for (rep, want) in [(Some(-2), "cold"), (Some(2), "warm"), (None, "plain")] {
        let town = town(&[(WITNESS, thefts(1))], rep);
        let mut mem = DialogueMemory::new(MemoryParams::defaults(HZ));
        assert_eq!(meet(&db, &town, &mut mem, params(true, 4), WITNESS, 0).0.as_deref(), Some(want), "band {rep:?}");
    }
}

#[test]
fn quest_and_functional_greetings_beat_recall() {
    let mut quest = greet_def("quest_hello");
    quest.criteria = vec!["quest.q1.stage >= 10".into()];
    quest.priority = 10;
    let mut arrest = greet_def("arrest");
    arrest.criteria = vec!["player.crime >= 1000".into()];
    arrest.priority = 10;
    let mut toll = greet_def("toll");
    toll.effects = vec![DialogueEffect::Gold(-5)];
    toll.priority = 10;
    for (rule, crime) in [(quest, 0), (arrest, 5_000), (toll, 0)] {
        let want = rule.id.to_string();
        let db = build(&[greet_def("hello"), rule, recall_def("recall_theft", &[], 0)]);
        let mut t = town(&[(WITNESS, thefts(1))], None);
        t.crime = crime;
        let mut mem = DialogueMemory::new(MemoryParams::defaults(HZ));
        assert_eq!(meet(&db, &t, &mut mem, params(true, 4), WITNESS, 0), (Some(want), 0));
    }
}

#[test]
fn nothing_known_or_recall_off_runs_no_query() {
    let db = build(&[greet_def("hello"), recall_def("recall_theft", &[], 0)]);
    let mut mem = DialogueMemory::new(MemoryParams::defaults(HZ));
    let nobody = town(&[], None);
    assert_eq!(meet(&db, &nobody, &mut mem, params(true, 4), WITNESS, 0), (Some("hello".into()), 0));
    let knows = town(&[(WITNESS, thefts(3))], None);
    assert_eq!(meet(&db, &knows, &mut mem, params(false, 4), WITNESS, 0), (Some("hello".into()), 0));
}

#[test]
fn max_candidates_bounds_the_queries() {
    // A rule that never matches: every candidate costs one query.
    let db = build(&[greet_def("hello"), recall_def("never", &["player.rep.here >= 9"], 0)]);
    let town = town(&[(WITNESS, thefts(6))], None);
    for max in [1, 2, 4] {
        let mut mem = DialogueMemory::new(MemoryParams::defaults(HZ));
        assert_eq!(meet(&db, &town, &mut mem, params(true, max), WITNESS, 0), (Some("hello".into()), max));
    }
}

/// Bark host: every speaker is `npc`, 20 m apart on x, the host player 1 m away.
struct Street;

impl BarkHost for Street {
    fn speaker_base(&self, _: ActorKey) -> Option<RecordId> {
        Some(RecordId::new("npc"))
    }
    fn position(&self, speaker: ActorKey) -> Option<[f32; 3]> {
        Some([f32::from(u8::try_from(speaker.0 % 256).unwrap_or(0)) * 20.0, 0.0, 0.0])
    }
    fn nearest_player(&self, _: [f32; 3]) -> Option<(PlayerId, f32)> {
        Some((PlayerId::HOST, 1.0))
    }
}

fn bark_greet() -> RuleDef {
    let mut greet = def("bark_hello", GREET_CONCEPT);
    greet.voice = None;
    greet
}

#[test]
fn one_recall_per_meeting_across_bark_and_greeting() {
    let mut seen = def("bark_seen", "bark.recall.theft");
    seen.voice = Some(RecallVoice::Saw);
    let db = build(&[greet_def("hello"), bark_greet(), seen, recall_def("recall_theft", &[], 0)]);
    let town = town(&[(WITNESS, thefts(3))], None);
    let mut mem = DialogueMemory::new(MemoryParams::defaults(HZ));
    let mut queue = BarkQueue::new(BarkParams::defaults(HZ));
    let p = params(true, 4);
    queue.push(BarkCue::new(WITNESS, GREET_CONCEPT, BarkUrgency::Greet, DialogueTick(0)));
    let tick = queue.run_with_recall(DialogueTick(0), &Street, &town, &db, &mut mem, BarkBudget::queries(8), Some((&town.source, p)));
    let line = &tick.lines[0];
    assert_eq!((line.rule.as_str(), line.concept.as_str()), ("bark_seen", "bark.recall.theft"));
    assert_eq!(line.recall.as_ref().map(|k| k.fact), Some(FactRef(1)));
    // The greeting a moment later is the same meeting: generic, no recall query.
    assert_eq!(meet(&db, &town, &mut mem, p, WITNESS, 60), (Some("hello".into()), 0));
    // Past the gap (600 ticks) the next meeting recalls again.
    assert_eq!(meet(&db, &town, &mut mem, p, WITNESS, 700).0.as_deref(), Some("recall_theft"));
}

#[test]
fn a_first_sight_storm_stays_in_the_bark_budget() {
    // A recall rule that never matches: each cue spends 4 candidate queries, then its greet query.
    let mut never = def("bark_never", "bark.recall.theft");
    never.criteria = vec!["player.rep.here >= 9".into()];
    let db = build(&[bark_greet(), never]);
    let speakers: Vec<(ActorKey, Vec<KnownView>)> = (1..=20).map(|i| (ActorKey(i), thefts(4))).collect();
    let town = town(&speakers, None);
    let mut mem = DialogueMemory::new(MemoryParams::defaults(HZ));
    let mut bp = BarkParams::defaults(HZ);
    bp.max_concurrent = 0;
    let mut queue = BarkQueue::new(bp);
    for (who, _) in &speakers {
        queue.push(BarkCue::new(*who, GREET_CONCEPT, BarkUrgency::Greet, DialogueTick(0)));
    }
    let budget = BarkBudget::queries(8);
    let tick = queue.run_with_recall(DialogueTick(0), &Street, &town, &db, &mut mem, budget, Some((&town.source, params(true, 4))));
    assert_eq!(tick.queries, 8);
    assert_eq!(tick.lines.len(), 1, "one cue fits: 4 recall queries + its greet");
    assert_eq!(tick.carried, 19, "the rest waits a tick");
}

#[test]
fn validate_reports_unspoken_and_unknown_kinds() {
    let arson = def("arson_bark", "bark.recall.arson");
    let db = build(&[recall_def("recall_theft", &[], 0), arson]);
    let kinds = [(RecordId::new("theft"), true), (RecordId::new("assault"), true), (RecordId::new("murder"), false)];
    assert_eq!(
        validate(&kinds, &db, &BTreeSet::new()),
        [
            RecallIssue::UnknownKind { rule: RecordId::new("arson_bark"), kind: RecordId::new("arson") },
            RecallIssue::NoLines { kind: RecordId::new("assault") },
        ]
    );
    let silent: BTreeSet<RecordId> = [RecordId::new("assault")].into_iter().collect();
    assert_eq!(validate(&kinds, &db, &silent).len(), 1);
}
