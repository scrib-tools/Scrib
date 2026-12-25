//! SW-9 is reachable (scene `level-foot-shapes`): the real level and the game's own records under the real weather and surface
//! plugins, a made-up picture for the snow. No window, no renderer, no install.

use std::collections::BTreeSet;
use std::sync::Arc;

use mw_mods::base_record_db;
use sf_scenekit_bevy::KitActions;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_surface_bevy::cover::{CoverChannel, CoverSource, LayerImage, SurfaceLayer};
use sf_surface_bevy::{CoverLayers, PrintFrame, SurfaceWeatherPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, Tunables};
use sf_wind_bevy::WindField;

use super::*;
use crate::level::cover::tests::{lying_at, weather_of};

const LEVEL: &str = "foot-shapes";

/// The level at its first camera, shaped prints as asked.
fn scene(on: bool) -> (Level, App) {
    let level = crate::level::find(LEVEL).expect("the level loads").1;
    let mut app = weather_of(&level);
    let snow = LayerImage { width: 4, height: 4, rgba: vec![230; 64] };
    let look = CoverSource { albedo_height: snow, normal: None, arm: None, layer: SurfaceLayer::new(CoverChannel::Snow, "made-up") };
    app.insert_resource(Assets::<Image>::default())
        .insert_resource(WindField::new(sf_wind_bevy::sf_wind::Wind::default(), sf_wind_bevy::sf_wind::WindSettings::default()))
        .init_resource::<sf_sky_bevy::WeatherState>()
        .add_plugins(SurfaceWeatherPlugin)
        .insert_resource(CoverLayers([Some(look), None, None]));
    crate::foot_shapes::add(&mut app, &Arc::new(base_record_db()));
    add(&mut app, &level);
    app.world_mut().spawn((Camera::default(), SurfaceWeatherCamera, GlobalTransform::from_translation(level.cameras[0].eye)));
    app.finish();
    app.world_mut().write_message(SetTunable::new("surface.prints.enabled", if on { "true" } else { "false" }, SetBy::Console));
    for _ in 0..12 {
        app.update();
    }
    (level, app)
}

/// Snow lies under every print, each shape is one of the game's and each print of each row is in the ring near the camera.
#[test]
fn every_row_of_the_scene_lies_in_its_snow() {
    let (level, app) = scene(true);
    let shapes = app.world().resource::<PrintShapes>();
    let named: BTreeSet<&str> = level.prints.iter().map(|l| l.shape.as_str()).collect();
    assert_eq!(named, BTreeSet::from(["print/bare", "print/boot", "print/claw", "print/hoof", "print/paw"]));
    let mut feet = 0;
    for line in &level.prints {
        assert!(shapes.index(&RecordId::new(&line.shape)).is_some(), "{} draws", line.shape);
        for step in line.steps() {
            feet += 1;
            assert!(lying_at(&app, f64::from(step.at.x), f64::from(step.at.y)).0 > 0.5, "no snow at {step:?}");
            // Shaped prints fade out 6 to 8 m from the camera.
            let far = (step.at - Vec2::new(level.cameras[0].eye.x, level.cameras[0].eye.z)).abs().max_element();
            assert!(far < 6.5, "{} is {far} m off", line.shape);
        }
    }
    let frame = app.world().resource::<PrintFrame>();
    assert!(frame.on && frame.memory.len() == feet, "{} of {feet} prints", frame.memory.len());
    assert!(app.world().resource::<Lines>().waiting.is_empty());
}

/// The scene opened with the switch off: ovals only, and the shapes come when it is switched on.
#[test]
fn the_shapes_follow_the_switch() {
    let (_, mut app) = scene(false);
    assert!(app.world().resource::<PrintFrame>().memory.is_empty());
    let waiting = &app.world().resource::<Lines>().waiting;
    assert!(!waiting.is_empty() && waiting.iter().all(|f| !f.oval && f.shape), "the ovals are pressed, the shapes wait");
    app.world_mut().write_message(SetTunable::new("surface.prints.enabled", "true", SetBy::Console));
    for _ in 0..12 {
        app.update();
    }
    assert!(app.world().resource::<PrintFrame>().on && app.world().resource::<Lines>().waiting.is_empty());
}

#[test]
fn the_panel_binds() {
    let (_, app) = scene(true);
    let kit = Kit::parse(&mw_base::GAME.text("levels/foot-shapes.kit.ron")).expect("the kit parses");
    let (tunables, actions) = (app.world().resource::<Tunables>(), app.world().resource::<KitActions>());
    kit.check_bindings(|n| tunables.id(n).is_some(), |a| a == "camera-go" || actions.has(a)).expect("every row binds something that exists");
}
