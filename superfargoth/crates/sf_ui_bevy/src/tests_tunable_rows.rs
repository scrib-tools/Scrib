//! A row whose id is a tunable's name (`tunable_rows.rs`), on a made-up kite's options.

use bevy::prelude::*;
use sf_mods::Profile;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::sf_tunables::def;
use sf_tunables_bevy::{Def, Tunables, TunablesAppExt, TunablesPlugin, Value};
use sf_ui::{SettingValue, SettingsStore, UiRegistry};

use crate::*;

const LINE: Def<f32> = def!(float "kite.line_m" = 20.0).range(5.0, 80.0);
const LOOPS: Def<bool> = def!(bool "kite.loops" = true);

fn rows() -> UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let source = db.add_source("kite", &[]);
    let text = r#"[
        define(kind: "ui.setting", id: "kite.line_m", value: (label: "line", kind: Float(default: 20.0, min: 5.0, max: 80.0, step: Some(5.0)))),
        define(kind: "ui.setting", id: "kite.loops", value: (label: "loops", kind: Bool(default: true))),
        define(kind: "ui.setting", id: "kite.nobody_reads", value: (label: "nothing", kind: Bool(default: false))),
    ]"#;
    let outcome = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
    assert_eq!(outcome.errors, []);
    UiRegistry::build(&db).0
}

/// A start with `profile`; the host's own registry and store have no rows yet.
fn start(profile: &Profile, ignore: bool) -> App {
    let empty = UiRegistry::build(&RecordDb::new()).0;
    let mut store = SettingsStore::new(&empty);
    assert_eq!(store.load_from(profile), []);
    let mut app = App::new();
    app.add_plugins(TunablesPlugin).register_tunables(&[&LINE, &LOOPS]);
    app.insert_resource(UiSettingsStore(store)).insert_resource(UiRegistryRes(empty)).add_plugins(TunableRowsPlugin { rows: |_| rows() });
    if ignore {
        app.insert_resource(IgnoreKeptOptions);
    }
    app.finish();
    app.cleanup();
    app.update();
    app
}

fn set(app: &mut App, key: &str, value: SettingValue) {
    app.world_mut().resource_mut::<UiSettingsStore>().0.set(key, value).unwrap();
    app.update();
}

fn values(app: &App) -> [Value; 2] {
    let tunables = app.world().resource::<Tunables>();
    [LINE.name(), LOOPS.name()].map(|name| tunables.get(tunables.id(name).unwrap()).clone())
}

#[test]
fn a_row_named_after_a_tunable_sets_it_now_and_at_the_next_start() {
    let mut profile = Profile::new("p", []);
    let mut app = start(&profile, false);
    assert!(app.world().resource::<UiRegistryRes>().0.setting("kite.loops").is_some(), "the row is on the options screen");
    assert_eq!(values(&app), [Value::Float(20.0), Value::Bool(true)]);
    set(&mut app, "kite.line_m", SettingValue::Float(35.0));
    assert_eq!(values(&app), [Value::Float(35.0), Value::Bool(true)]);
    set(&mut app, "kite.loops", SettingValue::Bool(false));
    // A row that is no tunable's name stops nothing.
    set(&mut app, "kite.nobody_reads", SettingValue::Bool(true));
    assert_eq!(values(&app), [Value::Float(35.0), Value::Bool(false)]);

    assert!(app.world().resource::<UiSettingsStore>().0.save_to(&mut profile));
    assert_eq!(values(&start(&profile, false)), [Value::Float(35.0), Value::Bool(false)]);
}

#[test]
fn a_run_that_ignores_kept_options_starts_without_them_and_takes_a_change() {
    let mut profile = Profile::new("p", []);
    let mut app = start(&profile, false);
    set(&mut app, "kite.line_m", SettingValue::Float(35.0));
    app.world().resource::<UiSettingsStore>().0.save_to(&mut profile);

    let mut app = start(&profile, true);
    assert_eq!(app.world().resource::<UiSettingsStore>().0.get("kite.line_m"), Some(&SettingValue::Float(35.0)));
    assert_eq!(values(&app), [Value::Float(20.0), Value::Bool(true)]);
    set(&mut app, "kite.line_m", SettingValue::Float(50.0));
    assert_eq!(values(&app), [Value::Float(50.0), Value::Bool(true)]);
}

#[test]
fn only_rows_of_declared_tunables_are_kept_and_they_start_at_the_value_in_force() {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin).register_tunables(&[&LINE, &LOOPS]);
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let line = tunables.id(LINE.name()).unwrap();
    tunables.set_noted(line, Value::Float(30.0), sf_tunables_bevy::SetBy::Mod, None).unwrap();
    let mut ui = rows();
    keep_tunable_rows(&mut ui, &tunables);
    let kept: Vec<_> = ui.settings().map(|d| d.id.as_str()).collect();
    assert_eq!(kept.len(), 3, "nor the engine's sound rows: {kept:?}");
    assert!([LINE.name(), LOOPS.name(), sf_ui::KEYBINDS_KEY].iter().all(|id| kept.contains(id)), "the way to the keys stays: {kept:?}");
    assert_eq!(SettingsStore::new(&ui).get(LINE.name()), Some(&SettingValue::Float(30.0)));
}
