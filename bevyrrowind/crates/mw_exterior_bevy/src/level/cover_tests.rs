//! Lying snow and ash under the real weather plugin, on a made-up level. No window, no renderer, no install.

use std::sync::Arc;

use bevy::math::{DVec2, DVec3};
use mw_environment_bevy::weather::{WeatherSetup, parse_weather};
use sf_records::{RecordFormat, apply_record_file};
use sf_scenekit_bevy::KitActions;
use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
use sf_sky_bevy::{GameClock, SkyConfig};
use sf_surface_bevy::sf_surface::sample;
use sf_tunables_bevy::TunablesPlugin;
use sf_weather_bevy::{WeatherPlugin, WeatherSite, WorldWeatherMap};

use super::super::cloud_lab::tests::{db_with, shipped};
use super::*;

/// The weather of `level` as the game starts it (the shipped records and looks, the level's own climates, hour and weather), at its first
/// camera, with its cover laid down.
pub(in crate::level) fn weather_of(level: &Level) -> App {
    let mut db = db_with(&shipped());
    let source = db.add_source("level", &[]);
    for file in [mw_weather::LEVEL_CLIMATES, mw_weather::SURFACE_LOOKS] {
        let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(file), RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{file}: {:?}", applied.errors);
    }
    let (ws, hour) = (crate::level::worldspace(&level.name), level.hour.unwrap_or(12.0));
    let force = level.weather.as_deref().map(|w| parse_weather(w).expect("a weather of the game"));
    let mut setup = WeatherSetup::build(&db, DVec3::ZERO, hour, force.as_ref(), 0);
    crate::level::weather_lab::lay(&mut setup, level.climates.as_deref().expect("climates of its own"), &ws, force.as_ref(), hour).unwrap();
    let mut map = WorldWeatherMap::new(setup.raster().unwrap()).with_worldspace(setup.worldspace());
    let eye = level.cameras[0].eye.as_dvec3();
    let at = DVec2::new(eye.x, eye.z);
    map.camera = Some(at);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin))
        .init_resource::<SkyConfig>()
        .insert_resource(GameClock::at(0.0, hour, 24 * MS_PER_HOUR))
        .add_plugins(WeatherPlugin { book: Arc::clone(&setup.book), state: setup.state.clone() })
        .insert_resource(WeatherSite { climates: map.site_at(at), altitude: 0.0 })
        .insert_resource(map)
        // As without the game's own files: only what is drawn has a look.
        .insert_resource(crate::surface_looks::looks(&sf_vfs::Vfs::builder().build(), &setup.cover));
    add(&mut app, level);
    app
}

/// Snow and ash at a place of the level now.
pub(in crate::level) fn lying_at(app: &App, x: f64, z: f64) -> (f32, f32) {
    let (surface, map) = (app.world().resource::<WorldSurface>(), app.world().resource::<WorldWeatherMap>());
    let grid = surface.grid().expect("the level has cells");
    let s = sample(&surface.state, map.map.raster(), grid.worldspace(), DVec2::new(x, z));
    (s.snow, s.ash)
}

fn made_up(cover: &str) -> Level {
    Level::parse(&format!(
        "(name: \"made-up\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))],
          objects: [(shape: Ground(size: (10.0, 10.0)))], weather: \"clear\", climates: \"weather-lab\"{cover})"
    ))
    .expect("it parses")
}

#[test]
fn it_lies_from_the_first_frame_and_stays() {
    let mut app = weather_of(&made_up(", cover: (snow: 0.6, ash: 0.2)"));
    app.update();
    assert_eq!(lying_at(&app, 3.0, -2.0), (0.6, 0.2));
    // Half a day of clear weather, in which snow left alone melts.
    for _ in 0..12 {
        app.world_mut().resource_mut::<GameClock>().skip(MS_PER_HOUR);
        app.update();
    }
    assert_eq!(lying_at(&app, 3.0, -2.0), (0.6, 0.2));
    // The panel's slider.
    let actions = app.world().resource::<KitActions>().clone();
    assert!(actions.has("level.cover.snow") && actions.has("level.cover.ash"));
    app.world_mut().resource_mut::<Lying>().0.snow = 0.0;
    app.update();
    assert_eq!(lying_at(&app, 3.0, -2.0), (0.0, 0.2));
    // At rest it writes nothing.
    app.update();
    let quiet = app.world().resource::<WorldSurface>().generation();
    app.update();
    assert_eq!(app.world().resource::<WorldSurface>().generation(), quiet);
}

#[test]
fn a_level_that_says_nothing_is_bare() {
    let mut app = weather_of(&made_up(""));
    app.update();
    assert_eq!(lying_at(&app, 3.0, -2.0), (0.0, 0.0));
    assert!(app.world().get_resource::<Lying>().is_none());
}
