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
use bevy::post_process::auto_exposure::{AutoExposure, AutoExposurePlugin, AutoExposureState, superfargoth_test::pre_expose};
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
    assert_eq!(main.get::<AutoExposureState>(e), Some(&AutoExposureState { ev100: None }));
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
    /// that TAA gets exactly this frame's exposure over the last one's. Returns the last EV100.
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

    lab.app.world_mut().entity_mut(camera).remove::<AutoExposure>();
    lab.app.update();
    let render = lab.app.sub_app(RenderApp).world();
    assert_eq!(render.get::<ExtractedCamera>(view).expect("camera").exposure, Exposure { ev100: 9.7 }.exposure());
    assert!(render.get::<ViewExposureTexture>(view).is_none() && render.get::<AdaptedExposureView>(view).is_none());
}
