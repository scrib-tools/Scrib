//! The camera's exposure has one owner (exposure-tonemap.md slice 2b): modes, places, cuts and the
//! settings handed to the GPU, without one. The readback is written by hand where a test needs it.
#![allow(clippy::float_cmp, reason = "exact: copied values")]

use bevy::MinimalPlugins;
use bevy::asset::{AssetApp, AssetPlugin};
use bevy::mesh::MeshPlugin;
use bevy_image::Image;
use bevy_light::atmosphere::ScatteringMedium;
use bevy_pbr::StandardMaterial;
use bevy_post_process::auto_exposure::{AutoExposure, AutoExposureState};
use sf_sky::{ExposureMode, ExposurePlace};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world::{Location, WorldspaceId};
use sf_world_bevy::{FadeTransition, StartTravel, WorldStreamingPlugin, WorldspaceRegistry, to_grid};

use crate::*;

/// Noon under the sky; `metering`: the renderer has the metering pass.
fn lab(metering: bool) -> (App, Entity) {
    let settings = SkySettings::default();
    let mut clock = GameClock::at(172.0, 12.0, settings.calendar.day_ms());
    clock.paused = true;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), MeshPlugin, TunablesPlugin))
        .init_asset::<ScatteringMedium>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .add_plugins(WorldStreamingPlugin::default())
        .add_plugins(SkyPlugin { settings, clock, render_path: RenderPath::Raster });
    if !app.is_plugin_added::<sf_world_bevy::big_space::plugin::BigSpaceCorePlugin>() {
        app.add_plugins(BigSpaceMinimalPlugins);
    }
    app.finish();
    app.cleanup();
    app.insert_resource(AutoExposureSupport(metering));
    let camera = app.world_mut().spawn(SkyCamera::default()).id();
    app.update();
    app.update();
    (app, camera)
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
}

fn ev(app: &App, camera: Entity) -> f32 {
    app.world().get::<Exposure>(camera).expect("exposure").ev100
}

fn readout(app: &App, camera: Entity) -> ExposureReadout {
    *app.world().get::<ExposureReadout>(camera).expect("readout")
}

fn schedule(app: &App) -> f32 {
    app.world().resource::<CurrentSky>().0.ev100
}

/// Whether the last frame asked for a reset; clears it, as the renderer's extraction does.
fn took_reset(app: &mut App, camera: Entity) -> bool {
    std::mem::take(&mut app.world_mut().get_mut::<AutoExposure>(camera).expect("auto exposure").reset)
}

#[test]
fn each_mode_and_the_way_back() {
    let (mut app, camera) = lab(true);
    let noon = schedule(&app);
    assert_eq!(readout(&app, camera).mode, ExposureMode::Auto, "the default");
    assert!(app.world().get::<AutoExposure>(camera).is_some() && ev(&app, camera) == noon, "auto: the reference, and the meter");
    app.world_mut().entity_mut(camera).insert(AutoExposureState { ev100: Some(12.5), metered_ev100: Some(11.0) });
    took_reset(&mut app, camera);
    app.update();
    let r = readout(&app, camera);
    assert_eq!((r.metered_ev100, r.camera_ev100, r.departure()), (Some(11.0), 12.5, Some(11.0 - r.anchor.expected_ev100)));
    assert!(r.describe().contains("metered EV100 11.00") && r.describe().contains("camera 12.50"), "{}", r.describe());

    set(&mut app, "exposure.mode", "schedule");
    assert!(app.world().get::<AutoExposure>(camera).is_none() && app.world().get::<AutoExposureState>(camera).is_none());
    assert_eq!((ev(&app, camera), readout(&app, camera).camera_ev100), (noon, noon));

    set(&mut app, "exposure.mode", "fixed");
    set(&mut app, "exposure.fixed_ev100", "11.5");
    assert!(app.world().get::<AutoExposure>(camera).is_none() && ev(&app, camera) == 11.5);

    // Back to auto: a new component and no old reading, so it starts at what it meters.
    set(&mut app, "exposure.mode", "auto");
    assert!(app.world().get::<AutoExposure>(camera).is_some() && ev(&app, camera) == noon);
    assert_eq!(app.world().get::<AutoExposureState>(camera), Some(&AutoExposureState::default()));

    // Without the metering pass, auto is the schedule.
    let (app, camera) = lab(false);
    assert!(app.world().get::<AutoExposure>(camera).is_none());
    assert_eq!((readout(&app, camera).mode, ev(&app, camera)), (ExposureMode::Schedule, schedule(&app)));
}

/// In and out of a place with its own light, in every mode, in the frame the app states it.
#[test]
fn a_place_is_the_reference_in_its_own_frame() {
    for (mode, outside, inside) in [("auto", None, 7.0), ("schedule", None, 7.0), ("fixed", Some(9.0), 9.0)] {
        let (mut app, camera) = lab(true);
        set(&mut app, "exposure.fixed_ev100", "9");
        set(&mut app, "exposure.mode", mode);
        app.update();
        let outside = outside.unwrap_or_else(|| schedule(&app));
        let auto = mode == "auto";
        for _ in 0..2 {
            assert!(!auto || { took_reset(&mut app, camera); app.update(); !took_reset(&mut app, camera) }, "nothing happened: no cut");
            app.world_mut().entity_mut(camera).remove::<SkyCamera>().insert(CameraPlace::Indoors(ExposurePlace::default()));
            app.update();
            assert_eq!(ev(&app, camera), inside, "{mode}: in");
            assert!(!auto || took_reset(&mut app, camera), "in is a cut");
            app.world_mut().entity_mut(camera).insert((SkyCamera::default(), CameraPlace::Sky));
            app.update();
            assert_eq!(ev(&app, camera), outside, "{mode}: out");
            assert!(!auto || took_reset(&mut app, camera), "out is a cut");
        }
    }
    // A place's own data, over the tunables.
    let (mut app, camera) = lab(true);
    app.world_mut().entity_mut(camera).insert(CameraPlace::Indoors(ExposurePlace { ev100: Some(5.0), expected: Some(-1.5) }));
    app.update();
    let r = readout(&app, camera);
    assert_eq!((r.anchor.reference_ev100, r.anchor.expected_ev100, ev(&app, camera)), (5.0, 3.5, 5.0));
}

/// Hours skipped, the app's own request, and the clock merely running.
#[test]
fn what_is_a_cut_outdoors() {
    let (mut app, camera) = lab(true);
    took_reset(&mut app, camera);
    let day = app.world().resource::<SkyConfig>().day_ms();
    let to = |app: &mut App, hour: f64| {
        let mut clock = GameClock::at(172.0, hour, day);
        clock.paused = true;
        *app.world_mut().resource_mut::<GameClock>() = clock;
        app.update();
    };
    to(&mut app, 12.02);
    assert!(!took_reset(&mut app, camera), "a minute of game time is not a cut");
    to(&mut app, 22.0);
    assert!(took_reset(&mut app, camera), "ten hours skipped");
    app.world_mut().resource_mut::<ExposureCut>().0 = true;
    app.update();
    assert!(took_reset(&mut app, camera) && !app.world().resource::<ExposureCut>().0, "asked for, once");
    app.update();
    assert!(!took_reset(&mut app, camera));
}

/// Doors, teleports, fast travel and save loads all go through the fade: it resets on every frame the
/// screen is black, so the first reading kept is the arrival's, and not while the screen shows anything.
#[test]
fn a_travel_resets_while_the_screen_is_black() {
    let (mut app, camera) = lab(true);
    {
        let mut fade = app.world_mut().resource_mut::<FadeTransition>();
        fade.fade_secs = 0.03;
        fade.max_hold_secs = 0.1;
    }
    let ws = WorldspaceId::new("somewhere");
    let entry = WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    let (cell, transform) = to_grid(sf_coords::WorldPos::ORIGIN);
    app.world_mut().entity_mut(camera).insert((cell, transform, ChildOf(entry.root)));
    app.update();
    took_reset(&mut app, camera);
    let to = Location::new(ws, sf_coords::WorldPos::ORIGIN);
    app.world_mut().write_message(StartTravel { traveler: camera, to, rotation: bevy_math::Quat::IDENTITY, reload: false, party: false });
    let (mut black, mut started) = (0, false);
    for _ in 0..2000 {
        app.update();
        let fade = app.world().resource::<FadeTransition>();
        let (holding, active) = (fade.is_holding(), fade.is_active());
        assert_eq!(took_reset(&mut app, camera), holding, "a reset on black frames only");
        black += u32::from(holding);
        started |= active;
        if started && !active {
            assert!(black >= 3, "{black} black frames");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the travel never ended");
}

/// Every value the GPU adapts by comes from its tunable, live, and the limits are the absolute range.
#[test]
fn the_settings_follow_their_tunables() {
    let (mut app, camera) = lab(true);
    let mask = app.world().get::<AutoExposure>(camera).expect("auto").metering_mask.clone();
    app.update();
    assert_eq!(app.world().get::<AutoExposure>(camera).expect("auto").metering_mask, mask, "no asset per frame");
    for (name, value) in [
        ("exposure.max_ev100", "15"),
        ("exposure.adapt.dark_near", "0.4"),
        ("exposure.adapt.dark_far", "0.6"),
        ("exposure.adapt.bright_near", "0.1"),
        ("exposure.adapt.bright_far", "0.2"),
        ("exposure.adapt.knee_stops", "3"),
        ("exposure.adapt.speed_bright", "5"),
        ("exposure.adapt.speed_dark", "2"),
        ("exposure.adapt.ease_stops", "0.5"),
        ("exposure.meter.trim_dark", "0.25"),
        ("exposure.meter.trim_bright", "0.125"),
        ("exposure.meter.centre", "0"),
        ("exposure.expected.day", "2"),
    ] {
        set(&mut app, name, value);
    }
    let noon = schedule(&app);
    let min = app.world().resource::<SkyConfig>().0.exposure_range.min_ev100;
    let a = app.world().get::<AutoExposure>(camera).expect("auto").clone();
    let anchor = a.anchor.expect("anchored");
    assert_eq!((anchor.expected_ev100, anchor.dark, anchor.bright, anchor.knee_stops), (noon + 2.0, [0.4, 0.6], [0.1, 0.2], 3.0));
    assert_eq!((a.speed_brighten, a.speed_darken, a.exponential_transition_distance), (5.0, 2.0, 0.5));
    assert_eq!(a.filter, 0.25..=0.875);
    assert_eq!(a.correction_range, noon - 15.0..=noon - min);
    assert!(a.pre_exposure && a.metering_mask != mask, "a new mask for a new centre weight");
    set(&mut app, "exposure.adapt.cut_stops", "20");
    assert_eq!(app.world().resource::<CameraExposureConfig>().0.cut_stops, 20.0);

    set(&mut app, "exposure.indoor.ev100", "6");
    set(&mut app, "exposure.indoor.expected", "0.5");
    app.world_mut().entity_mut(camera).insert(CameraPlace::Indoors(ExposurePlace::default()));
    app.update();
    assert_eq!((ev(&app, camera), readout(&app, camera).anchor.expected_ev100), (6.0, 6.5));

    let night = |app: &mut App| {
        let mut clock = GameClock::at(172.0, 0.0, app.world().resource::<SkyConfig>().day_ms());
        clock.paused = true;
        *app.world_mut().resource_mut::<GameClock>() = clock;
        app.world_mut().entity_mut(camera).insert(CameraPlace::Sky);
        app.update();
        readout(app, camera).anchor
    };
    set(&mut app, "exposure.expected.night", "-3");
    set(&mut app, "exposure.expected.horizon", "-3");
    let n = night(&mut app);
    assert!((n.expected_ev100 - n.reference_ev100 + 3.0).abs() < 1e-5, "{n:?}");
}
