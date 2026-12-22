//! BG-276 on the GPU: an anchor's depth view draws a listed GPU instance batch (the static scene's
//! roofs), read back as depths. The lists themselves are tested without a GPU where they are made
//! (`sf_surface_bevy`, `sf_precip_bevy`).

use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::{SetViewVisibility, VisibilitySystems};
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

use crate::sun_view::{self, SunViewReport, SunViewRequest, SunViewSource, ViewPart, add_sun_view, depth_view_anchor};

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
            part: ViewPart::default(),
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

/// BG-356: casters drawn in parts over several frames leave the depths of one whole capture.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_capture_in_parts_is_the_whole_capture() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    );
    add_sun_view::<Capture>(&mut app);
    let world = app.world_mut();
    let map = |images: &mut Assets<Image>| {
        let size = Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 };
        let mut map = Image::new_uninit(size, TextureDimension::D2, TextureFormat::Depth32Float, RenderAssetUsages::RENDER_WORLD);
        map.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
        images.add(map)
    };
    let mut images = world.resource_mut::<Assets<Image>>();
    let maps = [map(&mut images), map(&mut images)];
    let target = images.add(Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None));
    let meshes: Vec<_> = [2.0, 3.0, 5.0].map(|w| world.resource_mut::<Assets<Mesh>>().add(Cuboid::new(w, 0.5, w))).into();
    let materials: Vec<_> = (0..2).map(|_| world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default())).collect();
    // Overlapping slabs at different heights: a part drawn later may lie under or over the ones before.
    let casters: Vec<(Entity, MainEntity)> = (0..12u8)
        .map(|i| {
            let f = f32::from(i);
            let at = Transform::from_xyz((f * 2.7) % 13.0 - 6.5, (f * 5.3) % 9.0, (f * 4.1) % 13.0 - 6.5);
            let i = usize::from(i);
            let e = world.spawn((Mesh3d(meshes[i % 3].clone()), MeshMaterial3d(materials[i % 2].clone()), at)).id();
            (Entity::PLACEHOLDER, MainEntity::from(e))
        })
        .collect();
    let anchor = world.spawn(depth_view_anchor()).id();
    let look = Transform::from_xyz(0.0, 2.0, 50.0).looking_to(Vec3::Z, Vec3::Y);
    let camera = world.spawn((Camera3d::default(), RenderTarget::Image(target.into()), look)).id();
    let depths = [(), ()].map(|()| Arc::new(Mutex::new(Vec::<f32>::new())));
    for (map, out) in maps.iter().zip(&depths) {
        let out = out.clone();
        world.spawn(Readback::texture(map.clone())).observe(move |read: On<ReadbackComplete>| {
            *out.lock().unwrap() = read.data.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        });
    }
    // Only the captures see the slabs, as the host marks a frame's casters.
    let marked = casters.clone();
    app.add_systems(
        PostUpdate,
        (move |mut q: Query<&mut ViewVisibility>| {
            for (_, main) in &marked {
                q.get_mut(main.id()).unwrap().set_visible();
            }
        })
        .in_set(VisibilitySystems::CheckVisibility),
    );
    app.finish();
    app.cleanup();
    let view = Transform::from_xyz(0.0, 20.0, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z).to_matrix().inverse();
    let clip = Mat4::from_cols(Vec4::X / 8.0, Vec4::Y / 8.0, Vec4::Z / 40.0, Vec4::new(0.0, 0.0, 1.0, 1.0)) * view;
    let mut serial = 0;
    let mut capture = |app: &mut App, map: &Handle<Image>, parts: usize| {
        for _ in 0..500 {
            serial += 1;
            let chunk = casters.len() / parts;
            for (index, casters) in (0..).zip(casters.chunks(chunk)) {
                app.world_mut().resource_mut::<Capture>().0 = Some(SunViewRequest {
                    light: anchor,
                    camera,
                    subview: 0xF0,
                    image: map.id(),
                    size: SIZE,
                    view_from_world: view,
                    clip_from_world: clip,
                    casters: casters.to_vec(),
                    serial,
                    part: ViewPart { index, of: u32::try_from(parts).unwrap() },
                });
                app.update();
            }
            app.world_mut().resource_mut::<Capture>().0 = None;
            if app.world().resource::<SunViewReport<Capture>>().capture(serial) == sun_view::Capture::Drawn {
                // The readbacks catch up.
                for _ in 0..8 {
                    app.update();
                }
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("never drawn in {parts} parts");
    };
    capture(&mut app, &maps[0], 1);
    capture(&mut app, &maps[1], 4);
    let [whole, parts] = depths.map(|d| d.lock().unwrap().clone());
    let covered = whole.iter().filter(|d| **d > 0.0).count();
    assert!(whole.len() == (SIZE * SIZE) as usize && covered > 1000, "{covered} texels covered");
    let differ = whole.iter().zip(&parts).filter(|(a, b)| a.to_bits() != b.to_bits()).count();
    assert_eq!(differ, 0, "of {covered} covered texels");
}
