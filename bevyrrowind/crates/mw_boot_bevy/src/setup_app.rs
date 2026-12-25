//! The setup screen's own small app (`bevyrrowind/docs/specs/setup.md`): the framework's screen under the game's theme, words and records,
//! before any of the game's data is there. The binary brings the window ([`add_source`], `DefaultPlugins`, [`add`], a camera). With
//! [`add_page`] in place of [`add`] it is the start page, over the same work and the player's mods.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};

use bevy_app::{App, AppExit, Plugin, Startup, Update};
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use bevy_log::warn;
use mw_install::MorrowindInstall;
use sf_tunables_bevy::overrides::OverrideSet;
use sf_tunables_bevy::{Tunables, TunablesAppExt, TunablesPlugin};
use sf_ui::setup::{Folders, SetupPlan, SetupRun};
use sf_ui_bevy::{ScreenStackRes, SfUiPlugin, UiLocalizer, UiRegistryRes, UiScreenRoot, UiTextPlugin};
use sf_ui_screens::{InstalledMods, LegendShown, SetupDriver, SetupEvent, SetupPlugin, SetupScreen, SfScreensPlugin, StartDriver, StartEnd, StartModHost, StartPage, StartRunPlugin};
use sf_vfs::{DirSource, Vfs};

use crate::first_start::{FOLDER_STEP, values_over};
use crate::mods::{self, Selection};
use crate::{Result, ui_screens, ui_theme};

/// The screen's record (`records/screens.ron`).
const SCREEN: &str = "setup";
/// The start page's.
const START_SCREEN: &str = "start";
/// What stands over the start page.
const TITLE: &str = "Bevyrrowind";
/// The content file no Morrowind runs without: no mod of the player's.
const GAME_FILE: &str = "Morrowind.esm";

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

/// After `DefaultPlugins`: the screen over `run`, in the game's `strings`. The app exits when the player leaves it, and says how.
pub fn add(app: &mut App, run: SetupRun, strings: UiLocalizer) -> SetupEnded {
    app.insert_resource(SetupDriver::new(run)).add_systems(Startup, open).add_systems(Update, end);
    under(app, SetupPlugin, strings, &[])
}

/// As [`add`], but the start page, with the mods of the profile this start selected ([`mods::select`]). It is there at once: `plan` is
/// looked at and the mods are read off the frame. `own`: the player's values for tunables; those of the game's systems do nothing here.
pub fn add_page(app: &mut App, plan: SetupPlan, strings: UiLocalizer, version: &str, own: &[OverrideSet]) -> SetupEnded {
    page_over(app, plan, mods::selection(), strings, version, own)
}

fn page_over(app: &mut App, plan: SetupPlan, selection: Selection, strings: UiLocalizer, version: &str, own: &[OverrideSet]) -> SetupEnded {
    let no_game = strings.0.text("start-mods-no-game").unwrap_or_default();
    let driver = StartDriver::new(SetupRun::start_looking(plan), mod_host(selection, no_game), TITLE, version);
    app.insert_resource(driver).add_systems(Startup, open_page).add_systems(Update, end_page);
    under(app, StartRunPlugin, strings, own)
}

/// What both screens stand on; `plugin` has the systems of one.
fn under(app: &mut App, plugin: impl Plugin, strings: UiLocalizer, own: &[OverrideSet]) -> SetupEnded {
    let ended = SetupEnded::default();
    let (db, faults) = mw_mods::read_base_records();
    for fault in faults {
        warn!("{fault}");
    }
    app.add_plugins((EnhancedInputPlugin, TunablesPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin, plugin))
        .insert_resource(UiRegistryRes(ui_screens::screens()))
        .insert_resource(strings)
        .insert_resource(ended.clone());
    ui_theme::add(app, &db);
    // The line of keys, as in the game: without it the mouse has no way back.
    let _ = app.add_tunable(&sf_ui::legend::ENABLED).bind_resource(|s: &mut LegendShown, v| s.0 = v);
    values_over(&mut app.world_mut().resource_mut::<Tunables>(), &db, own);
    ended
}

/// The mods of the page: those of `selection`'s user folder, in its profile. None: there is no user folder.
fn mod_host(selection: Selection, no_game: String) -> Option<StartModHost> {
    let user = mw_mods::UserDirs::detect(selection.user_data.as_deref())?;
    let install = move |folders: &Folders| {
        let folder = folders.get(FOLDER_STEP).ok_or_else(|| no_game.clone())?;
        MorrowindInstall::open(folder).map_err(|e| e.to_string())
    };
    let (game, into, selected) = (install.clone(), user.mods(), user.mods());
    let add = move |folders: &Folders, folder: &Path| {
        let adapter = mw_mods::MwAdapter::new(game(folders)?, Vec::new());
        sf_mods::add_mods(folder, &into, &[&adapter]).map_err(|e| e.to_string())
    };
    let read = move |folders: &Folders| {
        let install = install(folders)?;
        // An archive put into the mods folder by hand is unpacked beside itself, once.
        let refused = sf_mods::add_archives(&selected, &[&mw_mods::MwAdapter::new(install.clone(), Vec::new())]);
        for words in &refused {
            warn!("mods folder: {words}");
        }
        let read = mods::open_as(&install, false, &selection, None).map_err(|e| e.to_string())?;
        Ok(InstalledMods { repo: read.repo, profile: read.profile, refused })
    };
    let game_file = mw_records::mod_id_for(GAME_FILE).expect("a mod's id");
    // The player's own values are a folder beside the mods, which every start takes in by itself: no row, for its switch would do nothing.
    let own = sf_mods::ModId::new(mods::MY_TUNABLES).expect("a mod's id");
    Some(StartModHost {
        folder: user.mods(),
        profiles: user.profiles(),
        fixed: vec![mw_mods::builtin_id(), mw_mods::data_id(), mw_mods::weather_id(), game_file, own],
        read: Arc::new(read),
        add: Arc::new(add),
        show: Some(Arc::new(show)),
    })
}

/// Opens a folder in the system's file window.
fn show(folder: &Path) -> std::result::Result<(), String> {
    let program = if cfg!(windows) { "explorer" } else { "xdg-open" };
    // Not waited for: Windows' own answers with a failure when it worked.
    Command::new(program).arg(folder).spawn().map(drop).map_err(|e| format!("{program}: {e}"))
}

fn open(commands: Commands, registry: Res<UiRegistryRes>, stack: ResMut<ScreenStackRes>) {
    push(commands, &registry, stack, SCREEN, SetupScreen::default());
}

fn open_page(commands: Commands, registry: Res<UiRegistryRes>, stack: ResMut<ScreenStackRes>) {
    push(commands, &registry, stack, START_SCREEN, StartPage::default());
}

fn push(mut commands: Commands, registry: &UiRegistryRes, mut stack: ResMut<ScreenStackRes>, id: &str, screen: impl Component) {
    commands.spawn((UiScreenRoot(id.into()), screen));
    if let Err(e) = stack.0.push(&registry.0, id) {
        warn!("screen {id}: {e}");
    }
}

fn end(mut events: MessageReader<SetupEvent>, driver: Res<SetupDriver>, ended: Res<SetupEnded>, mut exit: MessageWriter<AppExit>) {
    for event in events.read() {
        let end = match event {
            SetupEvent::Finished { .. } => start_with(driver.run()),
            SetupEvent::Quit => SetupEnd::Quit,
        };
        leave(&ended, &mut exit, end);
    }
}

fn end_page(mut events: MessageReader<StartEnd>, driver: Res<StartDriver>, ended: Res<SetupEnded>, mut exit: MessageWriter<AppExit>) {
    for event in events.read() {
        let end = match event {
            StartEnd::Play => start_with(driver.run()),
            StartEnd::Quit => SetupEnd::Quit,
        };
        leave(&ended, &mut exit, end);
    }
}

fn start_with(run: &SetupRun) -> SetupEnd {
    SetupEnd::Start(run.folders().get(FOLDER_STEP).map(PathBuf::from))
}

fn leave(ended: &SetupEnded, exit: &mut MessageWriter<AppExit>, end: SetupEnd) {
    ended.0.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert(end);
    exit.write(AppExit::Success);
}

#[cfg(test)]
#[path = "setup_app_tests.rs"]
mod tests;
