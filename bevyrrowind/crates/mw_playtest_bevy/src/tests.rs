//! The milestones' files against what the game has: verbs, arguments, keys and words. Nothing of the real game runs here.

use bevy_app::App;
use sf_playtest::{Playthrough, Skill, Start, State};
use sf_playtest_bevy::{Playtest, begin};
use sf_ui_bevy::UiKeymap;
use sf_vfs::{DirSource, Vfs, VfsPath};

use crate::PlaytestGamePlugin;

const BASE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../base");
const FILES: [&str; 5] = ["m1", "m2", "m3", "bench-fight", "bench-village"];

fn base() -> Vfs {
    Vfs::builder().mount(DirSource::scan("base", BASE).expect("the base folder")).build()
}

/// A small app with every verb and the game's own keys.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins(PlaytestGamePlugin).insert_resource(UiKeymap(mw_controls_bevy::keymap()));
    app
}

#[test]
fn every_step_of_the_milestones_has_its_verb_arguments_and_keys() {
    let vfs = base();
    for name in FILES {
        let play = Playthrough::read(&vfs, name).unwrap_or_else(|e| panic!("{e}"));
        let skill = Skill::read(&vfs, &play.skill).unwrap_or_else(|e| panic!("{e}"));
        if let Start::Level(level) = &play.start {
            assert!(vfs.contains(&VfsPath::new(&format!("levels/{level}.ron")).expect("a path")), "{name}: no level {level}");
        }
        let mut app = app();
        begin(app.world_mut(), &play, &skill).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(*app.world().resource::<Playtest>().state(), State::Running);
        // The key the hands press for Use is one of the keymap.
        let mut wrong = play.clone();
        wrong.steps[0] = sf_playtest::Step::new("press", "Key(\"gameplay.uze\")").expect("RON");
        assert!(begin(app.world_mut(), &wrong, &skill).unwrap_err().contains("gameplay.uze"));
        wrong.steps[0] = sf_playtest::Step::new("press", "Key(\"gameplay.use\")").expect("RON");
        begin(app.world_mut(), &wrong, &skill).expect("the key for Use");
    }
}

/// A word written like a key (`main-menu-new`) is one: a typo would only be looked for on the screen in vain.
#[test]
fn every_key_of_a_text_is_in_the_games_language_file() {
    let l10n = std::fs::read_to_string(format!("{BASE}/l10n/en/bevyrrowind.ftl")).expect("the language file");
    // The benches name no text.
    for name in &FILES[..3] {
        let text = std::fs::read_to_string(format!("{BASE}/playtests/{name}.ron")).expect("the file");
        let quoted = text.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(|l| l.split('"').skip(1).step_by(2));
        let keys: Vec<_> = quoted.filter(|w| w.contains('-') && w.chars().all(|c| c.is_ascii_lowercase() || c == '-')).filter(|w| *w != "eydis fire-eye").collect();
        assert!(!keys.is_empty());
        for key in keys {
            assert!(l10n.lines().any(|l| l.starts_with(&format!("{key} ="))), "{name}: no text {key}");
        }
    }
}

#[test]
fn a_verb_of_the_game_names_its_wrong_argument() {
    let skill = Skill::read(&base(), "careful").expect("the skill");
    let refused = |step: &str| {
        let text = format!(r#"(description: "d", start: MainMenu, seed: 1, skill: "s", steps: [{step}])"#);
        begin(app().world_mut(), &Playthrough::parse("p", &text).expect("it reads"), &skill)
    };
    assert_eq!(refused(r#"(do: "rest", with: (menu: "pause-rest", hours: 2, choose: "rest-wait"), limit: 60)"#), Ok(()));
    assert!(refused(r#"(do: "buy", with: (at: "Travel", wat: "x"), limit: 60)"#).unwrap_err().contains("wat"));
    // An empty prompt would talk to anybody.
    assert!(refused(r#"(do: "talk", with: (to: "x", near: 1.0, says: []), limit: 60)"#).unwrap_err().contains("says"));
}
