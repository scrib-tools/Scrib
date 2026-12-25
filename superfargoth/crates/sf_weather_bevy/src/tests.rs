#![allow(clippy::float_cmp)]

use std::time::Instant;

use bevy_app::App;
use sf_sky_bevy::sf_ids::clock::hours_ms;
use sf_weather::sf_wind::{Wind, WindSource};
use sf_weather::{Climate, SkyTerms, WeatherPreset, WindTerms};

use super::*;

fn id(s: &str) -> sf_records::RecordId {
    sf_records::RecordId::new(s)
}

fn book() -> WeatherBook {
    let clear = WeatherPreset {
        sky: SkyTerms {
            haze: 20.0,
            ..SkyTerms::default()
        },
        wind: WindTerms {
            speed: [2.0, 4.0],
            ..WindTerms::default()
        },
        ..WeatherPreset::default()
    };
    let ash = WeatherPreset {
        sky: SkyTerms {
            haze: 24.0,
            dust: 4.0,
            ..SkyTerms::default()
        },
        wind: WindTerms {
            speed: [10.0, 12.0],
            storm: 1.0,
            ..WindTerms::default()
        },
        ..WeatherPreset::default()
    };
    let source = WindSource::radial(sf_coords::WorldPos::default(), 6.0, 3000.0);
    let climate = Climate {
        weights: vec![(id("clear"), 1.0)],
        storm_source: Some(source),
        ..Climate::default()
    };
    WeatherBook::new(
        [(id("clear"), clear), (id("ash"), ash)],
        [(id("land"), climate)],
        [],
    )
}

fn app() -> App {
    let book = Arc::new(book());
    let mut app = App::new();
    app.insert_resource(GameClock::default())
        .init_resource::<SkyConfig>()
        .init_resource::<sf_sky_bevy::WeatherState>()
        .insert_resource(WindField::new(
            Wind::default(),
            sf_weather::sf_wind::WindSettings::default(),
        ))
        .add_plugins(WeatherPlugin {
            book,
            state: WeatherState::new(7),
        });
    app
}

fn site(app: &mut App) {
    let land = app
        .world()
        .resource::<WeatherRecords>()
        .0
        .climate(&id("land"))
        .unwrap();
    app.world_mut()
        .resource_mut::<WeatherSite>()
        .climates
        .push((land, 1.0));
}

#[test]
fn no_site_keeps_the_sky() {
    let mut app = app();
    app.update();
    assert!(!app.world().resource::<CurrentWeather>().valid);
    assert_eq!(
        app.world().resource::<sf_sky_bevy::WeatherState>().0.haze,
        sf_sky_bevy::sf_sky::Weather::default().haze
    );
}

#[test]
fn frame_drives_sky_and_wind() {
    let mut app = app();
    site(&mut app);
    app.update();
    let w = app.world();
    let current = w.resource::<CurrentWeather>();
    assert!(current.valid);
    assert_eq!(w.resource::<sf_sky_bevy::WeatherState>().0.haze, 20.0);
    let speed = w.resource::<WindField>().state.wind.speed();
    assert!((2.0..=4.0).contains(&speed), "{speed}");
    assert_eq!(w.resource::<WindField>().state.sources().count(), 0);

    app.world_mut().resource_mut::<WeatherOverrides>().haze = Some(5.0);
    app.update();
    assert_eq!(
        app.world().resource::<sf_sky_bevy::WeatherState>().0.haze,
        5.0
    );
}

/// What is pinned of the wind holds while the weather changes; the rest stays the weather's, and let go it all is again.
#[test]
fn a_pinned_wind_is_not_the_weathers() {
    let mut app = app();
    site(&mut app);
    app.update();
    let wind = |app: &App| app.world().resource::<WindField>().state.wind;
    let own = wind(&app);
    let pin = |app: &mut App, pin: WindPin| {
        app.world_mut().resource_mut::<WeatherOverrides>().wind = pin;
        app.update();
    };
    pin(&mut app, WindPin { speed_mps: Some(9.0), ..WindPin::default() });
    assert!((wind(&app).velocity - 9.0 * own.velocity.normalize()).length() < 1e-4, "its way is still the weather's");
    assert_eq!(wind(&app).gustiness, own.gustiness);
    let all = WindPin { speed_mps: Some(5.0), toward: Some(Vec2::new(0.0, -2.0)), gustiness: Some(0.0) };
    pin(&mut app, all);
    app.world_mut().resource_mut::<WorldWeather>().0.force(&id("land"), &id("storm"), 0.0, Some(0.0), Some(48.0));
    for _ in 0..5 {
        app.update();
    }
    assert_eq!((wind(&app).velocity, wind(&app).gustiness), (Vec2::new(0.0, -5.0), 0.0));
    pin(&mut app, WindPin { speed_mps: Some(0.0), ..all });
    assert_eq!(wind(&app).velocity.length(), 0.0);
    pin(&mut app, WindPin::default());
    assert_eq!(wind(&app), *app.world().resource::<CurrentWeather>().frame.wind());
}

#[test]
fn forced_storm_adds_one_source() {
    let mut app = app();
    site(&mut app);
    let now = 12.0;
    app.world_mut().resource_mut::<WorldWeather>().0.force(
        &id("land"),
        &id("ash"),
        now - 48.0,
        Some(0.0),
        Some(1000.0),
    );
    for _ in 0..3 {
        app.update();
    }
    let w = app.world();
    assert_eq!(w.resource::<sf_sky_bevy::WeatherState>().0.dust, 4.0);
    let sources: Vec<_> = w
        .resource::<WindField>()
        .state
        .sources()
        .map(|(_, s)| s.strength)
        .collect();
    assert_eq!(sources, vec![6.0]);
}

/// Gate (weather.md "WE3 as built"): evaluate + apply ≤ 0.05 ms per frame.
#[test]
fn cost_per_frame() {
    let mut app = app();
    site(&mut app);
    app.update();
    let n: u32 = 2000;
    let t0 = Instant::now();
    for i in 0..n {
        app.world_mut().resource_mut::<GameClock>().skip(8_640 * u64::from(i)); // 1e-4 day × i
        app.update();
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
    let eval = app.world().resource::<WeatherStats>().mean_ms;
    println!("app.update {ms:.4} ms/frame, weather evaluate mean {eval:.5} ms");
    assert!(eval < 0.05, "{eval} ms");
}

/// Two presets with clouds and fog: a clear sky and an overcast one.
fn sky_book() -> WeatherBook {
    use sf_weather::{CloudTerms, FogTerms};
    let clear = WeatherPreset {
        clouds: CloudTerms {
            coverage: 0.2,
            speed: 10.0,
            ..CloudTerms::default()
        },
        ..WeatherPreset::default()
    };
    let overcast = WeatherPreset {
        clouds: CloudTerms {
            coverage: 0.95,
            speed: 15.0,
            ..CloudTerms::default()
        },
        sky: SkyTerms {
            overcast_dimming: 0.7,
            deck_light: [0.5, 0.25],
            fog_light: 0.4,
            cloud_ambient_by_hour: sf_sky_bevy::sf_sky::KeyCurve::constant(0.6),
            ..SkyTerms::default()
        },
        fog: FogTerms {
            height_density: 1e-3,
            bank_density: 0.02,
            albedo: glam::Vec3::new(0.5, 0.4, 0.3),
            ..FogTerms::default()
        },
        ..WeatherPreset::default()
    };
    let climate = Climate {
        weights: vec![(id("clear"), 1.0)],
        ..Climate::default()
    };
    WeatherBook::new(
        [(id("clear"), clear), (id("overcast"), overcast)],
        [(id("land"), climate)],
        [],
    )
}

fn sky_app() -> App {
    let mut app = app();
    app.insert_resource(WeatherRecords(Arc::new(sky_book())))
        .insert_resource(sf_atmos_bevy::Clouds {
            settings: sf_atmos_bevy::sf_atmos::CloudSettings::default(),
            enabled: true,
            shadows: false,
            glows: [bevy_math::Vec4::ZERO; sf_atmos_bevy::GLOWS],
            temporal: sf_atmos_bevy::sf_atmos::CloudTemporal::default(),
        })
        .insert_resource(sf_atmos_bevy::Fog {
            settings: FogSettings::default(),
            enabled: true,
            froxels: None,
            view_ambient: sf_atmos_bevy::sf_atmos::VIEW_AMBIENT_IN_FOG,
        });
    site(&mut app);
    app
}

fn set_hours(app: &mut App, hours: f64) {
    app.world_mut().resource_mut::<GameClock>().now = sf_sky_bevy::GameInstant(hours_ms(hours));
    app.update();
}

#[test]
fn frame_drives_clouds_and_fog() {
    let mut app = sky_app();
    app.world_mut().resource_mut::<WorldWeather>().0.force(
        &id("land"),
        &id("overcast"),
        -100.0,
        Some(0.0),
        Some(1e4),
    );
    app.world_mut().resource_mut::<WeatherOverrides>().fog_scale = Some(2.0);
    set_hours(&mut app, 10.0);
    let w = app.world();
    let frame = &w.resource::<CurrentWeather>().frame;
    let clouds = w.resource::<sf_atmos_bevy::Clouds>().settings.weather;
    assert_eq!(clouds, frame.clouds);
    assert!((clouds.coverage - 0.95).abs() < 1e-5);
    assert!((clouds.wind.length() - 15.0).abs() < 1e-3);
    let fog = w.resource::<sf_atmos_bevy::Fog>().settings;
    assert!((fog.height.density - 2e-3).abs() < 1e-7);
    assert!((fog.banks.layer.density - 0.04).abs() < 1e-6);
    assert_eq!(fog.albedo, glam::Vec3::new(0.5, 0.4, 0.3));
    // The renderer's look fields stay.
    assert_eq!(fog.far, FogSettings::default().far);
    let sky = &w.resource::<sf_sky_bevy::WeatherState>().0;
    assert!((sky.cloud_cover - clouds.mean_cover()).abs() < 1e-6);
    assert!((sky.overcast_dimming - 0.7).abs() < 1e-6);
    assert!((sky.deck_light[0] - 0.5).abs() < 1e-6 && (sky.deck_light[1] - 0.25).abs() < 1e-6);
    assert!((sky.cloud_ambient - 0.6).abs() < 1e-6 && (sky.fog_light - 0.4).abs() < 1e-6);
    // The fog's share of the day's light, by the sun; the night's is whole.
    let settings = sf_sky_bevy::sf_sky::SkySettings::default();
    for (hour, share) in [(12.0, 0.4), (0.0, 1.0)] {
        let clock = sf_sky_bevy::sf_sky::SkyClock::at(172.0, hour, &settings.calendar);
        app.insert_resource(sf_sky_bevy::CurrentSky(settings.evaluate(&clock, &sf_sky_bevy::sf_sky::Weather::default())));
        set_hours(&mut app, 10.05);
        let got = app.world().resource::<sf_atmos_bevy::Fog>().settings.ambient;
        assert!((got - share).abs() < 1e-5, "{got} at {hour}");
    }

    // A pinned genus keeps the weather's wind.
    let pin = CloudWeather::preset(sf_atmos_bevy::sf_atmos::CloudPreset::Cirrus);
    app.world_mut().resource_mut::<WeatherOverrides>().clouds = Some(pin);
    set_hours(&mut app, 10.1);
    let clouds = app.world().resource::<sf_atmos_bevy::Clouds>().settings.weather;
    assert_eq!(clouds.coverage, pin.coverage);
    assert!((clouds.wind.length() - 15.0).abs() < 1e-3);
}

/// `sky.haze.scale` and `sky.fog.scale` (cloud lab "Image" tab, WE-23) multiply the weather's haze and fog densities.
#[test]
fn look_scales_multiply_haze_and_fog() {
    let mut app = sky_app();
    app.add_plugins(sf_tunables_bevy::TunablesPlugin);
    app.world_mut().resource_mut::<WorldWeather>().0.force(&id("land"), &id("overcast"), -100.0, Some(0.0), Some(1e4));
    set_hours(&mut app, 10.0);
    let haze = app.world().resource::<sf_sky_bevy::WeatherState>().0.haze;
    let fog = app.world().resource::<sf_atmos_bevy::Fog>().settings.height.density;
    assert!(haze > 0.0 && fog > 0.0);
    for (name, value) in [("sky.haze.scale", "0.5"), ("sky.fog.scale", "0.25")] {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new(name, value, sf_tunables_bevy::SetBy::Console));
    }
    app.update();
    set_hours(&mut app, 10.01);
    let w = app.world();
    let frame = &w.resource::<CurrentWeather>().frame;
    assert!((w.resource::<sf_sky_bevy::WeatherState>().0.haze - 0.5 * frame.sky.haze).abs() < 1e-4 * haze);
    assert!((w.resource::<sf_atmos_bevy::Fog>().settings.height.density - 0.25 * frame.fog.height.density).abs() < 1e-4 * fog);
    assert!(TUNABLES.iter().any(|d| d.name() == "sky.haze.scale") && TUNABLES.iter().any(|d| d.name() == "sky.fog.scale"));
}

/// `sky.fog.precip_local` and `sky.fog.precip_reach_m` (WE-23) set the fog's locality reach the renderer
/// draws with: on by default at the declared reach, off gives one sky-wide layer (reach 0).
#[test]
fn precipitation_fog_reach_follows_its_tunables() {
    let mut app = sky_app();
    app.add_plugins(sf_tunables_bevy::TunablesPlugin);
    app.world_mut().resource_mut::<WorldWeather>().0.force(&id("land"), &id("overcast"), -100.0, Some(0.0), Some(1e4));
    set_hours(&mut app, 10.0);
    let reach = |app: &App| app.world().resource::<sf_atmos_bevy::Fog>().settings.local.reach;
    assert_eq!(reach(&app), FOG_PRECIP_REACH.default_value());
    let mut hours = 10.0;
    for (name, value, want) in [("sky.fog.precip_local", "false", 0.0), ("sky.fog.precip_local", "true", 1_000.0), ("sky.fog.precip_reach_m", "2500", 2_500.0)] {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new(name, value, sf_tunables_bevy::SetBy::Console));
        app.update();
        hours += 0.01;
        set_hours(&mut app, hours);
        assert_eq!(reach(&app), want, "{name} = {value}");
    }
    assert!(TUNABLES.iter().any(|d| d.name() == "sky.fog.precip_local") && TUNABLES.iter().any(|d| d.name() == "sky.fog.precip_reach_m"));
}

/// A forced change clear -> overcast over 2 h glides (no step larger than a
/// smooth ramp's) and the clouds lead the fog (weather.md "Transitions").
#[test]
fn transition_glides_clouds_lead() {
    let mut app = sky_app();
    set_hours(&mut app, 10.0);
    let start = 10.0;
    app.world_mut().resource_mut::<WorldWeather>().0.force(
        &id("land"),
        &id("overcast"),
        start,
        Some(2.0),
        Some(100.0),
    );
    let steps = 400;
    let (mut last_cov, mut last_fog) = (None::<f32>, None::<f32>);
    let (mut max_cloud_step, mut max_fog_step) = (0.0f32, 0.0f32);
    let mut cloud_half = None;
    let mut fog_half = None;
    for i in 0..=steps {
        let h = start + 2.0 * f64::from(i) / f64::from(steps);
        set_hours(&mut app, h);
        let w = app.world();
        let cov = w.resource::<sf_atmos_bevy::Clouds>().settings.weather.coverage;
        let fog = w.resource::<sf_atmos_bevy::Fog>().settings.height.density;
        if let Some(c) = last_cov {
            max_cloud_step = max_cloud_step.max((cov - c).abs());
        }
        if let Some(f) = last_fog {
            max_fog_step = max_fog_step.max((fog - f).abs());
        }
        last_cov = Some(cov);
        last_fog = Some(fog);
        if cloud_half.is_none() && cov >= 0.2 + 0.5 * 0.75 {
            cloud_half = Some(i);
        }
        if fog_half.is_none() && fog >= 0.5e-3 {
            fog_half = Some(i);
        }
    }
    assert!((last_cov.unwrap() - 0.95).abs() < 1e-4, "{last_cov:?}");
    assert!((last_fog.unwrap() - 1e-3).abs() < 1e-7, "{last_fog:?}");
    // A smoothstep over 60 % of 400 steps rises at most 1.5/240 per step.
    assert!(max_cloud_step < 0.75 * 1.6 / 240.0, "cloud step {max_cloud_step}");
    assert!(max_fog_step < 1e-3 * 1.6 / 240.0, "fog step {max_fog_step}");
    assert!(cloud_half.unwrap() < fog_half.unwrap(), "{cloud_half:?} {fog_half:?}");
}

pub(crate) fn storm_app() -> App {
    let storm = WeatherPreset {
        precipitation: vec![sf_weather::PrecipTerm { kind: id("rain"), intensity: 0.8 }],
        cues: vec![sf_weather::Cue { sound: id("rain_loop"), volume: 1.0 }],
        lightning: Some(sf_weather::Lightning {
            per_hour: 100.0,
            thunder: vec![id("thunder")],
            ..sf_weather::Lightning::default()
        }),
        ..WeatherPreset::default()
    };
    let climate = Climate {
        weights: vec![(id("storm"), 1.0)],
        ..Climate::default()
    };
    let book = Arc::new(WeatherBook::new(
        [(id("storm"), storm)],
        [(id("land"), climate)],
        [(id("rain"), sf_weather::PrecipKind::default())],
    ));
    let mut app = App::new();
    app.insert_resource(GameClock::default())
        .init_resource::<SkyConfig>()
        .init_resource::<sf_sky_bevy::WeatherState>()
        .init_resource::<sf_precip_bevy::Precip>()
        .add_plugins(WeatherPlugin { book, state: WeatherState::new(3) });
    site(&mut app);
    app
}

#[test]
fn frame_drives_precip_cues_and_lightning() {
    let mut app = storm_app();
    app.update();
    let p = app.world().resource::<sf_precip_bevy::Precip>().clone();
    let slot = p.slots[0].expect("rain falls");
    assert_eq!(slot.shape, sf_precip_bevy::PrecipShape::Streak);
    assert!((slot.intensity - 0.8).abs() < 1e-5, "{}", slot.intensity);
    assert!(p.slots[1].is_none());
    assert!(p.brightness > 0.5, "noon without sky: day light");
    let loops: Vec<_> = app
        .world_mut()
        .resource_mut::<Messages<WeatherSound>>()
        .drain()
        .collect();
    assert_eq!(loops, vec![WeatherSound::Loop { sound: id("rain_loop"), volume: 1.0, region: false }]);
    // ~100 strikes per game hour: step the clock until one fires.
    let mut struck = false;
    for _ in 0..400 {
        app.world_mut().resource_mut::<GameClock>().skip(hours_ms(0.05));
        app.update();
        if !app.world().resource::<LightningFlash>().live.is_empty() {
            struck = true;
            break;
        }
    }
    assert!(struck, "no strike");
    let flash = app.world().resource::<LightningFlash>();
    assert!(flash.level > 0.5, "{flash:?}");
    // No real clock in the test: the thunder is due now (delay counted from 0
    // only when real time runs), so it waits; the light spawns next frame.
    app.update();
    let lights = app
        .world_mut()
        .query_filtered::<&bevy_light::DirectionalLight, With<LightningLight>>()
        .iter(app.world())
        .count();
    assert_eq!(lights, 1);
}

#[test]
fn slots_keep_their_kind_through_a_crossfade() {
    use sf_weather::PrecipIx;
    let mut a = [None; sf_precip_bevy::SLOTS];
    assign_slots(&mut a, &[(PrecipIx(1), 1.0)]);
    assert_eq!(a, [Some(PrecipIx(1)), None]);
    assign_slots(&mut a, &[(PrecipIx(0), 0.9), (PrecipIx(1), 0.2)]);
    assert_eq!(a, [Some(PrecipIx(1)), Some(PrecipIx(0))], "rain stays in its box");
    assign_slots(&mut a, &[(PrecipIx(0), 1.0)]);
    assert_eq!(a, [None, Some(PrecipIx(0))]);
    assert!(precip_brightness(-0.5, 0.0, 0.0) < 0.05);
    assert!(precip_brightness(0.5, 1.0, 0.0) < precip_brightness(0.5, 0.0, 0.0));
    assert!(lightning_direction(0.0).y < -0.5, "light shines down");
}

#[test]
fn only_near_strikes_light_the_land() {
    assert!((near_factor(1000.0) - 1.0).abs() < 1e-6);
    assert!(near_factor(6000.0) > 0.0 && near_factor(6000.0) < 1.0);
    assert!(near_factor(12_000.0).abs() < 1e-6);
}

/// Runs a console line on the app's world; returns the lines it logged.
fn console(app: &mut App, line: &str) -> Result<Vec<String>, String> {
    let world = app.world_mut();
    world.resource_scope(|world, mut c: Mut<sf_console_bevy::DevConsole>| {
        let before = c.log().lines().last().map_or(0, |l| l.seq);
        let r = c.exec(world, line).map_err(|e| e.to_string());
        let out = c.log().lines().filter(|l| l.seq > before).map(|l| l.text.clone()).collect();
        r.map(|()| out)
    })
}

#[test]
fn surface_steps_on_game_time_and_the_console_drives_it() {
    let mut app = app();
    let land = app.world().resource::<WeatherRecords>().0.climate(&id("land")).unwrap();
    let raster = ClimateRaster::new(DVec2::ZERO, 128.0, 2, 2, &[Some(land); 4], 256.0).unwrap();
    app.insert_resource(WorldWeatherMap::new(raster).with_worldspace(id("ws")));
    set_hours(&mut app, 100.0);
    app.update();
    {
        let s = app.world().resource::<WorldSurface>();
        assert!((s.state.t_h - 100.0).abs() < 1e-9, "stepped to the clock: {}", s.state.t_h);
        assert_eq!(s.grid().map(sf_surface::CellGrid::len), Some(64));
    }
    console(&mut app, "surface set wet 0.5 land").unwrap();
    assert_eq!(app.world().resource::<WorldSurface>().state.climate(land).wet, 0.5);
    console(&mut app, "surface set wet 0.25 all").unwrap();
    let climates = u32::try_from(app.world().resource::<WeatherRecords>().0.climate_count()).expect("few");
    let state = &app.world().resource::<WorldSurface>().state;
    assert!(climates > 0 && (0..climates).all(|c| state.climate(ClimateIx(c)).wet == 0.25), "every climate, without a camera's site");
    console(&mut app, "surface set wet 0.5 land").unwrap();
    // Clear weather, no drying rate: 1 / dry_h (0.5 per hour) dries it in one hour.
    set_hours(&mut app, 101.0);
    app.update();
    assert!(app.world().resource::<WorldSurface>().state.climate(land).wet < 1e-5);
    // Cover on every cell the climate weighs; it decays (ash 4x slower) when nothing falls.
    console(&mut app, "surface set ash 1 land").unwrap();
    assert_eq!(app.world().resource::<WorldSurface>().state.active_cells(), 64);
    site(&mut app);
    console(&mut app, "surface set puddle 0.25").unwrap();
    let dump = console(&mut app, "surface dump").unwrap();
    assert!(dump[0].starts_with("surface t 101.00 h") && dump[0].contains("64 active cells"), "{dump:?}");
    assert!(dump.iter().any(|l| l.contains("land wet 0.000 puddle 0.250")), "{dump:?}");
    assert!(dump.iter().any(|l| l.starts_with("cells ws: 64 active (0 snow, 64 ash)")), "{dump:?}");
    console(&mut app, "surface clear").unwrap();
    assert_eq!(app.world().resource::<WorldSurface>().state.active_cells(), 0);
    assert!(console(&mut app, "surface set wet 0.5 nowhere").is_err());
    // Every change the GPU copy follows bumps the generation; the debug view is a resource.
    let g = app.world().resource::<WorldSurface>().generation();
    console(&mut app, "surface set wet 0.25 land").unwrap();
    assert_eq!(app.world().resource::<WorldSurface>().generation(), g + 1);
    console(&mut app, "surface debug exposure").unwrap();
    assert_eq!(app.world().resource::<SurfaceDebug>().0, sf_surface::view::DebugView::Exposure);
    assert!(console(&mut app, "surface debug wet").is_err());
    console(&mut app, "surface clear").unwrap();
    assert_eq!(app.world().resource::<WorldSurface>().generation(), g + 2);
    // A save round trip through the book.
    let book = app.world().resource::<WeatherRecords>().0.clone();
    let mut s = app.world_mut().resource_mut::<WorldSurface>();
    s.state.set_climate(land, sf_surface::Channel::Wet, 0.75);
    let save = s.save(&book);
    s.restore(None, &book);
    assert!(!s.state.started(), "a v1 save starts over");
    s.restore(Some(&save), &book);
    assert!((s.state.climate(land).wet - 0.75).abs() <= sf_surface::QUANTUM);
}

/// `surface probe [x z] [half_m]` leaves the request the renderer takes, and a finished probe's
/// lines reach the console once; `surface set` still refuses an amount outside 0..1.
#[test]
fn surface_probe_asks_and_prints() {
    let mut app = app();
    let take = |app: &mut App| app.world_mut().resource_mut::<SurfaceProbe>().take_request();
    assert_eq!(app.world().resource::<SurfaceProbe>().status(), ProbeStatus::Idle);
    // (`console` returns the lines after the log's last one: give it one.)
    console(&mut app, "surface clear").unwrap();
    let out = console(&mut app, "surface probe").unwrap();
    assert!(out[0].starts_with("surface probe: asked for +-16 m around the camera"), "{out:?}");
    assert_eq!(app.world().resource::<SurfaceProbe>().status(), ProbeStatus::Pending);
    assert_eq!(take(&mut app), Some(ProbeRequest { center: None, half_m: 16.0 }));
    assert_eq!(take(&mut app), None);
    console(&mut app, "surface probe 8").unwrap();
    assert_eq!(take(&mut app), Some(ProbeRequest { center: None, half_m: 8.0 }));
    console(&mut app, "surface probe -2105.5 -3043.75").unwrap();
    assert_eq!(take(&mut app), Some(ProbeRequest { center: Some(DVec2::new(-2105.5, -3043.75)), half_m: 16.0 }));
    let out = console(&mut app, "surface probe 10 -20 4").unwrap();
    assert!(out[0].starts_with("surface probe: asked for +-4 m around x 10 z -20"), "{out:?}");
    assert_eq!(take(&mut app), Some(ProbeRequest { center: Some(DVec2::new(10.0, -20.0)), half_m: 4.0 }));
    for bad in ["surface probe here", "surface probe 0.5", "surface probe 1 2 500", "surface probe 1 2 x"] {
        assert!(console(&mut app, bad).is_err(), "{bad}");
    }
    assert_eq!(take(&mut app), None);
    // The renderer hands the text over; the console shows it once.
    let lines = |app: &App| app.world().resource::<sf_console_bevy::DevConsole>().log().lines().map(|l| l.text.clone()).collect::<Vec<_>>();
    app.world_mut().resource_mut::<SurfaceProbe>().finish(vec!["surface probe: a".into(), "surface probe: b".into()]);
    assert_eq!(app.world().resource::<SurfaceProbe>().status(), ProbeStatus::Done);
    let before = lines(&app).len();
    app.update();
    assert_eq!(lines(&app)[before..], ["surface probe: a", "surface probe: b"]);
    app.update();
    assert_eq!(lines(&app).len(), before + 2);
    assert_eq!(app.world().resource::<SurfaceProbe>().lines().len(), 2);
    assert!(console(&mut app, "surface set wet 2 land").is_err());
    assert!(console(&mut app, "surface set wet").is_err());
}

#[test]
fn capped_slot_follows_the_drift_formula() {
    let rain = sf_precip_bevy::PrecipSlot { fall_speed: 8.0, wind_follow: 0.8, ..sf_precip_bevy::PrecipSlot::default() };
    let wind = Vec2::new(3.0, 4.0);
    let s = capped_slot(rain, wind, 20.0);
    let want = sf_weather::drop_drift(5.0 * 0.8, 8.0, 20.0);
    assert!((s.wind_follow * 5.0 - want).abs() < 1e-5, "{} vs {want}", s.wind_follow * 5.0);
    assert!(sf_weather::tilt_deg(s.wind_follow * 5.0, 8.0) < 20.0);
    // Calm: nothing to rescale.
    assert_eq!(capped_slot(rain, Vec2::ZERO, 20.0), rain);
}

#[test]
fn precip_leans_in_the_smoothed_capped_wind_and_flips_back() {
    let mut app = storm_app();
    app.update();
    let target = app.world().resource::<CurrentWeather>().frame.wind().velocity;
    let cap = app.world().resource::<CurrentWeather>().frame.precip_tilt_max_deg;
    assert_eq!(cap, sf_weather::UNCAPPED_DEG, "default presets don't cap");
    let p = app.world().resource::<sf_precip_bevy::Precip>().clone();
    // First frame snaps to the frame's wind (no wind field here: profile 1).
    assert!(p.wind.distance(target) < 1e-4, "{:?} vs {target:?}", p.wind);
    let slot = p.slots[0].expect("rain falls");
    let want = sf_weather::drop_drift(target.length() * 0.8, slot.fall_speed, cap);
    assert!((slot.wind_follow * p.wind.length() - want).abs() < 1e-4);
    // A/B off: the frame's wind and the kind's own share.
    app.world_mut().resource_mut::<PrecipWind>().slant_cap = false;
    app.update();
    let p = app.world().resource::<sf_precip_bevy::Precip>().clone();
    assert_eq!(p.wind, app.world().resource::<CurrentWeather>().frame.wind().velocity);
    assert!((p.slots[0].expect("rain falls").wind_follow - 0.8).abs() < 1e-6);
}

#[test]
fn cloud_wind_speed_keeps_the_weather_direction() {
    let w = cloud_wind(Vec2::new(3.0, 4.0), 10.0);
    assert!((w - Vec2::new(6.0, 8.0)).length() < 1e-5, "{w}");
    assert_eq!(cloud_wind(Vec2::ZERO, 5.0), Vec2::new(5.0, 0.0), "calm weather: +X");
    assert_eq!(cloud_wind(Vec2::new(1.0, 0.0), -2.0), Vec2::ZERO, "no negative speed");
}

#[test]
fn the_books_genus_table_reaches_the_cloud_shape_and_follows_a_new_book() {
    use sf_atmos_bevy::sf_atmos::{GenusEntry, GenusTable};
    let mut app = sky_app();
    app.init_resource::<sf_atmos_bevy::CloudShape2>();
    app.update();
    assert_eq!(app.world().resource::<sf_atmos_bevy::CloudShape2>().0.genus, GenusTable::default(), "no genera: cloudscape's table");
    let mut book = sky_book();
    let entry = GenusEntry { erosion: 2.5, ..GenusEntry::cloudscape(0.5) };
    book.set_genera([(id("lumpy"), sf_weather::CloudGenus { position: 0.5, profile: entry.profile, erosion: 2.5, ..Default::default() })]);
    app.insert_resource(WeatherRecords(Arc::new(book)));
    app.update();
    assert_eq!(app.world().resource::<sf_atmos_bevy::CloudShape2>().0.genus.at(0.2).erosion, 2.5);
}

#[test]
fn the_books_cloud_forms_reach_the_renderer() {
    let mut app = sky_app();
    app.init_resource::<sf_atmos_bevy::CloudForms>();
    let mut db = sf_records::RecordDb::new();
    sf_weather::register_kinds(&mut db).unwrap();
    let base = db.add_source("base", &[]);
    db.define(base, id("clear"), WeatherPreset::default()).unwrap();
    db.define(base, id("land"), Climate { weights: vec![(id("clear"), 1.0)], ..Climate::default() }).unwrap();
    db.define(base, id("lump"), sf_weather::CloudForm { edge: 0.33, ..Default::default() }).unwrap();
    db.define(base, id("heap"), sf_weather::CloudGenus { forms: vec![id("lump")], ..Default::default() }).unwrap();
    app.insert_resource(WeatherRecords(Arc::new(WeatherBook::from_db(&db))));
    app.update();
    let forms = app.world().resource::<sf_atmos_bevy::CloudForms>();
    assert_eq!(forms.recipes.iter().map(|r| r.edge).collect::<Vec<_>>(), [0.33]);
    assert!(forms.own.is_none(), "the weather brings none itself");
    // A weather with forms of its own: they come with it.
    let own = sf_weather::WeatherForms { shapes: vec![id("lump")], size: 1.5, ..Default::default() };
    let preset = WeatherPreset { clouds: sf_weather::CloudTerms { forms: Some(own), ..Default::default() }, ..Default::default() };
    db.define(base, id("clear"), preset).unwrap();
    app.insert_resource(WeatherRecords(Arc::new(WeatherBook::from_db(&db))));
    app.update();
    app.update();
    let (own, share) = app.world().resource::<sf_atmos_bevy::CloudForms>().own.expect("the weather's own");
    assert_eq!((own.size, own.set.count, share), (1.5, sf_atmos_bevy::sf_atmos::forms::FORM_SEEDS, 1.0));
}

/// `sky.fog.valley` switches the book, live, and again after a hot reload replaced it.
#[test]
fn the_valley_switch_follows_its_tunable_and_survives_a_reload() {
    let mut app = sky_app();
    app.add_plugins(sf_tunables_bevy::TunablesPlugin);
    let on = |app: &App| app.world().resource::<WeatherRecords>().0.valley_fog;
    app.update();
    assert_eq!(on(&app), FOG_VALLEY.default_value());
    for value in [false, true] {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("sky.fog.valley", if value { "true" } else { "false" }, sf_tunables_bevy::SetBy::Console));
        app.update();
        app.update();
        assert_eq!(on(&app), value);
        let mut book = (*app.world().resource::<WeatherRecords>().0).clone();
        book.valley_fog = !value;
        app.world_mut().resource_mut::<WeatherRecords>().0 = Arc::new(book);
        app.update();
        assert_eq!(on(&app), value, "a reloaded book keeps the switch");
    }
}

/// The host gives the map its ground: resolved anew once, and the slider takes the land's say away.
fn follows_the_ground(app: &mut App) {
    app.world_mut().resource_mut::<WorldWeatherMap>().map.set_heights(|p| if p.x > 2000.0 { 300.0 } else { 5.0 });
    app.update();
    let heeds = |app: &App| {
        let w = app.world();
        w.resource::<WorldWeather>().0.patches_between(&w.resource::<WeatherRecords>().0, 0.0, 2000.0).iter().all(|e| e.ground.is_some())
    };
    assert!(heeds(app), "patches follow the ground");
    app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("weather.patches.land", "0", sf_tunables_bevy::SetBy::Console));
    app.update();
    app.update();
    assert!(!heeds(app));
}

/// `weather.moving` is off, and live: on, a patch over the camera brings its rain, near as on the map; off again it is gone at
/// once; a hot reload's new book and another world's map keep the switch.
#[test]
fn the_moving_weather_follows_its_tunable_at_the_camera() {
    use sf_weather::{MainWeather, MovingRecords, PatchKind, PatchScale, PrecipKind, PrecipTerm};
    let mut book = WeatherBook::new(
        [
            (id("clear"), WeatherPreset::default()),
            (id("rain"), WeatherPreset { precipitation: vec![PrecipTerm { kind: id("drops"), intensity: 1.0 }], ..WeatherPreset::default() }),
        ],
        [(id("land"), Climate { weights: vec![(id("clear"), 0.7), (id("rain"), 0.3)], ..Climate::default() })],
        [(id("drops"), PrecipKind::default())],
    );
    let shower = PatchKind { preset: id("rain"), under: Some(id("clear")), ground: sf_weather::GroundEffect { climb: 0.5, ..Default::default() }, ..PatchKind::default() };
    book.set_moving_records(MovingRecords::new([(id("sky"), MainWeather::default())], [], [(id("shower"), shower)]));
    let land = book.climate(&id("land")).unwrap();
    let raster = |cells: u32| ClimateRaster::new(DVec2::ZERO, 500.0, cells, cells, &vec![Some(land); (cells * cells) as usize], 256.0).unwrap();

    // A patch at its height, found in a copy of the book.
    let mut moving = book.clone();
    let r = raster(16);
    assert!(moving.set_moving(Some(&r)));
    let e = WeatherState::new(7).patches_between(&moving, 0.0, 2000.0).into_iter().find(|e| e.mid > 100.0).expect("a patch");

    let mut app = app();
    app.add_plugins(sf_tunables_bevy::TunablesPlugin).insert_resource(WeatherRecords(Arc::new(book.clone())));
    let mut map = WorldWeatherMap::new(r);
    map.camera = Some(e.target);
    app.insert_resource(map).init_resource::<sf_atmos_bevy::CloudWeatherMap>();
    site(&mut app);
    set_hours(&mut app, e.mid);
    let falls = |app: &App| app.world().resource::<CurrentWeather>().frame.precip.iter().map(|p| p.intensity).sum::<f32>();
    let on = |app: &App| app.world().resource::<WeatherRecords>().0.is_moving();
    let turn = |app: &mut App, value: &str| {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("weather.moving", value, sf_tunables_bevy::SetBy::Console));
        app.update();
        app.update();
    };
    app.update();
    assert!(!MOVING.default_value() && !on(&app), "off until the owner has judged it");
    let classic = app.world().resource::<CurrentWeather>().frame.clone();

    turn(&mut app, "true");
    assert!(on(&app) && falls(&app) > 0.9, "the patch rains on the camera: {}", falls(&app));
    let w = app.world();
    let there = w.resource::<WorldWeatherMap>().map.sample(e.target).ch[sf_weather::row::PRECIP];
    assert!((there - falls(&app)).abs() < 1e-4, "near {} and on the map {there}", falls(&app));
    assert_eq!(w.resource::<WeatherSite>().climates.len(), 1, "the site stays the climates");
    let still = Arc::as_ptr(&w.resource::<WeatherRecords>().0);
    app.update();
    assert_eq!(Arc::as_ptr(&app.world().resource::<WeatherRecords>().0), still, "nothing is resolved again while nothing changes");

    app.world_mut().resource_mut::<WeatherRecords>().0 = Arc::new(book);
    app.update();
    assert!(on(&app) && falls(&app) > 0.9, "a reloaded book keeps the switch");
    let mut other = WorldWeatherMap::new(raster(8));
    other.camera = Some(e.target);
    app.insert_resource(other);
    app.update();
    let w = app.world();
    assert!(w.resource::<WeatherRecords>().0.moves_over(w.resource::<WorldWeatherMap>().map.raster(), PatchScale::default()), "another world's map");

    // A slider on the patches resolves them anew, once.
    let row = w.resource::<WeatherRecords>().0.patch_rows().next().unwrap();
    let per_day = |app: &App| app.world().resource::<WeatherRecords>().0.patches_per_day(row);
    let before = per_day(&app);
    app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("weather.patches.amount", "2", sf_tunables_bevy::SetBy::Console));
    app.update();
    app.update();
    assert!((per_day(&app) - 2.0 * before).abs() < 1e-6 * before, "{before} a day, then {}", per_day(&app));
    let still = Arc::as_ptr(&app.world().resource::<WeatherRecords>().0);
    app.update();
    assert_eq!(Arc::as_ptr(&app.world().resource::<WeatherRecords>().0), still, "nothing is resolved again while nothing changes");

    follows_the_ground(&mut app);

    // Asked for, one stands over the camera whatever drifts by, and goes when it is let go; an unknown kind is refused.
    let row = |app: &App| app.world().resource::<WeatherRecords>().0.patch_rows().next().unwrap();
    let covers = |app: &App| {
        let w = app.world();
        let (book, state) = (&w.resource::<WeatherRecords>().0, &w.resource::<WorldWeather>().0);
        let map = w.resource::<WorldWeatherMap>();
        let site = map.under_patches(book, state, &w.resource::<WeatherSite>().climates, w.resource::<GameClock>().now.hours());
        site.iter().filter(|(c, _)| *c == row(app)).map(|(_, share)| *share).sum::<f32>()
    };
    let dry = (0..4000).map(f64::from).map(|h| e.mid + h).find(|h| {
        set_hours(&mut app, *h);
        app.update();
        let first = covers(&app) == 0.0;
        set_hours(&mut app, h + 3.5);
        app.update();
        first && covers(&app) == 0.0
    });
    let dry = dry.expect("three dry hours");
    set_hours(&mut app, dry);
    assert!(console(&mut app, "weather.park hail").unwrap_err().contains("shower"), "the kinds there are");
    console(&mut app, "weather.park shower 10").unwrap();
    app.update();
    set_hours(&mut app, dry + 2.0);
    app.update();
    assert!(covers(&app) > 0.99, "it stands over the camera: {}", covers(&app));
    console(&mut app, "weather.let_go shower").unwrap();
    app.update();
    set_hours(&mut app, dry + 3.5);
    app.update();
    assert_eq!(covers(&app), 0.0, "it went");
    app.world_mut().resource_mut::<WorldWeather>().0.overrides.clear();
    set_hours(&mut app, e.mid);
    app.update();

    turn(&mut app, "false");
    assert!(!on(&app));
    assert_eq!(app.world().resource::<CurrentWeather>().frame, classic, "off is the classic weather again");
}
