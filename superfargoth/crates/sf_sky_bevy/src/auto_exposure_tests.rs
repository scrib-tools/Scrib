//! Pre-exposure (exposure-tonemap.md slice 1): a camera with `AutoExposure` renders at its adapted
//! exposure (vendored `bevy_post_process`, bevyengine/bevy#26210 + #26211), and TAA rescales its
//! history to it. Without a GPU the meter and its readback can't run, so the headless test stands in
//! for the readback; the ignored one runs the whole chain on an adapter.

#![allow(clippy::float_cmp)] // the same expression on both sides

use bevy::anti_alias::taa::{TaaUniform, TemporalAntiAliasing};
use bevy::asset::RenderAssetUsages;
use bevy::camera::{CameraOutputMode, ClearColorConfig, Exposure, Hdr, MsaaWriteback, RenderTarget};
use bevy::core_pipeline::schedule::Core3d;
use bevy::core_pipeline::tonemapping::{AdaptedExposureView, ViewExposureTexture};
use bevy::light::Skybox;
use bevy::post_process::auto_exposure::{AutoExposure, AutoExposureAnchor, AutoExposurePlugin, AutoExposureState, superfargoth_test::pre_expose};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::camera::{CameraRenderGraph, ExtractedCamera};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
use bevy::render::sync_world::RenderEntity;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use std::time::{Duration, Instant};

fn extracted_camera(exposure: f32) -> ExtractedCamera {
    ExtractedCamera {
        target: None,
        physical_viewport_size: None,
        physical_target_size: None,
        viewport: None,
        schedule: CameraRenderGraph::new(Core3d).0,
        order: 0,
        output_mode: CameraOutputMode::default(),
        msaa_writeback: MsaaWriteback::default(),
        clear_color: ClearColorConfig::default(),
        sorted_camera_index_for_target: 0,
        exposure,
        hdr: true,
    }
}

/// `AutoExposure` brings `Hdr` and `AutoExposureState`; extraction clears `reset` and marks the view
/// from its first frame (DLSS creates its feature from that marker); the read-back EV100 replaces the
/// extracted camera's exposure exactly, and nothing does before one arrives or with `pre_exposure`
/// off. `Exposure` itself is never written, and a camera without the component is left alone.
#[test]
fn adapted_exposure_overrides_the_extracted_camera() {
    let (mut main, mut render) = (World::new(), World::new());
    let camera = Exposure { ev100: 7.0 };
    let [auto, fixed, plain] = [(); 3].map(|()| render.spawn(extracted_camera(camera.exposure())).id());
    let e = main.spawn((AutoExposure { reset: true, ..default() }, camera, RenderEntity::from(auto))).id();
    main.spawn((AutoExposure { pre_exposure: false, ..default() }, camera, RenderEntity::from(fixed)));
    main.spawn((camera, RenderEntity::from(plain)));
    assert!(main.get::<Hdr>(e).is_some());
    assert_eq!(main.get::<AutoExposureState>(e), Some(&AutoExposureState::default()));
    let exposures = |render: &World| [auto, fixed, plain].map(|v| render.get::<ExtractedCamera>(v).expect("camera").exposure);

    pre_expose(&mut main, &mut render, None);
    assert!(!main.get::<AutoExposure>(e).expect("auto").reset, "extraction consumes the reset");
    assert_eq!(exposures(&render), [camera.exposure(); 3], "no readback yet: the camera's own exposure");
    assert_eq!([auto, fixed, plain].map(|v| render.get::<AdaptedExposureView>(v).is_some()), [true, true, false]);
    assert!(render.get::<ViewExposureTexture>(auto).is_none());

    pre_expose(&mut main, &mut render, Some(12.5));
    let adapted = Exposure { ev100: 12.5 }.exposure();
    assert_eq!(exposures(&render), [adapted, camera.exposure(), camera.exposure()]);
    assert_eq!(main.get::<Exposure>(e).expect("exposure").ev100, 7.0);
}

/// A flat background is its colour, to the bit, at its EV100 and scales by the exposure the view is drawn with;
/// a view that isn't pre-exposed (the ray-traced path: corrected at tonemapping) keeps the reference's. A frame
/// that extracts no new camera doesn't scale twice, and a camera without one keeps its own clear colour.
#[test]
fn a_background_is_exposed_like_the_view() {
    use crate::ExposedBackground;
    use bevy::ecs::system::RunSystemOnce;
    let (mut main, mut render) = (World::new(), World::new());
    let room = Exposure { ev100: 7.0 };
    let color = LinearRgba::new(0.05, 0.1, 0.2, 1.0);
    let background = ExposedBackground { color, ev100: 7.0 };
    let [auto, traced, plain] = [(); 3].map(|()| render.spawn(extracted_camera(room.exposure())).id());
    for view in [auto, traced] {
        render.entity_mut(view).insert(background);
    }
    main.spawn((AutoExposure::default(), room, RenderEntity::from(auto)));
    main.spawn((AutoExposure { pre_exposure: false, ..default() }, room, RenderEntity::from(traced)));
    let mut clears = |read_back: Option<f32>| {
        pre_expose(&mut main, &mut render, read_back);
        for _ in 0..2 {
            render.run_system_once(crate::background::expose_backgrounds).expect("runs");
        }
        [auto, traced, plain].map(|v| match render.get::<ExtractedCamera>(v).expect("camera").clear_color {
            ClearColorConfig::Custom(c) => Some(c.to_linear()),
            _ => None,
        })
    };
    assert_eq!(clears(None), [Some(color), Some(color), None], "no reading yet: the reference");
    assert_eq!(clears(Some(7.0)), [Some(color), Some(color), None], "adapted to the reference");
    let brighter = LinearRgba::new(0.2, 0.4, 0.8, 1.0);
    assert_eq!(clears(Some(5.0)), [Some(brighter), Some(color), None], "two stops open");
    let darker = LinearRgba::new(0.025, 0.05, 0.1, 1.0);
    assert_eq!(clears(Some(8.0)), [Some(darker), Some(color), None], "a stop closed");
}

struct Lab {
    app: App,
    camera: Entity,
    view: Entity,
}

impl Lab {
    /// One frame: the adapted EV100, the exposure the view rendered with, TAA's history factor.
    fn frame(&mut self) -> (Option<f32>, f32, f32) {
        self.app.update();
        let ev100 = self.app.world().get::<AutoExposureState>(self.camera).and_then(|s| s.ev100);
        let render = self.app.sub_app(RenderApp).world();
        let exposure = render.get::<ExtractedCamera>(self.view).expect("an active camera").exposure;
        let taa = render.get::<TaaUniform>(self.view).map_or(f32::NAN, |u| u.history_exposure_correction);
        (ev100, exposure, taa)
    }

    /// Runs frames until `done`, checking on each that the view renders at the read-back exposure and
    /// that TAA gets exactly this frame's exposure over the last one's, and that the background is exposed
    /// with this frame's too. Returns the last EV100.
    fn run(&mut self, what: &str, mut done: impl FnMut(Option<f32>) -> bool) -> Option<f32> {
        let camera = self.app.world().get::<Exposure>(self.camera).copied().expect("exposure");
        let mut last = self.frame();
        let start = Instant::now();
        while !done(last.0) {
            assert!(start.elapsed() < Duration::from_secs(20), "{what}: still {last:?}");
            std::thread::sleep(Duration::from_millis(5));
            let now = self.frame();
            assert_eq!(now.1, now.0.map_or(camera.exposure(), |ev100| Exposure { ev100 }.exposure()), "{what}: the view's exposure");
            assert_eq!(now.2, now.1 / last.1, "{what}: TAA's history factor");
            let background = self.app.world().get::<crate::ExposedBackground>(self.camera).expect("background").at(now.1);
            let ClearColorConfig::Custom(clear) = self.app.sub_app(RenderApp).world().get::<ExtractedCamera>(self.view).expect("camera").clear_color else {
                panic!("{what}: no background");
            };
            assert_eq!(clear.to_linear(), background, "{what}: the background");
            last = now;
        }
        last.0
    }
}

/// The whole chain on a GPU: a uniform sky of known luminance is metered at that luminance whatever
/// exposure it is rendered with (no feedback), a brighter sky is adapted to gradually, `reset` falls
/// back to the camera's exposure and then jumps to the target, and removing the component restores
/// the camera's exposure.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_gpu_meters_and_pre_exposes_the_view() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(AutoExposurePlugin);
    crate::background::build(&mut app);
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let target = images.add(Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None));
    let mut white = Image::new(Extent3d { width: 1, height: 1, depth_or_array_layers: 6 }, TextureDimension::D2, vec![255; 24], TextureFormat::Rgba8Unorm, RenderAssetUsages::all());
    white.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    let sky = images.add(white);
    let camera = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            RenderTarget::Image(target.into()),
            Msaa::Off,
            Exposure { ev100: 9.7 },
            TemporalAntiAliasing::default(),
            Skybox { image: Some(sky), brightness: 4000.0, ..default() },
            AutoExposure::default(),
            crate::ExposedBackground { color: LinearRgba::rgb(0.1, 0.2, 0.3), ev100: 9.7 },
        ))
        .id();
    app.finish();
    app.cleanup();
    app.update();
    let view = app.world().get::<RenderEntity>(camera).expect("synced").id();
    let mut lab = Lab { app, camera, view };

    // The target stores the metered average at 1: log2(L) - ev100 - log2(1.2) = 0. The meter's bins are
    // 28 / 126 stops wide, so it is right to half of one.
    let target = |nits: f32| nits.log2() - 1.2_f32.log2();
    let near = |ev100: Option<f32>, nits: f32| ev100.is_some_and(|ev| (ev - target(nits)).abs() < 0.13);

    let first = lab.run("the first readback", |ev| ev.is_some());
    assert!(near(first, 4000.0), "starts at its target {}: {first:?}", target(4000.0));
    let mut frames = 0;
    let held = lab.run("a steady sky", |_| { frames += 1; frames > 30 });
    assert!(near(held, 4000.0), "metering its own pre-exposed image holds: {held:?}");

    lab.app.world_mut().get_mut::<Skybox>(camera).expect("sky").brightness = 16_000.0;
    let mut seen = Vec::new();
    lab.run("two stops brighter", |ev| { seen.extend(ev); near(ev, 16_000.0) });
    assert!(seen.windows(2).all(|w| w[1] >= w[0] - 1e-3), "one way: {seen:?}");
    assert!(seen.iter().any(|ev| (target(4000.0) + 0.4..target(16_000.0) - 0.4).contains(ev)), "gradual: {seen:?}");

    lab.app.world_mut().get_mut::<Skybox>(camera).expect("sky").brightness = 250.0;
    lab.app.world_mut().get_mut::<AutoExposure>(camera).expect("auto").reset = true;
    let (ev100, exposure, _) = lab.frame();
    assert_eq!((ev100, exposure), (None, Exposure { ev100: 9.7 }.exposure()), "a cut renders at the camera's exposure");
    assert!(lab.app.sub_app(RenderApp).world().get::<ViewExposureTexture>(view).is_none(), "no stale exposure for DLSS");
    let after = lab.run("the readback after a cut", |ev| ev.is_some());
    assert!(near(after, 250.0), "six stops at once: {after:?}");
    assert!(lab.app.sub_app(RenderApp).world().get::<ViewExposureTexture>(view).is_some());

    // Anchored (slice 2b): around the camera's EV100, by what the meter reads off the expected value;
    // the same sums as the CPU twin, the metered average read back, the limits kept.
    let metered = |nits: f32| nits.log2() + 3.0;
    let adaptation = sf_sky::exposure::Adaptation::default();
    let mut anchored = |nits: f32, expected_ev100: f32, limit: f32| {
        let world = lab.app.world_mut();
        world.get_mut::<Skybox>(camera).expect("sky").brightness = nits;
        let mut auto = world.get_mut::<AutoExposure>(camera).expect("auto");
        auto.anchor = Some(AutoExposureAnchor {
            expected_ev100,
            dark: [adaptation.dark_near, adaptation.dark_far],
            bright: [adaptation.bright_near, adaptation.bright_far],
            knee_stops: adaptation.knee_stops,
        });
        auto.correction_range = -limit..=limit;
        auto.reset = true;
        lab.frame();
        let ev = lab.run("the anchored readback", |ev| ev.is_some()).expect("read back");
        let read = lab.app.world().get::<AutoExposureState>(camera).and_then(|s| s.metered_ev100).expect("metered");
        assert!((read - metered(nits)).abs() < 0.13, "metered {read} for {}", metered(nits));
        assert!((ev - (9.7 + adaptation.follow(read - expected_ev100)).clamp(9.7 - limit, 9.7 + limit)).abs() < 1e-2, "{nits} nits: {ev}");
        ev
    };
    let usual = metered(1000.0);
    assert!((anchored(1000.0, usual, 20.0) - 9.7).abs() < 0.07, "the expected reading: the camera's own exposure");
    assert!(anchored(250.0, usual, 20.0) < 8.8 && anchored(4.0, usual, 20.0) < 5.0 && anchored(16_000.0, usual, 20.0) > 10.5);
    assert!((anchored(4.0, usual, 1.5) - 8.2).abs() < 1e-3, "the limit");

    lab.app.world_mut().entity_mut(camera).remove::<AutoExposure>();
    lab.app.update();
    let render = lab.app.sub_app(RenderApp).world();
    assert_eq!(render.get::<ExtractedCamera>(view).expect("camera").exposure, Exposure { ev100: 9.7 }.exposure());
    assert!(render.get::<ViewExposureTexture>(view).is_none() && render.get::<AdaptedExposureView>(view).is_none());
    lab.app.world_mut().entity_mut(camera).remove::<crate::ExposedBackground>();
    lab.app.update();
    let clear = lab.app.sub_app(RenderApp).world().get::<ExtractedCamera>(view).expect("camera").clear_color;
    assert!(matches!(clear, ClearColorConfig::Default), "the camera's own clear colour is back");
}

/// What the meter really reads on open ground under the rendered clear sky (no clouds), over the
/// schedule's EV100: the numbers behind `exposure.expected.*`. The light budget's CPU model has no
/// twilight sky. A camera at eye height looking level over ground of albedo 0.3, a hazy clear day, a
/// 4-nit night floor and an EV100 floor of 4.5.
#[test]
#[ignore = "measurement: needs a GPU adapter; metered EV100 of the rendered sky by sun elevation"]
fn print_metered_clear_sky() {
    use crate::{CurrentSky, ExposureCut, ExposureReadout, GameClock, SkyCamera, SkyPlugin, WeatherState};
    let mut settings = sf_sky::SkySettings::default();
    settings.exposure_range.min_ev100 = 4.5;
    settings.ambient = sf_sky::KeyCurve::new(vec![(sf_sky::fill::NIGHT_DEG, 4.0), (-4.0, 0.0)]);
    settings.moonlight.full_lux = 0.0;
    settings.moonlight.artistic = true;
    let day_ms = settings.calendar.day_ms();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((AutoExposurePlugin, sf_tunables_bevy::TunablesPlugin, SkyPlugin { settings: settings.clone(), clock: GameClock::at(172.0, 12.0, day_ms), ..default() }));
    app.world_mut().resource_mut::<WeatherState>().0.haze = 20.0;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(320, 180, TextureFormat::Rgba8UnormSrgb, None));
    let ground = app.world_mut().resource_mut::<Assets<Mesh>>().add(Plane3d::default().mesh().size(20_000.0, 20_000.0));
    let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::linear_rgb(0.3, 0.3, 0.3), perceptual_roughness: 1.0, reflectance: 0.0, ..default() });
    app.world_mut().spawn((Mesh3d(ground), MeshMaterial3d(material)));
    app.finish();
    app.cleanup();
    let camera = |yaw: f32| (SkyCamera::default(), RenderTarget::Image(target.clone().into()), Msaa::Off, Transform::from_xyz(0.0, 1.8, 0.0).with_rotation(Quat::from_rotation_y(yaw)));
    let sun = |hour: f64| settings.orbit.evaluate(&sf_sky::SkyClock::at(172.0, hour, &settings.calendar), &settings.calendar).sun;
    println!("| sun deg | reference | metered: north, sunward, away (offset from the reference) |");
    for deg in [45.0, 30.0, 15.0, 8.0, 4.0, 2.0, 0.0, -2.0, -4.0, -6.0, -8.0, -12.0, -16.0] {
        let (mut high, mut low) = (12.0, 24.0);
        for _ in 0..40 {
            let mid = f64::midpoint(high, low);
            if sun(mid).elevation_deg() > deg { high = mid } else { low = mid }
        }
        let mut clock = GameClock::at(172.0, low, day_ms);
        clock.paused = true;
        *app.world_mut().resource_mut::<GameClock>() = clock;
        let to_sun = sun(low).direction;
        let sunward = (-to_sun.x).atan2(-to_sun.z);
        let mut read = Vec::new();
        for yaw in [0.0, sunward, sunward + std::f32::consts::PI] {
            let e = app.world_mut().spawn(camera(yaw)).id();
            // The sky's light probe is rendered over several frames, and the first pipelines compile.
            let start = Instant::now();
            let mut frames = 0;
            while frames < 120 || start.elapsed() < Duration::from_millis(if read.is_empty() { 2500 } else { 1200 }) {
                app.update();
                frames += 1;
                std::thread::sleep(Duration::from_millis(2));
            }
            app.world_mut().resource_mut::<ExposureCut>().0 = true;
            for _ in 0..20 {
                app.update();
                std::thread::sleep(Duration::from_millis(5));
            }
            read.push(*app.world().get::<ExposureReadout>(e).expect("readout"));
            app.world_mut().despawn(e);
        }
        let sky = app.world().resource::<CurrentSky>().0;
        let offsets: Vec<String> = read.iter().map(|r| r.metered_ev100.map_or("none".into(), |m| format!("{m:.2} ({:+.2})", m - sky.ev100))).collect();
        println!("| {:.1} | {:.2} | {} |", sky.celestial.sun.elevation_deg(), sky.ev100, offsets.join(", "));
    }
}
