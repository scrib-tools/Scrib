//! Visitors at night over made-up records.

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::rest::{RestKind, RestPlan};
use crate::rules::{FactKey, FactValue, NoResolver};
use crate::visitors::{VisitorTables, register_kinds};

const FILE: &str = r#"[
  define(kind: "sf.rpg.visitor", id: "wolves", value: (who: Some("pack"), chance: 30.0, when: ["world.hour >= 20 or world.hour < 6"], away: (6.0, 12.0), hostile: true)),
]"#;
const PEDLAR: &str = r#"[
  define(kind: "sf.rpg.visitor", id: "pedlar", value: (chance: 100.0, awake: true, when: ["world.place is crossroads"], away: (3.0, 5.0))),
]"#;

fn load(files: &[&str]) -> (VisitorTables, Vec<String>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("camp", &[]);
    for text in files {
        let read = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
        assert!(read.errors.is_empty(), "{:?}", read.errors);
    }
    VisitorTables::build(&db, |id| id.as_str() == "pack", &NoResolver)
}

fn come(tables: &VisitorTables, plan: RestPlan, from: u32, place: &str, seed: u64, often: f32) -> Option<(String, u32)> {
    let mut facts = |key: FactKey, after: u32| match tables.facts().text(key) {
        "world.hour" => FactValue::Int(((from + after) % 24).into()),
        "world.place" => FactValue::Id(RecordId::new(place)),
        _ => FactValue::Missing,
    };
    tables.draw(&plan, often, seed, &mut facts).map(|v| (v.visitor.id.to_string(), v.after))
}

#[test]
fn a_visitor_comes_in_its_hours_to_a_sleeper_and_the_same_each_time() {
    let (tables, issues) = load(&[FILE]);
    assert!(issues.is_empty(), "{issues:?}");
    let sleep = RestPlan::new(8, RestKind::Sleep, 24);
    let night = |seed| come(&tables, sleep, 21, "wood", seed, 1.0);
    let nights = (0..200).filter(|s| night(*s).is_some()).count();
    // 1 - 0.7^8 = 94 of a hundred.
    assert!((170..200).contains(&nights), "{nights}");
    assert!((0..200).all(|s| night(s) == night(s) && night(s).is_none_or(|(_, after)| (1..=8).contains(&after))));
    // From eight in the morning the eight hours end before twenty.
    assert!((0..200).all(|s| come(&tables, sleep, 8, "wood", s, 1.0).is_none()), "by day nobody");
    let wait = RestPlan::new(8, RestKind::Wait, 24);
    assert!((0..200).all(|s| come(&tables, wait, 21, "wood", s, 1.0).is_none()), "who only waits sees them coming");
    assert!((0..200).all(|s| come(&tables, sleep, 21, "wood", s, 0.0).is_none()), "switched to never");
}

/// One more visitor is a file: it comes where it says, also to who is awake, and does not move when the others come.
#[test]
fn one_more_visitor_is_a_file_and_does_not_move_the_others() {
    let (one, _) = load(&[FILE]);
    let (two, issues) = load(&[FILE, PEDLAR]);
    assert!(issues.is_empty(), "{issues:?}");
    let sleep = RestPlan::new(8, RestKind::Sleep, 24);
    assert!((0..100).all(|s| come(&one, sleep, 21, "wood", s, 1.0) == come(&two, sleep, 21, "wood", s, 1.0)));
    let wait = RestPlan::new(2, RestKind::Wait, 24);
    assert_eq!(come(&two, wait, 12, "crossroads", 1, 1.0), Some(("pedlar".into(), 1)));
}

#[test]
fn what_is_wrong_is_left_out_and_told() {
    let wrong = r#"[
      define(kind: "sf.rpg.visitor", id: "a", value: (who: Some("nobody"), chance: 5.0, away: (6.0, 12.0))),
      define(kind: "sf.rpg.visitor", id: "b", value: (chance: 500.0, away: (6.0, 12.0))),
      define(kind: "sf.rpg.visitor", id: "c", value: (chance: 5.0, away: (12.0, 6.0))),
      define(kind: "sf.rpg.visitor", id: "d", value: (chance: 5.0, away: (6.0, 12.0), when: ["world.hour >="])),
    ]"#;
    let (tables, issues) = load(&[wrong]);
    assert_eq!(issues.len(), 4, "{issues:?}");
    let sleep = RestPlan::new(24, RestKind::Sleep, 24);
    assert!((0..100).all(|s| come(&tables, sleep, 0, "wood", s, 1.0).is_none()));
}
