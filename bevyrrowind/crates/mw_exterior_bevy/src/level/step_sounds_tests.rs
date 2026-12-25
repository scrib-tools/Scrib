//! AU-10 (scene `level-step-sounds`): the scene, its switch, its panel, and that every ground it has is one the records know. The sounds'
//! files are the install's; what plays when is `mw_audio_bevy` `step_tests`.

use sf_audio_bevy::sf_audio::{STEP_ENABLED, Step, StepRows};
use sf_scenekit_bevy::sf_scenekit::Kit;

use super::*;

const LEVEL: &str = "step-sounds";

#[test]
fn the_scene_turns_the_steps_on_and_every_strip_has_its_sound() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-step-sounds\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"step-sounds\"") && scene.contains("\"audio.step.enabled=true\"") && scene.contains("\"AU-10\""));
    assert!(!STEP_ENABLED.default_value(), "off without the game's own override");
    let kit: Kit = kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    kit.check_bindings(|t| catalog.id(t).is_some(), |_| false).expect("every row is a tunable of the catalog");

    let level = find(LEVEL).expect("the level loads").1;
    let rows = StepRows::load(&mw_mods::base_record_db());
    let plain = rows.cues(&Step { event: "left", wears: Some("bare"), ..Step::default() });
    let grounds: Vec<&str> = level.objects.iter().filter_map(|o| o.surface.as_deref()).collect();
    assert!(grounds.len() > 3);
    for ground in grounds {
        assert_ne!(rows.cues(&Step { event: "left", ground: Some(ground), wears: Some("bare"), ..Step::default() }), plain, "{ground}");
    }
}
