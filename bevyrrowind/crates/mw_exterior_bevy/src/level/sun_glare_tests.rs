//! GLARE-1 is reachable (scene `level-sun-glare`): the sun of the scene's hour stands in every camera's picture, the panel binds.

use sf_scenekit_bevy::ScenekitPlugin;
use sf_scenekit_bevy::KitActions;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_sky_bevy::sf_sky::{SkyClock, SkySettings, Weather, glare};

use super::*;

const LEVEL: &str = "sun-glare";

#[test]
fn the_low_sun_stands_in_every_picture_of_the_scene() {
    let level = crate::level::find(LEVEL).expect("the level loads").1;
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-sun-glare\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"sun-glare\"") && scene.contains("\"sky.sun_glare.enabled=true\"") && scene.contains("\"GLARE-1\"") && scene.contains("hour: 19.0"));
    assert!(!glare::ENABLED.default_value(), "off in the game");
    let settings = SkySettings::default();
    let lens = sf_sky_bevy::sf_sky::glam::camera::rh::proj::directx::perspective_infinite_reverse(70.0_f32.to_radians(), 16.0 / 9.0, 0.1);
    // An equinox and the day a new game begins (late summer).
    for day in [80.0, 227.0] {
        let sun = settings.evaluate(&SkyClock::at(day, 19.0, &settings.calendar), &Weather::default()).sun;
        eprintln!("day {day}: {:.1} degrees up, toward {}", sun.elevation.to_degrees(), sun.direction);
        if day > 200.0 {
            assert!(sun.under_deck() > 0.0 && sun.elevation.to_degrees() > 1.0, "it is up");
            for camera in &level.cameras {
                let toward = Transform::from_translation(camera.eye).looking_at(camera.target, Vec3::Y).rotation.inverse() * sun.direction;
                let at = glare::in_picture(&lens, toward).expect("before the camera");
                assert!(at.abs().max_element() < 0.6, "{}: the sun at {at}", camera.name);
            }
        }
    }
}

#[test]
fn every_row_of_the_panel_binds() {
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), ScenekitPlugin));
    crate::level::kit::add(&mut app, Some(LEVEL));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["GLARE-1"]);
}
