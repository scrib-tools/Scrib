//! A scene's kit (`levels/<name>.kit.ron` of the base folder; `superfargoth/docs/specs/test-scene-kit.md`): the controls its
//! panel offers, a level's own (beside the level) or any kit a scene names (`kit:` in `scenes.ron`, a cell scene's too). Found
//! as levels are ([`super::file_text`]): a new kit is a new file. Its rows' actions are registered by the lab's module and its
//! bindings checked once the plugins are in (`sf_scenekit_bevy`).

use bevy::prelude::*;
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue, Row};
use sf_scenekit_bevy::{ActiveKit, KitAppExt, VerdictFile};

/// The option list of the foam panel's texture row (`options_from`): the pictures of `framework/water/foam`, by file name.
pub const FOAM_TEXTURES: &str = "foam.textures";

/// The option list of a camera row (`options_from`): the level's own cameras (`cameras:` of its file), in file order. The row's
/// action moves the view to the chosen one, as `bevyrrowind/set camera` does.
pub const CAMERAS: &str = "cameras";

/// Registers [`CAMERAS`] with `level`'s cameras and the action that moves the free camera to the one picked.
fn camera_row(app: &mut App, level: &sf_level::Level) {
    let cameras = level.cameras.clone();
    let names: Vec<String> = cameras.iter().map(|c| c.name.clone()).collect();
    app.kit_options(CAMERAS, move |_| names.clone()).kit_action("camera-go", move |world, value| {
        let Some(KitValue::Index(i)) = value else { return "pick a camera".to_owned() };
        let Some(c) = cameras.get(i) else { return "no such camera".to_owned() };
        if mw_devtools_bevy::camera_pose::place_camera_in(world, c.eye.as_dvec3(), c.target.as_dvec3()) { format!("camera {}", c.name) } else { "no free camera in this run".to_owned() }
    });
}

/// A button whose action starts with this runs the rest as a line of the game's console, scripts' commands too: what a scene
/// makes happen that way is in its file alone.
const CONSOLE: &str = "console ";

/// Registers the action of every [`CONSOLE`] button of `kit`.
pub(crate) fn console_rows(app: &mut App, kit: &Kit) {
    for row in kit.rows() {
        let Row::Button { action, .. } = row else { continue };
        let Some(line) = action.strip_prefix(CONSOLE).map(str::to_owned) else { continue };
        app.kit_action(action, move |world, _| match world.write_message(sf_console_bevy::ConsoleSubmit::exec(line.clone())) {
            Some(_) => line.clone(),
            None => "no console in this run".to_owned(),
        });
    }
}

/// The value of a readout that says which upscaler or anti-aliasing really runs, whatever was asked for.
const UPSCALER: &str = "upscaler";

/// Registers [`UPSCALER`] for a kit that shows it.
pub(crate) fn upscaler_row(app: &mut App, kit: &Kit) {
    if kit.rows().any(|r| matches!(r, Row::Readout { action: Some(action), .. } if action == UPSCALER)) {
        app.kit_value(UPSCALER, |w| w.get_resource::<sf_sky_bevy::ActiveUpscaling>().map(|u| KitValue::Text(u.0.to_string())));
    }
}

/// The foam pictures the water found, named without the extension (what `water.foam.texture` takes).
pub(crate) fn foam_options(world: &World) -> Vec<String> {
    let Some(files) = world.get_resource::<sf_water_bevy::foam::WaterFoamFiles>() else { return Vec::new() };
    files.0.iter().filter_map(|p| p.rsplit('/').next()).map(|f| f.rsplit_once('.').map_or(f, |(stem, _)| stem).to_owned()).collect()
}

/// The kit `name` (`levels/<name>.kit.ron`), if there is one; a kit that does not parse is an error.
pub fn find(name: &str) -> Result<Option<Kit>, String> {
    let file = format!("{name}.kit.ron");
    if let Some((path, text)) = super::file_text(&file) {
        return Kit::parse(&text).map(Some).map_err(|e| format!("{}: {e}", path.display()));
    }
    Ok(None)
}

/// Inserts the run's kit for the panel (and the verdict file in the user data folder): the scene's `kit:`, else `level`'s own.
pub fn add(app: &mut App, level: Option<&str>) {
    let scene = mw_game_core::scenes::active();
    let Some(name) = scene.and_then(|s| s.kit.as_deref()).or(level) else { return };
    if name == super::storm_light::KIT {
        super::storm_light::add(app);
    }
    if name == super::lightning::KIT {
        super::lightning::add(app);
    }
    match find(name) {
        Ok(Some(kit)) => {
            if kit.rows().any(|r| matches!(r, Row::Choice { options_from: Some(from), .. } if from == FOAM_TEXTURES)) {
                app.kit_options(FOAM_TEXTURES, foam_options);
            }
            if kit.rows().any(|r| matches!(r, Row::Choice { options_from: Some(from), .. } if from == CAMERAS))
                && let Some(Ok((_, lvl))) = level.map(super::find)
            {
                camera_row(app, &lvl);
            }
            console_rows(app, &kit);
            upscaler_row(app, &kit);
            super::wind::rows(app, &kit);
            super::season::rows(app, &kit);
            info!("scene kit {name}: {:?}, {} rows", kit.title, kit.rows().count());
            app.insert_resource(ActiveKit { scene: scene.map_or_else(|| format!("level-{name}"), |s| s.name.clone()), kit });
            app.world_mut().get_resource_or_init::<VerdictFile>().path = mw_boot_bevy::mods::user_data().map(|d| d.join("scene-verdicts.toml"));
        }
        Ok(None) => {}
        Err(e) => error!("scene kit {name}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use sf_scenekit_bevy::sf_scenekit::{Chord, Kit, Row};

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

    /// Every `levels/*.kit.ron` file.
    fn kits() -> Vec<(String, Kit)> {
        let mut kits = Vec::new();
        for file in mw_base::GAME.files("levels", "ron") {
            if let Some(level) = file.strip_prefix("levels/").and_then(|f| f.strip_suffix(".kit.ron")) {
                let kit = Kit::parse(&mw_base::GAME.text(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
                kits.push((level.to_owned(), kit));
            }
        }
        kits
    }

    /// TK-6: no kit's quick key (`Alt+N`: Alt or the digit N) and not the open chord's key is bound by the game or
    /// read as a dev key, so a scene control never fires a game action (fails when someone binds Alt+3 or 3).
    /// Every `levels/*.kit.ron` is found by its level's name.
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
            assert!(super::find(level).is_ok_and(|k| k.is_some()), "{level}.kit.ron is not found");
            for (key, row) in kit.quick_keys() {
                let digit = format!("key:Digit{}", key.digit());
                assert!(!taken(&digit), "{level}: {} ({}) collides with a game or dev binding of {digit}", key.label(), row.id());
            }
        }
    }

    /// FP-5 reach: the first-person level parses (its start camera and spawn, a course of boxes, ramps and stairs), its panel
    /// binds tunables the game's catalog has (the old/new switch first, at most 14 rows), and the scene names the level and the check.
    #[test]
    fn the_first_person_panel_binds_the_game() {
        let level = sf_level::Level::parse(&mw_base::GAME.text("levels/first-person.ron")).expect("the level parses");
        assert!(level.spawns.iter().any(|s| s.name == "start") && level.cameras.first().is_some_and(|c| c.name == "start"));
        let kit = Kit::parse(&mw_base::GAME.text("levels/first-person.kit.ron")).expect("the kit parses");
        let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
        for name in kit.tunables() {
            assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
        }
        assert_eq!(kit.rows().next().map(Row::id), Some("motion"), "the first row is the player's slider");
        assert!(kit.rows().count() <= 14);
        assert!(kit.quick_keys().is_empty());
        assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["FP-7"]);
        assert!(super::find("first-person").is_ok_and(|k| k.is_some()), "the kit is found by its level's name");
        let scenes = mw_base::GAME.text("scenes.ron");
        assert!(scenes.contains("level: \"first-person\"") && scenes.contains("checks: [\"FP-7\"]"));
        // BG-569: it opens as the player on the ground, in first person, not as a flying view.
        let scene = scenes.split("name: \"level-first-person\"").nth(1).and_then(|s| s.split("checks:").next()).expect("the scene");
        assert!(!scene.contains("camera: \""), "a scene with a camera of its own starts as a flying view");
        assert_eq!(level.player_view, Some(sf_level::PlayerView::FirstPerson));
    }
}
