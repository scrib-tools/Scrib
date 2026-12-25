//! The main (title) menu of a release start (ROADMAP 2.2, visual check MM-1): the stock
//! `sf_ui_screens` main menu in the front end, with **no world** behind it (menus.md "App
//! phases", `phase.rs`).
//!
//! - **Open**: on entering `AppPhase::Frontend` when `ExteriorOptions::start_in_main_menu` is set
//!   (running `bevyrrowind` with no subcommand). Dev runs (`view`, `scene`) never open it.
//! - **New game** asks who the player is first (`mw_rpg_bevy::chargen_screen` over the menu; Back returns to it), unless the
//!   content has no creation flow or says `skip`. The confirmed character replaces the baseline's.
//! - **Leaving**: a new game restores the new-game baseline (`sf_save_bevy::apply_baseline`,
//!   captured on the first `Frontend` entry), closes the menu and enters `Loading` (the world
//!   builds at the new-game start). Continue, or a save chosen in the save/load screen, closes
//!   the menus and enters `Loading` with a [`LoadingSave`]: the world builds at the save's place
//!   (`phase.rs`), and a failed load comes back here. Should the menu close any other way in
//!   the front end, the world loads too (never a front end without a menu).
//! - **Pause**: the "`main_menu`" record declares `pause = "WhileOpen"`, so the virtual clock is
//!   paused while it is open (`pause_menu.rs` `pause_time`, the pause menu's mechanism) and the
//!   player's controls pause through the Menu-layer seam; the HUD hides under Menu screens.
//! - **Entries**, in Morrowind's order (`OpenMW` `apps/openmw/mwgui/mainmenu.cpp`, commit
//!   675146bd: return/new game/save/load/options/credits/exit): Continue, New game, Load,
//!   Options, Quit. Continue and Load are listed only while a single-player save of any world
//!   exists (`OpenMW` hides `loadgame` rather than disabling it), and Continue says which one it opens
//!   (`menu_saves.rs`, off the frame). No Credits (no credits screen yet).
//! - **Look** (`ui.main_menu.look`, the option "Main menu style"): classic or modern, one menu, two presentations
//!   (`sf_ui_screens` `MainMenuLook`, `theme.css` `.classic` / `.modern`). A change applies at once ([`follow_look`]).
//! - **Name**: the modern look writes the game's name over the entries, from the content's Fluent file (`main-menu-title`),
//!   so the menu is whole without any picture.
//! - **Art**, in the classic look only (in the modern one every entry is text; `OpenMW`'s `ImageButton`): New game, Load, Options and Quit show
//!   `textures/menu_<newgame|loadgame|options|exitgame>.dds` with `_over` and `_pressed` instead
//!   of their labels when all three files are in the VFS (else the label, never an empty entry);
//!   Continue (ours, no art) stays text. The version text (`Bevyrrowind <version>`) sits
//!   bottom-right; the theme sheet sizes and places both (`theme.css` "main menu").
//!   Continue takes the newest save of any reason (`OpenMW`'s "return" does the same) that loads, checked before the
//!   world is built ([`continue_checked`]); Load opens the save/load screen in Load mode
//!   over the menu (`mw_saves_bevy::menu`; its Back pops it, back to the menu), whose Load
//!   choices come back as `LoadChosen` while the front end holds `DeferLoads`. New game closes the
//!   menu and play begins; Options opens the options screen on top as the pause menu does
//!   ([`crate::pause_menu::open_options`]); Quit asks (the screen), then exits.
//!   Labels come from the builtin mod's Fluent file (`main-menu-<id>`).
//! - **Backdrop**: `menu_backdrop.rs`.

use bevy::prelude::*;
use mw_game_core::player::HOST_KEY;
use mw_rpg_bevy::chargen_screen::{self, ChargenConfirmed, OpenChargen};
use mw_rpg_bevy::stats::MwStats;
use mw_saves_bevy::menu::{DeferLoads, LoadChosen};
use mw_saves_bevy::{OpenSaveLoad, SAVELOAD};
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::{NextState, OnEnter, OnExit, in_state};
use sf_save_bevy::{LoadSource, SaveConfig, SaveStorage, VerifyDone, VerifyRequest};

use crate::menu_saves::{MenuSaves, Offer, follow_saves};
use crate::phase::LoadingSave;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::MainMenuLook;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot, UiSettingsStore};
use sf_ui_screens::{MainMenuEntry, MainMenuEvent, MainMenuImages, MainMenuModel, MainMenuScreen, SaveLoadMode, ScreenSystems};
use sf_vfs::{Vfs, VfsPath};

/// The main menu's screen id.
pub const MAIN_MENU: &str = "main_menu";

/// Entry ids (also the Fluent keys' suffixes).
pub const CONTINUE: &str = "continue";
pub const NEW_GAME: &str = "new";
pub const LOAD: &str = "load";
pub const OPTIONS: &str = "options";
pub const QUIT: &str = "quit";

/// The Fluent message with the game's name.
const TITLE: &str = "main-menu-title";

/// The start has a front end, so a game can go back to it; dev runs have none.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct FrontEnd;

/// The player's look of the menu, bound to `ui.main_menu.look`.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look(pub MainMenuLook);

/// After `pause_menu::add` and the app phases (`phase.rs`). `open`: the release start, whose
/// front end shows the menu.
pub fn add(app: &mut App, open: bool) {
    if !open {
        return;
    }
    if !app.world().contains_resource::<UiRegistryRes>() {
        return;
    }
    // Load's screen and its choices (the save menu and `pause_menu` register them too).
    app.add_message::<OpenSaveLoad>().add_message::<LoadChosen>();
    app.add_message::<VerifyRequest>().add_message::<VerifyDone>().init_resource::<ContinuePending>();
    app.add_message::<OpenChargen>().add_message::<ChargenConfirmed>();
    app.insert_resource(FrontEnd).init_resource::<Look>();
    let _ = app.add_tunable(&sf_ui::MAIN_MENU_LOOK).bind_resource(|l: &mut Look, v| l.0 = MainMenuLook::from_id(v));
    crate::menu_backdrop::add(app);
    crate::menu_saves::add(app);
    // The new-game baseline: the content's pristine state, before any world exists (New game), with whom and what the
    // skipped character generation hides: no frame may have run yet.
    // The save/load screen over the front end hands its Load choices back (`load_chosen`).
    app.add_systems(OnEnter(AppPhase::Frontend), (
        mw_rpg_bevy::dialogue::sync_overlay.run_if(resource_exists::<mw_rpg_bevy::dialogue::Rpg>),
        sf_save_bevy::capture_baseline,
        open_main_menu,
        defer_loads,
    ).chain())
        .add_systems(OnExit(AppPhase::Frontend), |mut commands: Commands| commands.remove_resource::<DeferLoads>())
        .add_systems(
            Update,
            (
                (host_main_menu, start_confirmed, load_chosen, continue_checked, follow_look, follow_saves).chain().run_if(in_state(AppPhase::Frontend)),
                leave_without_menu.run_if(in_state(AppPhase::Frontend)),
            )
                .chain()
                .after(ScreenSystems::Input)
                .before(crate::pause_menu::pause_time),
        );
}

/// Continue's search: the newest save that loads.
pub(crate) const CONTINUE_FROM: LoadSource = LoadSource::Newest(None);

/// Continue was the player's last choice and its check has not answered yet: any other choice takes it back.
#[derive(Resource, Default)]
struct ContinuePending(bool);

/// Continue's check is done (`host_main_menu` asked): the world builds at the save it found, or the menu stays; either way
/// the player is told what does not load. Nothing when the player chose something else meanwhile.
fn continue_checked(
    mut commands: Commands,
    mut done: MessageReader<VerifyDone>,
    mut pending: ResMut<ContinuePending>,
    mut stack: ResMut<ScreenStackRes>,
    mut phase: ResMut<NextState<AppPhase>>,
    (localizer, calendar): (Option<Res<UiLocalizer>>, Option<Res<sf_calendar::CalendarView>>),
    mut toasts: Option<ResMut<sf_ui_bevy::Toasts>>,
) {
    for done in done.read().filter(|d| d.source == CONTINUE_FROM) {
        if !std::mem::take(&mut pending.0) || !matches!(*phase, NextState::Unchanged) {
            continue;
        }
        let (l, cal) = (localizer.as_ref().map(|l| &l.0), calendar.as_deref());
        let told = match &done.result {
            Ok(found) => {
                info!("main menu: continue from {}", found.path.display());
                load_save(&mut commands, &mut stack, &mut phase, found.path.clone());
                mw_saves_bevy::menu::fell_back(l, cal, &found.passed_over, &found.meta)
            }
            Err(e) => {
                warn!("main menu: nothing to continue: {e}");
                Some(mw_saves_bevy::menu::load_failed(l, cal, e, false))
            }
        };
        if let (Some(toasts), Some(told)) = (toasts.as_mut(), told) {
            toasts.push(told);
        }
    }
}

/// `OpenMW`'s art id of an entry (`mainmenu.cpp` `updateMenu`); Continue has none.
fn art_id(id: &str) -> Option<&'static str> {
    match id {
        NEW_GAME => Some("newgame"),
        LOAD => Some("loadgame"),
        OPTIONS => Some("options"),
        QUIT => Some("exitgame"),
        _ => None,
    }
}

/// On the menu's root: the entries' art, each entry's three images loaded only when all three
/// files are in the VFS (a missing one leaves the entry its label).
#[derive(Component, Clone, Debug, Default)]
pub(crate) struct MenuArt(Vec<(&'static str, MainMenuImages)>);

impl MenuArt {
    /// What `look` shows: the classic one pictures, the modern one text.
    fn of(look: MainMenuLook, vfs: Option<&mw_assets::SharedVfs>, assets: Option<&AssetServer>) -> Self {
        match (look, vfs, assets) {
            (MainMenuLook::Classic, Some(vfs), Some(assets)) => Self::find(&vfs.0, assets),
            _ => Self::default(),
        }
    }

    fn find(vfs: &Vfs, assets: &AssetServer) -> Self {
        let entries = [NEW_GAME, LOAD, OPTIONS, QUIT].into_iter().filter_map(|id| {
            let art = art_id(id)?;
            let paths = ["", "_over", "_pressed"].map(|state| format!("textures/menu_{art}{state}.dds"));
            if !paths.iter().all(|p| exists(vfs, p)) {
                info!("main menu: no art for {id} (textures/menu_{art}*.dds), the label shows");
                return None;
            }
            let [normal, over, pressed] = paths.map(|p| assets.load(p));
            Some((id, MainMenuImages::new(normal, over, pressed)))
        });
        Self(entries.collect())
    }

    fn get(&self, id: &str) -> Option<MainMenuImages> {
        self.0.iter().find(|(i, _)| *i == id).map(|(_, images)| images.clone())
    }
}

/// The menu's model: the entries in `OpenMW`'s title order, labels localized (English
/// fallbacks), Continue and Load as `saves` offers them, art where `art` has it; the game's name as `look` has it; the version.
pub(crate) fn model(look: MainMenuLook, localizer: Option<&UiLocalizer>, saves: &Offer, art: &MenuArt) -> MainMenuModel {
    let label = |id: &str, fallback: &str| {
        let key = format!("main-menu-{id}");
        match localizer {
            Some(l) if l.0.has(&key) => l.0.format(&key, None).into_owned(),
            _ => fallback.to_owned(),
        }
    };
    let entry = |id: &str, fallback: &str| MainMenuEntry::new(id, label(id, fallback)).images(art.get(id));
    let mut entries = Vec::with_capacity(5);
    if let Offer::Saves { line, picture } = saves {
        entries.push(entry(CONTINUE, "Continue").detail(line).picture(picture.clone()));
    }
    if *saves != Offer::Waiting {
        entries.push(entry(NEW_GAME, "New Game"));
        if matches!(saves, Offer::Saves { .. }) {
            entries.push(entry(LOAD, "Load Game"));
        }
        entries.extend([entry(OPTIONS, "Options"), entry(QUIT, "Quit")]);
    }
    let mut model = MainMenuModel::new(entries).with_quit(QUIT);
    model.title_text = name(look, localizer);
    model.version = format!("Bevyrrowind {}", env!("CARGO_PKG_VERSION"));
    model
}

/// The game's name over the entries, the content's own words (`main-menu-title`): in the modern look only, the classic one
/// has it in its picture. A content without the message shows none.
fn name(look: MainMenuLook, localizer: Option<&UiLocalizer>) -> String {
    match localizer {
        Some(l) if look == MainMenuLook::Modern && l.0.has(TITLE) => l.0.format(TITLE, None).into_owned(),
        _ => String::new(),
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn open_main_menu(
    mut commands: Commands,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    localizer: Option<Res<UiLocalizer>>,
    (storage, config): (Option<Res<SaveStorage>>, Option<Res<SaveConfig>>),
    (vfs, assets): (Option<Res<mw_assets::SharedVfs>>, Option<Res<AssetServer>>),
    look: Res<Look>,
) {
    let saves = MenuSaves::new(look.0, storage.as_deref(), config.as_deref());
    let art = MenuArt::of(look.0, vfs.as_deref(), assets.as_deref());
    let screen = MainMenuScreen::new(model(look.0, localizer.as_deref(), &saves.offer(None, None), &art)).with_look(look.0);
    spawn_menu(&mut commands, screen, art, saves);
    if let Err(e) = stack.0.push(&registry.0, MAIN_MENU) {
        warn!("main menu: {e:?}");
    }
}

/// The menu's root and its background.
fn spawn_menu(commands: &mut Commands, screen: MainMenuScreen, art: MenuArt, saves: MenuSaves) {
    let root = commands.spawn((UiScreenRoot(MAIN_MENU.into()), screen, art, saves)).id();
    crate::menu_backdrop::spawn(commands, root);
}

/// Another look chosen while the menu is open (in the options over it): a new root with the same screen, saves and focus, so
/// nothing of the old look's styling is left on a part.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow_look(
    mut commands: Commands,
    look: Res<Look>,
    localizer: Option<Res<UiLocalizer>>,
    (vfs, assets): (Option<Res<mw_assets::SharedVfs>>, Option<Res<AssetServer>>),
    mut menus: Query<(Entity, &MainMenuScreen, &mut MenuSaves)>,
) {
    for (root, screen, mut saves) in &mut menus {
        if screen.look() == look.0 {
            continue;
        }
        info!("main menu: the {} look", look.0.id());
        let art = MenuArt::of(look.0, vfs.as_deref(), assets.as_deref());
        let mut screen = screen.clone().with_look(look.0);
        screen.model.title_text = name(look.0, localizer.as_deref());
        for entry in &mut screen.model.entries {
            entry.images = art.get(&entry.id);
        }
        let saves = std::mem::take(&mut *saves);
        commands.entity(root).despawn();
        spawn_menu(&mut commands, screen, art, saves);
    }
}

/// `Morrowind.ini`'s `[Movies]` names (ui-adapter.md "Menus and front end"), read by the app
/// from the install (`None`: no ini, or the key absent or blank). Bare file names under `video/`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuMovies {
    /// `Options Menu=`: the menu backdrop video (vanilla `mw_menu.bik`).
    pub options_menu: Option<String>,
    /// `Company Logo=` (vanilla `bethesda logo.bik`), the first intro video.
    pub company_logo: Option<String>,
    /// `Morrowind Logo=` (vanilla `mw_logo.bik`), the second intro video.
    pub morrowind_logo: Option<String>,
    /// `New Game=` (vanilla `mw_intro.bik`), played for New game.
    pub new_game: Option<String>,
}

impl MenuMovies {
    /// From a `[Movies] key` lookup (the app passes `MorrowindIni::get` for section `Movies`).
    pub fn from_ini<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Self {
        let value = |key| get(key).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        Self {
            options_menu: value("Options Menu"),
            company_logo: value("Company Logo"),
            morrowind_logo: value("Morrowind Logo"),
            new_game: value("New Game"),
        }
    }
}

fn exists(vfs: &Vfs, path: &str) -> bool {
    VfsPath::new(path).is_ok_and(|p| vfs.contains(&p))
}

/// The menu's choices (the screen never closes itself). Quit has asked already.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn host_main_menu(
    mut commands: Commands,
    mut choices: MessageReader<MainMenuEvent>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    store: Option<Res<UiSettingsStore>>,
    localizer: Option<Res<UiLocalizer>>,
    (mut verify, mut pending): (MessageWriter<VerifyRequest>, ResMut<ContinuePending>),
    mut phase: ResMut<NextState<AppPhase>>,
    stats: Option<Res<MwStats>>,
    mut open_chargen: MessageWriter<OpenChargen>,
    mut open_saves: MessageWriter<OpenSaveLoad>,
    mut exit: MessageWriter<AppExit>,
) {
    for event in choices.read() {
        pending.0 = event.id == CONTINUE;
        match event.id.as_str() {
            CONTINUE => {
                verify.write(VerifyRequest(CONTINUE_FROM));
            }
            NEW_GAME => {
                if chargen_screen::available(stats.as_deref()) {
                    open_chargen.write(OpenChargen { new_game: true, show: None });
                } else {
                    start_new_game(&mut commands, &mut stack, &mut phase, None);
                }
            }
            LOAD => {
                info!("main menu: load (the save list over the menu)");
                open_saves.write(OpenSaveLoad(SaveLoadMode::Load));
            }
            OPTIONS => crate::pause_menu::open_options(&mut commands, &mut stack, &registry, store.as_deref(), localizer.as_deref(), sf_ui::PHASE_FRONTEND),
            QUIT => {
                info!("main menu: quit");
                exit.write(AppExit::Success);
            }
            other => warn!("main menu: unknown entry {other}"),
        }
    }
}

/// Pristine game state and a new save session through the load path (menus.md "App phases"): after Main menu from a
/// game, its state would carry on otherwise. Then the player as `character` (`None`: the baseline's); a class of
/// their own is made after the baseline, which empties the list of made records.
fn start_new_game(commands: &mut Commands, stack: &mut ScreenStackRes, phase: &mut NextState<AppPhase>, character: Option<ChargenConfirmed>) {
    commands.queue(move |world: &mut World| {
        match sf_save_bevy::apply_baseline(world) {
            Ok(()) => info!("main menu: new game from baseline"),
            Err(e) => error!("main menu: new game: the baseline did not apply: {e}"),
        }
        lift_console_switches(world);
        mw_rpg_bevy::dialogue::start_calendar(world);
        if let Some(c) = character
            && let Err(e) = mw_rpg_bevy::chargen_made::become_new(world, HOST_KEY, c.identity, c.made.as_ref())
        {
            error!("main menu: new game: the character did not apply: {e}");
        }
        mw_rpg_bevy::chargen::give_start(world);
    });
    stack.0.close(MAIN_MENU);
    phase.set(AppPhase::Loading);
}

/// The console's `ai.run off` and `god on` belong to the last game (host state, in no save section): a new one starts
/// with people who think and a player who can be hurt. Said whatever is so now: a word no tick has heard yet (the console
/// over the main menu) comes before this one, and the last counts.
fn lift_console_switches(world: &mut World) {
    use sf_stats_bevy::{KeepHealth, sf_stats::StatOwner};
    if world.contains_resource::<Messages<sf_ai_bevy::RunAi>>() {
        world.write_message(sf_ai_bevy::RunAi(true));
    }
    if world.contains_resource::<Messages<KeepHealth>>() {
        world.write_message(KeepHealth { owner: StatOwner::Player(HOST_KEY), on: false });
    }
}

/// The creation screen's confirmed character starts the new game.
fn start_confirmed(mut commands: Commands, mut confirmed: MessageReader<ChargenConfirmed>, mut stack: ResMut<ScreenStackRes>, mut phase: ResMut<NextState<AppPhase>>) {
    if let Some(c) = confirmed.read().filter(|c| c.new_game).last() {
        start_new_game(&mut commands, &mut stack, &mut phase, Some(c.clone()));
    }
}

/// The front end never stands without its menu: closed some other way (a screen clearing the
/// Menu layer), the world loads as for New game.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn leave_without_menu(stack: Res<ScreenStackRes>, mut phase: ResMut<NextState<AppPhase>>) {
    if !stack.0.is_open(MAIN_MENU) && matches!(*phase, NextState::Unchanged) {
        warn!("main menu: closed in the front end; loading the world");
        phase.set(AppPhase::Loading);
    }
}

/// Leaves the front end to load `path`: the menus close, `Loading` builds the world at the
/// save's place ([`LoadingSave`], `phase.rs`).
fn load_save(commands: &mut Commands, stack: &mut ScreenStackRes, phase: &mut NextState<AppPhase>, path: std::path::PathBuf) {
    commands.insert_resource(LoadingSave::new(path));
    stack.0.close(SAVELOAD);
    stack.0.close(MAIN_MENU);
    phase.set(AppPhase::Loading);
}

/// The front end's save/load screen hands its Load choices here (no world to load into yet).
fn defer_loads(mut commands: Commands) {
    commands.insert_resource(DeferLoads);
}

/// A save chosen in the save/load screen over the menu: load it (the first, should two come).
fn load_chosen(
    mut commands: Commands,
    mut chosen: MessageReader<LoadChosen>,
    mut stack: ResMut<ScreenStackRes>,
    mut phase: ResMut<NextState<AppPhase>>,
) {
    let Some(LoadChosen(path)) = chosen.read().next().cloned() else { return };
    chosen.clear();
    if !matches!(*phase, NextState::Unchanged) {
        return;
    }
    info!("main menu: load {}", path.display());
    load_save(&mut commands, &mut stack, &mut phase, path);
}

#[cfg(test)]
pub(crate) mod tests {
    //! Headless, on the pause menu's test app (`pause_menu.rs` tests).
    use std::path::PathBuf;

    use bevy::ecs::message::Messages;
    use sf_app_bevy::AppPhasePlugin;
    use sf_app_bevy::bevy_state::prelude::State;
    use sf_save_bevy::sf_save::SaveReason;
    use sf_save_bevy::{LoadDone, SaveDone, SaveRequest, SfSavePlugin};
    use sf_ui_screens::{MainMenuParts, SaveLoadScreen};

    use super::*;
    use crate::pause_menu::tests::{app_with, app_with_first, frames, open, paused, roots, tap};
    use crate::pause_menu::{HUD, OPTIONS as OPTIONS_SCREEN, PAUSE};

    /// The files of the finished loads.
    #[derive(Resource, Default)]
    struct Loads(Vec<PathBuf>);

    fn record_loads(mut done: MessageReader<LoadDone>, mut loads: ResMut<Loads>) {
        loads.0.extend(done.read().filter_map(|d| d.0.as_ref().ok().map(|r| r.path.clone())));
    }

    fn release() -> App {
        app_with(|app| {
            app.add_plugins(AppPhasePlugin::default());
            add(app, true);
        })
    }

    fn phase(app: &App) -> AppPhase {
        *app.world().resource::<State<AppPhase>>().get()
    }

    pub(crate) fn menu(app: &mut App) -> MainMenuScreen {
        let mut q = app.world_mut().query::<&MainMenuScreen>();
        q.single(app.world()).expect("one main menu").clone()
    }

    #[test]
    fn release_start_opens_the_menu_paused_and_new_game_plays() {
        let mut app = release();
        assert!(open(&app, MAIN_MENU) && open(&app, HUD), "the menu over the HUD screen");
        assert_eq!(roots(&mut app, MAIN_MENU), 1);
        assert!(paused(&app), "the game is paused under the menu");
        let screen = menu(&mut app);
        assert_eq!(screen.model.ids(), [NEW_GAME, OPTIONS, QUIT], "no save plugin, no saves: no Continue or Load");
        assert_eq!(screen.model.entry(NEW_GAME).map(|e| e.label.as_str()), Some("New Game"), "the Fluent string");

        // Esc is the menu's Back: nothing at the top level, and no pause menu over it.
        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, MAIN_MENU) && !open(&app, PAUSE) && paused(&app));

        // Focus starts on New game (the first entry); confirm.
        tap(&mut app, KeyCode::Enter);
        assert!(!open(&app, MAIN_MENU), "New game closes the menu");
        assert_eq!(roots(&mut app, MAIN_MENU), 0);
        assert!(!paused(&app), "play begins");
        assert_eq!(phase(&app), AppPhase::Loading, "New game builds the world");
        assert!(app.should_exit().is_none());

        // Play: Esc is the pause menu now.
        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, PAUSE) && paused(&app));
    }

    /// What the console switched off for the last game is not the new one's.
    #[test]
    fn a_new_game_thinks_and_can_be_hurt_again() {
        use bevy::app::{FixedPreUpdate, FixedUpdate};
        use sf_stats_bevy::{HealthKeepers, KeepHealth, SfStatsPlugin, sf_stats::StatOwner};
        let player = StatOwner::Player(HOST_KEY);
        let mut app = app_with(|app| {
            app.add_plugins(AppPhasePlugin::default());
            if !app.is_plugin_added::<SfStatsPlugin>() {
                app.add_plugins(SfStatsPlugin);
            }
            if !app.world().contains_resource::<sf_ai_bevy::AiThinking>() {
                sf_ai_bevy::think::add(app);
            }
            add(app, true);
        });
        let switches = |app: &App| (app.world().resource::<sf_ai_bevy::AiThinking>().0, app.world().resource::<HealthKeepers>().contains(player));
        let tick = |app: &mut App| {
            app.world_mut().run_schedule(FixedPreUpdate);
            app.world_mut().run_schedule(FixedUpdate);
        };
        app.world_mut().write_message(sf_ai_bevy::RunAi(false));
        app.world_mut().write_message(KeepHealth { owner: player, on: true });
        tick(&mut app);
        assert_eq!(switches(&app), (false, true), "as `tai` and `tgm` leave them");
        // Said again over the menu, heard by no tick yet.
        app.world_mut().write_message(sf_ai_bevy::RunAi(false));
        app.world_mut().write_message(KeepHealth { owner: player, on: true });
        choose(&mut app, NEW_GAME);
        frames(&mut app, 2);
        tick(&mut app);
        assert_eq!(switches(&app), (true, false));
    }

    #[test]
    fn options_open_on_top_and_quit_exits_after_yes() {
        let mut app = release();
        // New game -> (no Load without saves) -> Options.
        tap(&mut app, KeyCode::ArrowDown);
        tap(&mut app, KeyCode::Enter);
        assert!(open(&app, OPTIONS_SCREEN) && open(&app, MAIN_MENU), "options over the menu");
        assert_eq!(roots(&mut app, OPTIONS_SCREEN), 1);
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, OPTIONS_SCREEN) && open(&app, MAIN_MENU) && paused(&app));
        assert_eq!(roots(&mut app, OPTIONS_SCREEN), 0);

        // Options -> Quit; it asks (No focused); left to Yes; confirm.
        tap(&mut app, KeyCode::ArrowDown);
        tap(&mut app, KeyCode::Enter);
        assert!(app.should_exit().is_none(), "Quit asks first");
        tap(&mut app, KeyCode::ArrowLeft);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }

    /// Each load request as it went out: its file, whether a streaming burst was armed then, and
    /// how often streaming had driven so far.
    #[derive(Resource, Default)]
    struct Requests(Vec<(PathBuf, bool, u32)>);

    #[allow(clippy::needless_pass_by_value)] // system parameters
    fn record_requests(
        mut requests: MessageReader<sf_save_bevy::LoadRequest>,
        streaming: Res<sf_world_bevy::Streaming>,
        runs: Res<DriveRuns>,
        mut seen: ResMut<Requests>,
    ) {
        for request in requests.read() {
            if let LoadSource::Path(path) = &request.0 {
                seen.0.push((path.clone(), streaming.in_burst(), runs.0));
            }
        }
    }

    /// A release start with the save plugin on `root` (the save/load screen hosted) and the app
    /// phases of `phase.rs` over streaming resources (no streaming plugin: nothing streams, the
    /// `Drive` set only counts its runs).
    fn release_with_saves(root: &std::path::Path) -> App {
        release_with(root, |_| {})
    }

    /// [`release_with_saves`] and `extra`, added before the app finishes.
    pub(crate) fn release_with(root: &std::path::Path, extra: impl FnOnce(&mut App)) -> App {
        let config = SaveConfig { root: root.to_path_buf(), background: false, ..default() };
        app_with(|app| {
            app.add_plugins(SfSavePlugin { config })
                .insert_resource(sf_world_bevy::WorldOverlay::default())
                .insert_resource(sf_sky_bevy::GameClock::default())
                .insert_resource(sf_world_bevy::Streaming::new(sf_world_bevy::StreamingConfig::default()))
                .init_resource::<sf_world_bevy::ActiveWorldspace>()
                .init_resource::<sf_world_bevy::FadeTransition>();
            mw_saves_bevy::register(app);
            mw_saves_bevy::menu::add(app);
            crate::phase::add(app, true);
            add(app, true);
            app.init_resource::<Loads>()
                .init_resource::<Requests>()
                .init_resource::<DriveRuns>()
                .add_systems(Update, (record_loads, record_requests.before(sf_world_bevy::StreamingSystems::Drive)))
                .add_systems(
                    Update,
                    (|mut runs: ResMut<DriveRuns>| runs.0 += 1).in_set(sf_world_bevy::StreamingSystems::Drive),
                );
            extra(app);
        })
    }

    /// A new game has hidden whom the skipped character generation's last lines hide, with no frame before the menu.
    #[test]
    fn a_new_game_hides_whom_the_skipped_chargen_hides() {
        use mw_rpg_bevy::dialogue::{GlobalScripts, Rpg};
        use sf_records::RecordId;
        use tes3::esp::{Cell, Dialogue, DialogueInfo, DialogueType2, Npc, Reference};
        const OFFICER: &str = "chargen captain";
        let mut db = sf_records::RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        db.define(src, RecordId::new(OFFICER), Npc { id: OFFICER.into(), ..Default::default() }).unwrap();
        let mut cell = Cell::default();
        cell.references.insert((0, 1), Reference { mast_index: 0, refr_index: 1, id: OFFICER.into(), ..Reference::default() });
        db.define(src, mw_records::keys::exterior((0, 0)), cell).unwrap();
        let dial = Dialogue { id: "duties".into(), dialogue_type: DialogueType2::Topic, ..Dialogue::default() };
        let mut info = DialogueInfo { id: "d1".into(), speaker_id: OFFICER.into(), script_text: "Disable".into(), ..DialogueInfo::default() };
        info.data.speaker_rank = -1;
        info.data.player_rank = -1;
        db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
        db.define(src, RecordId::new("duties"), dial).unwrap();
        let mut rpg = Rpg::new(std::sync::Arc::new(db)).unwrap();
        let scripts = GlobalScripts::new_game(&mut rpg);
        rpg.skip_chargen();

        let root = temp_root("chargen-hides");
        let mut app = release_with(&root, |app| {
            app.insert_resource(scripts).insert_resource(rpg);
        });
        let officer = mw_world::ids::placement_id("test", 1);
        let hidden = |app: &App| app.world().resource::<sf_world_bevy::WorldOverlay>().0.read().unwrap().is_disabled(officer);
        assert!(hidden(&app));
        // A game played and left, as after Main menu from the pause menu.
        app.world().resource::<sf_world_bevy::WorldOverlay>().0.write().unwrap().set_disabled(officer, false);
        choose(&mut app, NEW_GAME);
        frames(&mut app, 2);
        assert_eq!(phase(&app), AppPhase::Loading);
        assert!(hidden(&app));
        let _ = std::fs::remove_dir_all(&root);
    }

    fn fade_secs(app: &App) -> f32 {
        app.world().resource::<sf_world_bevy::FadeTransition>().fade_secs
    }

    /// A quicksave, then a manual save (the newest: Continue takes any reason, quickload only
    /// quicksaves), written by an earlier run into `root`. Returns (quick, manual) files.
    pub(crate) fn earlier_run(root: &std::path::Path) -> (PathBuf, PathBuf) {
        let mut app = App::new();
        app.add_plugins(SfSavePlugin { config: SaveConfig { root: root.to_path_buf(), background: false, ..default() } })
            .insert_resource(sf_world_bevy::WorldOverlay::default())
            .insert_resource(sf_sky_bevy::GameClock::default());
        mw_saves_bevy::register(&mut app);
        let mut save = |request: SaveRequest| {
            app.world_mut().write_message(request);
            app.update();
            let done: Vec<_> = app.world_mut().resource_mut::<Messages<SaveDone>>().drain().collect();
            done[0].0.as_ref().expect("saved").path.clone()
        };
        let quick = save(SaveRequest::quick());
        let manual = save(SaveRequest::slot(SaveReason::Manual));
        (quick, manual)
    }

    pub(crate) fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("bw-main-menu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    pub(crate) fn choose(app: &mut App, id: &str) {
        let mut q = app.world_mut().query_filtered::<Entity, With<MainMenuScreen>>();
        let screen = q.single(app.world()).expect("one main menu");
        app.world_mut().write_message(MainMenuEvent { screen, id: id.into() });
    }

    #[test]
    fn no_saves_hide_continue_and_load() {
        let root = temp_root("empty");
        let mut app = release_with_saves(&root);
        let screen = menu(&mut app);
        assert_eq!(screen.model.ids(), [NEW_GAME, OPTIONS, QUIT], "hidden, not disabled (OpenMW)");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// F3: Continue builds the world at the save's place: the load request goes out on entering
    /// `Loading`, before streaming has driven or a burst is armed at the new-game start; once the
    /// load has placed the player, streaming runs and the start burst is armed there.
    #[test]
    fn continue_loads_the_newest_save_before_streaming_starts() {
        let root = temp_root("continue");
        let (quick, manual) = earlier_run(&root);
        assert!(quick.is_file() && manual.is_file());
        let mut app = release_with_saves(&root);
        assert_eq!(phase(&app), AppPhase::Frontend);
        let screen = menu(&mut app);
        assert_eq!(screen.model.ids(), [CONTINUE, NEW_GAME, LOAD, OPTIONS, QUIT], "OpenMW order, Continue first");
        assert!(open(&app, MAIN_MENU) && paused(&app));
        assert_eq!(app.world().resource::<DriveRuns>().0, 0, "no streaming in the front end");

        // Focus starts on Continue now; confirm: the newest save of any reason.
        tap(&mut app, KeyCode::Enter);
        frames(&mut app, 3);
        assert_eq!(phase(&app), AppPhase::Loading);
        assert_eq!(
            app.world().resource::<Requests>().0,
            [(manual.clone(), false, 0)],
            "one request, sent before any burst or streaming at the new-game start"
        );
        assert_eq!(app.world().resource::<Loads>().0, [manual], "the manual save, newer than the quicksave");
        assert!(app.world().get_resource::<LoadingSave>().is_none(), "placed");
        assert!(!open(&app, MAIN_MENU) && !paused(&app), "the menu closes, play runs");
        assert_eq!(roots(&mut app, MAIN_MENU), 0);
        assert!(app.world().resource::<DriveRuns>().0 > 0, "streaming runs once placed");
        // No worldspace in the reduced app: the burst `phase.rs` arms never ends without the
        // streaming plugin, so the app stays in Loading.
        assert!(app.world().resource::<sf_world_bevy::Streaming>().in_burst(), "the start burst is armed");
        assert!((fade_secs(&app) - sf_world_bevy::FadeTransition::default().fade_secs).abs() < f32::EPSILON, "the fade-out restored");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// F3: a load that fails (here a corrupt file) returns to the front end and its menu, with
    /// no world kept and streaming never started.
    #[test]
    fn a_failed_load_returns_to_the_main_menu() {
        let root = temp_root("corrupt");
        let (_, manual) = earlier_run(&root);
        let mut app = release_with_saves(&root);
        choose(&mut app, CONTINUE);
        frames(&mut app, 2);
        assert_eq!(app.world().get_resource::<LoadingSave>().map(LoadingSave::path), Some(manual.as_path()));
        // Corrupted after the choice, before the load reads it.
        std::fs::write(&manual, b"not a save").expect("overwrite the save");
        frames(&mut app, 5);
        assert_eq!(app.world().resource::<Requests>().0, [(manual, false, 0)]);
        assert!(app.world().resource::<Loads>().0.is_empty(), "nothing loaded");
        assert_eq!(phase(&app), AppPhase::Frontend, "back to the front end");
        assert!(app.world().get_resource::<LoadingSave>().is_none());
        assert!(open(&app, MAIN_MENU) && paused(&app), "the main menu again");
        assert_eq!(roots(&mut app, MAIN_MENU), 1);
        assert_eq!(app.world().resource::<DriveRuns>().0, 0, "streaming never ran");
        assert!(!app.world().resource::<sf_world_bevy::Streaming>().in_burst());
        assert!((fade_secs(&app) - sf_world_bevy::FadeTransition::default().fade_secs).abs() < f32::EPSILON, "the fade-out restored");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The newest save is damaged: Continue builds the world at the one before it and says so. With both damaged the menu
    /// stays, says so, and both files are still there.
    #[test]
    fn continue_goes_past_a_damaged_save_and_never_dead_ends() {
        let root = temp_root("damaged");
        let (quick, manual) = earlier_run(&root);
        let toasts = |app: &App| app.world().resource::<sf_ui_bevy::Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect::<Vec<_>>();
        std::fs::write(&manual, b"not a save").expect("damage the save");
        let mut app = release_with_saves(&root);
        choose(&mut app, CONTINUE);
        frames(&mut app, 4);
        assert_eq!(app.world().resource::<Requests>().0, [(quick.clone(), false, 0)], "the good one, never the damaged one");
        assert_eq!(app.world().resource::<Loads>().0, std::slice::from_ref(&quick));
        assert!(toasts(&app).iter().any(|t| t.starts_with("Your newest save is damaged")), "{:?}", toasts(&app));

        std::fs::write(&quick, b"not a save").expect("damage the save");
        let mut app = release_with_saves(&root);
        assert_eq!(menu(&mut app).model.ids(), [CONTINUE, NEW_GAME, LOAD, OPTIONS, QUIT], "files exist: still offered");
        choose(&mut app, CONTINUE);
        frames(&mut app, 4);
        assert_eq!(phase(&app), AppPhase::Frontend, "no world was built");
        assert!(open(&app, MAIN_MENU) && app.world().resource::<Requests>().0.is_empty());
        assert!(toasts(&app).iter().any(|t| t.starts_with("None of your saves")), "{:?}", toasts(&app));
        assert!(quick.is_file() && manual.is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Continue still reads the saves when the player chooses something else: its late answer starts nothing under the
    /// screen that is open now, and Continue asked again works.
    #[test]
    fn a_late_continue_answer_does_nothing_over_another_screen() {
        #[derive(Resource, Default)]
        struct Answers(usize);
        let root = temp_root("late");
        let (_, manual) = earlier_run(&root);
        for (other, screen) in [(NEW_GAME, chargen_screen::CHARGEN), (LOAD, SAVELOAD), (OPTIONS, OPTIONS_SCREEN)] {
            let mut app = release_with(&root, |app| {
                let mut db = std::sync::Arc::into_inner(mw_rpg_bevy::effects::test_records::db(&[])).expect("the only handle");
                let src = db.add_source("test", &[]);
                sf_rpg::chargen::register_kinds(&mut db).expect("the flow kind");
                let flow = sf_records::RecordId::new(mw_rpg_bevy::chargen::NEW_GAME_FLOW);
                db.define(src, flow, sf_rpg::chargen::ChargenFlow::default()).expect("a flow");
                mw_rpg_bevy::stats::add(app, Some(std::sync::Arc::new(db)));
                chargen_screen::add(app);
                app.init_resource::<Answers>()
                    .add_systems(First, |mut done: MessageReader<VerifyDone>, mut answers: ResMut<Answers>| answers.0 += done.read().count());
            });
            app.world_mut().resource_mut::<SaveConfig>().background = true;
            // The menu asked for its own line when it opened.
            app.world_mut().resource_mut::<Answers>().0 = 0;
            // Continue's read starts at the end of this frame; the other choice comes before its answer.
            choose(&mut app, CONTINUE);
            frames(&mut app, 1);
            choose(&mut app, other);
            for _ in 0..2_000 {
                frames(&mut app, 1);
                if app.world().resource::<Answers>().0 > 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert_eq!(app.world().resource::<Answers>().0, 1, "{other}: Continue was answered");
            frames(&mut app, 3);
            assert_eq!(phase(&app), AppPhase::Frontend, "{other}: nothing loads");
            assert!(open(&app, screen) && open(&app, MAIN_MENU), "{other}: its screen stays");
            assert!(app.world().resource::<Requests>().0.is_empty());

            app.world_mut().resource_mut::<SaveConfig>().background = false;
            choose(&mut app, CONTINUE);
            frames(&mut app, 4);
            assert_eq!(app.world().resource::<Loads>().0, std::slice::from_ref(&manual), "{other}: asked again");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A class of one's own in a new game after another one: it is made after the last game's records are gone, and the player
    /// has it.
    #[test]
    fn a_new_game_with_a_class_of_ones_own_has_that_one_and_no_older() {
        use mw_rpg_bevy::chargen::PlayerIdentity;
        use mw_rpg_bevy::chargen_made::DRAFT;
        use mw_rpg_bevy::created::{CreatedRecords, get_or_create};
        use mw_rpg_bevy::effects::test_records::{CASTER_RACE, people_db};
        use sf_records::RecordId;
        use tes3::esp::Class;
        let root = temp_root("own-class");
        let class = |name: &str| Class { name: name.into(), ..Class::default() };
        let mut app = release_with(&root, |app| {
            let db = people_db();
            app.insert_resource(mw_rpg_bevy::dialogue::Rpg::new(db.clone()).expect("the talk"));
            mw_rpg_bevy::inventory::add(app, Some(db.clone()));
            mw_rpg_bevy::stats::add(app, Some(db));
        });
        sf_save_bevy::capture_baseline(app.world_mut());
        get_or_create(app.world_mut(), "CLAS", "class", &class("Pebble Counter")).expect("the last game's");
        let identity = PlayerIdentity { name: "Made Up".into(), race: RecordId::new(CASTER_RACE), class: RecordId::new(DRAFT), ..PlayerIdentity::default() };
        app.world_mut().write_message(ChargenConfirmed { identity, new_game: true, made: Some(class("Reed Counter")) });
        frames(&mut app, 2);
        assert_eq!(phase(&app), AppPhase::Loading);
        let made = &app.world().resource::<CreatedRecords>().overlay().created;
        assert_eq!(made.len(), 1, "the last game's is gone");
        let has = &app.world().resource::<PlayerIdentity>().class;
        assert_eq!(*has, made[0].id);
        let known = app.world().resource::<MwStats>().db.get::<Class>(has).map(|c| c.name.clone());
        assert_eq!(known.as_deref(), Some("Reed Counter"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A damaged save chosen by hand: nothing loads until the player takes the good one the screen names; deleted, it is gone.
    #[test]
    fn a_damaged_save_chosen_by_hand_asks_before_loading_another() {
        use sf_ui_screens::{SaveLoadChoice, SaveLoadEvent};
        let root = temp_root("offer");
        let (quick, manual) = earlier_run(&root);
        std::fs::write(&manual, b"not a save").expect("damage the save");
        let mut app = release_with_saves(&root);
        choose(&mut app, LOAD);
        frames(&mut app, 3);
        let screen = app.world_mut().query_filtered::<Entity, With<SaveLoadScreen>>().single(app.world()).expect("save/load screen");
        let list = app.world().resource::<mw_saves_bevy::menu::SaveList>().0.clone();
        let id = |path: &PathBuf| list.iter().find(|(_, p)| *p == path).map(|(id, _)| id.clone()).expect("listed");
        let send = |app: &mut App, choice| {
            app.world_mut().write_message(SaveLoadEvent { screen, choice });
            frames(app, 4);
        };
        send(&mut app, SaveLoadChoice::Load(id(&manual)));
        assert_eq!(phase(&app), AppPhase::Frontend, "asked, not loaded");
        let offered = app.world().get::<SaveLoadScreen>(screen).and_then(|s| s.pending().cloned());
        assert_eq!(offered, Some(SaveLoadChoice::Load(id(&quick))));
        send(&mut app, SaveLoadChoice::Delete(id(&manual)));
        assert!(!manual.exists() && quick.exists());
        send(&mut app, SaveLoadChoice::Load(id(&quick)));
        assert_eq!(app.world().resource::<Loads>().0, [quick]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An overwritten save, damaged: deleted from the list, its good backup takes its place and loads. Deleted again, it is gone.
    #[test]
    fn deleting_a_damaged_save_brings_back_its_good_backup() {
        use sf_save_bevy::sf_save::with_suffix;
        use sf_ui_screens::{SaveLoadChoice, SaveLoadEvent};
        let root = temp_root("backup");
        let (_, manual) = earlier_run(&root);
        let bak = with_suffix(&manual, "bak");
        std::fs::copy(&manual, &bak).expect("the backup an overwrite leaves");
        std::fs::write(&manual, b"not a save").expect("damage the save");
        let mut app = release_with_saves(&root);
        choose(&mut app, LOAD);
        frames(&mut app, 3);
        let screen = app.world_mut().query_filtered::<Entity, With<SaveLoadScreen>>().single(app.world()).expect("save/load screen");
        let row = |app: &App| {
            let id = app.world().resource::<mw_saves_bevy::menu::SaveList>().0.iter().find(|(_, p)| **p == manual).map(|(id, _)| id.clone())?;
            app.world().get::<SaveLoadScreen>(screen)?.model.entry(&id).cloned()
        };
        let delete = |app: &mut App, id: String| {
            app.world_mut().write_message(SaveLoadEvent { screen, choice: SaveLoadChoice::Delete(id) });
            frames(app, 2);
        };
        let damaged = row(&app).expect("listed");
        assert!(damaged.damaged);
        delete(&mut app, damaged.id.clone());
        let restored = row(&app).expect("the backup, under the save's name");
        assert!(!restored.damaged && !bak.exists() && manual.is_file());
        assert!(sf_save_bevy::sf_save::verifies(&sf_save_bevy::sf_save::StdFs, &manual));
        delete(&mut app, restored.id);
        assert!(row(&app).is_none() && !manual.exists() && !bak.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// F3: Load opens the save list over the main menu in the front end; Back returns to the
    /// menu; a save chosen there builds the world at it.
    #[test]
    fn load_opens_the_save_list_over_the_front_end() {
        let root = temp_root("load");
        let (_, manual) = earlier_run(&root);
        let mut app = release_with_saves(&root);

        choose(&mut app, LOAD);
        frames(&mut app, 3);
        assert_eq!(phase(&app), AppPhase::Frontend, "no world for the list");
        assert!(open(&app, SAVELOAD) && open(&app, MAIN_MENU) && paused(&app), "the list over the menu");
        let mut q = app.world_mut().query::<(Entity, &SaveLoadScreen)>();
        let (_, screen) = q.single(app.world()).expect("save/load screen");
        assert_eq!(screen.model.mode, SaveLoadMode::Load);
        assert_eq!(screen.model.entries.len(), 2, "a fresh run lists every world's saves");

        // Back: the main menu again, still in the front end.
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, SAVELOAD) && open(&app, MAIN_MENU) && paused(&app));
        assert_eq!(phase(&app), AppPhase::Frontend);

        // Again, and choose the manual save.
        choose(&mut app, LOAD);
        frames(&mut app, 3);
        let screen = app.world_mut().query_filtered::<Entity, With<SaveLoadScreen>>().single(app.world()).expect("save/load screen");
        let list = &app.world().resource::<mw_saves_bevy::menu::SaveList>().0;
        let id = list.iter().find(|(_, path)| **path == manual).map(|(id, _)| id.clone()).expect("the manual save listed");
        app.world_mut().write_message(sf_ui_screens::SaveLoadEvent { screen, choice: sf_ui_screens::SaveLoadChoice::Load(id) });
        frames(&mut app, 4);
        assert_eq!(phase(&app), AppPhase::Loading);
        assert!(!open(&app, SAVELOAD) && !open(&app, MAIN_MENU) && !paused(&app), "the menus close");
        assert_eq!(app.world().resource::<Requests>().0, [(manual.clone(), false, 0)]);
        assert_eq!(app.world().resource::<Loads>().0, [manual]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Something the world setup spawns (the reduced app has no exterior).
    #[derive(Component)]
    struct WorldProbe;

    #[derive(Resource, Default)]
    struct DriveRuns(u32);

    /// F1: the release start sits in the front end with no world (no setup, no streaming
    /// drive) behind its UI camera; New game builds the world and drops the camera. The
    /// reduced app (no Morrowind install): the phase wiring of `phase.rs` on the menu's test app.
    #[test]
    fn release_front_end_has_no_world_until_new_game() {
        let mut app = app_with(|app| {
            app.insert_resource(sf_world_bevy::Streaming::new(sf_world_bevy::StreamingConfig::default()))
                .init_resource::<sf_world_bevy::ActiveWorldspace>()
                .init_resource::<DriveRuns>()
                .add_systems(OnEnter(sf_app_bevy::WorldAlive), |mut commands: Commands| {
                    commands.spawn(WorldProbe);
                })
                .add_systems(
                    Update,
                    (|mut runs: ResMut<DriveRuns>| runs.0 += 1).in_set(sf_world_bevy::StreamingSystems::Drive),
                );
            crate::phase::add(app, true);
            add(app, true);
        });
        let world = |app: &mut App| app.world_mut().query::<&WorldProbe>().iter(app.world()).count();
        let cameras = |app: &mut App| app.world_mut().query::<&crate::phase::FrontendCamera>().iter(app.world()).count();
        frames(&mut app, 10);
        assert_eq!(phase(&app), AppPhase::Frontend);
        assert!(open(&app, MAIN_MENU));
        assert_eq!(world(&mut app), 0, "no world setup ran");
        assert_eq!(app.world().resource::<DriveRuns>().0, 0, "streaming never ran");
        assert_eq!(cameras(&mut app), 1, "the front end's UI camera");

        choose(&mut app, NEW_GAME);
        frames(&mut app, 3);
        assert!(app.world().get_resource::<State<sf_app_bevy::WorldAlive>>().is_some());
        assert_eq!(world(&mut app), 1, "the world set up once");
        assert!(app.world().resource::<DriveRuns>().0 > 0, "streaming runs");
        assert_eq!(cameras(&mut app), 0, "the front end's camera is gone");
        assert!(!open(&app, MAIN_MENU));
        // No worldspace active: no directory to wait for; the burst it arms never ends without
        // the streaming plugin, so the reduced app stays in Loading.
        assert_eq!(phase(&app), AppPhase::Loading);
        assert!(app.world().resource::<sf_world_bevy::Streaming>().in_burst(), "the start burst is armed");
    }

    fn set_look(app: &mut App, look: &str) {
        use sf_tunables_bevy::{SetBy, Tunables, Value};
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id("ui.main_menu.look").expect("registered");
        tunables.set_noted(id, Value::Str(look.to_owned()), SetBy::User, None).expect("a look");
    }

    /// A release start over an in-memory VFS of `files`.
    fn release_with_vfs(files: &[(&str, &[u8])]) -> App {
        let source = files.iter().fold(sf_vfs::MemSource::new("test"), |s, (path, bytes)| s.with(path, bytes.to_vec()));
        let vfs = std::sync::Arc::new(Vfs::builder().mount(source).build());
        app_with(|app| {
            app.insert_resource(mw_assets::SharedVfs(vfs));
            app.add_plugins(AppPhasePlugin::default());
            add(app, true);
        })
    }

    #[test]
    fn menu_movies_read_the_ini_keys_and_drop_blanks() {
        let ini = |key: &str| match key {
            "Options Menu" => Some(" mw_menu.bik "),
            "Company Logo" => Some("bethesda logo.bik"),
            "Morrowind Logo" => Some("  "),
            _ => None,
        };
        let movies = MenuMovies::from_ini(ini);
        assert_eq!(movies.options_menu.as_deref(), Some("mw_menu.bik"));
        assert_eq!(movies.company_logo.as_deref(), Some("bethesda logo.bik"));
        assert_eq!(movies.morrowind_logo, None, "blank");
        assert_eq!(movies.new_game, None, "absent");
        assert_eq!(MenuMovies::from_ini(|_| None), MenuMovies::default());
    }

    /// The menu under the shipped sheet as the game serves it, through the real cascade, with the shipped fonts. The window is
    /// 1600x1000.
    fn release_with_sheet(look: &str) -> App {
        let framework = sf_vfs::DirSource::scan("framework", concat!(env!("CARGO_MANIFEST_DIR"), "/../../../superfargoth/base")).expect("the framework's files");
        let game = sf_vfs::DirSource::scan("game", concat!(env!("CARGO_MANIFEST_DIR"), "/../../base")).expect("the game's files");
        let vfs = std::sync::Arc::new(Vfs::builder().mount(framework).mount(game).mount(mw_boot_bevy::ui_theme::source(None)).build());
        app_with_first(
            |app| mw_boot_bevy::ui_theme::add_source(app, vfs),
            |app| {
                let db = std::sync::Arc::new(mw_mods::base_record_db());
                // The cascade reads the windows' messages.
                app.add_plugins(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() });
                mw_boot_bevy::ui_theme::add(app, &db);
                // As `quality_presets::apply` does; a value waits for a tunable that is registered later.
                let mut tunables = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
                let _ = mw_environment_bevy::shadow_tunables::apply_mod_records(&mut tunables, &db);
                app.add_plugins(AppPhasePlugin::default());
                add(app, true);
                set_look(app, look);
            },
        )
    }

    fn rect(app: &App, e: Entity) -> Rect {
        let (node, at) = (app.world().get::<ComputedNode>(e).expect("laid out"), app.world().get::<UiGlobalTransform>(e).expect("placed"));
        Rect::from_center_size(at.translation, node.size())
    }

    /// The classic look is laid out as before the modern one came: button pictures of 128x64 with a step of 48 px, centred and
    /// 24 px off the bottom, text entries in the same column, the version in its box at the bottom right; no gradient.
    /// Switched to it from the modern look, nothing of that one stays.
    #[test]
    fn the_shipped_sheet_lays_the_classic_menu_out() {
        for from in ["classic", "modern"] {
            let mut app = release_with_sheet(from);
            set_look(&mut app, "classic");
            frames(&mut app, 2);
            let root = app.world_mut().query_filtered::<Entity, With<MainMenuScreen>>().single(app.world()).expect("one main menu");
            let picture = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
            {
                let mut screen = app.world_mut().get_mut::<MainMenuScreen>(root).expect("the menu");
                let art = MainMenuImages::new(picture.clone(), picture.clone(), picture);
                for id in [OPTIONS, QUIT] {
                    let entry = screen.model.entries.iter_mut().find(|e| e.id == id).expect("listed");
                    entry.images = Some(art.clone());
                }
            }
            let of = |app: &App, id: &str| rect(app, app.world().get::<MainMenuParts>(root).expect("drawn").entry(id).expect("listed"));
            let quit = Rect::new(736.0, 912.0, 864.0, 976.0);
            for _ in 0..1000 {
                app.update();
                if of(&app, QUIT) == quit {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            frames(&mut app, 3);
            assert_eq!(of(&app, QUIT), quit, "{from}");
            assert_eq!(of(&app, OPTIONS), Rect::new(736.0, 864.0, 864.0, 928.0), "{from}: 16 px over the next");
            let new = of(&app, NEW_GAME);
            assert!((new.min.x, new.max.x) == (736.0, 864.0) && (new.max.y - 880.0).abs() < 1.0, "{from}: {new:?}");
            let version = rect(&app, app.world().get::<MainMenuParts>(root).expect("drawn").version());
            assert_eq!(version, Rect::new(1320.0, 950.0, 1600.0, 1000.0), "{from}");
            // A button of the quiet look has a gradient at rest that draws nothing.
            let drawn = |g: &&BackgroundGradient| !g.0.iter().all(|g| matches!(g, bevy::ui::Gradient::Linear(line) if line.stops.iter().all(|s| s.color.alpha() == 0.0)));
            assert_eq!(app.world_mut().query::<&BackgroundGradient>().iter(app.world()).filter(drawn).count(), 0, "{from}");
        }
    }

    /// Every sign of Continue's second line, its middle dots too, comes from the theme's font or the framework's fallback in
    /// the menu itself: no glyph is number 0, the font's box.
    #[test]
    fn continues_line_has_no_missing_sign() {
        use bevy::text::{ComputedTextBlock, FontSource};
        let mut app = release_with_sheet("modern");
        let meta = sf_save_bevy::sf_save::SaveMeta { location_label: "Grey Harbour".into(), play_time_ms: 120_000, ..Default::default() };
        let line = mw_saves_bevy::menu::continue_line(None, None, std::path::Path::new("x"), &meta);
        assert!(line.contains('\u{b7}'), "{line}");
        let root = app.world_mut().query_filtered::<Entity, With<MainMenuScreen>>().single(app.world()).expect("one main menu");
        app.world_mut().get_mut::<MainMenuScreen>(root).expect("the menu").model.entries[0].detail = line;
        frames(&mut app, 2);
        let entry = app.world().get::<MainMenuParts>(root).expect("drawn").entry(NEW_GAME).expect("listed");
        let text = app.world().get::<sf_ui_screens::MainMenuEntryArt>(entry).expect("its parts").detail();
        // (in the theme's font, signs, boxes)
        let drawn = |app: &App| {
            let themed = app.world().get::<TextFont>(text).expect("text").font != FontSource::default();
            let block = app.world().get::<ComputedTextBlock>(text).expect("text").buffer();
            let runs = block.lines().flat_map(|l| l.runs().collect::<Vec<_>>());
            let ids: Vec<u32> = runs.flat_map(|r| r.clusters().flat_map(|c| c.glyphs().map(|g| g.id).collect::<Vec<_>>()).collect::<Vec<_>>()).collect();
            (themed, ids.len(), ids.iter().filter(|id| **id == 0).count())
        };
        for _ in 0..1000 {
            app.update();
            if matches!(drawn(&app), (true, 1.., 0)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("(themed, signs, boxes) = {:?}", drawn(&app));
    }

    /// Keys and the pointer reach every entry in both looks, and each does the same.
    #[test]
    fn every_entry_is_chosen_by_keys_and_pointer_in_both_looks() {
        for look in ["classic", "modern"] {
            let mut app = release();
            set_look(&mut app, look);
            frames(&mut app, 3);
            assert_eq!(menu(&mut app).look().id(), look);
            tap(&mut app, KeyCode::ArrowDown);
            tap(&mut app, KeyCode::Enter);
            frames(&mut app, 2);
            assert!(open(&app, OPTIONS_SCREEN), "{look}: options by keys");
            tap(&mut app, KeyCode::Escape);
            frames(&mut app, 2);
            tap(&mut app, KeyCode::ArrowDown);
            tap(&mut app, KeyCode::Enter);
            assert!(menu(&mut app).asking_quit(), "{look}: quit by keys");
            tap(&mut app, KeyCode::Escape);
            let parts = app.world_mut().query::<&MainMenuParts>().single(app.world()).expect("drawn");
            let (new, options) = (parts.entry(NEW_GAME).expect("listed"), parts.entry(OPTIONS).expect("listed"));
            app.world_mut().trigger(bevy::ui_widgets::Activate { entity: options });
            frames(&mut app, 2);
            assert!(open(&app, OPTIONS_SCREEN), "{look}: options by a click");
            tap(&mut app, KeyCode::Escape);
            frames(&mut app, 2);
            app.world_mut().trigger(bevy::ui_widgets::Activate { entity: new });
            frames(&mut app, 3);
            assert!(!open(&app, MAIN_MENU), "{look}: new game by a click");
        }
    }

    /// The modern look under the shipped sheets (`quiet`): no rule is refused, and the kit's text sizes, the grid's edge and the scrim reach the menu.
    #[test]
    fn the_shipped_sheet_sizes_the_entries_and_draws_the_scrim() {
        use bevy::text::RemSize;
        use bevy::ui::{BackgroundGradient, Gradient};

        let mut app = release_with_sheet("modern");
        let root = app.world_mut().query_filtered::<Entity, With<MainMenuScreen>>().single(app.world()).expect("one main menu");
        let entry = app.world().get::<MainMenuParts>(root).expect("the menu is drawn").entry(NEW_GAME).expect("New game");
        let label = app.world().get::<Children>(entry).expect("its label")[0];
        let font_px = |app: &App| app.world().get::<TextFont>(label).expect("text").font_size.eval(Vec2::new(1600.0, 1000.0), RemSize::default());
        // The sheet loads on the IO pool.
        for _ in 0..1000 {
            app.update();
            if (font_px(&app) - 36.0).abs() < 1e-3 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!((font_px(&app) - 36.0).abs() < 1e-3, "--text-title, not {}", font_px(&app));
        frames(&mut app, 3);

        let node = |e: Entity| app.world().get::<ComputedNode>(e).expect("laid out");
        assert!((node(entry).size().y - 48.0).abs() < 1.0, "an entry is 48 px high: {}", node(entry).size());
        let inset = node(root).padding;
        assert!((inset.min_inset.x - 96.0).abs() < 0.01 && (inset.max_inset.y - 56.0).abs() < 0.01, "the grid's edge, room for the keys: {inset:?}");

        // A long second line wraps in the column; the picture is 42vh of 16:9, clear of the column and of the version text.
        let picture = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
        let line = "A Town With A Long Name, The House Behind The Old Mill \u{b7} Day 24 - 16 Last Seed 7 p.m. \u{b7} Played 12 h 34 min 56 s";
        {
            let mut screen = app.world_mut().get_mut::<MainMenuScreen>(root).expect("the menu");
            let new = screen.model.entries[0].clone().detail(format!("{line} \u{b7} {line}")).picture(Some(picture));
            screen.model.entries[0] = new;
        }
        frames(&mut app, 5);
        let parts = app.world().get::<MainMenuParts>(root).expect("the menu is drawn");
        let detail = app.world().get::<sf_ui_screens::MainMenuEntryArt>(entry).expect("its parts").detail();
        let rect = |e: Entity| rect(&app, e);
        let (shot, column, version, detail) = (rect(parts.picture()), rect(entry), rect(parts.version()), rect(detail));
        assert!((shot.size() - Vec2::new(420.0, 236.25)).abs().max_element() < 1.0, "{shot:?}");
        assert!((shot.max.x - 1504.0).abs() < 1.0 && shot.max.y < version.min.y, "above the version: {shot:?} {version:?}");
        assert!(shot.min.x > column.max.x && detail.max.x <= column.max.x, "beside the column: {shot:?} {column:?} {detail:?}");
        assert!(detail.height() > 40.0 && column.height() > detail.height(), "two lines, inside the entry: {detail:?} {column:?}");

        let mut parts = app.world_mut().query::<(&Name, &BackgroundGradient)>();
        let mut gradient = |name: &str| parts.iter(app.world()).find(|(n, _)| n.as_str() == name).map_or_else(|| panic!("{name}: no gradient"), |(_, g)| g.0.clone());
        let [Gradient::Linear(scrim)] = &gradient("sf-main-menu-scrim")[..] else { panic!("the scrim is one linear gradient") };
        let at = |s: &ColorStop| if let Val::Vh(vh) = s.point { vh } else { panic!("in vh, as the column: {:?}", s.point) };
        let stops: Vec<(f32, f32)> = scrim.stops.iter().map(|s| (at(s), s.color.alpha())).collect();
        assert!(stops[..2].iter().zip([0.0, 69.0]).all(|(s, vh)| (s.0 - vh).abs() < 0.01 && (s.1 - 0.84).abs() < 0.01), "whole under the column: {stops:?}");
        assert!(stops.last().is_some_and(|s| s.1.abs() < 0.01), "{stops:?}");
        // It leaves the column slowly, is steepest on its way and ends slowly: a straight fade shows an edge at its start.
        let slopes: Vec<f32> = stops[1..].windows(2).map(|s| (s[0].1 - s[1].1) / (s[1].0 - s[0].0)).collect();
        let steepest = slopes.iter().copied().fold(0.0, f32::max);
        assert!(slopes.iter().all(|s| *s > 0.0) && slopes[0] < steepest && slopes[slopes.len() - 1] < steepest, "{slopes:?}");
        let issues = &app.world().resource::<sf_ui_css::UiCssReport>().issues;
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn dev_runs_open_no_main_menu() {
        let mut app = app_with(|app| add(app, false));
        assert!(!open(&app, MAIN_MENU) && !paused(&app));
        assert_eq!(roots(&mut app, MAIN_MENU), 0);
    }

    /// The art's asset path of each state, normal, over, pressed.
    fn art_paths(images: &MainMenuImages) -> [String; 3] {
        [&images.normal, &images.over, &images.pressed]
            .map(|h| h.path().map(|p| p.path().to_string_lossy().replace('\\', "/")).unwrap_or_default())
    }

    /// L2: an entry takes `OpenMW`'s art only when all three files exist; else its label.
    #[test]
    fn entries_take_their_art_only_when_all_three_files_exist() {
        let files: &[(&str, &[u8])] = &[
            ("textures/menu_newgame.dds", b"dds"),
            ("textures/menu_newgame_over.dds", b"dds"),
            ("textures/menu_newgame_pressed.dds", b"dds"),
            // Options lacks its pressed image.
            ("textures/menu_options.dds", b"dds"),
            ("textures/menu_options_over.dds", b"dds"),
            ("textures/menu_exitgame.dds", b"dds"),
            ("textures/menu_exitgame_over.dds", b"dds"),
            ("textures/menu_exitgame_pressed.dds", b"dds"),
        ];
        let mut app = release_with_vfs(files);
        // The modern look is text, whatever art there is; back in the classic one the art is.
        set_look(&mut app, "modern");
        frames(&mut app, 2);
        assert!(menu(&mut app).model.entries.iter().all(|e| e.images.is_none()));
        set_look(&mut app, "classic");
        frames(&mut app, 2);
        let screen = menu(&mut app);
        assert_eq!(screen.model.ids(), [NEW_GAME, OPTIONS, QUIT]);
        let images = |id: &str| screen.model.entry(id).and_then(|e| e.images.clone());
        assert_eq!(
            images(NEW_GAME).as_ref().map(art_paths),
            Some(["textures/menu_newgame.dds", "textures/menu_newgame_over.dds", "textures/menu_newgame_pressed.dds"].map(String::from))
        );
        assert_eq!(images(QUIT).as_ref().map(|i| art_paths(i)[0].clone()).as_deref(), Some("textures/menu_exitgame.dds"));
        assert!(images(OPTIONS).is_none(), "a missing file: the label, not an empty entry");
        assert_eq!(screen.model.entry(OPTIONS).map(|e| e.label.as_str()), Some("Options"));
        assert!(screen.model.version.starts_with("Bevyrrowind "), "the version text: {}", screen.model.version);

        // The art the menu found stays with it (Load, listed once saves exist, would take its own).
        let mut q = app.world_mut().query::<&MenuArt>();
        let art = q.single(app.world()).expect("the menu's art");
        let ids: Vec<_> = art.0.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [NEW_GAME, QUIT]);
    }

    /// Without a VFS (or art) every entry shows its label.
    #[test]
    fn without_art_every_entry_is_text() {
        let mut app = release_with_vfs(&[]);
        let screen = menu(&mut app);
        assert!(screen.model.entries.iter().all(|e| e.images.is_none()));
        let saves = model(MainMenuLook::Modern, None, &Offer::Saves { line: String::new(), picture: None }, &MenuArt::default());
        assert_eq!(saves.ids(), [CONTINUE, NEW_GAME, LOAD, OPTIONS, QUIT]);
        assert!(saves.entries.iter().all(|e| e.enabled && e.images.is_none()));
    }
}
