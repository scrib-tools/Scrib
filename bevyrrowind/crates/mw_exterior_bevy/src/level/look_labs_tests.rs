//! NV-1 (scene `level-night-colour`) and GLIT-1 (`level-glitter-lab`) are reachable: the moon lights what the camera sees, the small things
//! are small and the large one is not, the switches are off in the game, on in the scene, and on the panel.

use sf_level::Shape;
use sf_scenekit_bevy::ScenekitPlugin;
use sf_scenekit_bevy::KitActions;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_sky_bevy::sf_sky::{SkyClock, SkySettings, SkyState, Weather};

use super::*;
use mw_environment_bevy::look;

/// The scene's entry; it opens `level`, sets `switch`, names its check.
fn scene<'a>(scenes: &'a str, level: &str, switch: &str, check: &str) -> &'a str {
    let scene = &scenes[scenes.find(&format!("name: \"level-{level}\"")).expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    for part in [format!("level: \"{level}\""), format!("\"{switch}=true\""), format!("\"{check}\"")] {
        assert!(scene.contains(&part), "{part} in {scene}");
    }
    scene
}

/// The game's sky, with its two moons.
fn sky(day: f64, hour: f64) -> SkyState {
    let mut settings = SkySettings::default();
    mw_environment_bevy::night_sky::apply(&mut settings);
    settings.evaluate(&SkyClock::at(day, hour, &settings.calendar), &Weather::default())
}

#[test]
fn the_moon_lights_what_the_night_colours_camera_sees() {
    let level = find("night-colour").expect("the level loads").1;
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scene(&scenes, "night-colour", "render.night_vision.enabled", "NV-1");
    assert!(scene.contains("hour: 1.0") && scene.contains("\"--day\", \"168\""));
    assert!(!look::NIGHT_VISION.default_value(), "off in the game");
    let sky = sky(168.0, 1.0);
    let moon = sky.moon.direction;
    eprintln!("sun {:.0} degrees, moon {:.0} degrees up toward {moon}", sky.sun.elevation.to_degrees(), sky.moon.elevation.to_degrees());
    assert!(sky.sun.elevation < -0.2 && sky.moon.elevation > 0.5 && sky.moon.illuminance > 0.0);
    let looks = |name: &str| {
        let c = level.cameras.iter().find(|c| c.name == name).expect("the camera");
        (c.target - c.eye).normalize()
    };
    assert!(moon.dot(Vec3::NEG_Z) > 0.15 && looks("colours").z > 0.9, "the sides that the camera sees are lit");
    assert!(looks("moons").dot(moon) > 30.0_f32.to_radians().cos(), "it is in the picture");
}

#[test]
fn the_small_things_are_a_few_pixels_wide_and_the_large_one_is_not() {
    let level = find("glitter-lab").expect("the level loads").1;
    let scenes = mw_base::GAME.text("scenes.ron");
    assert!(scene(&scenes, "glitter-lab", "render.specular_aa.enabled", "GLIT-1").contains("hour: 19.0"));
    assert!(!look::SPECULAR_AA.default_value(), "off in the game");
    assert!((2.0..12.0).contains(&sky(172.0, 19.0).sun.elevation.to_degrees()), "a low sun");
    let eye = level.cameras[0].eye;
    // 1440 rows over 70 degrees.
    let pixels = |radius: f32, at: Vec3| 2.0 * radius / at.distance(eye) * 720.0 / 35.0_f32.to_radians().tan();
    let (mut small, mut large) = (0, 0);
    for o in &level.objects {
        let (Shape::Rod { radius, .. } | Shape::Ball { radius }) = o.shape else { continue };
        let wide = pixels(radius, o.at);
        if o.name.as_deref() == Some("large ball") {
            large += 1;
            assert!(wide > 100.0, "{wide}");
        } else {
            small += 1;
            assert!((1.5..15.0).contains(&wide), "{:?}: {wide}", o.name);
        }
        assert!(o.material.is_metal());
    }
    assert_eq!((small, large), (9 + 21 + 31 + 9 + 14 + 14, 1));
}

#[test]
fn every_row_of_both_panels_binds() {
    for (level, check) in [("night-colour", "NV-1"), ("glitter-lab", "GLIT-1")] {
        let kit: Kit = kit::find(level).expect("the kit parses").expect("the level has a kit");
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), ScenekitPlugin));
        kit::add(&mut app, Some(level));
        let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
        let actions = app.world().resource::<KitActions>();
        kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
        assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), [check]);
    }
}
