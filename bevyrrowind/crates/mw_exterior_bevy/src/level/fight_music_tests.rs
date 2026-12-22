//! AU-7 (scene `level-fight-music`): what can be checked without a Morrowind install: the scene, its switch, its panel, and
//! somebody in front of the player whom the game's AI drives. That the guard fights back is the game's, not tested here.

use sf_scenekit_bevy::sf_scenekit::Kit;

const LEVEL: &str = "fight-music";

#[test]
fn the_scene_turns_the_music_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-fight-music\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"fight-music\"") && scene.contains("\"audio.music.battle=true\"") && scene.contains("\"AU-7\""));
    let kit: Kit = super::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    assert!(!sf_audio_bevy::sf_audio::MUSIC_BATTLE.default_value(), "off in the game");
    kit.check_bindings(|t| catalog.id(t).is_some(), |_| false).expect("every row is a tunable of the catalog");
    let level = super::find(LEVEL).expect("the level loads").1;
    let at = |name: &str| level.spawn(name).expect(name).at;
    let guard = &level.actors[0];
    assert!(guard.ai && at("start").distance(at(&guard.spawn)) < 10.0);
    assert_eq!(at("start").with_y(0.0), level.cameras[0].eye.with_y(0.0));
}
