//! Loot lists over made-up records.

use std::collections::BTreeMap;

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::loot::{LootAsk, LootIssue, LootTables, register_kinds, seed};
use crate::rules::{FactValue, NoResolver};

const LISTS: &str = r#"[
  define(kind: "sf.rpg.loot", id: "chest", value: (pick: All, entries: {
    "pearls": (item: "pearl", count: (2, 5)),
    "tool": (list: "tools"),
    "key": (item: "key", when: ["player.level >= 3", "world.place is cave"]),
  })),
  define(kind: "sf.rpg.loot", id: "tools", value: (entries: {
    "rake": (item: "rake", weight: 3),
    "saw": (item: "saw"),
  })),
  define(kind: "sf.rpg.loot", id: "best", value: (pick: Highest, entries: {
    "rake": (item: "rake"),
    "saw": (item: "saw", level: 5),
    "drill": (item: "drill", level: 10),
  })),
  define(kind: "sf.rpg.loot", id: "rare", value: (nothing: 75.0, entries: { "pearl": (item: "pearl") })),
]"#;

/// `files` in order, each a source of its own.
fn load(files: &[&str]) -> (LootTables, Vec<LootIssue>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("a new kind");
    for (i, text) in files.iter().enumerate() {
        let source = db.add_source(format!("mod{i}"), &[]);
        let read = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("the file parses");
        assert!(read.errors.is_empty(), "{:?}", read.errors);
    }
    LootTables::build(&db, |id| ["pearl", "key", "rake", "saw", "drill"].contains(&id.as_str()), &NoResolver)
}

fn tables() -> LootTables {
    let (tables, issues) = load(&[LISTS]);
    assert_eq!(issues, []);
    tables
}

fn draw(tables: &LootTables, list: &str, level: u32, place: &str, seed: u64) -> BTreeMap<String, u32> {
    let mut facts = |key| match tables.facts().text(key) {
        "player.level" => FactValue::Int(level.into()),
        "world.place" => FactValue::Id(RecordId::new(place)),
        _ => FactValue::Missing,
    };
    let drawn = tables.draw(&RecordId::new(list), &mut LootAsk { level, facts: &mut facts, seed });
    let n = drawn.len();
    let all: BTreeMap<_, _> = drawn.into_iter().map(|(item, count)| (item.to_string(), count)).collect();
    assert_eq!(all.len(), n, "every item once");
    all
}

/// How many of `n` seeds give each item.
fn often(tables: &LootTables, list: &str, level: u32, n: u64) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    for i in 0..n {
        for item in draw(tables, list, level, "", seed(&[7, i])).into_keys() {
            *out.entry(item).or_default() += 1;
        }
    }
    out
}

#[test]
fn a_list_gives_its_items_and_those_of_the_lists_it_names() {
    let tables = tables();
    let mut counts = [0; 8];
    for i in 0..500 {
        let got = draw(&tables, "chest", 1, "cave", seed(&[i]));
        let pearls = got["pearl"];
        counts[pearls as usize] += 1;
        assert!(got.contains_key("rake") != got.contains_key("saw"), "one tool: {got:?}");
        assert_eq!(got.len(), 2, "no key below level 3: {got:?}");
    }
    assert!(counts[2..=5].iter().all(|n| *n > 60) && counts[..2] == [0, 0] && counts[6..] == [0, 0], "{counts:?}");
    assert_eq!(draw(&tables, "chest", 3, "cave", 1).get("key"), Some(&1));
    assert_eq!(draw(&tables, "chest", 3, "inn", 1).get("key"), None);
    assert!(draw(&tables, "no such list", 3, "cave", 1).is_empty());
}

#[test]
fn weights_levels_and_nothing() {
    let tables = tables();
    let tools = often(&tables, "tools", 1, 4000);
    assert!((2850..3150).contains(&tools["rake"]) && tools["rake"] + tools["saw"] == 4000, "three to one: {tools:?}");
    for (level, best) in [(0, "rake"), (4, "rake"), (5, "saw"), (9, "saw"), (10, "drill"), (99, "drill")] {
        assert_eq!(often(&tables, "best", level, 20), BTreeMap::from([(best.to_owned(), 20)]), "level {level}");
    }
    let rare = often(&tables, "rare", 1, 4000);
    assert!((900..1100).contains(&rare["pearl"]), "one in four: {rare:?}");
}

/// The same seed gives the same, whatever was drawn before; a neighbour that changes does not move it.
#[test]
fn a_seed_always_gives_the_same() {
    let tables = tables();
    let all = |tables: &LootTables| (0..200).map(|i| draw(tables, "chest", 9, "cave", seed(&[1, i]))).collect::<Vec<_>>();
    let first = all(&tables);
    assert_eq!(first, all(&self::tables()));
    assert!(first.iter().any(|d| *d != first[0]));
    assert_ne!(seed(&[1, 2]), seed(&[2, 1]));
    let more = r#"[patch(kind: "sf.rpg.loot", id: "tools", set: {"rolls": (4, 9)})]"#;
    let (changed, issues) = load(&[LISTS, more]);
    assert_eq!(issues, []);
    let pearls = |all: &[BTreeMap<String, u32>]| all.iter().map(|d| d["pearl"]).collect::<Vec<_>>();
    assert_eq!(pearls(&first), pearls(&all(&changed)));
}

/// A mod adds one entry, changes one and takes one away, by their names.
#[test]
fn a_mod_changes_one_entry() {
    let more = r#"[patch(kind: "sf.rpg.loot", id: "tools", merge: {"entries": {"drill": (item: "drill", weight: 1000)}}, set: {"entries.rake.weight": 0}, remove: ["entries.saw"])]"#;
    let (tables, issues) = load(&[LISTS, more]);
    assert_eq!(issues, []);
    assert_eq!(often(&tables, "tools", 1, 50), BTreeMap::from([("drill".to_owned(), 50)]));
}

/// Weight 0 takes an entry out of a list however it picks: the next best is given in its place.
#[test]
fn weight_0_is_as_if_it_were_not_there() {
    let more = r#"[
      patch(kind: "sf.rpg.loot", id: "best", set: {"entries.drill.weight": 0}),
      patch(kind: "sf.rpg.loot", id: "chest", set: {"entries.pearls.weight": 0}),
    ]"#;
    let (tables, issues) = load(&[LISTS, more]);
    assert_eq!(issues, []);
    assert_eq!(often(&tables, "best", 10, 20), BTreeMap::from([("saw".to_owned(), 20)]));
    assert_eq!(often(&tables, "chest", 1, 20).get("pearl"), None);
}

/// A mod that closes a ring loses its own entry, whichever list was defined first, also when another mod touched the lists after it.
#[test]
fn a_ring_costs_the_one_who_closed_it() {
    let base = r#"[
      define(kind: "sf.rpg.loot", id: "inner", value: (entries: { "saw": (item: "saw") })),
      define(kind: "sf.rpg.loot", id: "outer", value: (entries: { "in": (list: "inner") })),
    ]"#;
    let ring = r#"[patch(kind: "sf.rpg.loot", id: "inner", merge: {"entries": {"out": (list: "outer")}})]"#;
    let after = r#"[patch(kind: "sf.rpg.loot", id: "inner", set: {"entries.saw.weight": 5}), patch(kind: "sf.rpg.loot", id: "outer", set: {"rolls": (2, 2)})]"#;
    let (tables, issues) = load(&[base, ring, after]);
    let told: Vec<_> = issues.iter().map(|i| (i.id.as_str(), i.by.as_str())).collect();
    assert_eq!(told, [("inner", "mod1")], "{issues:#?}");
    assert_eq!(draw(&tables, "outer", 1, "", 1), BTreeMap::from([("saw".to_owned(), 2)]));
}

/// What is never drawn closes no ring, whichever of the two entries has weight 0.
#[test]
fn weight_0_closes_no_ring() {
    for (ab, ba) in [(0, 1), (1, 0), (0, 0)] {
        let lists = format!(
            r#"[
          define(kind: "sf.rpg.loot", id: "a", value: (entries: {{ "b": (list: "b", weight: {ab}), "saw": (item: "saw") }})),
          define(kind: "sf.rpg.loot", id: "b", value: (entries: {{ "a": (list: "a", weight: {ba}), "saw": (item: "saw") }})),
        ]"#
        );
        let (tables, issues) = load(&[&lists]);
        assert_eq!(issues, [], "{ab} {ba}");
        assert_eq!(often(&tables, "a", 1, 20), BTreeMap::from([("saw".to_owned(), 20)]));
    }
}

/// A list that asks for more draws than one opening takes is named, and gives what it has by then.
#[test]
fn a_list_too_large_to_draw_is_named() {
    let big = r#"[patch(kind: "sf.rpg.loot", id: "chest", set: {"entries.tool.count": (3000, 3000)})]"#;
    let (tables, issues) = load(&[LISTS, big]);
    assert!(matches!(&issues[..], [one] if one.id.as_str() == "chest" && one.by == "mod1" && one.harmless), "{issues:#?}");
    let got = draw(&tables, "chest", 1, "", 1);
    let tools: u32 = ["rake", "saw"].iter().filter_map(|t| got.get(*t)).sum();
    assert!((2000..3000).contains(&tools) && got["pearl"] >= 2, "{got:?}");
}

#[test]
fn what_is_wrong_is_left_out_and_named() {
    let wrong = r#"[
      define(kind: "sf.rpg.loot", id: "a", value: (pick: All, entries: { "b": (list: "b"), "pearl": (item: "pearl") })),
      define(kind: "sf.rpg.loot", id: "b", value: (pick: All, entries: { "a": (list: "a"), "key": (item: "key") })),
      define(kind: "sf.rpg.loot", id: "self", value: (entries: { "self": (list: "self") })),
      define(kind: "sf.rpg.loot", id: "typos", value: (pick: All, entries: {
        "both": (item: "key", list: "a"), "count": (item: "key", count: (3, 1)), "good": (item: "key"),
        "item": (item: "kee"), "list": (list: "c"), "when": (item: "key", when: ["player.level >="]),
      })),
      define(kind: "sf.rpg.loot", id: "never", value: (nothing: 101.0)),
    ]"#;
    let (tables, issues) = load(&[wrong]);
    let told: Vec<String> = issues.iter().map(ToString::to_string).collect();
    println!("{}", told.join("\n"));
    assert_eq!(told.len(), 8, "{told:#?}");
    for (part, n) in [("`never`: nothing", 1), ("`b`: entries.a: `a` leads back", 1), ("`self`: entries.self: `self` leads back", 1), ("`typos`: entries.", 5)] {
        assert_eq!(told.iter().filter(|t| t.contains(part)).count(), n, "{part}");
    }
    assert!(issues.iter().all(|i| i.by == "mod0" && !i.harmless) && told.iter().all(|t| t.ends_with("(written by mod0)")));
    assert_eq!(draw(&tables, "typos", 1, "", 1), BTreeMap::from([("key".to_owned(), 1)]));
    assert_eq!(draw(&tables, "a", 1, "", 1), BTreeMap::from([("key".to_owned(), 1), ("pearl".to_owned(), 1)]));
}

/// Lists that multiply each other end.
#[test]
fn a_draw_ends() {
    let lists: Vec<String> = (0..12)
        .map(|i| {
            let gives = if i == 11 { r#"item: "pearl""#.to_owned() } else { format!(r#"list: "l{}""#, i + 1) };
            format!(r#"define(kind: "sf.rpg.loot", id: "l{i}", value: (rolls: (1000, 1000), entries: {{ "x": ({gives}) }})),"#)
        })
        .collect();
    let (tables, issues) = load(&[&format!("[{}]", lists.concat())]);
    // Named once, at the innermost list that is too large, not at each one around it.
    let told: Vec<String> = issues.iter().map(ToString::to_string).collect();
    assert!(matches!(&told[..], [one] if one.contains("`l10`: may take ")), "{told:#?}");
    let got = draw(&tables, "l0", 1, "", 1);
    assert!(got["pearl"] > 0, "{got:?}");
}

/// A host can see what the lists ask, each fact once, and only what they ask.
#[test]
fn the_facts_the_lists_ask_for_are_told() {
    let tables = tables();
    let asked: Vec<_> = tables.asks().into_iter().map(|(list, key)| (list.as_str(), tables.facts().text(key))).collect();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked.contains(&("chest", "player.level")) && asked.contains(&("chest", "world.place")), "{asked:?}");
}
