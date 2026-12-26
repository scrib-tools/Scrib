//! Cloth drawn by the real renderer without a window. Numbers only: the pipelines build, and what is drawn is where the CPU twin says it is.
//! How it looks is the owner's. Run it on any adapter, a software one too: `test -p sf_cloth_bevy --lib -- --ignored render_tests`.
#![allow(clippy::cast_precision_loss)] // pixels and a 16-bit seed

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::asset::uuid_handle;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::prepass::{DeferredPrepass, DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{AsBindGroup, CachedPipelineState, PipelineCache, TextureFormat, TextureUsages};
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::shader::{ShaderCacheError, ShaderRef};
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

pub(crate) fn shoot(app: &mut App, target: &Handle<Image>) -> Vec<[u8; 4]> {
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

/// The renderer on whatever adapter there is, with cloth on, one kind loaded and a wind along the picture's right, a little out of it.
/// And what the camera at the front draws into.
pub(crate) fn stage() -> (App, Handle<Image>, Entity) {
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
    world.resource_mut::<WindField>().state.wind.velocity = Vec2::new(7.0, 1.0);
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
    (app, target, camera)
}

/// Runs until no pipeline has been waiting for ten frames.
pub(crate) fn settle(app: &mut App) {
    let begin = Instant::now();
    let mut quiet = 0;
    while quiet < 10 {
        app.update();
        quiet = if built(app) { quiet + 1 } else { 0 };
        assert!(begin.elapsed() < Duration::from_secs(120), "pipelines still not there");
    }
}

/// Every stage builds (main pass, prepass with motion vectors, sun and lamp shadows), and the flag is drawn from both sides exactly where
/// `sf_cloth::bend` puts it with the field's wind, the shader's clock and the entity's seed.
#[test]
#[ignore = "needs a graphics adapter (a software one will do)"]
fn drawn_where_the_cpu_twin_says() {
    let (mut app, target, camera) = stage();
    let world = app.world_mut();
    let lit = |on: bool| (PointLight { shadow_maps_enabled: on, intensity: 3.0e6, ..default() }, Transform::from_xyz(0.5, 0.5, if on { 3.0 } else { -3.0 }));
    world.spawn(lit(true));
    world.spawn(lit(false));
    world.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(1.0, 2.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let flag = world.spawn((Cloth::new(RecordId::new("pennon")), Transform::from_translation(POLE).with_rotation(Quat::from_rotation_y(0.4)))).id();
    app.finish();
    app.cleanup();
    tune(&mut app, "cloth.enabled", "true");
    settle(&mut app);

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
    settle(&mut app);
}

/// How far a point moves in a frame, in widths of the picture, that fills a colour of [`ShowMotion`].
const MOST: f32 = 0.02;

/// A clear sheet before everything (so not in the prepass) in the colour of the motion behind it: 0.5 is none.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
struct ShowMotion {}

const SHOW_MOTION: Handle<Shader> = uuid_handle!("0f2b0a0d-6f1c-4d9a-8a44-0b8a5d3b7a61");

impl Material for ShowMotion {
    fn fragment_shader() -> ShaderRef {
        SHOW_MOTION.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
}

/// The motion vectors are the cloth's own and its holder's: at each point of a flag that flies from a moving pole, where the CPU twin has the
/// point now less where it had it a frame before.
#[test]
#[ignore = "needs a graphics adapter (a software one will do)"]
fn motion_vectors_are_the_cpu_twins() {
    motion_vectors(false);
}

/// The same for one that swings by itself: half simulation, half bend, on a rising weight, and as the simulation alone.
#[test]
#[ignore = "needs a graphics adapter (a software one will do)"]
fn motion_vectors_of_a_near_cloth() {
    motion_vectors(true);
}

/// The points as `cloth_common.wesl` draws them: Catmull-Rom, straight on beyond the edges.
fn swung(points: &[Vec3], [across, down]: [usize; 2], uv: Vec2) -> Vec3 {
    let along = |n: usize, share: f32, at: &dyn Fn(usize) -> Vec3| {
        let place = share * (n - 1) as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // inside the grid
        let i = (place as usize).min(n - 2);
        let (from, to, t) = (at(i), at(i + 1), place - i as f32);
        let before = if i == 0 { 2.0 * from - to } else { at(i - 1) };
        let after = if i + 2 == n { 2.0 * to - from } else { at(i + 2) };
        let (curve, twist) = (2.0 * before - 5.0 * from + 4.0 * to - after, 3.0 * (from - to) + after - before);
        0.5 * (2.0 * from + (to - before) * t + curve * t * t + twist * t * t * t)
    };
    along(down, uv.y, &|j| along(across, uv.x, &|i| points[j * across + i]))
}

fn motion_vectors(near: bool) {
    let (mut app, target, _) = stage();
    app.add_plugins(MaterialPlugin::<ShowMotion>::default());
    let world = app.world_mut();
    let source = format!(
        "import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::prepass::utils::prepass_motion_vector;
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {{
    return vec4<f32>(prepass_motion_vector(in.position, 0u) / {:.4} + 0.5, 1.0, 1.0);
}}",
        2.0 * MOST
    );
    world.resource_mut::<Assets<Shader>>().insert(&SHOW_MOTION, Shader::from_wesl(source, "embedded://sf_cloth_bevy/show_motion.wesl")).unwrap();
    let sheet = world.resource_mut::<Assets<Mesh>>().add(Rectangle::new(6.4, 5.12));
    let show = world.resource_mut::<Assets<ShowMotion>>().add(ShowMotion {});
    world.spawn((Mesh3d(sheet), MeshMaterial3d(show), Transform::from_xyz(0.0, 0.0, 8.0)));
    let turned = Quat::from_rotation_y(0.4);
    let flag = world.spawn((Cloth::new(RecordId::new("pennon")), Transform::from_translation(POLE).with_rotation(turned))).id();
    app.finish();
    app.cleanup();
    tune(&mut app, "cloth.enabled", "true");
    settle(&mut app);
    if near {
        tune(&mut app, "cloth.blend_s", "0.6");
        fill(&mut app, &kinds(1.0, 0.12).replace("wind_height_m: 5", "touch: true, wind_height_m: 5"));
        tune(&mut app, "cloth.touch_distance_m", "20");
    }

    let kind = app.world().resource::<ClothLibrary>().0.get(&RecordId::new("pennon")).unwrap().clone();
    let params = ClothParams::new(&kind, kind.size_m.unwrap(), &BendSettings::default());
    let frame = ClothFrame::upright(0.4);
    // The same moment each time, however long the pipelines took: how fast the flag moves depends on it.
    while app.world().resource::<Time>().elapsed_secs() < 11.45 {
        app.update();
    }
    // What is drawn of the simulation: its points and weight.
    let sim = |app: &App| {
        let found = app.world().resource::<NearCloths>().of(flag);
        found.map_or((vec![Vec3::ZERO; 25], [5, 5], 0.0), |(sim, w)| (sim.positions().to_vec(), sim.points(), w))
    };
    // Still, then carried along. A near one is slower by itself.
    let ways = if near { [Vec3::new(0.01, 0.01, 0.0), Vec3::new(0.02, -0.01, 0.0), Vec3::new(-0.02, 0.0, 0.0)] } else { [Vec3::ZERO, Vec3::new(0.02, -0.01, 0.0), Vec3::new(-0.02, 0.0, 0.0)] };
    for carried in ways {
        for _ in 0..7 {
            app.update();
        }
        let got: Arc<Mutex<Vec<u8>>> = Arc::default();
        let sink = got.clone();
        let before = *app.world().get::<Transform>(flag).unwrap();
        let sim_then = sim(&app);
        app.world_mut().get_mut::<Transform>(flag).unwrap().translation += carried;
        let reader =
            app.world_mut().spawn(Readback::texture(target.clone())).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap())).id();
        app.update();
        // This frame's picture and no other.
        app.world_mut().entity_mut(reader).remove::<Readback>();
        let sim_now = sim(&app);
        let world = app.world();
        let (time, field) = (world.resource::<Time>(), world.resource::<WindField>());
        let (now, delta) = (time.elapsed_secs_wrapped(), time.delta_secs());
        let seed = (world.get::<MeshTag>(flag).unwrap().value & 0xffff) as f32 / 65536.0;
        let air = |wind: Vec3, time_s: f32| ClothAir { wind, strength: 1.0, time_s, seed };
        let (pole, pole_then) = (before.translation + carried, before.translation);
        let (held, held_then) = (pole + frame.down * 0.5, pole_then + frame.down * 0.5);
        let air_now = air(field.sample(held, kind.wind_height_m), now);
        let air_then = air(field.prev_frame().sample(held_then, kind.wind_height_m), now - delta);
        for _ in 0..12 {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
        }
        let bytes = got.lock().unwrap().clone();
        assert!(!bytes.is_empty(), "nothing read back");
        let stride = bytes.len() / SIZE.y as usize;
        let (mut worst, mut fastest) = (0.0f32, 0.0f32);
        for i in 1..20u8 {
            for j in 1..20u8 {
                let uv = Vec2::new(f32::from(i), f32::from(j)) / 20.0;
                let drawn = |air: &ClothAir, (points, grid, w): &(Vec<Vec3>, [usize; 2], f32)| bend(&params, uv, &frame, air).lerp(swung(points, *grid, uv), *w);
                let at = pole + drawn(&air_now, &sim_now);
                let moved = at - (pole_then + drawn(&air_then, &sim_then));
                let expected = Vec2::new(moved.x, -moved.y) * PX_PER_M / SIZE.as_vec2();
                let pixel = Vec2::new(160.0 + at.x * PX_PER_M, 128.0 - at.y * PX_PER_M).as_uvec2();
                let texel = &bytes[pixel.y as usize * stride + pixel.x as usize * 4..][..2];
                let shown = |c: u8| (Color::srgb_u8(c, 0, 0).to_linear().red - 0.5) * 2.0 * MOST;
                let drawn = Vec2::new(shown(texel[0]), shown(texel[1]));
                worst = worst.max(((drawn - expected) * SIZE.as_vec2()).length());
                fastest = fastest.max((expected * SIZE.as_vec2()).length());
            }
        }
        assert_eq!(near, sim_now.2 > 0.0);
        println!("weight {:.2} to {:.2}", sim_then.2, sim_now.2);
        println!("carried {carried}: the fastest point moves {fastest:.3} px a frame, the worst motion vector is {worst:.3} px off");
        assert!(fastest > 0.5, "it moves");
        assert!(worst < 0.25 * fastest && (!near || worst < 0.1), "{worst} px off");
    }
}
