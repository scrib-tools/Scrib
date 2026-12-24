//! SNK-1 reach (scene `level-sneak-eye`): both kinds of onlooker stand with their backs to the start, neither on the other's side;
//! the scene turns the eye on, which the game leaves off; every row of its panel is a tunable of the game's catalog. What the eye
//! says of such people is tested in `mw_player_bevy` (`sneak_use`).

use sf_scenekit_bevy::sf_scenekit::Kit;

use super::{find, kit};

const LEVEL: &str = "sneak-eye";

#[test]
fn the_sneak_eye_level_has_a_guard_and_a_passer_by_to_sneak_past() {
    let level = find(LEVEL).expect("the level loads").1;
    let start = level.spawn("start").expect("a start").at;
    assert_eq!(start.with_y(0.0), level.cameras[0].eye.with_y(0.0));
    let [guard, passer_by] = level.actors.as_slice() else { panic!("two people") };
    assert!(guard.watchful && !passer_by.watchful, "one whose awareness climbs, one whose does not");
    let [guard, passer_by] = [guard, passer_by].map(|a| level.spawn(&a.spawn).expect("a spawn"));
    for post in [guard, passer_by] {
        assert!(post.yaw.abs() < 1e-3 && start.z > post.at.z + 7.2, "looks away from the start, which is past `fSneakUseDist`");
    }
    let wall = level.objects.iter().find(|o| o.name.as_deref() == Some("between")).expect("the wall");
    assert!(passer_by.at.x < wall.at.x && wall.at.x < guard.at.x);
}

#[test]
fn the_scene_turns_the_eye_on_and_its_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-sneak-eye\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"sneak-eye\"") && scene.contains("\"ui.stealth.enabled=true\"") && scene.contains("\"SNK-1\""));
    assert!(!sf_ui_screens::stealth_eye::ENABLED.default_value(), "off in the game");
    let kit: Kit = kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    kit.check_bindings(|t| catalog.id(t).is_some(), |_| false).expect("every row is a tunable of the catalog");
}
