//! BG-276 on the GPU: an anchor's depth view draws a listed GPU instance batch (the static scene's
//! roofs), read back as depths. The lists themselves are tested without a GPU where they are made
//! (`sf_surface_bevy`, `sf_precip_bevy`).

use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::pbr::gpu_instance_batch::{
    GpuBatchedMesh3d, GpuInstanceBatchPlugin, GpuInstanceBatchReservations, GpuInstanceBatchSystems,
};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::renderer::{RenderGraph, RenderQueue};
use bevy::render::sync_world::MainEntity;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use crate::sun_view::{SunViewRequest, SunViewSource, add_sun_view, depth_view_anchor};

const SIZE: u32 = 64;

#[derive(Resource, Clone, Default)]
struct Capture(Option<SunViewRequest>);

impl SunViewSource for Capture {
    const PASS_NAME: &'static str = "test_capture";
    fn request(&self) -> Option<&SunViewRequest> {
        self.0.as_ref()
    }
}

/// Writes one active instance, 5 m up, into every batch's slot 0.
fn publish(batches: Res<GpuInstanceBatchReservations>, queue: Res<RenderQueue>) {
    // `GpuMeshInstance`: the three rows of `world_from_local`, then `is_active`, `tag` and padding.
    let rows = [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5.0, 0.0, 0.0, 1.0, 0.0].map(f32::to_bits);
    let words = rows.into_iter().chain([1, 0, 0, 0]);
    let bytes: Vec<u8> = words.flat_map(u32::to_le_bytes).collect();
    for (_, batch) in batches.iter() {
        queue.write_buffer(batch.output_buffer(), 0, &bytes);
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn an_anchor_view_draws_a_gpu_instance_batch() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(GpuInstanceBatchPlugin);
    add_sun_view::<Capture>(&mut app);
    app.sub_app_mut(RenderApp).add_systems(RenderGraph, publish.in_set(GpuInstanceBatchSystems::Publish));
    let world = app.world_mut();
    let mut map = Image::new_uninit(
        Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Depth32Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    map.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
    let mut images = world.resource_mut::<Assets<Image>>();
    let (map, target) = (images.add(map), images.add(Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None)));
    let mesh = world.resource_mut::<Assets<Mesh>>().add(Cuboid::new(4.0, 0.5, 4.0));
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    let roof = world.spawn((GpuBatchedMesh3d { mesh, max_capacity: 1, ranges: Vec::new() }, MeshMaterial3d(material))).id();
    let anchor = world.spawn(depth_view_anchor()).id();
    // Looks away from the roof: only the capture sees it.
    let camera = world.spawn((Camera3d::default(), RenderTarget::Image(target.into()), Transform::from_xyz(0.0, 2.0, 50.0).looking_to(Vec3::Z, Vec3::Y))).id();
    let depths = Arc::new(Mutex::new(Vec::<f32>::new()));
    let out = depths.clone();
    world.spawn(Readback::texture(map.clone())).observe(move |read: On<ReadbackComplete>| {
        *out.lock().unwrap() = read.data.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    });
    app.finish();
    app.cleanup();
    // 16 m wide, from 20 m up, 40 m deep, reverse Z (as the shelter maps).
    let view = Transform::from_xyz(0.0, 20.0, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z).to_matrix().inverse();
    let clip = Mat4::from_cols(Vec4::X / 8.0, Vec4::Y / 8.0, Vec4::Z / 40.0, Vec4::new(0.0, 0.0, 1.0, 1.0)) * view;
    let texel = |d: &[f32], x: u32, y: u32| d.get((y * SIZE + x) as usize).copied().unwrap_or(0.0);
    for _ in 0..2000 {
        app.world_mut().resource_mut::<Capture>().0 = Some(SunViewRequest {
            light: anchor,
            camera,
            subview: 0xF0,
            image: map.id(),
            size: SIZE,
            view_from_world: view,
            clip_from_world: clip,
            casters: vec![(Entity::PLACEHOLDER, MainEntity::from(roof))],
            serial: 0,
        });
        app.update();
        if texel(&depths.lock().unwrap(), SIZE / 2, SIZE / 2) > 0.0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let depths = depths.lock().unwrap();
    let height = |x, y| 20.0 - (1.0 - texel(&depths, x, y)) * 40.0;
    assert!((height(SIZE / 2, SIZE / 2) - 5.25).abs() < 0.01, "the roof's top, read {} m", height(SIZE / 2, SIZE / 2));
    assert!(texel(&depths, 2, 2).abs() < f32::EPSILON, "open sky beside it");
}
