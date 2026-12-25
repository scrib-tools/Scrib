use std::sync::Arc;

use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use mw_environment_bevy::weather::WeatherSetup;
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue};
use sf_scenekit_bevy::{ActiveKit, KitActions, KitToast, press};
use sf_sky_bevy::{GameClock, SkyConfig};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_weather_bevy::sf_weather::{Override, row};
use sf_weather_bevy::{CurrentWeather, WeatherPlugin, WeatherRecords, WeatherSite, WorldWeather, WorldWeatherMap};
use sf_world::WorldspaceId;

use super::super::cloud_lab::tests::{db_with, shipped};

const LEVEL: &str = "weather-lab";

/// The level's weather as the scene starts it: the shipped records and drawing, the real plugin, at the start camera.
fn lab() -> App {
    let mut db = db_with(&shipped());
    let source = db.add_source("level", &[]);
    for file in [mw_weather::MOVING_RECORDS, mw_weather::LEVEL_CLIMATES] {
        let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(file), RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{file}: {:?}", applied.errors);
    }
    let level = crate::level::find(LEVEL).expect("the level").1;
    let ws: WorldspaceId = crate::level::worldspace(LEVEL);
    let hour = level.hour.expect("the level's hour");
    let mut setup = WeatherSetup::build(&db, DVec3::ZERO, hour, None, 0);
    super::lay(&mut setup, level.climates.as_deref().expect("climates of its own"), &ws, None, hour).unwrap();
    assert_eq!(setup.worldspace(), ws.0);
    let eye = level.cameras[0].eye;
    let mut map = WorldWeatherMap::new(setup.raster().unwrap()).with_worldspace(setup.worldspace());
    let at = DVec2::new(f64::from(eye.x), f64::from(eye.z));
    map.camera = Some(at);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin))
        .init_resource::<SkyConfig>()
        .insert_resource(GameClock::at(0.0, hour, 24 * super::MS_PER_HOUR))
        .add_plugins(WeatherPlugin { book: Arc::clone(&setup.book), state: setup.state.clone() })
        .add_plugins(sf_weathermap_bevy::WeatherMapPlugin)
        .insert_resource(WeatherSite { climates: map.site_at(at), altitude: 0.0 })
        .insert_resource(map)
        .init_resource::<sf_atmos_bevy::CloudWeatherMap>()
        .init_resource::<KitToast>()
        .insert_resource(ActiveKit { scene: format!("level-{LEVEL}"), kit: Kit::parse(&mw_base::GAME.text("levels/weather-lab.kit.ron")).expect("the kit parses") });
    super::add(&mut app);
    app.world_mut().write_message(SetTunable::new("weather.moving", "true", SetBy::CommandLine));
    for _ in 0..3 {
        app.update();
    }
    app
}

/// WE-27 reach: in the level as it starts, the panel's rows work, every kind of travelling weather comes over the start camera when
/// asked for, brings its own weather there, and the switch takes it away.
#[test]
fn every_travelling_weather_comes_over_the_start_camera() {
    let mut app = lab();
    let actions = app.world().resource::<KitActions>().clone();
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let tunables = app.world().resource::<sf_tunables_bevy::Tunables>();
    kit.check_bindings(|n| tunables.id(n).is_some(), |a| actions.has(a)).expect("every row binds something that exists");
    kit.check_options(|o| actions.has_options(o)).expect("the choice has its provider");
    let kinds = super::kinds(app.world());
    assert_eq!(kinds.len(), 3, "{kinds:?}");
    for (i, (kind, name)) in kinds.iter().enumerate() {
        let before = app.world().resource::<GameClock>().now;
        let said = press(app.world_mut(), "next", Some(KitValue::Index(i))).expect("the pick goes through");
        println!("{said}");
        assert!(app.world().resource::<GameClock>().now > before, "{name}: {said}");
        // Within three game hours it covers the place.
        let covered = (0..60).any(|_| {
            app.world_mut().resource_mut::<GameClock>().skip(3 * 60 * 1000);
            app.update();
            let w = app.world();
            let (at, now) = super::here(w).unwrap();
            let (book, state) = (&w.resource::<WeatherRecords>().0, &w.resource::<WorldWeather>().0);
            let site = state.site_under_patches(book, &w.resource::<WeatherSite>().climates, at, now);
            site.iter().any(|(c, share)| c == kind && *share > 0.5)
        });
        assert!(covered, "{name} never covered the start camera");
        let text = super::now_text(app.world()).unwrap();
        assert!(text.contains(name.as_str()), "{text}");
        let near = app.world().resource::<CurrentWeather>().frame.fog.height.density;
        let (at, _) = super::here(app.world()).unwrap();
        let far = app.world().resource::<WorldWeatherMap>().map.sample(at).ch[row::FOG_DENSITY];
        assert!((near - far).abs() < 1e-4 + 0.01 * near, "{name}: fog here {near}, on the map {far}");
    }
    // Each can be asked to stand here: it comes, and is still over the camera hours later.
    for (i, (kind, name)) in kinds.iter().enumerate() {
        let said = press(app.world_mut(), "park", Some(KitValue::Index(i))).expect("the pick goes through");
        app.update();
        app.world_mut().resource_mut::<GameClock>().skip(3 * super::MS_PER_HOUR);
        app.update();
        let w = app.world();
        let (at, now) = super::here(w).unwrap();
        let site = w.resource::<WorldWeather>().0.site_under_patches(&w.resource::<WeatherRecords>().0, &w.resource::<WeatherSite>().climates, at, now);
        assert!(site.iter().any(|(c, share)| c == kind && *share > 0.99), "{name}: {said}, {site:?}");
        app.world_mut().resource_mut::<GameClock>().skip(3 * super::MS_PER_HOUR);
    }
    app.world_mut().write_message(SetTunable::new("weather.moving", "false", SetBy::Console));
    for _ in 0..3 {
        app.update();
    }
    assert!(super::kinds(app.world()).is_empty() && super::now_text(app.world()).is_none(), "off: nothing travels");
    assert!(press(app.world_mut(), "next", Some(KitValue::Index(0))).map_or(true, |said| said.contains("switch it on")));
}

/// A talk's answer brings the weather its rule file names over the player, and another lets it go.
#[test]
fn an_answer_in_a_talk_brings_weather() {
    use mw_rpg_bevy::dialogue::checks::WorldEffect;
    use sf_rpg::rules::DialogueEffect;
    let mut app = lab();
    app.add_message::<WorldEffect>().add_systems(Update, crate::weather_effects::ask_weather.before(sf_weather_bevy::WeatherSystems::Evaluate));
    let kinds = super::kinds(app.world());
    let kind = app.world().resource::<WeatherRecords>().0.climate_id(kinds[0].0).clone();
    let standing = |app: &App| {
        let now = super::here(app.world()).unwrap().1;
        let parked = |o: &Override| matches!(o, Override::Park(p) if p.kind == kind && p.start <= now && now < p.until);
        app.world().resource::<WorldWeather>().0.overrides.iter().filter(|o| parked(o)).count()
    };
    app.world_mut().write_message(WorldEffect(DialogueEffect::Weather { kind: kind.clone(), radius_m: 1500, minutes: 180, grow_minutes: 30 }));
    app.update();
    app.world_mut().resource_mut::<GameClock>().skip(super::MS_PER_HOUR);
    app.update();
    assert_eq!(standing(&app), 1);
    app.world_mut().write_message(WorldEffect(DialogueEffect::WeatherEnds(kind.clone())));
    app.update();
    app.world_mut().resource_mut::<GameClock>().skip(super::MS_PER_HOUR);
    app.update();
    assert_eq!(standing(&app), 0, "it went before its three hours were over");
}

/// Morrowind's own regions have none of the levels' climates.
#[test]
fn no_region_has_a_level_climate() {
    let text = mw_base::GAME.text(mw_weather::LEVEL_CLIMATES);
    assert!(text.matches("id: \"").count() > 0 && text.matches("id: \"").count() == text.matches("id: \"level/").count());
    assert!(!mw_weather::climate_id("Bitter Coast Region").as_str().starts_with(RecordId::new("level/").as_str()));
}

/// WE-27 reach: the lab's ridge is in its climates' relief and the game's records heed it: the rain and storms that come lean on it.
#[test]
fn the_labs_ridge_steers_the_travelling_weather() {
    let app = lab();
    let w = app.world();
    let raster = w.resource::<WorldWeatherMap>().map.raster();
    let (squares, heights) = (raster.squares(), raster.heights().expect("a relief"));
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a square of the lab")]
    let at = |x: f64| heights[(((x + 6000.0) / 500.0) as u32 + 8 * squares.0) as usize];
    assert!(at(2250.0) > 250.0 && at(0.0) < 1.0 && at(3500.0) < 1.0, "the ridge stands where the level's boxes do");
    let (book, state) = (&w.resource::<sf_weather_bevy::WeatherRecords>().0, &w.resource::<sf_weather_bevy::WorldWeather>().0);
    let (mut before, mut behind) = (0.0, 0.0);
    for i in 0..3000 {
        for p in state.rain_patches(book, f64::from(i) * 2.0) {
            before += p.weight_at(DVec2::new(1750.0, 0.0));
            behind += p.weight_at(DVec2::new(3000.0, 0.0));
        }
    }
    assert!(before > 1.3 * behind, "{before} before the ridge, {behind} behind it");
}
