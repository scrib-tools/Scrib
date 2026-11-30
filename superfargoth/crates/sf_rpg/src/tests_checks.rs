//! DQ-41b exact tests (dialogue-checks.md "Tests"): the seeded roll, save/restore of a try, the
//! retry lock (`OnChange` on the stat in fixed point, an item count, an id; `Never`, `critical`,
//! `Always`), `D20Rules` and `Score` odds, per-speaker results, and the lock in option rows.

use std::collections::HashMap;

use smallvec::smallvec;

use crate::checks::{
    self, CheckDb, CheckDef, CheckError, CheckLock, CheckMode, CheckRules, CheckSpec, D20Rules, Retry, RetryRule,
};
use crate::ids::{ActorKey, PlayerId, PlayerKey};
use crate::options::{self, OptionEnv, OptionState};
use crate::rules::{
    Concept, DialogueMemory, DialogueTick, FactKey, FactSpec, FactValue, Facts, LineRef, Lock, MemoryParams,
    NoResolver, QueryCtx, RuleDb, RuleDbBuilder, RuleDef,
};
use crate::RecordId;

const HZ: f32 = 10.0;
const NOW: DialogueTick = DialogueTick(100);
const STAT: &str = "player.stat.persuasion";
const KEYS: &str = "player.item.gold_key";
const FACTION: &str = "player.faction";

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn check(name: &str, mode: CheckMode, dc: i32, retry: Retry, critical: bool) -> CheckDef {
    CheckDef { id: id(name), stat: STAT.to_owned(), dc, mode, retry, critical }
}

fn opt(rule: &str, slot: &str, priority: i32, check: Option<&str>) -> RuleDef {
    RuleDef {
        id: id(rule),
        concept: Concept::Named(id("option.s")),
        criteria: vec![],
        priority,
        once: None,
        once_per: crate::rules::OncePer::Rule,
        voice: None,
        cooldown: None,
        slot: Some(id(slot)),
        line: Some(LineRef { topic: id("opts"), response: id(rule) }),
        then: None,
        replies: None,
        writes: vec![],
        options: None,
        requires: vec![],
        lock: Lock::Show,
        check: check.map(id),
        effects: vec![],
    }
}

/// The checks every test uses, and option set `s`: `opt.check` (slot a, check `score`) over
/// `opt.other` (slot b).
fn world() -> (RuleDb, CheckDb) {
    let mut b = RuleDbBuilder::new();
    let mut db = CheckDb::new();
    for d in [
        check("roll", CheckMode::Roll, 15, Retry::default(), false),
        check("score", CheckMode::Score, 40, Retry::default(), false),
        check("score.keys", CheckMode::Score, 40, Retry::OnChange { facts: vec![KEYS.to_owned()] }, false),
        check("score.faction", CheckMode::Score, 40, Retry::OnChange { facts: vec![FACTION.to_owned()] }, false),
        check("score.never", CheckMode::Score, 40, Retry::Never, false),
        check("score.critical", CheckMode::Score, 40, Retry::default(), true),
        check("score.always", CheckMode::Score, 40, Retry::Always, false),
    ] {
        assert!(!db.insert_def(&d, b.table(), &NoResolver).expect("check"));
    }
    for d in [opt("opt.check", "a", 10, Some("score")), opt("opt.other", "b", 5, None)] {
        b.insert_def(&d, &NoResolver, HZ).expect("rule");
    }
    (b.build(), db)
}

#[derive(Default, Clone)]
struct Stats(HashMap<FactKey, FactValue>);

impl Stats {
    fn of(db: &RuleDb, pairs: &[(&str, FactValue)]) -> Self {
        Self(pairs.iter().map(|(k, v)| (db.table().key(k).expect("interned"), v.clone())).collect())
    }
    fn stat(db: &RuleDb, v: i64) -> Self {
        Self::of(db, &[(STAT, FactValue::Int(v))])
    }
}

impl Facts for Stats {
    fn get(&self, _: &QueryCtx, key: FactKey, _: &FactSpec) -> FactValue {
        self.0.get(&key).cloned().unwrap_or_default()
    }
}

fn ctx(speaker: u128) -> QueryCtx {
    QueryCtx { player: PlayerId::HOST, speaker: Some(ActorKey(speaker)), speaker_base: Some(id("npc")), listener: None }
}

fn mem() -> DialogueMemory {
    DialogueMemory::new(MemoryParams::defaults(HZ))
}

fn lock(db: &RuleDb, checks: &CheckDb, name: &str, facts: &Stats, mem: &DialogueMemory, speaker: u128) -> CheckLock {
    checks::lock(checks.get(&id(name)).expect("check"), db, facts, mem, &ctx(speaker), NOW)
}

fn attempt(
    db: &RuleDb,
    checks: &CheckDb,
    name: &str,
    facts: &Stats,
    mem: &mut DialogueMemory,
    speaker: u128,
) -> Result<checks::CheckTry, CheckError> {
    checks::resolve(checks.get(&id(name)).expect("check"), &D20Rules, db, facts, mem, &ctx(speaker), NOW)
}

const ROLL: CheckSpec = CheckSpec { dc: 15, mode: CheckMode::Roll };

/// A speaker whose first `roll` try at stat 10 (pass on 15-20) passes, or fails.
fn speaker_where(passes: bool) -> u128 {
    (1..500u128)
        .find(|s| {
            let r = checks::roll(&D20Rules, ROLL, PlayerKey(0), ActorKey(*s), &id("roll"), 0);
            D20Rules.pass(ROLL, 10.0, r).0 == passes
        })
        .expect("a speaker in 500 rolls each way")
}

/// `D20Rules` with a per-game salt.
struct Salted;

impl CheckRules for Salted {
    fn faces(&self, s: CheckSpec) -> u32 {
        D20Rules.faces(s)
    }
    fn pass(&self, s: CheckSpec, stat: f64, roll: u32) -> (bool, i32) {
        D20Rules.pass(s, stat, roll)
    }
    fn salt(&self) -> u64 {
        1
    }
}

#[test]
fn same_inputs_roll_the_same_and_use_no_other_state() {
    let a = checks::roll(&D20Rules, ROLL, PlayerKey(3), ActorKey(9), &id("roll"), 0);
    for _ in 0..4 {
        assert_eq!(checks::roll(&D20Rules, ROLL, PlayerKey(3), ActorKey(9), &id("roll"), 0), a);
    }
    let by_attempt: Vec<u32> = (0..40).map(|n| checks::roll(&D20Rules, ROLL, PlayerKey(3), ActorKey(9), &id("roll"), n)).collect();
    assert!(by_attempt.iter().all(|r| *r < 20));
    assert!(by_attempt.iter().any(|r| *r != by_attempt[0]), "attempts roll anew");
    let salted: Vec<u32> = (0..40).map(|n| checks::roll(&Salted, ROLL, PlayerKey(3), ActorKey(9), &id("roll"), n)).collect();
    assert_ne!(salted, by_attempt, "the adapter's salt is part of the seed");
}

#[test]
fn save_restore_keeps_the_result_and_a_save_before_the_try_rolls_the_same() {
    let (db, checks) = world();
    let facts = Stats::stat(&db, 10);
    let speaker = speaker_where(false);
    let mut live = mem();
    let before = live.to_save(NOW);
    let first = attempt(&db, &checks, "roll", &facts, &mut live, speaker).expect("try");
    assert!(!first.passed);
    assert_eq!(first.attempt, 0);
    assert_eq!(first.odds, 300);

    let mut restored = DialogueMemory::restore(&live.to_save(NOW), NOW, MemoryParams::defaults(HZ));
    assert_eq!(lock(&db, &checks, "roll", &facts, &restored, speaker), CheckLock::Failed);
    assert_eq!(
        attempt(&db, &checks, "roll", &facts, &mut restored, speaker),
        Err(CheckError::Locked(id("roll"), CheckLock::Failed))
    );

    let mut reloaded = DialogueMemory::restore(&before, NOW, MemoryParams::defaults(HZ));
    let again = attempt(&db, &checks, "roll", &facts, &mut reloaded, speaker).expect("try");
    assert_eq!((again.passed, again.roll, again.margin, again.attempt), (first.passed, first.roll, first.margin, 0));

    let raised = Stats::stat(&db, 11);
    let second = attempt(&db, &checks, "roll", &raised, &mut restored, speaker).expect("reopened");
    assert_eq!(second.attempt, 1);
    assert_eq!(second.roll, checks::roll(&D20Rules, ROLL, PlayerKey(0), ActorKey(speaker), &id("roll"), 1));
}

#[test]
fn a_pass_is_spent() {
    let (db, checks) = world();
    let facts = Stats::stat(&db, 10);
    let speaker = speaker_where(true);
    let mut m = mem();
    assert!(attempt(&db, &checks, "roll", &facts, &mut m, speaker).expect("try").passed);
    assert_eq!(lock(&db, &checks, "roll", &Stats::stat(&db, 30), &m, speaker), CheckLock::Spent);
}

#[test]
fn on_change_reopens_on_a_stat_gain_or_a_listed_fact() {
    let (db, checks) = world();
    let mut m = mem();
    let try_at = |facts: &Stats, m: &mut DialogueMemory, name: &str| {
        assert!(!attempt(&db, &checks, name, facts, m, 7).expect("try").passed);
    };
    try_at(&Stats::stat(&db, 35), &mut m, "score");
    assert_eq!(lock(&db, &checks, "score", &Stats::stat(&db, 35), &m, 7), CheckLock::Failed);
    assert_eq!(lock(&db, &checks, "score", &Stats::stat(&db, 36), &m, 7), CheckLock::Ready);

    let keys = |n: i64| Stats::of(&db, &[(STAT, FactValue::Int(35)), (KEYS, FactValue::Int(n))]);
    try_at(&keys(0), &mut m, "score.keys");
    assert_eq!(lock(&db, &checks, "score.keys", &keys(0), &m, 7), CheckLock::Failed);
    assert_eq!(lock(&db, &checks, "score.keys", &keys(1), &m, 7), CheckLock::Ready);

    let faction = |f: &str| Stats::of(&db, &[(STAT, FactValue::Int(35)), (FACTION, FactValue::Id(id(f)))]);
    try_at(&faction("hlaalu"), &mut m, "score.faction");
    assert_eq!(lock(&db, &checks, "score.faction", &faction("hlaalu"), &m, 7), CheckLock::Failed);
    assert_eq!(lock(&db, &checks, "score.faction", &faction("redoran"), &m, 7), CheckLock::Ready);
}

#[test]
fn a_fractional_stat_compares_in_fixed_point() {
    let (db, checks) = world();
    let at = |v: f32| Stats::of(&db, &[(STAT, FactValue::Float(v))]);
    let mut m = mem();
    assert!(!attempt(&db, &checks, "score", &at(35.4), &mut m, 7).expect("try").passed);
    let mut m = DialogueMemory::restore(&m.to_save(NOW), NOW, MemoryParams::defaults(HZ));
    assert_eq!(lock(&db, &checks, "score", &at(35.4), &m, 7), CheckLock::Failed);
    assert_eq!(lock(&db, &checks, "score", &at(35.5), &m, 7), CheckLock::Ready);
    assert!(attempt(&db, &checks, "score", &at(40.0), &mut m, 7).expect("try").passed);
}

#[test]
fn never_and_critical_never_reopen_always_reopens_at_once() {
    let (db, checks) = world();
    assert_eq!(checks.get(&id("score.critical")).expect("check").retry, RetryRule::Never);
    let mut m = mem();
    for name in ["score.never", "score.critical", "score.always"] {
        assert!(!attempt(&db, &checks, name, &Stats::stat(&db, 35), &mut m, 7).expect("try").passed);
    }
    for name in ["score.never", "score.critical"] {
        assert_eq!(lock(&db, &checks, name, &Stats::stat(&db, 39), &m, 7), CheckLock::Failed, "{name}");
    }
    assert_eq!(lock(&db, &checks, "score.always", &Stats::stat(&db, 35), &m, 7), CheckLock::Ready);
    let second = attempt(&db, &checks, "score.always", &Stats::stat(&db, 35), &mut m, 7).expect("try");
    assert_eq!(second.attempt, 1);
}

#[test]
fn d20_odds_are_exact() {
    // dc 15: modifier m passes on d20 >= 15 - m, a natural 1 fails, a natural 20 passes.
    for (stat, modifier, permille) in [(6.0, -2, 200), (10.0, 0, 300), (16.0, 3, 450), (20.0, 5, 550), (28.0, 9, 750), (-10.0, -10, 50), (38.0, 14, 950)] {
        assert_eq!(checks::odds(&D20Rules, ROLL, stat), permille, "modifier {modifier}");
    }
    assert_eq!(D20Rules.pass(ROLL, 16.0, 11), (true, 0), "12 + 3 = dc");
    assert_eq!(D20Rules.pass(ROLL, 38.0, 0), (false, 0), "a natural 1 fails at 1 + 14 = dc");
    assert_eq!(D20Rules.pass(ROLL, -10.0, 19), (true, -5), "a natural 20 passes at 20 - 10");
}

#[test]
fn score_odds_are_all_or_nothing() {
    let spec = CheckSpec { dc: 40, mode: CheckMode::Score };
    assert_eq!(D20Rules.faces(spec), 1);
    assert_eq!(checks::odds(&D20Rules, spec, 39.9), 0);
    assert_eq!(checks::odds(&D20Rules, spec, 40.0), 1000);
    assert_eq!(D20Rules.pass(spec, 43.5, 0), (true, 3));
}

#[test]
fn two_speakers_keep_separate_results() {
    let (db, checks) = world();
    let facts = Stats::stat(&db, 35);
    let mut m = mem();
    assert!(!attempt(&db, &checks, "score", &facts, &mut m, 7).expect("try").passed);
    assert_eq!(lock(&db, &checks, "score", &facts, &m, 7), CheckLock::Failed);
    assert_eq!(lock(&db, &checks, "score", &facts, &m, 8), CheckLock::Ready);
    let changed = attempt(&db, &checks, "score", &facts, &mut m, 8).expect("try").changed;
    assert_eq!(changed.keys[0], format!("check.score.{:032x}.result", 8u128));
}

#[test]
fn option_rows_follow_the_retry_lock() {
    let (db, checks) = world();
    let mut m = mem();
    let qctx = ctx(7);
    let rows = |facts: &Stats, m: &DialogueMemory, max: u8| {
        let env = OptionEnv { max, ..OptionEnv::new(&db, facts, m, NOW).with_checks(&checks) };
        options::rows(&id("s"), qctx.clone(), &env)
    };
    let low = Stats::stat(&db, 35);
    assert_eq!(rows(&low, &m, 4).iter().map(|r| &r.state).collect::<Vec<_>>(), [&OptionState::Open, &OptionState::Open]);

    assert!(!attempt(&db, &checks, "score", &low, &mut m, 7).expect("try").passed);
    let failed = rows(&low, &m, 4);
    assert_eq!(failed[0].rule, id("opt.check"));
    assert_eq!(failed[0].state, OptionState::Locked { reqs: smallvec![], failed: true });
    let no_lock = options::rows(&id("s"), qctx.clone(), &OptionEnv::new(&db, &low, &m, NOW));
    assert_eq!(no_lock[0].state, OptionState::Open, "a host without checks reads no retry lock");

    let high = Stats::stat(&db, 45);
    assert_eq!(rows(&high, &m, 4)[0].state, OptionState::Open, "the stat rose");
    assert!(attempt(&db, &checks, "score", &high, &mut m, 7).expect("try").passed);
    let spent = rows(&high, &m, 1);
    assert_eq!(spent.len(), 1);
    assert_eq!((spent[0].value, &spent[0].rule), (1, &id("opt.other")), "a spent check leaves; its place is not counted");
}
