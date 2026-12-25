//! The main menu, the pause menu and the list of saves: the engine's screens (`sf_ui_screens`) and phases (`sf_app_bevy`). In
//! `Frontend` the level stands still behind the menu and nothing can be saved; a new game or a finished load is `InGame`. A new
//! game is the engine's baseline (`sf_save_bevy::baseline`): what the sections held at the start, applied as a load.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::{NextState, OnEnter, in_state};
use sf_save_bevy::sf_save::{SaveReason, SlotEntry, list_worlds, newest_first};
use sf_save_bevy::{
    LeaveEvent, LeaveRequest, LeaveTo, LoadDone, LoadRequest, LoadSource, SaveConfig, SaveGate, SaveIdentity, SaveRequest, SaveSession, SaveStorage, VerifyDone, VerifyRequest,
    abandon_session, apply_baseline, leaving_saves,
};
use sf_ui::{FluentArgs, Layer, PHASE_FRONTEND, PHASE_IN_GAME};
use sf_ui_bevy::{ScreenStackRes, Toasts, UiAction, UiActionEvent, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::open_options::open_options;
use sf_ui_screens::{
    MainMenuEntry, MainMenuEvent, MainMenuModel, MainMenuScreen, PauseChoice, PauseEntry, PauseMenuEvent, PauseMenuModel, PauseMenuScreen, SaveEntryView, SaveLoadChoice,
    SaveLoadEvent, SaveLoadMode, SaveLoadModel, SaveLoadScreen, ScreenLabels, ScreenSystems,
};

use crate::death::alive;
use crate::hud::HUD;
use crate::search::{Games, Searched};
use crate::{people, usable};

/// The records of the screens this module fills.
const MAIN: &str = "main_menu"; // content: code (the screen this module fills)
const PAUSE: &str = "pause"; // content: code (the screen this module fills)
const SAVES: &str = "saveload"; // content: code (the screen this module fills)

/// The main menu's entries; their words are `menu-<entry>`.
const CONTINUE: &str = "continue"; // content: code (the entry this module carries out)
const NEW: &str = "new"; // content: code (as above)
const LOAD: &str = "load"; // content: code (as above)
const OPTIONS: &str = "options"; // content: code (as above)
const QUIT: &str = "quit"; // content: code (as above)

/// The newest save of any playthrough that loads.
const NEWEST: LoadSource = LoadSource::Newest(None);

/// Why nothing can be saved behind the main menu.
const NO_GAME: &str = "no game is running";

/// Needs the engine's screens and phases.
pub(crate) fn add(app: &mut App) {
    // Without saves there is no main menu, but a pause.
    app.add_message::<LoadRequest>().add_message::<SaveRequest>().add_message::<LeaveRequest>().add_message::<VerifyRequest>();
    app.add_systems(Startup, words).add_systems(Update, (pause.run_if(alive), paused).chain().before(ScreenSystems::Spawn).run_if(in_state(AppPhase::InGame)));
    if !app.world().contains_resource::<SaveSession>() {
        return;
    }
    app.add_systems(OnEnter(AppPhase::Frontend), front_end)
        .add_systems(OnEnter(AppPhase::InGame), |mut gate: ResMut<SaveGate>| gate.start_game(NO_GAME))
        .add_systems(Update, (chosen, offer, begin).before(ScreenSystems::Spawn).run_if(in_state(AppPhase::Frontend)))
        .add_systems(Update, (picked, leave).before(ScreenSystems::Spawn))
        .add_systems(Update, questions.before(ScreenSystems::Spawn).run_if(any_with_component::<PauseMenuScreen>));
}

fn words(strings: Res<UiLocalizer>, mut labels: ResMut<ScreenLabels>) {
    let l = &mut *labels;
    for (label, key) in [
        (&mut l.main_confirm_quit, "menu-confirm-quit"),
        (&mut l.pause_title, "pause-title"),
        (&mut l.resume, "pause-resume"),
        (&mut l.pause_save, "pause-save"),
        (&mut l.pause_load, "menu-load"),
        (&mut l.options, "menu-options"),
        (&mut l.main_menu, "pause-main-menu"),
        (&mut l.quit, "menu-quit"),
        (&mut l.load_title, "menu-load"),
        (&mut l.no_saves, "load-none"),
        (&mut l.yes, "yes"),
        (&mut l.no, "no"),
    ] {
        if let Some(words) = strings.0.text(key) {
            *label = words;
        }
    }
}

/// Opens a screen on the ones that are open.
#[derive(SystemParam)]
struct Screens<'w, 's> {
    commands: Commands<'w, 's>,
    stack: ResMut<'w, ScreenStackRes>,
    registry: Res<'w, UiRegistryRes>,
}

impl Screens<'_, '_> {
    fn open(&mut self, id: &str, screen: impl Bundle) {
        match self.stack.0.push(&self.registry.0, id) {
            Ok(_) => _ = self.commands.spawn((UiScreenRoot(id.into()), screen)),
            Err(e) => error!("no screen {id}: {e}"),
        }
    }
}

/// This level's saves, newest first; the damaged ones, whose level nobody knows, too.
#[derive(SystemParam)]
struct Folder<'w> {
    storage: Res<'w, SaveStorage>,
    config: Res<'w, SaveConfig>,
    identity: Res<'w, SaveIdentity>,
    strings: Res<'w, UiLocalizer>,
}

/// The files behind the rows of a list, by the row's id.
#[derive(Component)]
struct Files(Vec<(String, PathBuf)>);

impl Folder<'_> {
    fn saves(&self) -> Vec<SlotEntry> {
        let fs = &*self.storage.0;
        let mut all = newest_first(fs, list_worlds(fs, &self.config.root, self.config.mode).into_iter().map(|(_, dir)| dir));
        all.retain(|e| e.meta.as_ref().map_or(true, |m| m.content_id == self.identity.content_id));
        all
    }

    fn words(&self, key: &str) -> String {
        self.strings.0.text(key).unwrap_or_else(|| key.to_owned())
    }

    fn list(&self) -> (SaveLoadModel, Files) {
        let saves = self.saves();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
        let row = |(before, save): (usize, &SlotEntry)| {
            let kind = match save.reason {
                SaveReason::Quick => "save-kind-quick",
                SaveReason::Exit => "save-kind-exit",
                _ => "save-kind-manual",
            };
            let order = u64::try_from(saves.len() - before).unwrap_or_default();
            let mut row = SaveEntryView::new(save.path.to_string_lossy(), order, self.words(kind));
            row.damaged = save.meta.is_err();
            if let Ok(meta) = &save.meta {
                let ago = (now - save.written).max(0) / 60;
                let (unit, ago) = if ago < 60 { ("minutes", ago) } else if ago < 24 * 60 { ("hours", ago / 60) } else { ("days", ago / (24 * 60)) };
                let mut args = FluentArgs::new();
                args.set("played", meta.play_time_ms / 60_000);
                args.set("ago", ago);
                row.subtitle = self.strings.0.format(&format!("save-about-{unit}"), Some(&args)).into_owned();
            }
            row
        };
        let entries = saves.iter().enumerate().map(row).collect();
        let files = saves.iter().map(|s| (s.path.to_string_lossy().into_owned(), s.path.clone())).collect();
        (SaveLoadModel { mode: SaveLoadMode::Load, entries, can_delete: true, pictures: false, new_name: String::new() }, Files(files))
    }
}

/// The game is over: its window gives way to the menu, whose entries come once the saves were looked at.
fn front_end(mut screens: Screens, mut gate: ResMut<SaveGate>, mut verify: MessageWriter<VerifyRequest>) {
    gate.end_game(NO_GAME);
    screens.commands.queue(abandon_session);
    screens.stack.0.close(HUD);
    screens.stack.0.clear(Layer::Menu);
    screens.open(MAIN, MainMenuScreen::default());
    verify.write(VerifyRequest(NEWEST));
}

/// Continue is there with a save that loads, Load with any.
fn offer(mut done: MessageReader<VerifyDone>, folder: Folder, mut menus: Query<&mut MainMenuScreen>) {
    let Some(loads) = done.read().filter(|d| d.source == NEWEST).last().map(|d| d.result.is_ok()) else { return };
    let there = [(CONTINUE, loads), (NEW, true), (LOAD, !folder.saves().is_empty()), (OPTIONS, true), (QUIT, true)];
    let entries = there.into_iter().filter(|(_, there)| *there).map(|(id, _)| MainMenuEntry::new(id, folder.words(&format!("menu-{id}"))));
    let model = MainMenuModel { title_text: folder.words("menu-title"), ..MainMenuModel::new(entries).with_quit(QUIT) };
    for mut menu in menus.iter_mut().filter(|m| m.model != model) {
        // A new one: the first entry has the focus.
        *menu = MainMenuScreen::new(model.clone());
    }
}

fn chosen(mut choices: MessageReader<MainMenuEvent>, mut screens: Screens, folder: Folder, mut loads: MessageWriter<LoadRequest>, mut exit: MessageWriter<AppExit>) {
    for event in choices.read() {
        match event.id.as_str() {
            CONTINUE => _ = loads.write(LoadRequest(NEWEST)),
            NEW => screens.commands.queue(new_game),
            LOAD => screens.open(SAVES, saves(&folder)),
            OPTIONS => screens.commands.run_system_cached_with(open_options, PHASE_FRONTEND),
            QUIT => _ = exit.write(AppExit::Success),
            other => warn!("main menu: no entry {other}"),
        }
    }
}

fn saves(folder: &Folder) -> impl Bundle + use<> {
    let (model, files) = folder.list();
    (SaveLoadScreen::new(model), files)
}

/// The level as at the first start, and a playthrough of its own for the saves.
fn new_game(world: &mut World) {
    // A load asked for just before must not end in this game.
    abandon_session(world);
    let seed = world.resource_mut::<Games>().next();
    if let Err(e) = apply_baseline(world) {
        error!("no new game: {e}");
        return;
    }
    // The baseline's number is that of the first game.
    world.resource_mut::<Searched>().seed = seed;
    // What no save holds.
    let left = [world.run_system_cached(usable::rest), world.run_system_cached(people::turn_back)];
    for e in left.into_iter().filter_map(Result::err) {
        error!("new game: {e}");
    }
    world.resource_mut::<NextState<AppPhase>>().set(AppPhase::InGame);
}

/// A finished load is a game.
fn begin(mut done: MessageReader<LoadDone>, mut phase: ResMut<NextState<AppPhase>>) {
    if done.read().any(|d| d.0.is_ok()) {
        phase.set(AppPhase::InGame);
    }
}

/// The engine hands the key to the topmost screen: it is the HUD's while no window is open.
fn pause(mut actions: MessageReader<UiActionEvent>, saves: Option<Res<SaveSession>>, mut screens: Screens) {
    if !actions.read().any(|a| a.action == UiAction::OpenMenu && a.screen.as_str() == HUD) || screens.stack.0.top(Layer::Menu).is_some() {
        return;
    }
    let all = [PauseChoice::Resume, PauseChoice::Save, PauseChoice::Load, PauseChoice::Options, PauseChoice::MainMenu, PauseChoice::Quit];
    let needs_none = |c: &PauseChoice| matches!(c, PauseChoice::Resume | PauseChoice::Options | PauseChoice::Quit);
    let entries = all.into_iter().filter(|c| saves.is_some() || needs_none(c)).map(PauseEntry::new).collect();
    screens.open(PAUSE, PauseMenuScreen::new(PauseMenuModel { entries, aside: Vec::new() }));
}

fn paused(
    mut choices: MessageReader<PauseMenuEvent>,
    saves_there: Option<Res<SaveSession>>,
    mut commands: Commands,
    mut save: MessageWriter<SaveRequest>,
    mut leave: MessageWriter<LeaveRequest>,
    mut exit: MessageWriter<AppExit>,
) {
    for event in choices.read() {
        match event.choice {
            PauseChoice::Save => _ = save.write(SaveRequest::slot(SaveReason::Manual)),
            PauseChoice::Load => commands.run_system_cached(|mut screens: Screens, folder: Folder| screens.open(SAVES, saves(&folder))),
            PauseChoice::Options => commands.run_system_cached_with(open_options, PHASE_IN_GAME),
            PauseChoice::MainMenu => _ = leave.write(LeaveRequest(LeaveTo::FrontEnd)),
            PauseChoice::Quit if saves_there.is_some() => _ = leave.write(LeaveRequest(LeaveTo::Desktop)),
            PauseChoice::Quit => _ = exit.write(AppExit::Success),
            // Resume has closed the menu; the others are not listed.
            _ => {}
        }
    }
}

/// The engine has saved the game that is left, or says why not.
fn leave(mut events: MessageReader<LeaveEvent>, mut phase: ResMut<NextState<AppPhase>>, strings: Res<UiLocalizer>, mut toasts: ResMut<Toasts>) {
    for event in events.read() {
        match event {
            LeaveEvent::Go { to: LeaveTo::FrontEnd, .. } => phase.set(AppPhase::Frontend),
            LeaveEvent::Failed { .. } => _ = toasts.push(strings.0.text("leave-again").unwrap_or_default()),
            _ => {}
        }
    }
}

/// A row of the list was chosen.
fn picked(
    mut choices: MessageReader<SaveLoadEvent>,
    folder: Folder,
    mut lists: Query<(&mut SaveLoadScreen, &mut Files)>,
    mut loads: MessageWriter<LoadRequest>,
    mut verify: MessageWriter<VerifyRequest>,
) {
    for event in choices.read() {
        let Ok((mut screen, mut files)) = lists.get_mut(event.screen) else { continue };
        let file = |id: &String| files.0.iter().find(|(i, _)| i == id).map(|(_, path)| path.clone());
        match &event.choice {
            SaveLoadChoice::Load(id) => _ = file(id).map(|path| loads.write(LoadRequest::path(path))),
            SaveLoadChoice::Delete(id) => {
                if let Some(Err(e)) = file(id).map(|path| folder.storage.0.remove(&path)) {
                    error!("the save is not deleted: {e}");
                }
                (screen.model, *files) = folder.list();
                verify.write(VerifyRequest(NEWEST));
            }
            _ => {}
        }
    }
}

/// What leaving does with the game: it is saved (`save.on_exit`), or not.
fn questions(world: &mut World) {
    let key = if leaving_saves(world) { "pause-leave-saves" } else { "pause-leave-loses" };
    let Some(words) = world.resource::<UiLocalizer>().0.text(key) else { return };
    let mut labels = world.resource_mut::<ScreenLabels>();
    if labels.confirm_quit != words {
        (labels.confirm_main_menu, labels.confirm_quit) = (words.clone(), words);
    }
}
