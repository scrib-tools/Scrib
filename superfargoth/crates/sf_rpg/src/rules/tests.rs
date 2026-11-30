//! DQ-23a exact tests (dialogue-rules.md "Tests"): rank order, specificity, `Missing`, soft near
//! miss, tie-break (least recent, then a fixed seed), once and cooldown per scope, `Exists`,
//! `Ranked` per slot, speaker sub-bucket = flat scan, write validation, text form, quest shim.
#![expect(clippy::many_single_char_names, reason = "short fixture names: b builder, f facts, r rule")]

use std::collections::{HashMap, HashSet};

use super::*;
use crate::ids::{ActorKey, PlayerId};
use crate::quest::{QuestLog, StageFlags};

/// Facts from a map, plus `speaker.id` from the query.
#[derive(Default)]
struct MapFacts(HashMap<FactKey, FactValue>);

impl Facts for MapFacts {
    fn get(&self, ctx: &QueryCtx, key: FactKey, spec: &FactSpec) -> FactValue {
        if let FactSpec::Speaker(p) = spec
            && p.head == sym::ID
            && p.arg.is_none()
        {
            return ctx.speaker_base.clone().map_or(FactValue::Missing, FactValue::Id);
        }
        self.0.get(&key).cloned().unwrap_or_default()
    }
}

#[derive(Default)]
struct TestMemory {
    once: HashSet<(RecordId, MemScope)>,
    cooling: HashSet<(RecordId, MemScope)>,
    last: HashMap<(RecordId, MemScope), DialogueTick>,
    facts: HashMap<(MemScope, String), FactValue>,
}

impl MemoryView for TestMemory {
    fn once_spent(&self, rule: &RecordId, scope: MemScope) -> bool {
        self.once.contains(&(rule.clone(), scope))
    }
    fn cooling(&self, rule: &RecordId, scope: MemScope, _ticks: u32, _now: DialogueTick) -> bool {
        self.cooling.contains(&(rule.clone(), scope))
    }
    fn fired_ago(&self, rule: &RecordId, scope: MemScope, now: DialogueTick) -> Option<u64> {
        self.last.get(&(rule.clone(), scope)).map(|t| now.0 - t.0)
    }
    fn fact(&self, scope: MemScope, name: &str, _now: DialogueTick) -> FactValue {
        self.facts.get(&(scope, name.to_owned())).cloned().unwrap_or_default()
    }
}

const SPEAKER: ActorKey = ActorKey(0x1234_5678_9abc_def0_0fed_cba9_8765_4321);

fn ctx() -> QueryCtx {
    QueryCtx { player: PlayerId::HOST, speaker: Some(SPEAKER), speaker_base: Some(RecordId::new("guard")), listener: None }
}

fn hello() -> Concept {
    Concept::Named(RecordId::new("bark.greet"))
}

fn query() -> Query {
    Query::new(hello(), ctx(), DialogueTick(100))
}

/// A rule from text criteria.
fn rule(b: &mut RuleDbBuilder, id: &str, priority: i32, criteria: &[&str]) -> Rule {
    let mut r = Rule::new(id, hello());
    r.priority = priority;
    for c in criteria {
        r.criteria.push(Criterion::parse(c, b.table(), &NoResolver).expect("criterion"));
    }
    r
}

fn add(b: &mut RuleDbBuilder, id: &str, priority: i32, criteria: &[&str]) {
    let r = rule(b, id, priority, criteria);
    b.insert(r).expect("insert");
}

fn picked(db: &RuleDb, s: &Selection) -> Vec<String> {
    match s {
        Selection::Picked(p) => p.iter().map(|p| db.rule(p.rule).id.to_string()).collect(),
        Selection::None { .. } => Vec::new(),
    }
}

fn set(db: &RuleDb, facts: &mut MapFacts, key: &str, v: FactValue) {
    facts.0.insert(db.table().key(key).expect("interned"), v);
}

#[test]
fn rank_is_priority_then_specificity_then_order() {
    let mut b = RuleDbBuilder::new();
    add(&mut b, "specific", 0, &["world.hour >= 0", "world.day >= 0", "player.level >= 0"]);
    add(&mut b, "first", 0, &["world.hour >= 0"]);
    add(&mut b, "second", 0, &["world.hour >= 0"]);
    add(&mut b, "override", PRIORITY_OVERRIDE, &[]);
    add(&mut b, "fallback", PRIORITY_FALLBACK, &[]);
    let db = b.build();
    let mut f = MapFacts::default();
    for k in ["world.hour", "world.day", "player.level"] {
        set(&db, &mut f, k, FactValue::Int(1));
    }
    let q = query().mode(Mode::Ranked { max: 5 });
    assert_eq!(picked(&db, &db.select(&q, &f, &NoMemory)), ["override", "specific", "first", "second", "fallback"]);
    assert_eq!(picked(&db, &db.select(&query(), &f, &NoMemory)), ["override"]);
}

#[test]
fn specificity_sums_weights() {
    let mut b = RuleDbBuilder::new();
    add(&mut b, "three", 0, &["world.hour >= 0", "world.day >= 0", "player.level >= 0"]);
    add(&mut b, "heavy", 0, &["world.hour >= 0 ^5"]);
    let db = b.build();
    assert_eq!(db.rule(RuleIdx(0)).specificity, 3);
    assert_eq!(db.rule(RuleIdx(1)).specificity, 5);
    let mut f = MapFacts::default();
    for k in ["world.hour", "world.day", "player.level"] {
        set(&db, &mut f, k, FactValue::Int(1));
    }
    assert_eq!(picked(&db, &db.select(&query(), &f, &NoMemory)), ["heavy"]);
}

#[test]
fn missing_follows_on_missing() {
    let mut b = RuleDbBuilder::new();
    add(&mut b, "fails", 10, &["world.var.x = 1"]);
    add(&mut b, "passes", 5, &["world.var.y = 1 ?pass"]);
    add(&mut b, "absent", 1, &["world.var.z absent"]);
    let db = b.build();
    let f = MapFacts::default();
    assert_eq!(picked(&db, &db.select(&query().mode(Mode::Ranked { max: 3 }), &f, &NoMemory)), ["passes", "absent"]);
}

#[test]
fn soft_failure_is_a_near_miss() {
    let mut b = RuleDbBuilder::new();
    let mut r = rule(&mut b, "refusable", 0, &["world.hour >= 0", "speaker.disposition >= 50"]);
    r.criteria[1].soft = true;
    b.insert(r).expect("insert");
    let db = b.build();
    let mut f = MapFacts::default();
    set(&db, &mut f, "world.hour", FactValue::Int(1));
    set(&db, &mut f, "speaker.disposition", FactValue::Int(30));
    assert_eq!(db.select(&query(), &f, &NoMemory), Selection::None { near_miss: true });
    set(&db, &mut f, "world.hour", FactValue::Int(-1));
    assert_eq!(db.select(&query(), &f, &NoMemory), Selection::None { near_miss: false });
    set(&db, &mut f, "world.hour", FactValue::Int(1));
    set(&db, &mut f, "speaker.disposition", FactValue::Int(60));
    assert_eq!(picked(&db, &db.select(&query(), &f, &NoMemory)), ["refusable"]);
}

fn tie_db() -> RuleDb {
    let mut b = RuleDbBuilder::new();
    add(&mut b, "a", 0, &["world.hour >= 0"]);
    add(&mut b, "b", 0, &["world.hour >= 0"]);
    add(&mut b, "c", 0, &["world.hour >= 0"]);
    b.build()
}

#[test]
fn tie_group_prefers_least_recent() {
    let db = tie_db();
    let mut f = MapFacts::default();
    set(&db, &mut f, "world.hour", FactValue::Int(1));
    let scope = MemScope::Speaker(SPEAKER);
    let mut mem = TestMemory::default();
    mem.last.insert((RecordId::new("a"), scope), DialogueTick(90));
    mem.last.insert((RecordId::new("b"), scope), DialogueTick(50));
    mem.last.insert((RecordId::new("c"), scope), DialogueTick(70));
    let s = db.select(&query(), &f, &mem);
    assert_eq!(picked(&db, &s), ["b"]);
    let Selection::Picked(p) = s else { unreachable!() };
    assert!(p[0].fire, "a tie-group win stamps recency");
    mem.last.remove(&(RecordId::new("c"), scope));
    assert_eq!(picked(&db, &db.select(&query(), &f, &mem)), ["c"], "never fired is oldest");
}

#[test]
fn tie_group_seeded_pick_is_fixed_and_varies_by_tick() {
    let db = tie_db();
    let mut f = MapFacts::default();
    set(&db, &mut f, "world.hour", FactValue::Int(1));
    // The seed is a pure function of tick, speaker and concept: a hasher change fails here.
    assert_eq!(query().seed(), SEED_AT_100);
    let expected = ["a", "b", "c"][usize::try_from(SEED_AT_100 % 3).expect("small")];
    assert_eq!(picked(&db, &db.select(&query(), &f, &NoMemory)), [expected]);
    assert_eq!(picked(&db, &db.select(&query(), &f, &NoMemory)), [expected], "same query, same pick");
    let mut seen = HashSet::new();
    for t in 0..64 {
        let q = Query::new(hello(), ctx(), DialogueTick(t));
        seen.extend(picked(&db, &db.select(&q, &f, &NoMemory)));
    }
    assert_eq!(seen.len(), 3, "other ticks pick the others");
}

const SEED_AT_100: u64 = 15_636_520_847_039_502_335;

#[test]
fn once_and_cooldown_per_scope() {
    let mut b = RuleDbBuilder::new();
    let mut w = Rule::new("world_once", hello());
    w.priority = 3;
    w.once = Some(MemScopeKind::World);
    let mut s = Rule::new("speaker_once", hello());
    s.priority = 2;
    s.once = Some(MemScopeKind::Speaker);
    let mut c = Rule::new("cooling", hello());
    c.priority = 1;
    c.cooldown = Some(Cooldown { scope: MemScopeKind::Player, ticks: 600 });
    for r in [w, s, c] {
        b.insert(r).expect("insert");
    }
    add(&mut b, "always", 0, &[]);
    let db = b.build();
    let f = MapFacts::default();
    let mut mem = TestMemory::default();
    assert_eq!(picked(&db, &db.select(&query(), &f, &mem)), ["world_once"]);
    assert!(matches!(db.select(&query(), &f, &mem), Selection::Picked(p) if p[0].fire));
    mem.once.insert((RecordId::new("world_once"), MemScope::World));
    assert_eq!(picked(&db, &db.select(&query(), &f, &mem)), ["speaker_once"]);
    mem.once.insert((RecordId::new("speaker_once"), MemScope::Speaker(SPEAKER)));
    assert_eq!(picked(&db, &db.select(&query(), &f, &mem)), ["cooling"]);
    let mut other = query();
    other.ctx.speaker = Some(ActorKey(7));
    assert_eq!(picked(&db, &db.select(&other, &f, &mem)), ["speaker_once"], "once per speaker");
    mem.cooling.insert((RecordId::new("cooling"), MemScope::Player(PlayerId::HOST)));
    assert_eq!(picked(&db, &db.select(&query(), &f, &mem)), ["always"]);
    let mut p2 = query();
    p2.ctx.player = PlayerId::new(1).expect("player 1");
    assert_eq!(picked(&db, &db.select(&p2, &f, &mem)), ["cooling"], "cooldown per player");
    assert!(matches!(db.select(&query(), &f, &mem), Selection::Picked(p) if !p[0].fire));
}

#[test]
fn exists_and_ranked_per_slot() {
    let mut b = RuleDbBuilder::new();
    for (id, prio, slot) in [("defuse_a", 5, "defuse"), ("defuse_b", 4, "defuse"), ("pay", 3, "pay"), ("retort", 2, "retort")] {
        let mut r = Rule::new(id, hello());
        r.priority = prio;
        r.slot = Some(RecordId::new(slot));
        b.insert(r).expect("insert");
    }
    add(&mut b, "ignore", 1, &[]);
    let db = b.build();
    let f = MapFacts::default();
    assert_eq!(picked(&db, &db.select(&query().mode(Mode::Exists), &f, &NoMemory)), ["defuse_a"]);
    assert_eq!(picked(&db, &db.select(&query().mode(Mode::Ranked { max: 3 }), &f, &NoMemory)), ["defuse_a", "pay", "retort"]);
    assert_eq!(
        picked(&db, &db.select(&query().mode(Mode::Ranked { max: 9 }), &f, &NoMemory)),
        ["defuse_a", "pay", "retort", "ignore"]
    );
    let none = Query::new(Concept::Greeting, ctx(), DialogueTick(0)).mode(Mode::Exists);
    assert_eq!(db.select(&none, &f, &NoMemory), Selection::None { near_miss: false });
}

#[test]
fn speaker_sub_bucket_equals_flat_scan() {
    let speakers = ["guard", "smith", "monk"];
    let mut b = RuleDbBuilder::new();
    let mut n = 0;
    for (i, s) in speakers.iter().cycle().take(30).enumerate() {
        let prio = i32::try_from((i * 7) % 11).expect("small");
        let mut crit = vec![format!("speaker.id is {s}")];
        if i % 3 == 0 {
            crit.push("world.hour >= 12".to_owned());
        }
        let c: Vec<&str> = crit.iter().map(String::as_str).collect();
        add(&mut b, &format!("r{i}"), prio, &c);
        n += 1;
        if i % 4 == 0 {
            add(&mut b, &format!("g{i}"), prio, &["world.hour < 12"]);
            n += 1;
        }
    }
    let db = b.build();
    assert_eq!(db.len(), n);
    for hour in [6, 18] {
        let mut f = MapFacts::default();
        set(&db, &mut f, "world.hour", FactValue::Int(hour));
        for s in speakers.iter().chain(&["nobody"]) {
            let mut q = query().mode(Mode::Ranked { max: 64 });
            q.ctx.speaker_base = Some(RecordId::new(s));
            let fast = picked(&db, &db.select(&q, &f, &NoMemory));
            // Flat reference: every rule of the concept, sorted by rank, each criterion read plainly.
            let mut all: Vec<RuleIdx> = (0..db.len()).map(|i| RuleIdx(u32::try_from(i).expect("small"))).collect();
            all.sort_by_key(|&i| {
                let r = db.rule(i);
                (std::cmp::Reverse(r.priority), std::cmp::Reverse(r.specificity), r.order)
            });
            let flat: Vec<String> = all
                .into_iter()
                .filter(|&i| {
                    db.rule(i).criteria.iter().all(|c| {
                        let spec = db.table().spec(c.key).expect("spec");
                        holds(c, &f.get(&q.ctx, c.key, spec), None)
                    })
                })
                .map(|i| db.rule(i).id.to_string())
                .collect();
            assert_eq!(fast, flat, "speaker {s}, hour {hour}");
        }
    }
}

#[test]
fn criteria_are_stored_speaker_id_event_rest_soft() {
    let mut b = RuleDbBuilder::new();
    let mut r = rule(&mut b, "r", 0, &["world.hour >= 0", "speaker.disposition >= 10", "event.roll < 50", "speaker.id is guard"]);
    r.criteria[1].soft = true;
    b.insert(r).expect("insert");
    let db = b.build();
    let order: Vec<&str> = db.rule(RuleIdx(0)).criteria.iter().map(|c| db.table().text(c.key)).collect();
    assert_eq!(order, ["speaker.id", "event.roll", "world.hour", "speaker.disposition"]);
}

#[test]
fn event_and_memory_facts_read_from_query_and_memory() {
    let mut b = RuleDbBuilder::new();
    add(&mut b, "rolled", 2, &["event.roll < 30", "memory.speaker.warned = 1"]);
    add(&mut b, "plain", 0, &[]);
    let db = b.build();
    let f = MapFacts::default();
    let mut mem = TestMemory::default();
    mem.facts.insert((MemScope::Speaker(SPEAKER), "warned".to_owned()), FactValue::Int(1));
    let q = query().with(event::ROLL, FactValue::Int(10));
    assert_eq!(picked(&db, &db.select(&q, &f, &mem)), ["rolled"]);
    let q = query().with(event::ROLL, FactValue::Int(40));
    assert_eq!(picked(&db, &db.select(&q, &f, &mem)), ["plain"]);
    let mut q = query().with(event::ROLL, FactValue::Int(10));
    q.ctx.speaker = None;
    assert_eq!(picked(&db, &db.select(&q, &f, &mem)), ["plain"], "memory.speaker without a speaker is Missing");
}

#[test]
fn writes_outside_memory_are_refused() {
    let mut b = RuleDbBuilder::new();
    let ok = RuleDef {
        id: RecordId::new("ok"),
        concept: hello(),
        criteria: vec![],
        priority: 0,
        once: None,
        once_per: OncePer::Rule,
        voice: None,
        cooldown: Some(CooldownDef { scope: MemScopeKind::Speaker, seconds: 2.5 }),
        slot: None,
        line: None,
        then: Some(FollowUpDef { concept: RecordId::new("bark.idle"), delay_s: 0.5, who: FollowWho::Listener }),
        replies: None,
        writes: vec![WriteDef { key: "memory.player.met".into(), op: WriteOp::Set(1), expires_s: Some(1.0) }],
        options: None,
        requires: vec![],
        lock: Lock::Show,
        check: None,
        effects: vec![],
    };
    b.insert_def(&ok, &NoResolver, 60.0).expect("memory write");
    let mut bad = ok.clone();
    bad.id = RecordId::new("bad");
    bad.writes[0].key = "quest.a1.stage".into();
    assert_eq!(
        b.insert_def(&bad, &NoResolver, 60.0),
        Err(RuleError::WriteOutsideMemory { rule: RecordId::new("bad"), key: "quest.a1.stage".into() })
    );
    let db = b.build();
    let r = db.rule(RuleIdx(0));
    assert_eq!(r.cooldown, Some(Cooldown { scope: MemScopeKind::Speaker, ticks: 150 }));
    assert_eq!(r.response.then.as_ref().map(|t| t.delay_ticks), Some(30));
    assert_eq!(r.writes[0].expires_ticks, Some(60));
}

#[test]
fn text_form_parses_and_refuses() {
    struct Mw;
    impl FactResolver for Mw {
        fn resolve(&self, text: &str) -> Option<u32> {
            (text == "mw.pc_clothing_modifier").then_some(9)
        }
    }
    let mut t = FactTable::new();
    let c = Criterion::parse("speaker.faction is not redoran ?pass ^2", &mut t, &Mw).expect("parse");
    assert_eq!((c.test, c.on_missing, c.weight), (Test::IsNot(RecordId::new("redoran")), MissingIs::Pass, 2));
    let c = Criterion::parse("player.item.gold_001 >= 100", &mut t, &Mw).expect("parse");
    assert_eq!(c.test, Test::Cmp(CmpOp::Ge, 100.0));
    let Some(FactSpec::Player(p)) = t.spec(c.key) else { panic!("player key") };
    assert_eq!((p.head, p.arg.clone(), p.tail), (sym::ITEM, Some(RecordId::new("gold_001")), None));
    let c = Criterion::parse("player.faction.redoran.rank >= 2", &mut t, &Mw).expect("parse");
    let Some(FactSpec::Player(p)) = t.spec(c.key) else { panic!("player key") };
    assert_eq!((p.head, p.arg.clone(), p.tail), (sym::FACTION, Some(RecordId::new("redoran")), Some(sym::RANK)));
    let c = Criterion::parse("mw.pc_clothing_modifier > 3", &mut t, &Mw).expect("adapter key");
    assert_eq!(t.spec(c.key), Some(&FactSpec::Ext(9)));
    assert!(matches!(Criterion::parse("foo.bar = 1", &mut t, &Mw), Err(RuleError::Key(KeyError::UnknownNamespace(_)))));
    assert!(matches!(Criterion::parse("world.hour ~ 1", &mut t, &Mw), Err(RuleError::BadCriterion(_))));
    assert!(matches!(Criterion::parse("world.hour >= x", &mut t, &Mw), Err(RuleError::BadCriterion(_))));
    assert_eq!(t.key("event.roll"), Some(event::ROLL));
    assert_eq!(t.sym_text(sym::NIGHT), "night");
}

#[test]
fn duplicate_id_replaces_in_place() {
    let mut b = RuleDbBuilder::new();
    add(&mut b, "x", 0, &["world.hour >= 100"]);
    add(&mut b, "y", 0, &[]);
    add(&mut b, "x", 0, &[]);
    assert_eq!(b.replaced(), [RecordId::new("x")]);
    let db = b.build();
    assert_eq!(db.len(), 2);
    let f = MapFacts::default();
    assert_eq!(picked(&db, &db.select(&query().mode(Mode::Ranked { max: 2 }), &f, &NoMemory)), ["x", "y"]);
}

#[test]
fn quest_shim_reads_stage_and_status() {
    let mut log = QuestLog::default();
    let mut t = FactTable::new();
    let spec = |t: &mut FactTable, s: &str| {
        let k = t.intern(s, &NoResolver).expect("key");
        match t.spec(k) {
            Some(FactSpec::Quest(q)) => q.clone(),
            other => panic!("{other:?}"),
        }
    };
    let stage = spec(&mut t, "quest.a1_1.stage");
    let status = spec(&mut t, "quest.a1_1.status");
    let objective = spec(&mut t, "quest.a1_1.objective.find_caius");
    assert_eq!(quest_fact(&log, &stage), FactValue::Int(0));
    assert_eq!(quest_fact(&log, &status), FactValue::Int(0));
    log.set_stage(RecordId::new("a1_1"), 10, StageFlags::default());
    assert_eq!(quest_fact(&log, &stage), FactValue::Int(10));
    assert_eq!(quest_fact(&log, &status), FactValue::Int(1));
    log.set_stage(RecordId::new("a1_1"), 100, StageFlags { finish: true, restart: false });
    assert_eq!(quest_fact(&log, &status), FactValue::Int(2));
    assert_eq!(quest_fact(&log, &objective), FactValue::Missing);
    assert_eq!(objective.field, QuestField::Other("objective.find_caius".into()));
}
