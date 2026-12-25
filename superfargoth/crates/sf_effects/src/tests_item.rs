//! What made-up items do by themselves.

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_rpg::{Attrs, Loadout, StackId};

use crate::item::{ItemTables, register_kinds};
use crate::{MagicIssue, When};

const DT: f32 = 1.0 / 60.0;

const ITEMS: &str = r#"[
  define(kind: "sf.effects.item", id: "lantern", value: (
    meters: { "fuel": (title: "Fuel", max: 3.0, at_zero: UseUp, gives: { "light": (0.0, 1.0) }) },
    changes: { "burns": (on: Every(1.0), meter: "fuel", by: -1.0) },
  )),
  define(kind: "sf.effects.item", id: "blade", value: (
    meters: { "edge": (title: "Edge", max: 10.0, gives: { "damage": (1.0, 1.5) }) },
    changes: { "dulls": (on: Strikes, meter: "edge", by: -1.0) },
  )),
]"#;

fn load(files: &[&str]) -> (ItemTables, Vec<MagicIssue>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("a new kind");
    for (n, text) in files.iter().enumerate() {
        let source = db.add_source(format!("file {n}"), &[]);
        let read = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("the records parse");
        assert!(read.errors.is_empty(), "{:?}", read.errors);
    }
    let known = |id: &RecordId| ["lantern", "blade"].contains(&id.as_str());
    ItemTables::build(&db, known, |when| matches!(when, When::Strikes | When::Struck | When::Every(_)))
}

fn one(item: &str) -> (Loadout, StackId) {
    let mut has = Loadout::new();
    let stack = has.add(RecordId::new(item), 1, Attrs::new()).expect("room");
    (has, stack)
}

fn number(tables: &ItemTables, has: &Loadout, stack: StackId, name: &str) -> f32 {
    let s = has.inventory().get(stack).expect("it is there");
    tables.number(&s.item, &s.attrs, name).expect("a meter gives it")
}

#[test]
fn a_lantern_burns_by_the_tick_s_number_until_it_is_gone() {
    let (tables, issues) = load(&[ITEMS]);
    assert_eq!(issues, []);
    let (mut has, stack) = one("lantern");
    let mut when = Vec::new();
    for tick in 1..=180 {
        let moved = tables.ticked(&mut has, stack, tick, DT).expect("it burns");
        when.extend(moved.iter().map(|m| (tick, m.change.after.to_bits(), m.change.emptied)));
        if tick == 90 {
            assert!((number(&tables, &has, stack, "light") - 2.0 / 3.0).abs() < 1e-5);
        }
    }
    let at = |v: f32| v.to_bits();
    assert_eq!(when, [(60, at(2.0), false), (120, at(1.0), false), (180, at(0.0), true)]);
    assert!(has.inventory().is_empty(), "used up");
}

#[test]
fn a_blade_dulls_with_its_blows_alone() {
    let (tables, _) = load(&[ITEMS]);
    let (mut has, stack) = one("blade");
    assert_eq!(tables.happened(&mut has, stack, When::Struck), Ok(vec![]));
    assert_eq!(tables.ticked(&mut has, stack, 60, DT), Ok(vec![]));
    assert!((number(&tables, &has, stack, "damage") - 1.5).abs() < 1e-5);
    for _ in 0..20 {
        tables.happened(&mut has, stack, When::Strikes).expect("it strikes");
    }
    assert!((number(&tables, &has, stack, "damage") - 1.0).abs() < 1e-5, "never below what it gives when it is empty");
    let nothing = has.add(RecordId::new("spoon"), 1, Attrs::new()).expect("room");
    assert_eq!(tables.happened(&mut has, nothing, When::Strikes), Ok(vec![]), "an item without a record does nothing");
}

/// A mod's file alone gives the blade a second meter, of a name nobody knows, that blows received fill.
#[test]
fn one_more_meter_is_a_file() {
    let more = r#"[patch(kind: "sf.effects.item", id: "blade", merge: {
        "meters": { "grudge": (title: "Grudge", max: 4.0, starts: 0.0, gives: { "damage": (1.0, 2.0) }) },
        "changes": { "remembers": (on: Struck, meter: "grudge", by: 2.0) },
    })]"#;
    let (tables, issues) = load(&[ITEMS, more]);
    assert_eq!(issues, []);
    let (mut has, stack) = one("blade");
    let moved = tables.happened(&mut has, stack, When::Struck).expect("it is struck");
    assert_eq!(moved.iter().map(|m| m.meter.as_str()).collect::<Vec<_>>(), ["grudge"]);
    assert!((number(&tables, &has, stack, "damage") - 2.25).abs() < 1e-5);
}

#[test]
fn a_mistake_is_named_with_who_wrote_it() {
    for (set, says) in [
        (r#""changes.dulls.meter": "egde""#, "changes.dulls.meter: the item has no meter `egde`"),
        (r#""changes.dulls.on": Dies"#, "changes.dulls.on: nothing in this game tells of `Dies`"),
        (r#""changes.dulls.on": Every(0.0)"#, "changes.dulls.on: `Every` needs more than 0 seconds"),
        (r#""meters.edge.starts": 11.0"#, "meters.edge.starts: 11 is not between 0 and `max` (10)"),
        (r#""meters.Edge": (title: "Edge", max: 5.0)"#, "meters.edge: the same name as `Edge`, capitals do not count"),
    ] {
        let patch = format!(r#"[patch(kind: "sf.effects.item", id: "blade", set: {{{set}}})]"#);
        let (tables, issues) = load(&[ITEMS, &patch]);
        let told: Vec<_> = issues.iter().map(|i| (i.message.as_str(), i.by.as_str())).collect();
        assert_eq!(told, [(says, "file 1")]);
        assert!(tables.get(&RecordId::new("blade")).is_none() && tables.get(&RecordId::new("lantern")).is_some());
    }
    let (_, issues) = load(&[r#"[define(kind: "sf.effects.item", id: "spoon", value: ())]"#]);
    assert!(issues[0].message.contains("no item"), "{issues:?}");
}
