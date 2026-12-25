//! `ThemeDef::based_on`: the order of the sheets, and what a wrong base does.

use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::{UiConflict, UiRegistry, register_look_kinds};

/// The pick, else what the records prefer: a set that wants to be first is, as soon as it is there.
#[test]
fn the_frame_set_in_use_is_the_pick_or_the_preferred() {
    let mut db = RecordDb::new();
    register_look_kinds(&mut db).unwrap();
    let source = db.add_source("zoo", &[]);
    let used = |db: &RecordDb, pick: &str| UiRegistry::build(db).0.frames_for(pick).map(|f| f.id.clone());
    assert_eq!(used(&db, "default"), None);
    let mut add = |id: &str, prefer: i32| {
        let row = format!("[define(kind: \"ui.frames\", id: \"{id}\", value: (name: \"{id}\", folder: \"{id}\", prefer: {prefer}))]");
        assert!(apply_record_file(&mut db, source, &row, RecordFormat::Ron).unwrap().errors.is_empty());
        ["default", "bark"].map(|pick| used(&db, pick).unwrap())
    };
    assert_eq!(add("bark", 0), ["bark", "bark"]);
    assert_eq!(add("reed", 2), ["reed", "bark"]);
    assert_eq!(add("slate", 1), ["reed", "bark"]);
}

#[test]
fn a_theme_builds_on_its_base_and_a_wrong_base_is_left_out() {
    let mut db = RecordDb::new();
    register_look_kinds(&mut db).unwrap();
    let source = db.add_source("zoo", &[]);
    let row = |id: &str, base: &str| format!("define(kind: \"ui.theme\", id: \"{id}\", value: (name: \"{id}\", stylesheet: \"{id}.css\"{base})),");
    let rows = [
        row("plain", ", shows_focus: true, styles_loading: true"),
        row("warm", ", based_on: \"plain\""),
        row("red", ", based_on: \"warm\", shows_focus: false"),
        row("lost", ", based_on: \"nowhere\""),
        row("hen", ", based_on: \"egg\""),
        row("egg", ", based_on: \"hen\""),
        row("chick", ", based_on: \"hen\""),
    ];
    let outcome = apply_record_file(&mut db, source, &format!("[{}]", rows.concat()), RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let (registry, conflicts) = UiRegistry::build(&db);
    let chain = |id: &str| registry.theme_chain(id).iter().map(|t| t.id.as_str()).collect::<Vec<_>>();
    assert_eq!(chain("red"), ["plain", "warm", "red"]);
    assert_eq!(chain("lost"), ["lost"]);
    assert_eq!(chain("hen"), ["egg", "hen"]);
    assert_eq!(chain("chick"), ["egg", "hen", "chick"]);
    assert!(chain("nobody").is_empty());
    assert_eq!(["plain", "warm", "red", "lost"].map(|t| registry.theme_shows_focus(t)), [true, true, false, false]);
    assert_eq!(["plain", "red", "lost"].map(|t| registry.theme_styles_loading(t)), [true, true, false]);
    let told: Vec<_> = conflicts
        .iter()
        .map(|c| match c {
            UiConflict::ThemeBase { theme, circle, .. } => (theme.as_str(), *circle),
            other => panic!("{other}"),
        })
        .collect();
    assert_eq!(told, [("lost", false), ("hen", true), ("egg", true)]);
}
