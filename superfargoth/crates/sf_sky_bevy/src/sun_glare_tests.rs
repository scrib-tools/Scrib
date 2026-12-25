//! The glare as numbers: who has one (headless), and drawn by the real renderer on any adapter, a CPU one too (ignored on the server,
//! as the other drawn tests: `test -p sf_sky_bevy --lib -- --ignored sun_glare`). How it looks is the owner's.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, TextureFormat, TextureUsages};
use bevy::shader::ShaderCacheError;
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::{SunGlare, drawn_size};
use crate::{CurrentSky, SkyCamera, SkyConfig, WeatherState};

const SIZE: UVec2 = UVec2::new(240, 160);
/// How bright the made-up sky is, after exposure.
const SKY: f32 = 0.25;

/// The sun straight ahead of a camera in the origin.
fn with_sun(app: &mut App) {
    let mut sky = CurrentSky::default();
    sky.0.sun.direction = Vec3::NEG_Z;
    sky.0.sun.illuminance = 100_000.0;
    sky.0.sun.transmittance = Vec3::new(1.0, 0.7, 0.4);
    sky.0.sun.deck_share = 1.0;
    app.insert_resource(sky).init_resource::<SkyConfig>().init_resource::<WeatherState>().insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
}

fn tune(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    for _ in 0..3 {
        app.update();
    }
}

#[test]
fn only_a_camera_with_the_sun_in_its_picture_has_a_glare_and_only_while_it_is_on() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, TunablesPlugin));
    super::build(&mut app);
    with_sun(&mut app);
    let mut camera = |look: Vec3, sky: bool| {
        let mut camera = Camera::default();
        camera.computed.clip_from_view = sf_sky::glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 1.5, 0.1);
        let e = app.world_mut().spawn((camera, Projection::from(PerspectiveProjection::default()), Msaa::Off, Transform::default().looking_to(look, Vec3::Y))).id();
        let mut e_mut = app.world_mut().entity_mut(e);
        if sky {
            e_mut.insert(SkyCamera::default());
        } else {
            e_mut.insert(Camera3d::default());
        }
        e
    };
    let (ahead, back, indoors) = (camera(Vec3::NEG_Z, true), camera(Vec3::Z, true), camera(Vec3::NEG_Z, false));
    let has = |app: &App, e: Entity| app.world().get::<SunGlare>(e).copied();
    app.update();
    assert!(has(&app, ahead).is_none(), "off by default");
    tune(&mut app, "sky.sun_glare.enabled", "true");
    let glare = has(&app, ahead).expect("the sun is ahead");
    assert!(has(&app, back).is_none() && has(&app, indoors).is_none());
    assert!(glare.uniform.wide.x > glare.uniform.wide.z, "the hue of the low sun");
    tune(&mut app, "sky.sun_glare.strength", "2.0");
    let strong = has(&app, ahead).expect("still");
    assert!((strong.uniform.wide.x / glare.uniform.wide.x - 4.0).abs() < 1e-3, "0.5 to 2");
    app.world_mut().get_mut::<Transform>(ahead).expect("a camera").rotate_y(3.0);
    app.update();
    assert!(has(&app, ahead).is_none(), "it turned away");
    app.world_mut().get_mut::<Transform>(ahead).expect("a camera").rotate_y(-3.0);
    app.world_mut().resource_mut::<WeatherState>().0.sun_glare = 0.0;
    app.update();
    assert!(has(&app, ahead).is_none(), "a weather without a glare");
    app.world_mut().resource_mut::<WeatherState>().0.sun_glare = 1.0;
    app.update();
    assert!(has(&app, ahead).is_some());
    tune(&mut app, "sky.sun_glare.enabled", "false");
    assert!(has(&app, ahead).is_none(), "off leaves nothing");
}

#[test]
fn the_players_switch_and_slider_reach_the_glow_in_the_sky_and_over_things() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin));
    super::build(&mut app);
    let share = |app: &App, sun_glare: f32| app.world().resource::<super::SunGlow>().share(&sf_sky::Weather { sun_glare, ..Default::default() });
    app.update();
    assert_eq!((share(&app, 1.0), share(&app, 0.4)), (1.0, 0.4), "untouched: as the weather gives it");
    tune(&mut app, "sky.sun_glow.strength", "2.0");
    assert_eq!((share(&app, 1.0), share(&app, 0.0)), (2.0, 0.0), "strong, but none in a weather without");
    tune(&mut app, "sky.sun_glow.enabled", "false");
    assert!(share(&app, 1.0).abs() < f32::EPSILON, "off");
}

#[test]
fn the_depth_is_read_where_the_main_pass_drew() {
    let target = UVec2::new(1920, 1080);
    assert_eq!(drawn_size(None, target), target);
    assert_eq!(drawn_size(Some(&bevy::camera::MainPassResolutionOverride(UVec2::new(1280, 720))), target), UVec2::new(1280, 720));
}

fn half(bits: u16) -> f32 {
    let (exponent, rest) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    let size = match exponent {
        0 => rest * 2.0_f32.powi(-24),
        31 => f32::NAN,
        e => (1.0 + rest / 1024.0) * 2.0_f32.powi(e - 15),
    };
    if bits >> 15 == 1 { -size } else { size }
}

struct Stage {
    app: App,
    target: Handle<Image>,
}

impl Stage {
    /// A plain sky, a bright disk 2 degrees wide in it that leaves no depth, as the real one, and the eye that looks at it.
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<PipelinedRenderingPlugin>(),
        )
        .add_plugins(TunablesPlugin)
        .insert_resource(ClearColor(Color::linear_rgb(SKY, SKY, SKY)));
        super::build(&mut app);
        with_sun(&mut app);
        let world = app.world_mut();
        let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba16Float, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let target = world.resource_mut::<Assets<Image>>().add(image);
        world.spawn((SkyCamera::default(), Hdr, Projection::from(PerspectiveProjection { fov: 0.5, ..default() }), Tonemapping::None, DebandDither::Disabled, Msaa::Off, RenderTarget::Image(target.clone().into())));
        app.finish();
        app.cleanup();
        let mut stage = Self { app, target };
        stage.thing(Circle::new(100.0 * 1.0_f32.to_radians()).into(), Vec3::new(0.0, 0.0, -100.0), 1000.0, AlphaMode::Add);
        tune(&mut stage.app, "sky.sun_glare.enabled", "true");
        stage
    }

    fn thing(&mut self, mesh: Mesh, at: Vec3, bright: f32, alpha_mode: AlphaMode) -> Entity {
        let world = self.app.world_mut();
        let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::linear_rgb(bright, bright, bright), unlit: true, alpha_mode, ..default() });
        world.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::from_translation(at))).id()
    }

    /// Red of each pixel, once every pipeline is there and the glare has settled.
    fn shoot(&mut self) -> Vec<f32> {
        let begin = Instant::now();
        loop {
            self.app.update();
            let cache = self.app.sub_app(bevy::render::RenderApp).world().resource::<super::PipelineCache>();
            let mut waiting = false;
            for p in cache.pipelines() {
                match &p.state {
                    CachedPipelineState::Ok(_) => {}
                    CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) | CachedPipelineState::Queued | CachedPipelineState::Creating(_) => waiting = true,
                    CachedPipelineState::Err(e) => panic!("{e}"),
                }
            }
            if !waiting {
                break;
            }
            assert!(begin.elapsed() < Duration::from_secs(120), "a pipeline that never came");
            std::thread::sleep(Duration::from_millis(2));
        }
        for _ in 0..40 {
            self.app.update();
        }
        let got: Arc<Mutex<Vec<u8>>> = Arc::default();
        let sink = got.clone();
        let reader = self.app.world_mut().spawn(Readback::texture(self.target.clone())).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap())).id();
        for _ in 0..200 {
            self.app.update();
            if !got.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.app.world_mut().despawn(reader);
        let bytes = got.lock().unwrap().clone();
        let picture: Vec<f32> = bytes.chunks_exact(bytes.len() / SIZE.y as usize).flat_map(|row| row.as_chunks::<8>().0[..SIZE.x as usize].iter().map(|p| half(u16::from_le_bytes([p[0], p[1]])))).collect();
        assert!(picture.len() == (SIZE.x * SIZE.y) as usize && picture.iter().all(|v| v.is_finite()), "a pixel that is no number");
        picture
    }
}

/// Right of and above the middle, pixels: 320 a radian, so the disk is 5.6 wide to each side.
fn at(picture: &[f32], right: i32, up: i32) -> f32 {
    let (x, y) = ((SIZE.x / 2).strict_add_signed(right), (SIZE.y / 2).strict_add_signed(-up));
    picture[(y * SIZE.x + x) as usize]
}

#[test]
#[ignore = "draws on a graphics adapter; lavapipe will do"]
fn a_seen_sun_bleeds_over_a_dark_pole_and_a_hidden_one_does_not() {
    let mut stage = Stage::new();
    // A black pole beside the disk, 12 to 19 pixels from its middle.
    stage.thing(Cuboid::new(0.22, 20.0, 0.1).into(), Vec3::new(0.48, 0.0, -10.0), 0.0, AlphaMode::Opaque);
    let seen = stage.shoot();
    let (pole, far, sky) = (at(&seen, 15, 0), at(&seen, 15, 70), at(&seen, -15, 0));
    eprintln!("on the pole {pole}, far up the pole {far}, in the sky beside the sun {sky}");
    assert!(pole > SKY, "the pole is lit by the glare: {pole}");
    assert!(pole > 3.0 * far && far > 0.0, "less the farther from the sun");
    assert!(sky > SKY && sky < pole + SKY, "the sky has only the wide part: its own glow is drawn by the night sky's pass");

    tune(&mut stage.app, "sky.sun_glare.enabled", "false");
    let off = stage.shoot();
    assert!(at(&off, 15, 0) < 1e-6 && (at(&off, -15, 0) - SKY).abs() < 1e-3, "off is the picture as it was");
    tune(&mut stage.app, "sky.sun_glare.enabled", "true");

    // A wall before the whole disk, and still some sky beside it.
    stage.thing(Cuboid::new(0.4, 0.4, 0.1).into(), Vec3::new(0.0, 0.0, -9.0), 0.0, AlphaMode::Opaque);
    let hidden = stage.shoot();
    assert!(at(&hidden, 15, 0) < 1e-4 && (at(&hidden, -15, 0) - SKY).abs() < 1e-3, "a hidden sun has none: {} {}", at(&hidden, 15, 0), at(&hidden, -15, 0));
}

#[test]
#[ignore = "draws on a graphics adapter; lavapipe will do"]
fn the_light_goes_in_small_steps_as_an_edge_passes_the_sun() {
    // A disk of 40 pixels, so that an edge can stand at many places of it.
    let radius = 20.0 / 320.0_f32;
    let mut stage = Stage::new();
    stage.app.world_mut().resource_mut::<SkyConfig>().0.sun_disk.angular_size = 2.0 * radius;
    stage.thing(Circle::new(99.0 * radius).into(), Vec3::new(0.0, 0.0, -99.0), 1000.0, AlphaMode::Add);
    // Where the light is read: dark, far from the disk.
    stage.thing(Cuboid::new(0.2, 0.2, 0.1).into(), Vec3::new(0.0, 1.8, -10.0), 0.0, AlphaMode::Opaque);
    let wall = stage.thing(Cuboid::new(4.0, 1.4, 0.1).into(), Vec3::new(-10.0, 0.0, -10.0), 0.0, AlphaMode::Opaque);
    let light: Vec<f32> = (0..=10_u8)
        .map(|step| {
            // The wall's right edge goes from the disk's left rim to its right one.
            let edge = (f32::from(step) / 5.0 - 1.0) * radius * 9.95;
            stage.app.world_mut().get_mut::<Transform>(wall).expect("the wall").translation.x = edge - 2.0;
            at(&stage.shoot(), 0, 57)
        })
        .collect();
    let share: Vec<f32> = light.iter().map(|l| l / light[0]).collect();
    eprintln!("left of the light, edge from rim to rim: {share:.2?}");
    assert!(light[0] > 0.0 && share[10] < 0.05, "from all to nothing: {share:?}");
    assert!((share[5] - 0.5).abs() < 0.08, "half the disk, half the light: {share:?}");
    assert!(share.windows(2).all(|w| w[1] <= w[0] + 1e-3 && w[0] - w[1] < 0.2), "no jump: {share:?}");
}
