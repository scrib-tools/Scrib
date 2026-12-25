//! The gate alone, and whole apps on a device (a software one will do) against a picture whose right answer is known:
//! the same scene drawn four times as large.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::image::{ImageSampler, TextureFormatPixelInfo};
use bevy::camera::Hdr;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use super::*;
use crate::FsrUpscalingPlugin;

const OUTPUT: UVec2 = UVec2::new(320, 180);

#[test]
fn the_first_build_is_at_once_and_a_dragged_window_waits() {
    let shape = |n: u32| Shape { render: UVec2::splat(n), output: UVec2::splat(2 * n), exposure: ExposureSource::Auto };
    let mut gate = Gate::default();
    assert!(gate.opens(shape(8)) && gate.opens(shape(8)));
    assert!((0..100).all(|n| !gate.opens(shape(9 + n))), "it keeps changing");
    assert!((1..Gate::STEADY_FRAMES).all(|_| !gate.opens(shape(108))));
    assert!(gate.opens(shape(108)), "it stands still");
}

struct Lab {
    app: App,
    camera: Entity,
    picture: Handle<Image>,
}

impl Lab {
    /// A wall with a fine pattern, `size` pixels large on the screen.
    fn new(size: UVec2, fsr: Option<FsrUpscaling>) -> Self {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .disable::<WinitPlugin>()
                .disable::<PipelinedRenderingPlugin>(),
        )
        .add_plugins(FsrUpscalingPlugin);
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let mut picture = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8Unorm, None);
        picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let picture = images.add(picture);
        let mut pattern = Image::new_fill(
            Extent3d { width: 512, height: 512, depth_or_array_layers: 1 },
            TextureDimension::D2,
            &[0; 4],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::all(),
        );
        pattern.sampler = ImageSampler::nearest();
        for (at, texel) in (0u16..).zip(pattern.data.as_mut().expect("data").chunks_mut(4 * 512)) {
            for (x, texel) in (0u16..).zip(texel.chunks_mut(TextureFormat::Rgba8Unorm.pixel_size().expect("4 bytes"))) {
                let (x, y) = (f32::from(x), f32::from(at));
                let stripes = (x * 0.45 + y * 0.175).sin() > 0.0;
                let rings = ((x - 256.0).hypot(y - 256.0) * 0.3).sin() > 0.0;
                texel.copy_from_slice(if stripes ^ rings { &[204, 204, 204, 255] } else { &[38, 38, 38, 255] });
            }
        }
        let pattern = images.add(pattern);
        let wall = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(4.0, 4.0));
        let paint = StandardMaterial { base_color_texture: Some(pattern), unlit: true, ..default() };
        let paint = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(paint);
        app.world_mut().spawn((Mesh3d(wall), MeshMaterial3d(paint)));
        let view = (Camera3d::default(), RenderTarget::Image(picture.clone().into()), Msaa::Off, Tonemapping::None, Hdr, Self::at(0));
        let camera = app.world_mut().spawn(view).id();
        if let Some(fsr) = fsr {
            app.world_mut().entity_mut(camera).insert(fsr);
        }
        app.finish();
        app.cleanup();
        Self { app, camera, picture }
    }

    /// The camera `steps` steps to the side, each 1.3 output pixels.
    fn at(steps: u16) -> Transform {
        Transform::from_xyz(f32::from(steps) * 0.0104, 0.0, 1.8)
    }

    fn override_of(&self) -> Option<UVec2> {
        let view = self.app.world().get::<RenderEntity>(self.camera)?.id();
        self.app.sub_app(RenderApp).world().get::<MainPassResolutionOverride>(view).map(|r| r.0)
    }

    /// Frames until the camera renders smaller (`small`) or whole again.
    fn wait(&mut self, small: bool) {
        let start = Instant::now();
        while self.override_of().is_some() != small {
            assert!(start.elapsed() < Duration::from_secs(60), "small: {small}, still {:?}", self.override_of());
            self.app.update();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The red of every pixel.
    fn read(&mut self) -> Vec<f32> {
        let got = Arc::new(Mutex::new(None));
        let put = got.clone();
        let reader = self.app.world_mut().spawn(Readback::texture(self.picture.clone())).id();
        self.app.world_mut().entity_mut(reader).observe(move |done: On<ReadbackComplete>| {
            put.lock().expect("lock").get_or_insert_with(|| done.data.clone());
        });
        let start = Instant::now();
        loop {
            self.app.update();
            if let Some(data) = got.lock().expect("lock").take() {
                self.app.world_mut().despawn(reader);
                return data.chunks(4).map(|t| f32::from(t[0]) / 255.0).collect();
            }
            assert!(start.elapsed() < Duration::from_secs(60), "no picture");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// The scene drawn four times as large, every output pixel the mean of its sixteen.
fn truth(steps: u16) -> Vec<f32> {
    let mut lab = Lab::new(OUTPUT * 4, None);
    lab.app.world_mut().entity_mut(lab.camera).insert(Lab::at(steps));
    let start = Instant::now();
    // The wall's pipeline compiles off the frame.
    let large = loop {
        let picture = lab.read();
        if picture.iter().any(|v| *v > 0.7) {
            break picture;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "the wall never came");
    };
    let row = (OUTPUT.x * 4) as usize;
    (0..OUTPUT.y as usize)
        .flat_map(|y| (0..OUTPUT.x as usize).map(move |x| (x, y)))
        .map(|(x, y)| (0..16).map(|i| large[(y * 4 + i / 4) * row + x * 4 + i % 4]).sum::<f32>() / 16.0)
        .collect()
}

#[expect(clippy::cast_precision_loss, reason = "a small picture")]
fn psnr(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    let sum: f32 = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum();
    -10.0 * (sum / a.len() as f32).max(1e-12).log10()
}

/// A still picture finer than a rendered pixel comes back, better than the camera draws it at full resolution without
/// anti-aliasing: with the jitter's sign turned it does not. Without the component the camera is what it was.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_camera_renders_smaller_and_its_detail_comes_back() {
    let truth = truth(0);
    let mut lab = Lab::new(OUTPUT, Some(FsrUpscaling::new(1.5, 0.0)));
    lab.wait(true);
    assert_eq!(lab.override_of(), Some(UVec2::new(213, 120)));
    for _ in 0..60 {
        lab.app.update();
    }
    let upscaled = psnr(&lab.read(), &truth);
    lab.app.world_mut().entity_mut(lab.camera).remove::<FsrUpscaling>();
    lab.wait(false);
    let plain = psnr(&lab.read(), &truth);
    println!("still: FSR x1.5 {upscaled:.1} dB, full resolution without anti-aliasing {plain:.1} dB");
    assert!(upscaled > plain + 1.0, "{upscaled} {plain}");
    assert!(lab.app.world().resource::<FsrSupport>().available());
}

/// The camera moves on every frame: the history follows by the motion vectors. A reset, a new ratio and a picture of
/// another size are taken without a fault.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_moving_camera_keeps_its_detail() {
    const STEPS: u16 = 40;
    let mut lab = Lab::new(OUTPUT, Some(FsrUpscaling::new(1.5, 0.0)));
    lab.wait(true);
    for step in 0..=STEPS {
        lab.app.world_mut().entity_mut(lab.camera).insert(Lab::at(step));
        lab.app.update();
    }
    let truth = truth(STEPS);
    let moved = psnr(&lab.read(), &truth);
    lab.app.world_mut().get_mut::<FsrUpscaling>(lab.camera).expect("on").reset = true;
    lab.app.update();
    assert!(!lab.app.world().get::<FsrUpscaling>(lab.camera).expect("on").reset, "a reset clears itself");
    let after_reset = psnr(&lab.read(), &truth);
    println!("moving: {moved:.1} dB, one or two frames after a reset {after_reset:.1} dB");
    assert!(moved > after_reset + 1.0, "{moved} {after_reset}");

    lab.app.world_mut().get_mut::<FsrUpscaling>(lab.camera).expect("on").ratio = 2.0;
    lab.app.update();
    assert_eq!(lab.override_of(), None, "full resolution until it is rebuilt");
    lab.wait(true);
    assert_eq!(lab.override_of(), Some(UVec2::new(160, 90)));
    assert!(lab.app.world().resource::<FsrSupport>().available());
}
