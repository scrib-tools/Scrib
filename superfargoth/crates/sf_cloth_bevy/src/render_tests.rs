//! Cloth drawn by the real renderer without a window. Numbers only: the pipelines build, and what is drawn is where the CPU twin says it is.
//! How it looks is the owner's. Run it on any adapter, a software one too: `test -p sf_cloth_bevy --lib -- --ignored render_tests`.
#![allow(clippy::cast_precision_loss)] // pixels and a 16-bit seed

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::prepass::{DeferredPrepass, DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, TextureFormat, TextureUsages};
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::shader::ShaderCacheError;
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use bevy_mesh::MeshTag;
use sf_cloth::{BendSettings, ClothAir, ClothFrame, ClothParams, bend};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesPlugin;
use sf_wind_bevy::{WindField, WindPlugin};

use crate::tests::{fill, kinds, tune};
use crate::*;

const SIZE: UVec2 = UVec2::new(320, 256);
/// The picture is 6.4 m by 5.12 m, in the plane z = 0.
const PX_PER_M: f32 = 50.0;
const POLE: Vec3 = Vec3::new(-0.6, 0.9, 0.0);

/// No pipeline is waiting; panics for one that failed.
fn built(app: &App) -> bool {
    let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
    cache.pipelines().all(|p| match &p.state {
        CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) => false,
        CachedPipelineState::Err(e) => panic!("{:?}: {e}", p.descriptor),
        state => matches!(state, CachedPipelineState::Ok(_)),
    })
}

fn shoot(app: &mut App, target: &Handle<Image>) -> Vec<[u8; 4]> {
    let got: Arc<Mutex<Vec<u8>>> = Arc::default();
    let sink = got.clone();
    let reader =
        app.world_mut().spawn(Readback::texture(target.clone())).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap())).id();
    // The first answers may still be of an earlier frame.
    for _ in 0..12 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    app.world_mut().despawn(reader);
    let bytes = got.lock().unwrap().clone();
    let stride = bytes.len() / SIZE.y as usize;
    bytes.chunks_exact(stride).flat_map(|row| row.as_chunks::<4>().0[..SIZE.x as usize].to_vec()).collect()
}

/// Every stage builds (main pass, prepass with motion vectors, sun and lamp shadows), and the flag is drawn from both sides exactly where
/// `sf_cloth::bend` puts it with the field's wind, the shader's clock and the entity's seed.
#[test]
#[ignore = "needs a graphics adapter (a software one will do)"]
fn drawn_where_the_cpu_twin_says() {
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
    .add_plugins((TunablesPlugin, WindPlugin::default(), ClothPlugin))
    .insert_resource(ClearColor(Color::BLACK))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
    fill(&mut app, &kinds(1.0, 0.12));
    let world = app.world_mut();
    let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(image);
    let mut wind = world.resource_mut::<WindField>();
    // Along the picture's right, a little out of it.
    wind.state.wind.velocity = Vec2::new(7.0, 1.0);
    let lit = |on: bool| (PointLight { shadow_maps_enabled: on, intensity: 3.0e6, ..default() }, Transform::from_xyz(0.5, 0.5, if on { 3.0 } else { -3.0 }));
    world.spawn(lit(true));
    world.spawn(lit(false));
    world.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(1.0, 2.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let camera = world
        .spawn((
            Camera3d::default(),
            Projection::from(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: 6.4, height: 5.12 }, ..OrthographicProjection::default_3d() }),
            Msaa::Off,
            (DepthPrepass, NormalPrepass, MotionVectorPrepass),
            RenderTarget::Image(target.clone().into()),
            Transform::from_xyz(0.0, 0.0, 10.0),
        ))
        .id();
    let flag = world.spawn((Cloth::new(RecordId::new("pennon")), Transform::from_translation(POLE).with_rotation(Quat::from_rotation_y(0.4)))).id();
    app.finish();
    app.cleanup();
    tune(&mut app, "cloth.enabled", "true");
    let begin = Instant::now();
    let mut quiet = 0;
    while quiet < 10 {
        app.update();
        quiet = if built(&app) { quiet + 1 } else { 0 };
        assert!(begin.elapsed() < Duration::from_secs(300), "pipelines still not there");
    }

    let kind = app.world().resource::<ClothLibrary>().0.get(&RecordId::new("pennon")).unwrap().clone();
    let params = ClothParams::new(&kind, kind.size_m.unwrap(), &BendSettings::default());
    let mut lit_from = [0, 0];
    for (side, lit_from) in lit_from.iter_mut().enumerate() {
        for _ in 0..40 {
            app.update();
        }
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        app.update();
        let picture = shoot(&mut app, &target);
        let world = app.world();
        let frame = ClothFrame::upright(0.4);
        let held = POLE + frame.down * 0.5;
        let air = ClothAir {
            wind: world.resource::<WindField>().sample(held, kind.wind_height_m),
            strength: 1.0,
            time_s: world.resource::<Time>().elapsed_secs_wrapped(),
            seed: (world.get::<MeshTag>(flag).unwrap().value & 0xffff) as f32 / 65536.0,
        };
        let mirrored = if side == 0 { 1.0 } else { -1.0 };
        let pixel = |p: Vec3| {
            let at = Vec2::new(160.0 + p.x * mirrored * PX_PER_M, 128.0 - p.y * PX_PER_M).as_ivec2();
            picture[usize::try_from(at.y * 320 + at.x).unwrap()]
        };
        let is_lit = |p: [u8; 4]| p[..3].iter().any(|v| *v > 4);
        let (mut low, mut high) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for i in 0..=20u8 {
            for j in 0..=20u8 {
                let p = POLE + bend(&params, Vec2::new(f32::from(i), f32::from(j)) / 20.0, &frame, &air);
                (low, high) = (low.min(p.xy()), high.max(p.xy()));
                if (1..20).contains(&i) && (1..20).contains(&j) {
                    assert!(is_lit(pixel(p)), "side {side}: nothing drawn at {p}, {i} {j}");
                }
            }
        }
        // And nowhere else.
        for (i, p) in picture.iter().enumerate().filter(|(_, p)| is_lit(**p)) {
            let at = Vec2::new(((i % 320) as f32 - 159.5) / PX_PER_M * mirrored, (127.5 - (i / 320) as f32) / PX_PER_M);
            assert!(at.cmpge(low - 0.05).all() && at.cmple(high + 0.05).all(), "side {side}: {p:?} at {at}, the cloth is {low} to {high}");
            *lit_from += 1;
        }
        assert!(high.x - low.x > 0.8, "it flies: {low} {high}");
        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        // The other side of it.
        *app.world_mut().get_mut::<Transform>(camera).unwrap() = Transform::from_xyz(0.0, 0.0, -10.0).looking_at(Vec3::ZERO, Vec3::Y);
    }
    println!("lit pixels from the front and the back: {lit_from:?}");
    // The deferred path takes it too (it stays forward itself).
    app.world_mut().entity_mut(camera).insert(DeferredPrepass);
    for _ in 0..60 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    while !built(&app) {
        app.update();
        assert!(begin.elapsed() < Duration::from_secs(600));
    }
}
