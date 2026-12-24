//! The game itself over an install made up here: no file of the original, only the few names the game asks of any content (its first
//! village, office and bodies). Baked and played by the program as on a player's machine, so what `bevyrrowind playtest` meets there is met here too.

mod install;

use std::path::Path;
use std::process::Command;

/// The real menu, character creation, the bag, a door opened by hand, a save, quit and Continue. Not here yet: the cup in the shop, which
/// gets no prompt although the player looks down at it (cause unknown).
const BEGIN: &str = r#"(
    description: "A new game, the shop, a save in it, quit, Continue",
    start: MainMenu, seed: 1, skill: "careful", dismiss: ["Ok"],
    steps: [
        (do: "wait_for", with: Screen("main_menu"), expect: [Not(Says("main-menu-continue"))], limit: 1200),
        (do: "choose", with: (row: "main-menu-new"), expect: [Screen("chargen")], limit: 1200),
        // The first Begin leads to the name, which nobody was asked for yet.
        (do: "choose", with: (row: "chargen-confirm"), expect: [Screen("chargen")], limit: 600),
        (do: "choose", with: (row: "chargen-confirm"), expect: [Screen("hud"), Not(Screen("main_menu"))], limit: 1200),
        (do: "press", with: Key("gameplay.inventory"), expect: [Screen("inventory")], limit: 600),
        (do: "press", with: Key("ui.back"), expect: [Not(Screen("inventory"))], limit: 600),
        (do: "go_in", with: (to: "seyda neen, arrille's tradehouse", near: 1.8, says: ["Open"], opens: true), expect: [In("seyda neen, arrille's tradehouse")], limit: 2400),
        (do: "press", with: Key("ui.open_menu"), expect: [Screen("pause")], limit: 600),
        (do: "choose", with: (row: "Save game"), expect: [Screen("saveload")], limit: 600),
        (do: "choose", with: (row: "Save"), expect: [Says("Saved")], limit: 1200),
        // The save screen closes at the second Back.
        (do: "press", with: Key("ui.back"), limit: 600),
        (do: "press", with: Key("ui.back"), expect: [Not(Screen("saveload"))], limit: 600),
        (do: "choose", with: (row: "Quit"), expect: [Says("pause-confirm-quit-saves")], limit: 600),
        (do: "choose", with: (row: "Yes"), limit: 600),
        (do: "start_again", with: (), expect: [Screen("main_menu"), Says("main-menu-continue")], limit: 1200),
        (do: "choose", with: (row: "main-menu-continue"), expect: [Screen("hud"), Alive, In("seyda neen, arrille's tradehouse")], limit: 1200),
    ],
)"#;

/// Runs the game's own program on the install in `folder`; its output, and whether it ended well.
fn game(folder: &Path, args: &[&str]) -> (String, bool) {
    let cache = folder.join("cache");
    let out = Command::new(env!("CARGO_BIN_EXE_bevyrrowind"))
        .current_dir(folder)
        .arg("--morrowind")
        .arg(folder.join("install"))
        .args(args)
        .arg("--cache")
        .arg(&cache)
        .output()
        .expect("the program starts");
    (format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)), out.status.success())
}

#[test]
fn a_made_up_village_is_baked_and_played_from_the_main_menu() {
    let kept = std::env::var_os("MADE_UP").map(std::path::PathBuf::from);
    let temp = tempfile::tempdir().expect("a folder");
    let folder = kept.as_deref().unwrap_or(temp.path());
    install::write(&folder.join("install"));
    let quests = folder.join("install/Data Files/playtests/made");
    std::fs::create_dir_all(&quests).expect("a folder");
    std::fs::write(quests.join("begin.ron"), BEGIN).expect("a file");
    // It says what it misses of the original (clips, sky) and goes on: the game starts without.
    let (said, _) = game(folder, &["bake"]);
    println!("{said}");
    let (said, well) = game(folder, &["playtest", "made"]);
    println!("{said}");
    assert!(well, "{said}");
}
