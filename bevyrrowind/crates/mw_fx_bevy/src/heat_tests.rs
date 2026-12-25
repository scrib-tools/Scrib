//! The file reaches the library: no window, no renderer, no Morrowind install.

use bevy_app::TaskPoolPlugin;
use bevy_time::TimePlugin;
use mw_mods::base_record_db;
use sf_heat_bevy::sf_heat::{HeatDef, KIND};
use sf_heat_bevy::HeatSettings;
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::TunablesPlugin;

use super::*;

fn with(radius: f32) -> RecordDb {
    let mut db = base_record_db();
    let source = db.add_source("other", &[]);
    let text = format!("[define(kind: \"{KIND}\", id: \"made_up_vent\", value: Plume(radius_m: {radius:?}, height_m: 2.0, strength: 0.2))]");
    let applied = apply_record_file(&mut db, source, &text, RecordFormat::Ron).unwrap();
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    db
}

/// Another reload, as `mw_boot_bevy::hot_reload` announces it.
fn reloaded(app: &mut App, db: RecordDb, errors: Vec<String>) {
    app.insert_resource(LiveRecords(Arc::new(db)));
    app.world_mut().write_message(RecordsChanged { files: Vec::new(), errors });
    app.update();
}

fn radius(app: &App) -> Option<f32> {
    app.world().resource::<HeatLibrary>().0.get(&RecordId::new("made_up_vent")).map(|def| match def {
        HeatDef::Plume { radius_m, .. } => *radius_m,
        HeatDef::Layer { .. } => panic!("a plume"),
    })
}

#[test]
fn a_saved_file_counts_and_a_bad_one_leaves_the_last_good() {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, TunablesPlugin, GameHeatPlugin(Some(Arc::new(with(1.0))))));
    app.update();
    assert_eq!(radius(&app), Some(1.0));
    assert!(app.world().resource::<HeatLibrary>().0.len() > 1, "beside the shipped ones");
    assert!(!app.world().resource::<HeatSettings>().enabled, "off in the game");
    reloaded(&mut app, with(2.0), Vec::new());
    assert_eq!(radius(&app), Some(2.0), "a good file is taken");
    reloaded(&mut app, base_record_db(), vec!["records/heat.ron: 1:7 expected ...".to_owned()]);
    assert_eq!(radius(&app), Some(2.0), "it does not parse: its record is missing");
    reloaded(&mut app, base_record_db(), Vec::new());
    assert_eq!(radius(&app), None, "taken out of the file, it is gone");
}

/// Hot air over the made-up light `quux_fire`: `rows` of a mod's file after the shipped ones.
fn lights(rows: &str) -> RecordDb {
    let mut db = with(1.0);
    let source = db.add_source("another", &[]);
    let applied = apply_record_file(&mut db, source, &format!("[{rows}]"), RecordFormat::Ron).unwrap();
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    db
}

const ROW: &str = r#"define(kind: "mw.light.heat", id: "Quux_Fire", value: (source: "made_up_vent", size: 2.0)),"#;

fn fire_app(db: RecordDb) -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, TunablesPlugin, GameHeatPlugin(Some(Arc::new(db)))));
    app
}

fn fire(app: &mut App, light: &str, scale: f32) -> Entity {
    app.world_mut().spawn(FireLight { light: RecordId::new(light), scale }).id()
}

/// The hot air of a light: which, and how large.
fn heat(app: &App, light: Entity) -> Option<(String, f32)> {
    app.world().get::<HeatSource>(light).map(|s| (s.source.as_str().to_owned(), s.size))
}

#[test]
fn a_fire_with_a_row_is_hot_and_one_without_is_not() {
    let mut app = fire_app(lights(ROW));
    let (hot, not) = (fire(&mut app, "quux_fire", 1.5), fire(&mut app, "quux_candle", 1.0));
    app.world_mut().flush();
    assert_eq!((heat(&app, hot), heat(&app, not)), (Some(("made_up_vent".to_owned(), 3.0)), None));
}

/// Saving the file counts for the fires that already burn.
#[test]
fn a_reload_adds_changes_and_removes_the_heat_of_a_fire() {
    let mut app = fire_app(lights(""));
    let light = fire(&mut app, "quux_fire", 1.5);
    app.update();
    assert_eq!(heat(&app, light), None);
    reloaded(&mut app, lights(ROW), Vec::new());
    assert_eq!(heat(&app, light), Some(("made_up_vent".to_owned(), 3.0)), "added");
    let patch = r#"patch(kind: "mw.light.heat", id: "quux_fire", set: { "source": "torch", "size": 1.0 }),"#;
    reloaded(&mut app, lights(&format!("{ROW}{patch}")), Vec::new());
    assert_eq!(heat(&app, light), Some(("torch".to_owned(), 1.5)), "changed by a patch");
    reloaded(&mut app, lights(""), vec!["records/heat.ron: 1:7 expected ...".to_owned()]);
    assert_eq!(heat(&app, light), Some(("torch".to_owned(), 1.5)), "it does not parse: the last good one stays");
    reloaded(&mut app, lights(""), Vec::new());
    assert_eq!(heat(&app, light), None, "removed");
}

#[test]
fn every_shipped_fire_names_a_plume_there_is() {
    let db = base_record_db();
    let library = Library::of(&db);
    let rows: Vec<_> = db.iter::<LightHeat>().collect();
    assert!(!rows.is_empty());
    for (id, row) in rows {
        assert!(matches!(library.get(&row.source), Some(HeatDef::Plume { .. })), "{}: \"{}\" is no plume", id.as_str(), row.source.as_str());
    }
}

#[test]
fn a_wrong_size_is_refused() {
    let mut db = base_record_db();
    let source = db.add_source("other", &[]);
    let text = r#"[define(kind: "mw.light.heat", id: "quux_fire", value: (source: "torch", size: 0.0))]"#;
    let errors = apply_record_file(&mut db, source, text, RecordFormat::Ron).map_or(1, |a| a.errors.len());
    assert!(errors > 0 && db.iter::<LightHeat>().all(|(id, _)| id.as_str() != "quux_fire"));
}
