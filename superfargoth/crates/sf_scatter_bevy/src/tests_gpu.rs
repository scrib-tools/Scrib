//! Batched plants against entities on a graphics card: the same pixels.
//!
//! `cargo test -p sf_scatter_bevy --lib tests_gpu -- --ignored --nocapture`: needs a GPU adapter, opens no window.

use bevy::asset::RenderAssetUsages;
use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::pbr::gpu_instance_batch::GpuInstanceBatchPlugin;
use bevy::prelude::*;
use bevy::render::batching::gpu_preprocessing::GpuPreprocessingSupport;
use bevy::render::error_handler::RenderErrorHandler;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, TextureFormat, TextureUsages};
use bevy::render::view::Msaa;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use sf_world_bevy::{Streaming, WorldspaceId, WorldspaceRegistry, dynamic_layer};
use sf_world_bevy::big_space::prelude::FloatingOrigin;

use super::tests::{furnish, placements};
use super::*;

const SIDE: u32 = 256;

#[derive(Resource, Default)]
struct Pixels(Vec<u8>);

/// How long a world of plants takes with a renderer beside it, small as the picture is.
#[test]
#[ignore = "measurement: needs a GPU adapter"]
fn measure_plants_with_a_renderer() {
    for batched in [false, true] {
        let mut plants = Vec::new();
        for p in placements() {
            for k in 0..50_u16 {
                let mut p = p.clone();
                p.id = sf_world::PlacementId::from_key("many", format!("{:?}/{k}", p.id).as_bytes());
                let at = |v: u16| f32::from(v) * 90.0 - 350.0;
                p.transform.pos = p.transform.pos.offset(Vec3::new(at(k % 8), 0.0, at(k / 8)));
                plants.push(p);
            }
        }
        let count = plants.len();
        let start = std::time::Instant::now();
        let (_, frames, last) = run(batched, plants, &[]).unwrap();
        println!("{count} plants, batched {batched}: settled after {:.1} s, {frames} frames, the last {last:.0} ms", start.elapsed().as_secs_f32());
    }
}

/// The picture of the made-up plants, drawn as entities or as batches; and whether the adapter can draw batches.
fn picture(batched: bool) -> Option<Vec<u8>> {
    // Apart, turned, of different heights; the ground plants end in the picture (`scatter.draw.ground_m`).
    let mut plants = placements();
    #[allow(clippy::cast_precision_loss)] // a few hundred
    for (i, p) in plants.iter_mut().enumerate() {
        let turn = i as f32 * 2.4;
        p.transform.rotation = Quat::from_rotation_y(turn);
        p.transform.scale = Vec3::new(0.35, 0.8 + turn.sin() * 0.3, 0.35);
    }
    run(batched, plants, &[("scatter.draw.ground_m", "12"), ("scatter.draw.fade", "0")]).map(|r| r.0)
}

/// The picture of `plants` once it stands still, how many frames that took, and the mean time of the last ones, ms.
fn run(batched: bool, plants: Vec<sf_world::Placement>, more: &[(&str, &str)]) -> Option<(Vec<u8>, u32, f32)> {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>()
            // The streamed world places its entities on a grid of its own.
            .disable::<TransformPlugin>(),
    )
    .add_plugins(GpuInstanceBatchPlugin)
    .insert_resource(RenderErrorHandler(|error, _, _| panic!("render error: {error:?}")))
    .init_resource::<Pixels>();
    let overrides = [&[("scatter.batched", if batched { "true" } else { "false" })], more].concat();
    let root = furnish(&mut app, &overrides, plants);
    if !app.sub_app(RenderApp).world().get_resource::<GpuPreprocessingSupport>()?.is_culling_supported() {
        return None;
    }
    // The plants are on the layer of their worldspace.
    let layer = app.world().resource::<WorldspaceRegistry>().get(&WorldspaceId::new("test")).unwrap().layer;
    let layers = dynamic_layer(layer);
    let mut image = Image::new_target_texture(SIDE, SIDE, TextureFormat::Rgba8Unorm, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    image.asset_usage = RenderAssetUsages::default();
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let sun = DirectionalLight { shadow_maps_enabled: true, illuminance: 5000.0, ..default() };
    app.world_mut().spawn((sun, Transform::from_xyz(1.0, 2.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y), layers.clone(), ChildOf(root)));
    let anchor = app.world_mut().query_filtered::<Entity, With<FloatingOrigin>>().single(app.world()).unwrap();
    app.world_mut().entity_mut(anchor).insert((
        (Camera3d::default(), RenderTarget::Image(image.clone().into()), Hdr, Msaa::Off, Tonemapping::None, DebandDither::Disabled),
        (DepthPrepass, NormalPrepass, layers),
        Transform::from_xyz(-14.0, 7.0, -14.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    app.world_mut().spawn(Readback::texture(image)).observe(|read: On<ReadbackComplete>, mut pixels: ResMut<Pixels>| pixels.0.clone_from(&read.data));
    let (mut still, mut last) = (0_u32, 0.0);
    for frame in 1..3000 {
        let start = std::time::Instant::now();
        app.update();
        last = if still == 0 { 0.0 } else { last + start.elapsed().as_secs_f32() * 1000.0 };
        let compiled = app.sub_app(RenderApp).world().resource::<PipelineCache>().waiting_pipelines().next().is_none();
        still = if compiled && app.world().resource::<Streaming>().is_idle() { still + 1 } else { 0 };
        if still > 12 {
            for p in app.sub_app(RenderApp).world().resource::<PipelineCache>().pipelines() {
                assert!(!matches!(p.state, CachedPipelineState::Err(_)), "a pipeline failed: {:?}", p.state);
            }
            assert_eq!(batched_plants(app.world_mut()) > 0, batched);
            return Some((app.world().resource::<Pixels>().0.clone(), frame, last / 13.0));
        }
    }
    panic!("never settled");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn batched_plants_draw_the_same_pixels() {
    let (Some(entities), Some(batches)) = (picture(false), picture(true)) else {
        panic!("instance batches draw nothing on this adapter");
    };
    assert_eq!((entities.len(), batches.len()), ((SIDE * SIDE * 4) as usize, (SIDE * SIDE * 4) as usize));
    let empty = &entities[..4];
    let drawn = entities.chunks(4).filter(|p| *p != empty).count();
    let differ = entities.chunks(4).zip(batches.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 2)).count();
    let of_batches = batches.chunks(4).filter(|p| *p != empty).count();
    println!("{drawn} pixels of plants, {of_batches} as batches, {differ} differ");
    assert!(drawn > 2000, "only {drawn} pixels of plants");
    assert!(differ * 200 < drawn, "{differ} of {drawn} pixels differ");
}
