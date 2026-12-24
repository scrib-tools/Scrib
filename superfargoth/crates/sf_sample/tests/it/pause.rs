//! The engine's pause menu (`sf_menu_bevy`) over the sample's files: a mod's entries, and every way out of a game.

use bevy::app::AppExit;
use bevy::window::WindowCloseRequested;
use sf_app_bevy::AppPhase;
use sf_save_bevy::{SaveConfig, SaveGate};
use sf_ui_bevy::Toasts;
use sf_ui_screens::{PauseChoice, PauseMenuEvent, PauseMenuScreen};

use super::save::{files, yard};
use super::*;

impl Run {
    fn listed(&mut self) -> Vec<PauseChoice> {
        let world = self.app.world_mut();
        world.query::<&PauseMenuScreen>().single(world).expect("the pause menu").model.choices()
    }

    fn close_window(&mut self) {
        let window = self.player;
        self.app.world_mut().write_message(WindowCloseRequested { window });
    }

    /// The message of the end lives two frames.
    fn ends(&mut self) -> bool {
        (0..10).any(|_| {
            self.frames(1);
            self.app.should_exit() == Some(AppExit::Success)
        })
    }

    fn says(&self, words: &str) -> bool {
        self.app.world().resource::<Toasts>().queue().visible().iter().any(|t| t.text == words)
    }
}

/// One more entry, another place, one less: a mod's file. A word nobody knows is left out, and the rest stands.
#[test]
fn a_mods_file_says_what_the_pause_menu_lists() {
    let folder = tempfile::tempdir().expect("a folder");
    let file = |path: &str, text: &str| {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        std::fs::write(path, text).expect("a file");
    };
    file("mod.toml", "id = \"teapots\"\nname = \"Teapots\"\nversion = \"1.0.0\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/\"]\n");
    let rows = r#"[
        define(kind: "ui.menu_entry", id: "teapots.journal", value: (menu: "pause", entry: "journal", order: 15)),
        define(kind: "ui.menu_entry", id: "teapots.pour", value: (menu: "pause", entry: "pour", order: 16)),
        define(kind: "ui.menu_entry", id: "teapots.elsewhere", value: (menu: "teapot", entry: "rest", order: 1)),
        patch(kind: "ui.menu_entry", id: "pause.quit", set: { "order": 85 }),
        delete(kind: "ui.menu_entry", id: "pause.save"),
    ]"#;
    file("assets/records/teapots.ron", rows);
    let saves = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_home(saves.path(), Content::load_mod(folder.path(), "start").expect("the mod loads"));
    run.tap(KeyCode::Escape);
    let there = run.listed();
    assert_eq!(there, [PauseChoice::Resume, PauseChoice::Journal, PauseChoice::Load, PauseChoice::Quit, PauseChoice::Options, PauseChoice::MainMenu]);
}

/// The menu's Quit and the window's button: the game waits for its save, and says so.
#[test]
fn every_way_out_saves_first_and_says_so() {
    for by_window in [false, true] {
        let folder = tempfile::tempdir().expect("a folder");
        let mut run = Run::at_home(folder.path(), yard(&[]));
        run.app.world_mut().resource_mut::<SaveGate>().block("held");
        if by_window {
            run.close_window();
        } else {
            let screen = run.player;
            run.app.world_mut().write_message(PauseMenuEvent { screen, choice: PauseChoice::Quit });
        }
        run.frames(5);
        assert!(run.app.should_exit().is_none() && run.says("Saving..."), "by the window: {by_window}");
        run.app.world_mut().resource_mut::<SaveGate>().unblock("held");
        assert!(run.ends());
        assert_eq!(files(folder.path()).len(), 1);
    }
}

#[test]
fn a_window_closes_without_a_save_where_there_is_no_game() {
    // No saves at all.
    let mut run = Run::new(yard(&[]));
    run.close_window();
    assert!(run.ends());
    // Behind the main menu, and behind the loading screen before it.
    for loading in [false, true] {
        let folder = tempfile::tempdir().expect("a folder");
        let held = |app: &mut App| {
            let pending = sf_diag_bevy::PendingDraws::default();
            pending.store(sf_diag_bevy::PendingSample { waiting: 8, ..default() });
            app.insert_resource(pending).init_resource::<sf_world_bevy::RevealGate>();
        };
        let mut run = Run::made(yard(&[]), Some(folder.path()), true, held, |game| if loading { game.with_loading() } else { game });
        run.app.world_mut().resource_mut::<SaveConfig>().background = false;
        run.frames(10);
        assert_eq!(run.phase(), if loading { AppPhase::Loading } else { AppPhase::Frontend });
        run.close_window();
        assert!(run.ends(), "loading: {loading}");
        assert!(files(folder.path()).is_empty(), "loading: {loading}");
    }
}
