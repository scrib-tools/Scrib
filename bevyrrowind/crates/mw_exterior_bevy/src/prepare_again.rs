//! "Prepare again" in the main menu's options (`bevyrrowind/docs/specs/setup.md`): the action [`ACTION`] of `base/ui/options.ron` ends the
//! game, and the program starts again on the setup screen. Offered only where a start again is the game again: a run without a command.

use bevy::prelude::*;
use mw_boot_bevy::first_start::{Setup, ask_restart};
use sf_ui::SettingsStore;
use sf_ui_bevy::UiSettingsStore;
use sf_ui_screens::{OptionsChange, OptionsEvent, ScreenSystems};

/// The row's record.
pub const ACTION: &str = "setup.again";
/// What its `visible_if` asks for beside the front end's phase.
const TRAIT: &str = "setup";

/// No run offers it but the one [`add`] is called for.
pub(crate) fn not_offered(store: &mut SettingsStore) {
    store.set_trait(TRAIT, false);
}

/// After `pause_menu::add`, which makes the store.
pub(crate) fn add(app: &mut App) {
    if let Some(mut store) = app.world_mut().get_resource_mut::<UiSettingsStore>() {
        store.0.set_trait(TRAIT, true);
    }
    app.add_systems(Update, restart.after(ScreenSystems::Input).run_if(on_message::<OptionsEvent>));
}

/// The player's changes of this visit are kept: the profile is written on the way out (`sf_ui_bevy` `profile.rs`).
fn restart(mut events: MessageReader<OptionsEvent>, mut exit: MessageWriter<AppExit>) {
    if events.read().any(|e| matches!(&e.change, OptionsChange::Activate(key) if key == ACTION)) {
        info!("options: prepare again; the game ends and starts again");
        ask_restart(Setup::Again, None);
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use mw_boot_bevy::first_start::next_start;
    use sf_app_bevy::AppPhasePlugin;
    use sf_ui::records::SettingKind;
    use sf_ui_screens::{OptionsFocus, OptionsScreen, PauseChoice};

    use super::*;
    use crate::main_menu::MAIN_MENU;
    use crate::pause_menu::tests::{app_with, open, pick_entry, tap};
    use crate::pause_menu::{OPTIONS, PAUSE};

    /// The game on its main menu, with its own option rows; `command`: as `scene` or `playtest` starts it.
    fn game(command: bool) -> App {
        let mut app = app_with(|app| {
            app.add_plugins((AppPhasePlugin::default(), sf_tunables_bevy::TunablesPlugin, mw_rpg_bevy::player_options::PlayerOptionsPlugin));
            if !command {
                add(app);
            }
            crate::main_menu::add(app, true);
        });
        app.cleanup();
        app.update();
        assert!(open(&app, MAIN_MENU));
        app
    }

    fn options(app: &mut App) -> OptionsScreen {
        app.world_mut().query::<&OptionsScreen>().single(app.world()).expect("the options are open").clone()
    }

    /// New game, then Options (no saves here).
    fn open_options(app: &mut App) {
        tap(app, KeyCode::ArrowDown);
        tap(app, KeyCode::Enter);
        assert!(open(app, OPTIONS));
    }

    /// By keys alone from the main menu to the row; the program ends, starts again with `--setup again`, and what the player changed
    /// just before is in the profile.
    #[test]
    fn a_player_reaches_it_and_the_next_start_prepares_again() {
        let dir = std::env::temp_dir().join(format!("bw-prepare-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp profiles dir");
        let mut app = game(false);
        app.insert_resource(sf_ui_bevy::UiProfile { profile: sf_mods::Profile::new("test", []), dir: Some(dir.clone()), dirty: false, last_error: None });
        open_options(&mut app);
        let pages = options(&mut app).model.pages.len();
        let here = |app: &mut App| {
            let screen = options(app);
            screen.model.pages[screen.page()].rows.iter().any(|r| r.key == ACTION)
        };
        for _ in 0..pages {
            if !here(&mut app) {
                tap(&mut app, KeyCode::KeyE);
            }
        }
        assert!(here(&mut app), "a page has it");
        tap(&mut app, KeyCode::ArrowRight);
        let row = OptionsFocus::Row(ACTION.into());
        for _ in 0..options(&mut app).model.pages[options(&mut app).page()].rows.len() {
            if *options(&mut app).focus() != row {
                tap(&mut app, KeyCode::ArrowDown);
            }
        }
        let screen = options(&mut app);
        assert_eq!(*screen.focus(), row);
        let words = screen.described().unwrap();
        assert!(!words.label.is_empty() && words.description.as_ref().is_some_and(|d| d.contains("restarts")), "{words:?}");
        assert!(app.should_exit().is_none() && next_start().is_none());

        let changed = sf_mods::Profile::path_in(&dir, "test");
        assert!(!changed.exists());
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Enter);
        for _ in 0..4 {
            if app.should_exit().is_none() {
                app.update();
            }
        }
        assert_eq!(app.should_exit(), Some(AppExit::Success));
        assert!(changed.exists(), "written in the frame that ends the game");
        let args = next_start().expect("it starts again");
        assert_eq!(args[args.len() - 2..], ["--setup", "again"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn neither_a_run_with_a_command_nor_the_pause_menu_offers_it() {
        let mut app = game(true);
        open_options(&mut app);
        assert!(options(&mut app).model.row(ACTION).is_none(), "its start again would be the command's");

        let mut app = game(false);
        open_options(&mut app);
        assert!(options(&mut app).model.row(ACTION).is_some());
        tap(&mut app, KeyCode::Escape);
        tap(&mut app, KeyCode::ArrowUp);
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, PAUSE), "in the game");
        pick_entry(&mut app, PauseChoice::Options);
        assert!(options(&mut app).model.row(ACTION).is_none(), "a game in play has something to lose");
    }

    /// An action nobody reads would be a row that does nothing.
    #[test]
    fn every_action_of_the_game_has_a_reader() {
        let rows = mw_rpg_bevy::player_options::registry();
        let actions: Vec<_> = rows.settings().filter(|d| d.def.kind == SettingKind::Action).map(|d| d.id.as_str()).collect();
        // The key bindings' row: the screen sends `OptionsChange::OpenKeybinds` for it (`sf_ui_screens` `tests.rs`), which `pause_menu.rs` answers.
        assert_eq!(actions, [sf_ui::KEYBINDS_KEY, crate::pause_menu::HUD_LAYOUT, crate::pause_menu::STUCK, ACTION]);
    }
}
