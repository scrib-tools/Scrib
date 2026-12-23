//! Settings on trial (`apply = Confirm`) and options given while running (`options_from`),
//! menus.md §5, under made-up names.

use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::records::SettingApply;
use crate::*;

/// `m.hat` (15 s, machine), `m.coat` (4 s, profile), `m.shoe` (staged, no countdown), `m.vol`
/// (live), `m.pet` (options from `zoo.pets`, plus its own `none`).
fn registry() -> UiRegistry {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let src = db.add_source("m", &[]);
    let text = r#"
[[define]]
kind = "ui.setting"
id = "m.hat"
value = { label = "hat", kind = { Choice = { default = "red", options = ["red", "blue"] } }, scope = "Machine", apply = { Confirm = {} } }

[[define]]
kind = "ui.setting"
id = "m.coat"
value = { label = "coat", kind = { Bool = { default = false } }, apply = { Confirm = { keep_seconds = 4 } } }

[[define]]
kind = "ui.setting"
id = "m.shoe"
value = { label = "shoe", kind = { Bool = { default = false } }, apply = { Confirm = { keep_seconds = 0 } } }

[[define]]
kind = "ui.setting"
id = "m.vol"
value = { label = "vol", kind = { Int = { default = 5, min = 0, max = 9 } } }

[[define]]
kind = "ui.setting"
id = "m.pet"
value = { label = "pet", kind = { Choice = { default = "none", options = ["none"], options_from = "zoo.pets" } } }
"#;
    let outcome = apply_record_file(&mut db, src, text, RecordFormat::Toml).unwrap();
    assert_eq!(outcome.errors, []);
    let (reg, conflicts) = UiRegistry::build(&db);
    assert_eq!(conflicts, []);
    reg
}

fn text(s: &str) -> SettingValue {
    SettingValue::Text(s.into())
}

fn on() -> SettingValue {
    SettingValue::Bool(true)
}

fn pets(ids: &[&str]) -> Vec<SettingOption> {
    ids.iter()
        .map(|id| SettingOption {
            id: (*id).to_owned(),
            label: format!("The {id}"),
        })
        .collect()
}

/// The new values of the changes since the last call.
fn changes(store: &mut SettingsStore) -> Vec<(String, SettingValue)> {
    let drained = store.take_changes().into_iter();
    drained.map(|c| (c.key.0, c.new)).collect()
}

#[test]
fn a_confirm_record_without_seconds_counts_down_from_fifteen() {
    let registry = registry();
    let apply = |key: &str| registry.setting(key).unwrap().def.apply;
    assert_eq!(apply("m.hat"), SettingApply::Confirm { keep_seconds: 15 });
    assert_eq!(apply("m.coat"), SettingApply::Confirm { keep_seconds: 4 });
    assert_eq!(apply("m.vol"), SettingApply::Live);
}

#[test]
fn a_value_on_trial_is_in_force_but_not_saved_until_kept() {
    let mut store = SettingsStore::new(&registry());
    let ran = store.begin_trial([("m.hat".to_owned(), text("blue")), ("m.coat".to_owned(), on())]);
    assert_eq!(ran, Ok(true));
    assert_eq!(store.trial_left(), Some(15.0), "the longest countdown of the two");
    assert_eq!(store.get("m.hat"), Some(&text("blue")));
    assert_eq!(
        changes(&mut store),
        [("m.hat".to_owned(), text("blue")), ("m.coat".to_owned(), on())]
    );
    assert!(store.to_machine().is_empty(), "the file still says red");
    assert!(store.to_profile().is_empty());

    assert!(store.keep());
    assert_eq!(store.trial_left(), None);
    assert_eq!(store.to_machine()["m"]["hat"].as_str(), Some("blue"));
    assert_eq!(store.to_profile()["m"]["coat"].as_bool(), Some(true));
    assert_eq!(changes(&mut store), [], "keeping changes no value");
    assert!(!store.keep() && !store.revert(), "nothing is on trial any more");
}

#[test]
fn a_revert_puts_back_the_saved_value_not_the_default() {
    let mut store = SettingsStore::new(&registry());
    store.set("m.hat", text("blue")).unwrap();
    let _ = store.take_changes();
    assert_eq!(store.begin_trial([("m.hat".to_owned(), text("red"))]), Ok(true));
    assert_eq!(store.to_machine()["m"]["hat"].as_str(), Some("blue"), "a crash now starts on blue");
    let _ = store.take_changes();
    assert!(store.revert());
    assert_eq!(changes(&mut store), [("m.hat".to_owned(), text("blue"))]);
    assert_eq!(store.to_machine()["m"]["hat"].as_str(), Some("blue"));
}

#[test]
fn the_countdown_reverts_at_its_end_and_only_once() {
    let mut store = SettingsStore::new(&registry());
    store.begin_trial([("m.coat".to_owned(), on())]).unwrap();
    assert!(!store.tick_trial(3.5));
    assert_eq!(store.trial_left(), Some(0.5));
    assert_eq!(store.get("m.coat"), Some(&on()));
    assert!(store.tick_trial(0.5));
    assert_eq!(store.get("m.coat"), Some(&SettingValue::Bool(false)));
    assert!(!store.tick_trial(10.0));
}

#[test]
fn zero_seconds_is_kept_at_once_alone_and_goes_along_with_a_trial() {
    let mut store = SettingsStore::new(&registry());
    assert_eq!(store.begin_trial([("m.shoe".to_owned(), on())]), Ok(false));
    assert_eq!(store.to_profile()["m"]["shoe"].as_bool(), Some(true));

    let mut store = SettingsStore::new(&registry());
    let both = [("m.shoe".to_owned(), on()), ("m.coat".to_owned(), on())];
    assert_eq!(store.begin_trial(both), Ok(true));
    store.revert();
    assert_eq!(store.get("m.shoe"), Some(&SettingValue::Bool(false)), "one Apply, one answer");
}

#[test]
fn a_refused_or_unchanged_value_starts_nothing() {
    let mut store = SettingsStore::new(&registry());
    let one_bad = [("m.coat".to_owned(), on()), ("m.hat".to_owned(), text("green"))];
    assert!(matches!(store.begin_trial(one_bad), Err(SettingError::NotAnOption { .. })));
    assert_eq!(store.get("m.coat"), Some(&SettingValue::Bool(false)), "all or nothing");
    assert_eq!(store.begin_trial([("m.hat".to_owned(), text("red"))]), Ok(false));
    assert!(store.begin_trial([("m.gone".to_owned(), on())]).is_err());
    assert!(!store.has_changes());
}

#[test]
fn options_from_takes_any_value_until_the_list_comes_then_only_what_it_offers() {
    let mut store = SettingsStore::new(&registry());
    assert_eq!(store.offered("zoo.pets"), None);
    store.set("m.pet", text("cat")).unwrap();
    assert_eq!(store.offer_options("zoo.pets", pets(&["cat", "dog"])), []);
    assert_eq!(store.get("m.pet"), Some(&text("cat")), "offered: it stays");
    assert_eq!(store.offered("zoo.pets"), Some(&pets(&["cat", "dog"])[..]));
    store.set("m.pet", text("dog")).unwrap();
    assert!(store.set("m.pet", text("cow")).is_err());
    store.set("m.pet", text("none")).unwrap();

    // The list changes under the value: the default, and the caller hears of it.
    store.set("m.pet", text("dog")).unwrap();
    let dropped = store.offer_options("zoo.pets", pets(&["cat"]));
    assert_eq!(
        dropped,
        [SettingError::NotAnOption {
            key: "m.pet".into(),
            value: "dog".into()
        }]
    );
    assert_eq!(store.get("m.pet"), Some(&text("none")));
    // An empty list is no knowledge, not "nothing is allowed".
    store.offer_options("zoo.pets", Vec::new());
    store.set("m.pet", text("cow")).unwrap();
}

/// A list that changes because of the trial itself (a new mode lists other sizes) must not end
/// it, and the old value comes back whether the new list has it or not.
#[test]
fn a_new_list_leaves_a_value_on_trial_alone() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let src = db.add_source("m", &[]);
    let file = "[[define]]\nkind = \"ui.setting\"\nid = \"m.pet\"\nvalue = { label = \"pet\", kind = { Choice = { default = \"none\", options_from = \"zoo.pets\" } }, apply = { Confirm = { keep_seconds = 9 } } }";
    apply_record_file(&mut db, src, file, RecordFormat::Toml).unwrap();
    let mut store = SettingsStore::new(&UiRegistry::build(&db).0);
    store.offer_options("zoo.pets", pets(&["cat", "dog"]));
    store.set("m.pet", text("cat")).unwrap();
    store.begin_trial([("m.pet".to_owned(), text("dog"))]).unwrap();
    assert_eq!(store.offer_options("zoo.pets", pets(&["cow"])), []);
    assert_eq!(store.get("m.pet"), Some(&text("dog")));
    store.revert();
    assert_eq!(store.get("m.pet"), Some(&text("cat")));
}

/// A second provider offers: the first one's setting keeps a value its old list lacks (put back by a revert), until its
/// own provider speaks again.
#[test]
fn a_list_only_judges_its_own_settings() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let src = db.add_source("m", &[]);
    let file: String = [("m.pet", "zoo.pets"), ("m.town", "map.towns")]
        .map(|(id, from)| format!("[[define]]\nkind = \"ui.setting\"\nid = \"{id}\"\nvalue = {{ label = \"x\", kind = {{ Choice = {{ default = \"none\", options = [\"none\"], options_from = \"{from}\" }} }}, apply = {{ Confirm = {{}} }} }}\n"))
        .concat();
    let outcome = apply_record_file(&mut db, src, &file, RecordFormat::Toml).unwrap();
    assert_eq!(outcome.errors, []);
    let mut store = SettingsStore::new(&UiRegistry::build(&db).0);
    store.set("m.pet", text("cat")).unwrap();
    store.offer_options("zoo.pets", pets(&["cat", "dog"]));
    store.begin_trial([("m.pet".to_owned(), text("dog"))]).unwrap();
    assert_eq!(store.offer_options("zoo.pets", pets(&["dog"])), []);
    assert!(store.revert());
    assert_eq!(store.offer_options("map.towns", pets(&["york"])), []);
    assert_eq!(store.get("m.pet"), Some(&text("cat")));
    assert_eq!(store.offer_options("zoo.pets", pets(&["dog"])).len(), 1);
    assert_eq!(store.get("m.pet"), Some(&text("none")));
}
