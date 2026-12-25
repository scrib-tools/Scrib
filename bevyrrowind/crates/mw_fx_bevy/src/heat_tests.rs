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
