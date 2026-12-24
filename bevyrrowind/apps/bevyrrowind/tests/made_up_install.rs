//! The game itself over an install made up here: no file of the original, only the few names the game asks of any content (its first
//! village, office and bodies). Baked and played by the program as on a player's machine, so what `bevyrrowind playtest` meets there is met here too.

mod install;

use std::path::Path;
use std::process::Command;

/// The real menu, character creation, the bag, a door opened by hand, a cup taken from the floor, a save, quit and Continue.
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
        (do: "take", with: (what: "made_cup", near: 1.0, says: ["Take"]), expect: [Gained("bag:made_cup", 1)], limit: 1200),
        (do: "press", with: Key("ui.open_menu"), expect: [Screen("pause")], limit: 600),
        (do: "choose", with: (row: "Save game"), expect: [Screen("saveload")], limit: 600),
        // A save of its own: "Save" would ask to write over the one the door made, and that one's line says "Saved" too.
        (do: "choose", with: (row: "New save"), expect: [Gained("saves:by_hand", 1)], limit: 1200),
        (do: "press", with: Key("ui.back"), expect: [Not(Screen("saveload"))], limit: 600),
        (do: "choose", with: (row: "Quit"), expect: [Says("pause-confirm-quit-saves")], limit: 600),
        (do: "choose", with: (row: "Yes"), limit: 600),
        (do: "start_again", with: (), expect: [Screen("main_menu"), Says("main-menu-continue")], limit: 1200),
        (do: "choose", with: (row: "main-menu-continue"), expect: [Screen("hud"), Alive, In("seyda neen, arrille's tradehouse"), Is("bag:made_cup", 1)], limit: 1200),
    ],
)"#;

/// A quest as `quests/m2` has them: its words come from the install's own records.
const ERRAND: &str = r#"(
    description: "An errand taken, a ride, a rat, the pay and a rest",
    start: MainMenu, seed: 1, skill: "careful", dismiss: ["Ok"],
    steps: [
        (do: "choose", with: (row: "main-menu-new"), expect: [Screen("chargen")], limit: 1200),
        // The first Begin leads to the name, which nobody was asked for yet.
        (do: "choose", with: (row: "chargen-confirm"), expect: [Screen("chargen")], limit: 600),
        (do: "choose", with: (row: "chargen-confirm"), expect: [Screen("hud"), Not(Screen("main_menu"))], limit: 1200),
        (do: "ask", with: (to: "arrille", near: 1.8, says: ["Talk"], about: ["errand"], hears: ["Kill the rat", "journal has been updated"], bye: "Goodbye"), expect: [Is("journal:made_errand", 10), Gained("bag:gold_001", 100)], limit: 2400),
        // It lives: no pay yet.
        (do: "ask", with: (to: "arrille", near: 1.8, says: ["Talk"], about: ["errand"], hears: ["It still lives"], bye: "Goodbye"), expect: [Is("journal:made_errand", 10)], limit: 2400),
        (do: "talk", with: (to: "made_driver", near: 1.8, says: ["Talk"]), expect: [Screen("dialogue")], limit: 2400),
        (do: "buy", with: (at: "Travel", what: "Made Farm", then: ["Yes"]), expect: [Not(Screen("dialogue")), AtMost("metres:door:made barn", 60), AtMost("bag:gold_001", 99)], limit: 2400),
        (do: "go_in", with: (to: "made barn", near: 1.8, says: ["Open"], opens: true), expect: [In("made barn")], limit: 2400),
        (do: "kill", with: (who: "made_rat", near: 2.0), expect: [Is("dead:made_rat", 1), Died("made_rat")], limit: 2400),
        (do: "ask", with: (to: "arrille", near: 1.8, says: ["Talk"], about: ["errand"], hears: ["Here is your pay"], bye: "Goodbye"), expect: [Is("journal:made_errand", 50), Gained("bag:gold_001", 200), In("seyda neen, arrille's tradehouse")], limit: 2400),
        (do: "rest", with: (menu: "pause-rest", hours: 2, choose: "rest-wait"), expect: [Not(Screen("rest")), Alive, GainedAtLeast("clock:hours", 2)], limit: 2400),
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
    for (name, quest) in [("begin", BEGIN), ("errand", ERRAND)] {
        std::fs::write(quests.join(format!("{name}.ron")), quest).expect("a file");
    }
    // It says what it misses of the original (clips, sky) and goes on: the game starts without.
    let (said, _) = game(folder, &["bake"]);
    println!("{said}");
    let (said, well) = game(folder, &["playtest", "made"]);
    println!("{said}");
    assert!(well, "{said}");
}
