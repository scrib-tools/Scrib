//! CLO-1 is reachable (scene `level-cloth-lab`): the real level and the shipped kinds, with the game's own cloth plugin. No window, no
//! renderer, no install.

use bevy::time::TimeUpdateStrategy;
use mw_fx_bevy::GameClothPlugin;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{KitActions, ScenekitPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_weather_bevy::{WeatherOverrides, WindPin};
use sf_wind_bevy::sf_wind::Wind;
use sf_wind_bevy::{WindField, WindPlugin};
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world_bevy::big_space::prelude::FloatingOrigin;

use sf_level::LevelWind;

use super::*;

const LEVEL: &str = "cloth-lab";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// The level's cloths, shelters and wind under the game's cloth, switched on; the first camera is the origin.
fn show(level: &Level) -> App {
    let ws = crate::level::worldspace(LEVEL);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), BigSpaceMinimalPlugins, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(16)))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<Shader>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<WeatherOverrides>()
        .add_plugins((WindPlugin::default(), GameClothPlugin(None)));
    add(&mut app, level, &ws);
    crate::level::wind::add(&mut app, level, &ws);
    app.update();
    let entry = WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.world_mut().spawn((FloatingOrigin, Camera3d::default(), to_grid(WorldPos::from_f64(level.cameras[0].eye.as_dvec3())), ChildOf(entry.root)));
    app.world_mut().write_message(SetTunable::new("cloth.enabled", "true", SetBy::Console));
    // As the weather does each frame (`sf_weather_bevy`'s `apply_wind`).
    let blows = app.world().resource::<WeatherOverrides>().wind.over(Wind::default());
    app.world_mut().resource_mut::<WindField>().state.wind = blows;
    for _ in 0..3 {
        app.update();
    }
    app
}

fn hanging(app: &mut App) -> usize {
    app.world_mut().query::<&Hung>().iter(app.world()).filter(|h| h.drawn()).count()
}

/// Each line of the file hangs, in the first camera's picture; one more line is one more cloth.
#[test]
fn every_cloth_of_the_level_hangs() {
    let mut level = level();
    let mut app = show(&level);
    assert!(level.cloths.len() >= 6);
    assert_eq!(hanging(&mut app), level.cloths.len());
    let camera = &level.cameras[0];
    let view = Transform::from_translation(camera.eye).looking_at(camera.target, Vec3::Y).compute_affine().inverse();
    for c in &level.cloths {
        // 70 degrees high, 16:9 (`exterior::setup`).
        let seen = view.transform_point3(c.at);
        let high = 35.0_f32.to_radians().tan();
        assert!(seen.z < 0.0 && (seen.y / seen.z).abs() < high && (seen.x / seen.z).abs() < high * 16.0 / 9.0, "{:?} is out of the picture: {seen}", c.name);
    }
    level.cloths.push(LevelCloth { name: None, scale: 2.0, ..level.cloths[0].clone() });
    assert_eq!(hanging(&mut show(&level)), level.cloths.len());
}

/// The same flag twice: in the open it has the level's wind, in the corner next to none.
#[test]
fn the_shelter_calms_its_flag() {
    let level = level();
    let mut app = show(&level);
    let (own, kind) = (level.wind.expect("the level's wind"), level.cloths[0].kind.clone());
    let blows = app.world().resource::<WindField>().state.wind;
    assert!((blows.velocity - own.speed * LevelWind::way(own.toward)).length() < 1e-4, "{blows:?}");
    let world = app.world_mut();
    let mut flags: Vec<(usize, Vec3)> = world.query::<(&Line, &GlobalTransform, &Cloth)>().iter(world).filter(|(.., c)| c.kind == RecordId::new(&kind)).map(|(l, at, _)| (l.0, at.translation())).collect();
    flags.sort_unstable_by_key(|f| f.0);
    let field = world.resource::<WindField>();
    let speeds: Vec<f32> = flags.iter().map(|(_, at)| field.sample(*at - Vec3::Y * 0.5, 4.0).length()).collect();
    println!("flags in {speeds:?} m/s");
    assert!(speeds.len() == 2 && speeds[1] < 0.3 * speeds[0], "{speeds:?}");
}

/// The scene switches cloth on, the game has it off, and every row of the panel is bound and moves the wind.
#[test]
fn the_scene_turns_cloth_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-cloth-lab\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"cloth-lab\"") && scene.contains("\"cloth.enabled=true\"") && scene.contains("\"CLO-1\""));
    assert!(!sf_cloth_bevy::sf_cloth::ENABLED.default_value(), "off in the game");
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = show(&level());
    app.add_plugins(ScenekitPlugin);
    crate::level::kit::add(&mut app, Some(LEVEL));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert!(kit.quick_keys().is_empty());
    let pinned = |app: &App| app.world().resource::<WeatherOverrides>().wind;
    let own = pinned(&app);
    for (row, value) in [("speed", 12.0), ("gusts", 0.0), ("toward", 90.0)] {
        sf_scenekit_bevy::press(app.world_mut(), row, Some(KitValue::Float(value))).expect(row);
    }
    let WindPin { speed_mps, toward, gustiness } = pinned(&app);
    assert_eq!((speed_mps, gustiness), (Some(12.0), Some(0.0)));
    assert!((toward.unwrap() - Vec2::NEG_X).length() < 1e-6);
    sf_scenekit_bevy::press(app.world_mut(), "own", None).expect("own");
    assert_eq!(pinned(&app), own);
}

/// On the day `view` opens on (`--day`'s default) the scene's sun is low and stands behind the row for who looks from the east.
#[test]
fn the_sun_stands_low_behind_the_cloth() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-cloth-lab\"").expect("the scene")..];
    let hour: f64 = scene[scene.find("hour: ").expect("its hour") + 6..].split(',').next().unwrap().parse().expect("a number");
    let sky = sf_sky_bevy::sf_sky::SkySettings::default();
    let sun = sky.evaluate(&sf_sky_bevy::sf_sky::SkyClock::at(172.0, hour, &sky.calendar), &sf_sky_bevy::sf_sky::Weather::default()).sun.direction;
    println!("the sun is at {sun}");
    assert!(sun.x < -0.8 && (0.1..0.35).contains(&sun.y), "{sun}");
}
