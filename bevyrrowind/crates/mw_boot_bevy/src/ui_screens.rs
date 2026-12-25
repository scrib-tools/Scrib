//! The game's screens as records (`base/records/screens.ron`, `ui.screen`): the layer of each and whether the world waits
//! while it is open. One more needs: a line in that file, or in a mod's.
//!
//! A screen's host calls [`add`], which knows the shipped ones, so a host stands without the loaded mods (tests, viewers).
//! The game then puts the mods' over them ([`follow`]), again after a saved record file (dev builds).

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::error;
use sf_records::{RecordDb, RecordFormat};
use sf_ui::UiRegistry;
use sf_ui_bevy::UiRegistryRes;

use crate::hot_reload::LiveRecords;

const FILE: &str = "records/screens.ron";

/// The shipped screens, without the mods'. A file that does not read leaves out what it cannot say, with an error in the log.
pub fn screens() -> UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    let base = db.add_source("bevyrrowind", &[]);
    match mw_base::GAME.read(FILE) {
        Ok(text) => match sf_records::apply_record_file(&mut db, base, &text, RecordFormat::Ron) {
            Ok(outcome) => outcome.errors.iter().for_each(|e| error!("{FILE}: {e:?}")),
            Err(e) => error!("{FILE}: {e}"),
        },
        Err(e) => error!("{e}"),
    }
    UiRegistry::build(&db).0
}

/// A screen's host: the shipped screens are known to the UI, under what it knows already (a host may come after [`follow`]).
/// Nothing without the UI.
pub fn add(app: &mut App) {
    if let Some(mut registry) = app.world_mut().get_resource_mut::<UiRegistryRes>() {
        let mut all = screens();
        all.extend_screens(&registry.0);
        registry.0.extend_screens(&all);
    }
}

/// The loaded mods' screens and menu entries over the shipped ones, now and after a saved record file.
pub fn follow(app: &mut App, db: Option<&RecordDb>) {
    if let (Some(db), Some(mut registry)) = (db, app.world_mut().get_resource_mut::<UiRegistryRes>()) {
        registry.0.extend_screens(&UiRegistry::build(db).0);
    }
    app.add_systems(Update, live.run_if(resource_exists_and_changed::<LiveRecords>.and_then(resource_exists::<UiRegistryRes>)));
}

/// An open screen keeps what it was opened with; the next opening has the new record.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn live(live: Res<LiveRecords>, mut registry: ResMut<UiRegistryRes>) {
    registry.0.extend_screens(&UiRegistry::build(&live.0).0);
}

#[cfg(test)]
mod tests {
    use sf_ui::{Layer, records::PausePolicy};

    use super::*;

    /// The shipped file reads without an error, and a mod's own screen is known beside it.
    #[test]
    fn a_mod_adds_a_screen_with_a_line_in_a_file() {
        let mut db = mw_mods::base_record_db();
        let shipped = UiRegistry::build(&db).0;
        assert_eq!(shipped.screens().count(), screens().screens().count());
        assert!(shipped.screens().count() > 20 && shipped.screen("kettle").is_none());
        let user = db.add_source("kettles", &[]);
        let line = r#"[
            define(kind: "ui.screen", id: "kettle", value: (layer: Menu, pause: WhileOpen, implementation: Template("container"))),
            patch(kind: "ui.menu_entry", id: "pause.quit", set: { "order": 5 }),
            delete(kind: "ui.menu_entry", id: "pause.rest"),
        ]"#;
        let outcome = sf_records::apply_record_file(&mut db, user, line, RecordFormat::Ron).expect("parses");
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);

        let mut app = App::new();
        app.insert_resource(UiRegistryRes(UiRegistry::default()));
        add(&mut app);
        follow(&mut app, Some(&db));
        // A host that comes later does not bring the shipped list back.
        add(&mut app);
        let known = &app.world().resource::<UiRegistryRes>().0;
        let kettle = known.screen("kettle").expect("the mod's screen");
        assert_eq!((kettle.def.layer, kettle.def.pause), (Layer::Menu, PausePolicy::WhileOpen));
        assert!(known.screen("pause").is_some(), "beside the shipped ones");
        let entries: Vec<_> = known.menu_entries("pause").iter().map(|e| e.def.entry.as_str()).collect();
        assert_eq!(entries[..3], ["quit", "resume", "level-up"]);
        assert!(!entries.contains(&"rest") && entries.len() == shipped.menu_entries("pause").len() - 1, "{entries:?}");
    }
}
