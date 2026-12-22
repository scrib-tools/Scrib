//! DQ-23b exact tests (dialogue-rules.md "Tests"): once per scope, cooldown expiry, recency window
//! and rotation, writes (set, add, clear, expiry, lazy drop), caps and eviction, the save as ages
//! with a rebase on load, players keyed by their persistent key.

use super::*;
use crate::ids::{ActorKey, PlayerId, PlayerKey};

const GUARD: ActorKey = ActorKey(0xaa);
const SMITH: ActorKey = ActorKey(0xbb);
const HZ: f32 = 60.0;

fn params() -> MemoryParams {
    MemoryParams { recency_window_ticks: 1_000, max_entries: 64, per_speaker: 16 }
}

fn ctx(speaker: Option<ActorKey>, player: PlayerId) -> QueryCtx {
    QueryCtx { player, speaker, speaker_base: Some(RecordId::new("guard")), listener: None }
}

fn greet() -> Concept {
    Concept::Named(RecordId::new("bark.greet"))
}

fn def(id: &str) -> RuleDef {
    RuleDef {
        id: RecordId::new(id),
        concept: greet(),
        criteria: vec![],
        priority: 0,
        once: None,
        once_per: OncePer::Rule,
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

fn build(defs: &[RuleDef]) -> RuleDb {
    let mut b = RuleDbBuilder::new();
    for d in defs {
        b.insert_def(d, &NoResolver, HZ).expect("rule");
    }
    b.build()
}

fn idx(db: &RuleDb, id: &str) -> RuleIdx {
    (0..db.len())
        .map(|i| RuleIdx(u32::try_from(i).expect("small")))
        .find(|&i| db.rule(i).id.as_str() == id)
        .expect("rule id")
}

fn fire(mem: &mut DialogueMemory, db: &RuleDb, id: &str, c: &QueryCtx, tick: u64) -> MemoryChanged {
    mem.fire(db, &RuleFired { rule: idx(db, id), ctx: c.clone(), tick: DialogueTick(tick), fact: None })
}

fn pick(db: &RuleDb, mem: &DialogueMemory, c: &QueryCtx, tick: u64) -> Option<String> {
    let q = Query::new(greet(), c.clone(), DialogueTick(tick));
    db.select(&q, &NoFacts, mem).first().map(|i| db.rule(i).id.to_string())
}

struct NoFacts;

impl Facts for NoFacts {
    fn get(&self, _: &QueryCtx, _: FactKey, _: &FactSpec) -> FactValue {
        FactValue::Missing
    }
}

#[test]
fn once_is_spent_per_scope() {
    let mut world = def("world");
    world.priority = 3;
    world.once = Some(MemScopeKind::World);
    let mut speaker = def("speaker");
    speaker.priority = 2;
    speaker.once = Some(MemScopeKind::Speaker);
    let mut player = def("player");
    player.priority = 1;
    player.once = Some(MemScopeKind::Player);
    let db = build(&[world, speaker, player, def("rest")]);
    let mut mem = DialogueMemory::new(params());
    let p1 = PlayerId::new(1).expect("p1");
    let guard = ctx(Some(GUARD), PlayerId::HOST);
    for (expect, then_fire) in [("world", true), ("speaker", true), ("player", true), ("rest", false)] {
        assert_eq!(pick(&db, &mem, &guard, 10).as_deref(), Some(expect));
        if then_fire {
            fire(&mut mem, &db, expect, &guard, 10);
        }
    }
    assert_eq!(pick(&db, &mem, &ctx(Some(SMITH), PlayerId::HOST), 10).as_deref(), Some("speaker"), "another speaker");
    assert_eq!(pick(&db, &mem, &ctx(Some(GUARD), p1), 10).as_deref(), Some("player"), "another player");
}

#[test]
fn cooldown_runs_its_ticks_then_expires() {
    let mut d = def("halt");
    d.priority = 1;
    d.cooldown = Some(CooldownDef { scope: MemScopeKind::Speaker, seconds: 1.0 });
    let db = build(&[d, def("rest")]);
    let mut mem = DialogueMemory::new(params());
    let guard = ctx(Some(GUARD), PlayerId::HOST);
    fire(&mut mem, &db, "halt", &guard, 100);
    assert_eq!(pick(&db, &mem, &guard, 159).as_deref(), Some("rest"));
    assert_eq!(pick(&db, &mem, &guard, 160).as_deref(), Some("halt"));
    assert_eq!(pick(&db, &mem, &ctx(Some(SMITH), PlayerId::HOST), 101).as_deref(), Some("halt"), "per speaker");
}

#[test]
fn recency_rotates_a_tie_group_inside_the_window() {
    let db = build(&[def("a"), def("b"), def("c")]);
    let mut mem = DialogueMemory::new(params());
    let guard = ctx(Some(GUARD), PlayerId::HOST);
    let mut heard = Vec::new();
    for t in [10, 20, 30] {
        let q = Query::new(greet(), guard.clone(), DialogueTick(t));
        let Selection::Picked(p) = db.select(&q, &NoFacts, &mem) else { panic!("pick") };
        assert!(p[0].fire, "tie wins are reported");
        heard.push(db.rule(p[0].rule).id.to_string());
        mem.fire(&db, &RuleFired { rule: p[0].rule, ctx: guard.clone(), tick: DialogueTick(t), fact: p[0].fact });
    }
    heard.sort();
    assert_eq!(heard, ["a", "b", "c"], "three greetings, three different lines");
    let a = RecordId::new("a");
    let scope = MemScope::Speaker(GUARD);
    assert!(mem.fired_ago(&a, scope, DialogueTick(1_000)).is_some());
    let last_a = mem.fired_ago(&a, scope, DialogueTick(30)).expect("fired");
    assert_eq!(mem.fired_ago(&a, scope, DialogueTick(30 - last_a + 1_001)), None, "past the window: forgotten");
}

#[test]
fn writes_set_add_clear_and_expire() {
    let mut d = def("w");
    d.writes = vec![
        WriteDef { key: "memory.speaker.warned".into(), op: WriteOp::Add(1), expires_s: None },
        WriteDef { key: "memory.player.met".into(), op: WriteOp::Set(7), expires_s: Some(0.5) },
        WriteDef { key: "memory.world.alarm".into(), op: WriteOp::Set(1), expires_s: None },
    ];
    let mut clear = def("clear");
    clear.writes = vec![WriteDef { key: "memory.world.alarm".into(), op: WriteOp::Clear, expires_s: None }];
    let db = build(&[d, clear]);
    let mut mem = DialogueMemory::new(params());
    let guard = ctx(Some(GUARD), PlayerId::HOST);
    let changed = fire(&mut mem, &db, "w", &guard, 100);
    assert_eq!(changed.keys, ["memory.speaker.warned", "memory.player.met", "memory.world.alarm"]);
    fire(&mut mem, &db, "w", &guard, 101);
    let sp = MemScope::Speaker(GUARD);
    let pl = MemScope::Player(PlayerId::HOST);
    assert_eq!(mem.fact(sp, "warned", DialogueTick(101)), FactValue::Int(2));
    assert_eq!(mem.fact(pl, "met", DialogueTick(130)), FactValue::Int(7));
    assert_eq!(mem.fact(pl, "met", DialogueTick(131)), FactValue::Missing, "expires 30 ticks after the second write");
    assert_eq!(mem.fact(MemScope::World, "alarm", DialogueTick(131)), FactValue::Int(1));
    fire(&mut mem, &db, "clear", &guard, 140);
    assert_eq!(mem.fact(MemScope::World, "alarm", DialogueTick(140)), FactValue::Missing);
    // A speakerless fire skips the speaker write; the expired `met` is dropped by this write.
    let before = mem.len();
    fire(&mut mem, &db, "w", &ctx(None, PlayerId::HOST), 200);
    assert_eq!(mem.fact(sp, "warned", DialogueTick(200)), FactValue::Int(2));
    assert_eq!(mem.fact(pl, "met", DialogueTick(200)), FactValue::Int(7));
    // + world stamp of `w` (no speaker) + alarm again; `met` replaced in place.
    assert_eq!(mem.len(), before + 2);
}

#[test]
fn caps_evict_oldest_stamps_never_once_marks() {
    let defs: Vec<RuleDef> = (0..6).map(|i| def(&format!("r{i}"))).collect();
    let db = build(&defs);
    let mut mem = DialogueMemory::new(MemoryParams { recency_window_ticks: 1_000, max_entries: 64, per_speaker: 3 });
    let guard = ctx(Some(GUARD), PlayerId::HOST);
    for i in 0..5u64 {
        fire(&mut mem, &db, &format!("r{i}"), &guard, 10 + i);
    }
    assert_eq!(mem.len(), 3, "per speaker cap");
    let scope = MemScope::Speaker(GUARD);
    assert_eq!(mem.fired_ago(&RecordId::new("r1"), scope, DialogueTick(20)), None, "oldest evicted");
    assert!(mem.fired_ago(&RecordId::new("r4"), scope, DialogueTick(20)).is_some());

    let mut once: Vec<RuleDef> = (0..4).map(|i| def(&format!("o{i}"))).collect();
    for d in &mut once {
        d.once = Some(MemScopeKind::World);
    }
    let db = build(&once);
    let mut mem = DialogueMemory::new(MemoryParams { recency_window_ticks: 1_000, max_entries: 3, per_speaker: 16 });
    let mut capped = false;
    for i in 0..4u64 {
        capped |= fire(&mut mem, &db, &format!("o{i}"), &ctx(None, PlayerId::HOST), i).capped;
    }
    // 4 once marks stay over a cap of 3: stamps went first, the overflow is reported.
    assert!(capped);
    assert_eq!(mem.len(), 4);
    assert!((0..4).all(|i| mem.once_spent(&RecordId::new(&format!("o{i}")), MemScope::World)));
}

#[test]
fn save_is_ages_and_rebases_on_load() {
    let mut d = def("halt");
    d.once = Some(MemScopeKind::Player);
    d.cooldown = Some(CooldownDef { scope: MemScopeKind::Speaker, seconds: 10.0 });
    d.writes = vec![
        WriteDef { key: "memory.speaker.warned".into(), op: WriteOp::Set(1), expires_s: Some(20.0) },
        WriteDef { key: "memory.world.gone".into(), op: WriteOp::Set(1), expires_s: Some(1.0) },
    ];
    let db = build(&[d]);
    let key = PlayerKey(0xfeed);
    let mut mem = DialogueMemory::new(params());
    mem.bind_player(PlayerId::HOST, key);
    let guard = ctx(Some(GUARD), PlayerId::HOST);
    fire(&mut mem, &db, "halt", &guard, 1_000);
    let save = mem.to_save(DialogueTick(1_300));
    assert_eq!(save.once, [(MemScopeKey::Player(key), RecordId::new("halt"))]);
    assert_eq!(save.last, [(MemScopeKey::Speaker(GUARD), RecordId::new("halt"), 300)]);
    assert_eq!(save.facts, [(MemScopeKey::Speaker(GUARD), "warned".to_owned(), 1, Some(900))], "expired facts left out");
    let bytes = postcard::to_allocvec(&save).expect("encode");
    let back: DialogueMemorySave = postcard::from_bytes(&bytes).expect("decode");
    assert_eq!(back, save);

    // A new session starts its tick at 5; the player rejoins in slot 1.
    let mut loaded = DialogueMemory::restore(&back, DialogueTick(5), params());
    let p1 = PlayerId::new(1).expect("p1");
    loaded.bind_player(p1, key);
    let scope = MemScope::Speaker(GUARD);
    let halt = RecordId::new("halt");
    assert_eq!(loaded.fired_ago(&halt, scope, DialogueTick(5)), Some(300));
    assert!(loaded.cooling(&halt, scope, 600, DialogueTick(304)), "cooldown left: 299 ticks");
    assert!(!loaded.cooling(&halt, scope, 600, DialogueTick(305)));
    assert_eq!(loaded.fact(scope, "warned", DialogueTick(904)), FactValue::Int(1));
    assert_eq!(loaded.fact(scope, "warned", DialogueTick(905)), FactValue::Missing);
    assert!(loaded.once_spent(&halt, MemScope::Player(p1)), "player scope follows the persistent key");
    assert!(!loaded.once_spent(&halt, MemScope::Player(PlayerId::HOST)));
    let resaved = postcard::to_allocvec(&loaded.to_save(DialogueTick(5))).expect("encode");
    assert_eq!(resaved, bytes, "same ages, same bytes");
    assert!(DialogueMemorySave::default().is_empty());
}

#[test]
fn params_from_tunables() {
    let p = MemoryParams::defaults(60.0);
    assert_eq!(p, MemoryParams { recency_window_ticks: 54_000, max_entries: 8_192, per_speaker: 16 });
    assert_eq!(MemoryParams::new(0.0, 256, 1, 60.0).recency_window_ticks, 0);
}

#[test]
fn a_rule_without_an_id_is_refused() {
    assert!(matches!(def("").compile(&mut FactTable::new(), &NoResolver, 60.0), Err(RuleError::NoId { .. })));
}
