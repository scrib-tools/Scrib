//! A level's scene kit (`levels/<name>.kit.ron` beside the level; `superfargoth/docs/specs/test-scene-kit.md`):
//! the controls the scene's panel offers. Found as the level is (the current folder's `levels/`, then next to
//! the exe, then built in), parsed and validated on load; its rows' actions are registered by the lab's module
//! and its bindings checked once the plugins are in (`sf_scenekit_bevy`).

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{ActiveKit, VerdictFile};

/// Kits built into the exe (the repo's `levels/`), used when no file is found.
const BUILT_IN: &[(&str, &str)] = &[
    ("sparring", include_str!("../../../../levels/sparring.kit.ron")),
    ("talk-lab", include_str!("../../../../levels/talk-lab.kit.ron")),
    ("grip-lab", include_str!("../../../../levels/grip-lab.kit.ron")),
    ("object-use", include_str!("../../../../levels/object-use.kit.ron")),
    ("pose-lab", include_str!("../../../../levels/pose-lab.kit.ron")),
    ("ai-lab", include_str!("../../../../levels/ai-lab.kit.ron")),
    ("street-life", include_str!("../../../../levels/street-life.kit.ron")),
    ("turns", include_str!("../../../../levels/turns.kit.ron")),
    ("body-lab", include_str!("../../../../levels/body-lab.kit.ron")),
];

/// Every level name with a built-in kit.
pub fn built_in() -> impl Iterator<Item = &'static str> {
    BUILT_IN.iter().map(|(n, _)| *n)
}

/// The kit of level `name`, if it has one; a kit that does not parse is an error.
pub fn find(name: &str) -> Result<Option<Kit>, String> {
    let file = format!("{name}.kit.ron");
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    for path in std::iter::once(PathBuf::from("levels").join(&file)).chain(exe_dir.map(|d| d.join("levels").join(&file))) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            return Kit::parse(&text).map(Some).map_err(|e| format!("{}: {e}", path.display()));
        }
    }
    BUILT_IN
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, text)| Kit::parse(text).map_err(|e| format!("built-in {file}: {e}")))
        .transpose()
}

/// Inserts the level's kit for the panel (and the verdict file in the user data folder), if it has one.
pub fn add(app: &mut App, level: &str) {
    match find(level) {
        Ok(Some(kit)) => {
            let scene = mw_game_core::scenes::active().map_or_else(|| format!("level-{level}"), |s| s.name.clone());
            info!("level {level}: scene kit {:?}, {} rows", kit.title, kit.rows().count());
            app.insert_resource(ActiveKit { scene, kit });
            app.world_mut().get_resource_or_init::<VerdictFile>().path = mw_boot_bevy::mods::user_data().map(|d| d.join("scene-verdicts.toml"));
        }
        Ok(None) => {}
        Err(e) => error!("level {level}: scene kit: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use sf_scenekit_bevy::sf_scenekit::{Chord, Kit};

    /// The dev keys every interactive run reads (`mw_devtools_bevy::live_ab::keys`, the console's backquote, F-row).
    const DEV_KEYS: &[&str] = &[
        "key:F1", "key:F2", "key:F3", "key:F4", "key:F5", "key:F6", "key:F7", "key:F8", "key:F9", "key:F10", "key:F11", "key:F12", "key:Backquote",
        "key:KeyC", "key:KeyP", "key:KeyT", "key:KeyG", "key:KeyO", "key:KeyB", "key:BracketLeft", "key:BracketRight",
    ];

    /// The game's default bindings: gameplay, UI and the dialogue's quick replies.
    fn game_bindings() -> Vec<String> {
        let mut keymap = mw_controls_bevy::keymap();
        mw_rpg_bevy::dialogue::replies::register(&mut keymap);
        keymap.actions().flat_map(|a| a.defaults.iter().cloned()).collect()
    }

    /// Every kit: the built-in ones and every `levels/*.kit.ron` file.
    fn kits() -> Vec<(String, Kit)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../levels");
        let mut kits: Vec<(String, Kit)> = super::BUILT_IN.iter().map(|(n, t)| ((*n).to_owned(), Kit::parse(t).unwrap_or_else(|e| panic!("{n}: {e}")))).collect();
        for entry in std::fs::read_dir(&dir).expect("levels/") {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if let Some(level) = name.strip_suffix(".kit.ron") {
                let kit = Kit::parse(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
                kits.push((level.to_owned(), kit));
            }
        }
        kits
    }

    /// TK-6: no kit's quick key (`Alt+N`: Alt or the digit N) and not the open chord's key is bound by the game or
    /// read as a dev key, so a scene control never fires a game action (fails when someone binds Alt+3 or 3).
    /// Every `levels/*.kit.ron` is built in, so the shipped exe has it too.
    #[test]
    fn quick_keys_and_the_open_chord_collide_with_no_game_or_dev_key() {
        let game = game_bindings();
        assert!(game.iter().any(|b| b == "key:Digit1"), "the replies' digits are in the set");
        let taken = |b: &str| game.iter().any(|g| g == b) || DEV_KEYS.contains(&b);
        for alt in ["key:AltLeft", "key:AltRight"] {
            assert!(!taken(alt), "{alt} is bound: quick keys need Alt free");
        }
        // The chord's key against play and the dev keys: the menus' Back also takes Backspace, but the panel is a
        // play-time overlay (a menu open over it takes its own keys).
        let mut keymap = mw_controls_bevy::keymap();
        mw_rpg_bevy::dialogue::replies::register(&mut keymap);
        let play: Vec<String> = keymap.actions().filter(|a| a.id.context != "ui").flat_map(|a| a.defaults.iter().cloned()).collect();
        let chord = Chord::parse(sf_scenekit_bevy::sf_scenekit::OPEN_KEY.default_value()).unwrap();
        let code = sf_scenekit_bevy::key_code(&chord.key).expect("the chord's key maps");
        let key = format!("key:{code:?}");
        assert!(!play.contains(&key) && !DEV_KEYS.contains(&key.as_str()), "the open chord's key {code:?} is bound in play");
        let kits = kits();
        assert!(kits.len() >= 2);
        for (level, kit) in &kits {
            assert!(super::BUILT_IN.iter().any(|(n, _)| n == level), "{level}.kit.ron is not built in");
            for (key, row) in kit.quick_keys() {
                let digit = format!("key:Digit{}", key.digit());
                assert!(!taken(&digit), "{level}: {} ({}) collides with a game or dev binding of {digit}", key.label(), row.id());
            }
        }
    }
}
