//! The dusk hold and the cloud deck's light reach the camera's ambient and follow their tunables
//! live (exposure-tonemap.md "Light that was missing").
#![allow(clippy::float_cmp, reason = "exact: copied values")]

use bevy::MinimalPlugins;
use bevy::asset::{AssetApp, AssetPlugin};
use bevy_light::atmosphere::ScatteringMedium;
use bevy_pbr::AtmosphereSettings;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::*;

/// A sky at `hour` of midsummer, and its camera.
fn app(hour: f64) -> (App, Entity) {
    let settings = SkySettings::default();
    let mut clock = GameClock::at(172.0, hour, settings.calendar.day_ms());
    clock.paused = true;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TunablesPlugin))
        .init_asset::<ScatteringMedium>()
        .add_plugins(SkyPlugin { settings, clock, render_path: RenderPath::Raster });
    app.finish();
    app.cleanup();
    let camera = app.world_mut().spawn(SkyCamera::default()).id();
    app.update();
    app.update();
    (app, camera)
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
}

fn ambient(app: &App, camera: Entity) -> f32 {
    app.world().get::<AmbientLight>(camera).expect("ambient light").brightness
}

fn sun_deg(app: &App) -> f32 {
    app.world().resource::<CurrentSky>().0.celestial.sun.elevation_deg()
}

#[test]
fn the_dusk_hold_follows_its_tunables() {
    // The evening's first quarter hour with the sun between -4 and -1 degrees.
    let hour = (64..96).map(|q| f64::from(q) * 0.25).find(|h| (-4.0..-1.0).contains(&sun_deg(&app(*h).0))).expect("a dusk");
    let (mut app, camera) = app(hour);
    let held = ambient(&app, camera);
    let deg = sun_deg(&app);
    let curve = app.world().resource::<SkyConfig>().0.ambient.sample(deg);
    assert!(held > 0.0 && held > 10.0 * curve, "held at {deg} deg: {held} over {curve}");

    set(&mut app, "exposure.twilight.strength", "0");
    assert_eq!(ambient(&app, camera), curve, "strength 0: the floor's own curve");
    set(&mut app, "exposure.twilight.strength", "0.5");
    assert!((ambient(&app, camera) - f32::midpoint(held, curve)).abs() < 1e-6);
    set(&mut app, "exposure.twilight.strength", "1");
    assert_eq!(ambient(&app, camera), held);
    // The window: closing it before this sun elevation takes the hold away.
    set(&mut app, "exposure.twilight.hold_deg", "-6");
    let fading = ambient(&app, camera);
    assert!(fading > curve && fading < held, "{fading}");
    set(&mut app, "exposure.twilight.end_deg", "0");
    assert!(ambient(&app, camera) < fading, "an earlier end leaves less");
}

#[test]
fn the_cloud_ambient_follows_its_tunables_and_never_the_glow() {
    let (mut app, camera) = app(12.0);
    assert_eq!(ambient(&app, camera), 0.0, "a clear noon has no flat ambient");
    {
        let mut weather = app.world_mut().resource_mut::<WeatherState>();
        weather.0.cloud_cover = 1.0;
        weather.0.cloud_ambient = 0.5;
    }
    app.update();
    let deck = ambient(&app, camera);
    assert!(deck > 0.0);
    assert_eq!(app.world().get::<AtmosphereSettings>(camera).expect("atmosphere").airglow, Vec3::ZERO, "no night glow by day");

    set(&mut app, "sky.cloud.weather_brightness", "0");
    assert!((ambient(&app, camera) / deck - 2.0).abs() < 1e-5, "without the weather's 0.5");
    set(&mut app, "sky.cloud.weather_brightness", "1");
    set(&mut app, "sky.cloud.ambient_nits", "3000");
    assert!((ambient(&app, camera) / deck - 3000.0 / sf_sky::fill::CLOUD_AMBIENT.default_value()).abs() < 1e-5);
    set(&mut app, "sky.cloud.ambient_nits", "0");
    assert_eq!(ambient(&app, camera), 0.0, "0: off");
}
