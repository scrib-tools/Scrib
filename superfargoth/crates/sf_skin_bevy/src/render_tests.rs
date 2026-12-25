//! Skin, eyes and hair drawn by the real renderer without a window. Numbers only: every pipeline builds, and light behaves as the table says. How
//! it looks is the owner's. On any adapter, a software one too: `test -p sf_skin_bevy --lib -- --ignored render_tests`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, TextureFormat, TextureUsages};
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::shader::ShaderCacheError;
use bevy::window::ExitCondition;
use sf_tunables_bevy::TunablesPlugin;

use crate::*;

/// Three pieces side by side, 64 px and 40 mm each.
const SIZE: UVec2 = UVec2::new(192, 64);
const PIECE_M: f32 = 0.04;
const RADIUS_M: f32 = 0.016;

/// No pipeline is waiting; panics for one that failed.
fn built(app: &App) -> bool {
    let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
    cache.pipelines().all(|p| match &p.state {
        CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) => false,
        CachedPipelineState::Err(e) => panic!("{:?}: {e}", p.descriptor),
        state => matches!(state, CachedPipelineState::Ok(_)),
    })
}

fn settle(app: &mut App) {
    let begin = Instant::now();
    let mut quiet = 0;
    while quiet < 10 {
        app.update();
        quiet = if built(app) { quiet + 1 } else { 0 };
        assert!(begin.elapsed() < Duration::from_secs(120), "pipelines still not there");
    }
}

/// Rows of linear colours.
fn shoot(app: &mut App, target: &Handle<Image>) -> Vec<Vec<Vec3>> {
    let got: Arc<Mutex<Vec<u8>>> = Arc::default();
    let sink = got.clone();
    let reader = app.world_mut().spawn(Readback::texture(target.clone())).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap())).id();
    // The first answers may still be of an earlier frame.
    for _ in 0..12 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    app.world_mut().despawn(reader);
    let bytes = got.lock().unwrap().clone();
    let color = |p: &[u8; 4]| Color::srgb_u8(p[0], p[1], p[2]).to_linear().to_vec3();
    bytes.chunks_exact(bytes.len() / SIZE.y as usize).map(|row| row.as_chunks::<4>().0[..SIZE.x as usize].iter().map(color).collect()).collect()
}

#[test]
#[ignore = "needs a graphics adapter (a software one will do)"]
fn every_pipeline_builds_and_skin_reddens_past_the_edge_of_the_light() {
    let mut app = App::new();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let info = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("an adapter").get_info();
    eprintln!("adapter: {} ({:?}, {:?})", info.name, info.backend, info.device_type);
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((TunablesPlugin, SkinPlugin))
    .insert_resource(ClearColor(Color::BLACK))
    .insert_resource(GlobalAmbientLight::NONE);
    let world = app.world_mut();
    let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(image);
    world.spawn((
        Camera3d::default(),
        Projection::from(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: 3.0 * PIECE_M, height: PIECE_M }, ..OrthographicProjection::default_3d() }),
        Msaa::Off,
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        (DepthPrepass, NormalPrepass, MotionVectorPrepass),
        RenderTarget::Image(target.clone().into()),
        Transform::from_xyz(0.0, 0.0, 1.0),
    ));
    // The sun from the right, straight across the picture; a lamp too weak to count builds the other half of the light loop.
    world.spawn((DirectionalLight { illuminance: 2_000.0, ..default() }, Transform::default().looking_to(Vec3::NEG_X, Vec3::Y)));
    world.spawn((PointLight { intensity: 1.0, shadow_maps_enabled: true, ..default() }, Transform::from_xyz(0.2, 0.0, 1.0)));
    let ball = world.resource_mut::<Assets<Mesh>>().add(Sphere::new(RADIUS_M).mesh().uv(96, 48));
    for (i, look) in ["skin", "eye-blue", "hair"].into_iter().enumerate() {
        let own = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::from(Color::linear_rgb(0.6, 0.6, 0.6)));
        #[allow(clippy::cast_precision_loss)] // three
        world.spawn((Mesh3d(ball.clone()), MeshMaterial3d(own), BodyPart(look.to_owned()), Transform::from_xyz((i as f32 - 1.0) * PIECE_M, 0.0, 0.0)));
    }
    app.finish();
    app.cleanup();
    let px_per_m = 64.0 / PIECE_M;
    for (enabled, full) in [(false, false), (true, false), (true, true)] {
        *app.world_mut().resource_mut::<BodySettings>() = BodySettings { enabled, full, ..BodySettings::default() };
        app.update();
        settle(&mut app);
        let picture = shoot(&mut app, &target);
        // The skin ball's middle row, by the cosine of the light.
        let at = |cos: f32| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // inside the picture
            let x = (32.0 + cos * RADIUS_M * px_per_m) as usize;
            picture[32][x]
        };
        let (lit, past) = (at(0.7), at(-0.04));
        println!("on {enabled}, full {full}: lit {lit}, just past the edge {past}");
        assert!(lit.min_element() > 0.02, "lit");
        assert!(picture.iter().flatten().all(|c| c.is_finite()));
        for piece in 0..3 {
            assert!(picture[32][piece * 64 + 44].max_element() > 0.01, "piece {piece} is there");
        }
        if enabled {
            assert!(past.x > 1.3 * past.z && past.x > 0.001, "red comes further round");
        } else {
            assert!(past.max_element() < 0.01, "a hard edge without");
        }
    }
}
