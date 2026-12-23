//! The dev console's names from files (`sf.console.alias`; superfargoth `docs/specs/console.md` "Names from files"): the loaded
//! profile's once every command is registered, and again when a record file is saved while the game runs (dev builds).

use std::sync::Arc;

use bevy::ecs::message::MessageCursor;
use bevy::log::warn;
use bevy::prelude::*;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use mw_devtools_bevy::console::console_names;
use sf_console_bevy::{DevConsole, set_console_aliases};
use sf_records::RecordDb;

/// `records`: the loaded profile's; without one the shipped names.
pub fn add(app: &mut App, records: Option<Arc<RecordDb>>) {
    let start = move |world: &mut World| apply(world, records.as_deref().unwrap_or_else(|| mw_environment_bevy::shadow_tunables::base_records()));
    app.add_message::<RecordsChanged>()
        .add_systems(PostStartup, start.run_if(resource_exists::<DevConsole>))
        .add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>).run_if(resource_exists::<DevConsole>));
}

fn apply(world: &mut World, db: &RecordDb) {
    for line in set_console_aliases(world, console_names(db)) {
        warn!("{line}");
    }
}

/// While a record file can't be read the names stay as they are.
fn reload(world: &mut World, mut cursor: Local<MessageCursor<RecordsChanged>>) {
    let Some(errors) = cursor.read(world.resource::<Messages<RecordsChanged>>()).last().map(|m| m.errors.len()) else { return };
    let Some(live) = world.get_resource::<LiveRecords>().map(|l| l.0.clone()) else { return };
    if errors == 0 {
        apply(world, &live);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_console_bevy::sf_console::{ALIAS_KIND, AliasRecord, CommandSpec};
    use sf_console_bevy::{ConsoleAppExt, ConsolePlugin, ConsoleSubmit};

    /// A made-up mod's records: each name and what it runs.
    fn db(names: &[(&str, &str)]) -> Arc<RecordDb> {
        let mut db = RecordDb::new();
        db.register_serde::<AliasRecord>(ALIAS_KIND).unwrap();
        let lines: Vec<String> = names.iter().map(|(n, r)| format!("define(kind: {ALIAS_KIND:?}, id: {n:?}, value: (runs: {r:?})),")).collect();
        let text = format!("[{}]", lines.join("\n"));
        let source = db.add_source("made_up_mod", &[]);
        let outcome = sf_records::apply_record_file(&mut db, source, &text, sf_records::RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        Arc::new(db)
    }

    #[derive(Resource, Default)]
    struct Rang(u32);

    /// How often the bell rang after `line`.
    fn rang(app: &mut App, line: &str) -> u32 {
        app.world_mut().write_message(ConsoleSubmit::exec(line));
        app.update();
        app.world().resource::<Rang>().0
    }

    #[test]
    fn a_saved_file_brings_its_names_while_the_game_runs() {
        let mut app = App::new();
        app.add_plugins(ConsolePlugin).init_resource::<Rang>();
        // Before the command it names: the names wait for every plugin.
        add(&mut app, Some(db(&[("ding", "bell"), ("lost", "nothing.here")])));
        app.add_console_command(CommandSpec::new("bell"), |inv| {
            inv.ctx.resource_mut::<Rang>().0 += 1;
            Ok(())
        });
        assert_eq!(rang(&mut app, "ding"), 1, "a line of the first frame knows the names");
        let warned = app.world().resource::<DevConsole>().log().lines().any(|l| l.text.contains("lost") && l.text.contains("nothing.here"));
        assert!(warned, "a bad name is reported");

        let save = |app: &mut App, names: &[(&str, &str)], errors: Vec<String>| {
            app.insert_resource(LiveRecords(db(names)));
            app.world_mut().write_message(RecordsChanged { files: Vec::new(), errors });
            app.update();
        };
        save(&mut app, &[("dong", "bell")], vec!["made_up_mod: broken".to_owned()]);
        assert_eq!(rang(&mut app, "ding"), 2, "a file that can't be read changes nothing");
        save(&mut app, &[("dong", "bell")], Vec::new());
        assert_eq!(rang(&mut app, "dong"), 3);
        assert_eq!(rang(&mut app, "ding"), 3, "a removed name is gone");
    }
}
