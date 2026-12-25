//! `ui.menu_entry`: the order, and what a later mod does to another's entries.

use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::{UiRegistry, register_screen_kind};

const TEAROOM: &str = r#"[
    define(kind: "ui.menu_entry", id: "till.leave", value: (menu: "till", entry: "leave", order: 30)),
    define(kind: "ui.menu_entry", id: "till.pay", value: (menu: "till", entry: "pay", order: 10)),
    define(kind: "ui.menu_entry", id: "till.tip", value: (menu: "till", entry: "tip", order: 20)),
    define(kind: "ui.menu_entry", id: "door.knock", value: (menu: "door", entry: "knock", order: 5)),
]"#;

fn registry(files: &[(&str, &str)]) -> UiRegistry {
    let mut db = RecordDb::new();
    register_screen_kind(&mut db).unwrap();
    for (name, file) in files {
        let source = db.add_source(*name, &[]);
        let outcome = apply_record_file(&mut db, source, file, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    UiRegistry::build(&db).0
}

fn listed(registry: &UiRegistry, menu: &str) -> Vec<String> {
    registry.menu_entries(menu).iter().map(|d| d.def.entry.clone()).collect()
}

#[test]
fn a_mod_adds_moves_and_removes_an_entry() {
    let mut tearoom = registry(&[("tearoom", TEAROOM)]);
    assert_eq!(listed(&tearoom, "till"), ["pay", "tip", "leave"]);
    assert_eq!(listed(&tearoom, "door"), ["knock"]);
    assert!(listed(&tearoom, "cellar").is_empty());

    // On the place of another: after it, as it was loaded later.
    let scones = r#"[
        define(kind: "ui.menu_entry", id: "till.scones", value: (menu: "till", entry: "scones", order: 10)),
        patch(kind: "ui.menu_entry", id: "till.leave", set: { "order": 1 }),
        delete(kind: "ui.menu_entry", id: "till.tip"),
    ]"#;
    let modded = registry(&[("tearoom", TEAROOM), ("scones", scones)]);
    assert_eq!(listed(&modded, "till"), ["leave", "pay", "scones"]);

    // A host that had the tearoom's own takes the mods' list whole.
    tearoom.extend_screens(&modded);
    assert_eq!(listed(&tearoom, "till"), ["leave", "pay", "scones"]);
    tearoom.extend_screens(&UiRegistry::default());
    assert_eq!(listed(&tearoom, "till"), ["leave", "pay", "scones"], "a set without a list takes none away");
}
