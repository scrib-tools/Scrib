//! The setup screen's own small app (`bevyrrowind/docs/specs/setup.md`): the framework's screen under the game's theme, words and records,
//! before any of the game's data is there. The binary brings the window ([`add_source`], `DefaultPlugins`, [`add`], a camera).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use bevy_app::{App, AppExit, Startup, Update};
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use bevy_log::warn;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{Tunables, TunablesPlugin};
use sf_ui::UiRegistry;
use sf_ui::setup::SetupRun;
use sf_ui_bevy::{ScreenStackRes, SfUiPlugin, UiLocalizer, UiRegistryRes, UiScreenRoot, UiTextPlugin};
use sf_ui_screens::{SetupDriver, SetupEvent, SetupPlugin, SetupScreen, SfScreensPlugin};
use sf_vfs::{DirSource, Vfs};

use crate::first_start::FOLDER_STEP;
use crate::{Result, ui_theme};

/// The screen's record (`ui/screens.ron`).
const SCREEN: &str = "setup";
const SCREENS_FILE: &str = "ui/screens.ron";

/// How the player left the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupEnd {
    /// Into the game, with this folder.
    Start(Option<PathBuf>),
    /// Out of the program.
    Quit,
}

/// Where the app says it: running it takes the app.
#[derive(Resource, Clone, Default)]
pub struct SetupEnded(Arc<Mutex<Option<SetupEnd>>>);

impl SetupEnded {
    /// None while the screen is open; a closed window is none too.
    #[must_use]
    pub fn get(&self) -> Option<SetupEnd> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Before `DefaultPlugins`: the theme's files from the base folders alone, for there is no profile yet.
///
/// # Errors
/// A base folder is missing or cannot be read.
pub fn add_source(app: &mut App) -> Result {
    let [framework, game] = mw_mods::base_folders()?;
    let files = Vfs::builder().mount(ui_theme::source(None)).mount(DirSource::scan("framework", framework)?).mount(DirSource::scan("game", game)?);
    ui_theme::add_source(app, Arc::new(files.build()));
    Ok(())
}

fn screens() -> UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI kinds register once");
    let source = db.add_source(mw_mods::BUILTIN, &[]);
    match mw_base::GAME.read(SCREENS_FILE).map_err(|e| e.to_string()).and_then(|text| apply_record_file(&mut db, source, &text, RecordFormat::Ron).map_err(|e| e.to_string())) {
        Ok(outcome) => outcome.errors.iter().for_each(|e| warn!("{SCREENS_FILE}: {e:?}")),
        Err(e) => warn!("{SCREENS_FILE}: {e}"),
    }
    UiRegistry::build(&db).0
}

/// After `DefaultPlugins`: the screen over `run`, in the game's `strings`. The app exits when the player leaves it, and says how.
pub fn add(app: &mut App, run: SetupRun, strings: UiLocalizer) -> SetupEnded {
    let ended = SetupEnded::default();
    let (db, faults) = mw_mods::read_base_records();
    for fault in faults {
        warn!("{fault}");
    }
    app.add_plugins((EnhancedInputPlugin, TunablesPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin, SetupPlugin))
        .insert_resource(UiRegistryRes(screens()))
        .insert_resource(strings)
        .insert_resource(SetupDriver::new(run))
        .insert_resource(ended.clone());
    ui_theme::add(app, &db);
    let values = sf_tunables_bevy::presets::mod_values(&db);
    let values = values.iter().map(|(name, value, owner)| (name.as_str(), value, owner.as_str()));
    // Most are the game's systems', which are not here.
    let _ = sf_tunables::presets::apply_mod_values(&mut app.world_mut().resource_mut::<Tunables>(), values);
    app.add_systems(Startup, open).add_systems(Update, end);
    ended
}

fn open(mut commands: Commands, registry: Res<UiRegistryRes>, mut stack: ResMut<ScreenStackRes>) {
    commands.spawn((UiScreenRoot(SCREEN.into()), SetupScreen::default()));
    if let Err(e) = stack.0.push(&registry.0, SCREEN) {
        warn!("{SCREENS_FILE}: {e}");
    }
}

fn end(mut events: MessageReader<SetupEvent>, driver: Res<SetupDriver>, ended: Res<SetupEnded>, mut exit: MessageWriter<AppExit>) {
    for event in events.read() {
        let end = match event {
            SetupEvent::Finished { .. } => SetupEnd::Start(driver.run().folders().get(FOLDER_STEP).map(PathBuf::from)),
            SetupEvent::Quit => SetupEnd::Quit,
        };
        ended.0.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert(end);
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
#[path = "setup_app_tests.rs"]
mod tests;
