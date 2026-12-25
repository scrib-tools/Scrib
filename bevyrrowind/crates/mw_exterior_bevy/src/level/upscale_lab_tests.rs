//! UP-1 (scene `level-upscale`): what can be checked without a graphics card and without a Morrowind install: the scene asks for
//! FSR, which is off in the game, its panel binds, and the readout says what runs. How it looks is the owner's.

use bevy::prelude::*;
use sf_scenekit_bevy::sf_scenekit::Kit;

const LEVEL: &str = "upscale-lab";

#[test]
fn the_scene_asks_for_fsr_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-upscale\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    for part in ["level: \"upscale-lab\"", "\"render.upscaler=fsr\"", "\"render.upscaling=quality\"", "\"UP-1\""] {
        assert!(scene.contains(part), "{part}");
    }
    assert_eq!(sf_sky_bevy::quality::UPSCALER.default_value(), "dlss", "off in the game");
    let kit: Kit = super::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    let mut app = App::new();
    super::kit::upscaler_row(&mut app, &kit);
    assert!(app.world().resource::<sf_scenekit_bevy::KitActions>().has("upscaler"));
    let level = super::find(LEVEL).expect("the level loads").1;
    assert!(level.effects.is_some());
    // The runner passes behind the near fence, in front of the wires.
    let path = &level.actors[0].path.as_ref().expect("somebody moves").points;
    let near = level.objects.iter().find(|o| o.name.as_deref() == Some("near-rail")).expect("the near fence").at.z;
    assert!(path.iter().all(|p| p.z < near && p.z > near - 3.0));
}
