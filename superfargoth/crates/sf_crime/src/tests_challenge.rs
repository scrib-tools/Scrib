//! `LW11a`: challenge kinds as data (crime-locks.md "Tests", "Kinds as data") and the roll solver.
#![allow(clippy::float_cmp)] // exact values: resolved params and progress are set, not computed

use std::collections::BTreeMap;

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::challenge::{
    ChallengeCatalog, ChallengeEnd, ChallengeError, ChallengeEvent, ChallengeKindDef, ChallengeMode, ChallengeSlotDef,
    ChallengeSolver, ChallengeStart, ParamDef, ROLL, RollSolver, SLOT_PICK, register_kinds, resolve_params,
    rules_version, session_seed,
};

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn kind(solver: &str, view: Option<&str>, fallback: Option<&str>) -> ChallengeKindDef {
    ChallengeKindDef {
        solver: solver.into(),
        view: view.map(Into::into),
        fallback: fallback.map(Into::into),
        ..ChallengeKindDef::default()
    }
}

/// Made-up kinds and slots from a record file, as a mod would write them.
fn db(text: &str) -> RecordDb {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let outcome = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    db
}

const FILE: &str = r#"[
  define(kind: "sf.challenge.kind", id: "roll", value: (solver: "roll")),
  define(kind: "sf.challenge.kind", id: "dials", value: (solver: "dials", view: "dials", fallback: "roll", params: { "turns": 3 })),
  define(kind: "sf.challenge.kind", id: "chimes", value: (solver: "chimes", fallback: "dials")),
  define(kind: "sf.challenge.slot", id: "lock.pick", value: (default: "dials", auto: "roll")),
]"#;

#[test]
fn kinds_and_slots_resolve_from_a_record_file() {
    let c = ChallengeCatalog::from_records(&db(FILE)).unwrap();
    assert_eq!(c.kind(&id("dials")).unwrap().params.get("turns"), Some(&3.0));
    assert_eq!(c.slot(SLOT_PICK).unwrap().auto, "roll");
    // Every solver and view present: the slot's default runs.
    assert_eq!(c.resolve(&c.choose(SLOT_PICK, None, None), |_| true), id("dials"));
    // No `dials` view on this client: its fallback.
    assert_eq!(c.resolve(&id("dials"), |k| k.view.is_none()), id("roll"));
    // `chimes` unregistered -> `dials` -> registered.
    assert_eq!(c.resolve(&id("chimes"), |k| k.solver != "chimes"), id("dials"));
    // Nothing runnable, a missing kind, an unknown slot: the roll.
    assert_eq!(c.resolve(&id("chimes"), |_| false), id(ROLL));
    assert_eq!(c.resolve(&id("nowhere"), |_| true), id(ROLL));
    assert_eq!(c.choose("pickpocket", None, None), id(ROLL));
}

#[test]
fn patching_the_slot_changes_the_kind_run() {
    let mut db = db(FILE);
    let src = db.add_source("a mod", &[]);
    let patch = r#"[ define(kind: "sf.challenge.slot", id: "lock.pick", value: (default: "chimes", auto: "roll")) ]"#;
    assert!(apply_record_file(&mut db, src, patch, RecordFormat::Ron).unwrap().errors.is_empty());
    let c = ChallengeCatalog::from_records(&db).unwrap();
    assert_eq!(c.choose(SLOT_PICK, None, None), id("chimes"));
}

#[test]
fn lock_then_tool_then_slot() {
    let c = ChallengeCatalog::from_records(&db(FILE)).unwrap();
    let (lock, tool) = (id("chimes"), id("roll"));
    assert_eq!(c.choose(SLOT_PICK, Some(&lock), Some(&tool)), lock);
    assert_eq!(c.choose(SLOT_PICK, None, Some(&tool)), tool);
    assert_eq!(c.choose(SLOT_PICK, None, None), id("dials"));
}

#[test]
fn a_fallback_cycle_is_a_load_error() {
    let kinds = [(id("a"), kind("x", None, Some("b"))), (id("b"), kind("y", None, Some("a")))];
    assert!(matches!(ChallengeCatalog::new(kinds, []), Err(ChallengeError::FallbackCycle(_))));
    let fine = [(id("a"), kind("x", None, Some("roll"))), (id("roll"), kind("roll", None, None))];
    assert!(ChallengeCatalog::new(fine, Vec::<(RecordId, ChallengeSlotDef)>::new()).is_ok());
}

const DEFS: &[ParamDef] = &[ParamDef { name: "turns", unit: "notches", min: 1.0, max: 5.0, default: 2.0 }];

#[test]
fn out_of_range_or_unknown_params_warn_and_use_the_default() {
    let mut warnings = Vec::new();
    let given: BTreeMap<String, f32> = [("turns".to_owned(), 4.0)].into();
    assert_eq!(resolve_params(DEFS, &given, &mut warnings).get("turns"), 4.0);
    assert!(warnings.is_empty());
    let given: BTreeMap<String, f32> = [("turns".to_owned(), 9.0), ("speed".to_owned(), 1.0)].into();
    let p = resolve_params(DEFS, &given, &mut warnings);
    assert_eq!((p.get("turns"), p.0.contains_key("speed")), (2.0, false));
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert_eq!(resolve_params(DEFS, &BTreeMap::new(), &mut Vec::new()).get("turns"), 2.0, "missing: the default");
}

fn start(chance: f32, attempt: u32) -> ChallengeStart {
    ChallengeStart {
        kind: id(ROLL),
        rules_version: rules_version(&kind("roll", None, None), RollSolver.version()),
        seed: session_seed(0xfeed_u128 << 64 | 3, 40),
        attempt,
        rank: 2,
        term01: 0.5,
        chance,
        tools: 3,
        break_chance: 0.0,
        keep_on_break: 0.0,
        auto_steps: 0,
        mode: ChallengeMode::Normal,
    }
}

fn run(s: &ChallengeStart) -> (Vec<ChallengeEvent>, Option<ChallengeEnd>) {
    let p = resolve_params(RollSolver.params(), &BTreeMap::new(), &mut Vec::new());
    let mut st = RollSolver.start(s, &p);
    assert_eq!(RollSolver.progress(&st), 0.0);
    let mut events = Vec::new();
    let end = RollSolver.step(&mut st, s, &p, None, &mut events);
    assert_eq!(RollSolver.progress(&st), 1.0);
    (events, end)
}

#[test]
fn the_roll_is_one_use_and_replays_per_object_and_attempt() {
    assert_eq!(run(&start(100.0, 0)), (vec![ChallengeEvent::Wear], Some(ChallengeEnd::Success)));
    assert_eq!(run(&start(0.0, 0)), (vec![ChallengeEvent::Wear], Some(ChallengeEnd::Failed)));
    // The same object, level and attempt: the same roll (a reload replays the first roll).
    let first: Vec<_> = (0..40).map(|a| run(&start(50.0, a)).1).collect();
    assert_eq!(first, (0..40).map(|a| run(&start(50.0, a)).1).collect::<Vec<_>>());
    assert!(first.contains(&Some(ChallengeEnd::Success)) && first.contains(&Some(ChallengeEnd::Failed)));
    // The seed is per object and level only.
    assert_eq!(session_seed(7, 40), session_seed(7, 40));
    assert_ne!(session_seed(7, 40), session_seed(7, 41));
    assert_ne!(session_seed(7, 40), session_seed(8, 40));
}

#[test]
fn rules_version_follows_the_record_and_the_solver() {
    let a = kind("dials", Some("dials"), None);
    let mut b = a.clone();
    b.params.insert("turns".into(), 3.0);
    assert_eq!(rules_version(&a, 1), rules_version(&a.clone(), 1));
    assert_ne!(rules_version(&a, 1), rules_version(&b, 1));
    assert_ne!(rules_version(&a, 1), rules_version(&a, 2));
}
