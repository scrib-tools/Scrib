//! Object-terrain blending on a real device (`blend.rs`, vendored `bevy_pbr` patch "TB"): the terrain camera's view gets
//! the ground's bindings with the switch on and loses them with it off; the mesh pipelines compile and draw both ways
//! without a validation error (the pipeline layout fits this adapter); and the switch changes nothing of a mesh but its
//! pipeline: same bind groups, slabs, batches and grouping.
//!
//! `cargo test -p sf_terrain_bevy --lib tests_blend_gpu -- --ignored --nocapture`: needs a GPU adapter, opens no window.

use std::collections::{BTreeMap, BTreeSet};

use bevy::camera::RenderTarget;
use bevy::core_pipeline::core_3d::Opaque3d;
use bevy::pbr::gpu_instance_batch::{GpuBatchedMesh3d, GpuBatchedMeshRange, GpuInstanceBatchPlugin};
use bevy::pbr::{MeshFlags, MeshPipelineKey, SpecializedMaterialPipelineCache, TerrainBlendReceiver, TerrainBlendView, ViewKeyCache};
use bevy::prelude::*;
use bevy::render::error_handler::RenderErrorHandler;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_phase::ViewBinnedRenderPhases;
use bevy::render::render_resource::{CachedPipelineState, CachedRenderPipelineId, PipelineCache, TextureFormat};
use bevy::render::renderer::RenderDevice;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use sf_terrain::{LayerArrays, LayerCap, MacroProduct, TileProduct};

use super::{TerrainCamera, TerrainPlugin, TerrainSettings, TerrainTiles, TerrainWorld, TileCoord, WorldspaceId};

/// A flat ground without one tile: every clipmap texel is the fill.
struct Flat(WorldspaceId);

impl TerrainTiles for Flat {
    fn worldspace(&self) -> &WorldspaceId {
        &self.0
    }
    fn has_tile(&self, _: TileCoord) -> bool {
        false
    }
    fn tile(&self, _: TileCoord) -> Option<Result<TileProduct, String>> {
        None
    }
    fn macro_albedo(&self, _: TileCoord) -> Option<Result<MacroProduct, String>> {
        None
    }
    fn layers_capped(&self, _: Option<u32>, _: &LayerCap) -> Option<Result<LayerArrays, String>> {
        None
    }
}

/// What the render world holds for the one camera.
#[derive(Debug, PartialEq)]
struct Seen {
    blend_views: usize,
    key: MeshPipelineKey,
    /// The pipeline each mesh entity draws with.
    pipelines: BTreeMap<Entity, CachedRenderPipelineId>,
    /// Per group the opaque phase draws: its batch set key without the pipeline, and the entities it names.
    batches: Vec<String>,
}

fn seen(app: &mut App) -> Seen {
    let render = app.sub_app_mut(RenderApp).world_mut();
    let blend_views = render.query::<&TerrainBlendView>().iter(render).count();
    let keys: Vec<_> = render.resource::<ViewKeyCache>().values().copied().collect();
    assert_eq!(keys.len(), 1, "one view");
    let pipelines = render.resource::<SpecializedMaterialPipelineCache>().values().flat_map(|v| v.iter().map(|(e, p)| (e.id(), *p))).collect();
    let mut batches = Vec::new();
    for phase in render.resource::<ViewBinnedRenderPhases<Opaque3d>>().values() {
        let mut row = |kind: &str, k: &<Opaque3d as bevy::render::render_phase::BinnedPhaseItem>::BatchSetKey, what: String| {
            batches.push(format!("{kind} {:?} {:?} {:?} {:?}: {what}", k.draw_function, k.material_bind_group_index, k.slabs, k.lightmap_slab));
        };
        for k in phase.multidrawable_meshes.keys() {
            row("multidraw", k, String::new());
        }
        for ((k, bin), v) in &phase.batchable_meshes {
            row("batch", k, format!("{:?} {:?}", bin.asset_id, v.entities().keys().collect::<Vec<_>>()));
        }
        for ((k, bin), v) in &phase.unbatchable_meshes {
            row("single", k, format!("{:?} {:?}", bin.asset_id, v.entities.keys().map(bevy::render::sync_world::MainEntity::id).collect::<BTreeSet<_>>()));
        }
        for ((k, bin), v) in &phase.instance_batches {
            row("instances", k, format!("{:?} {v:?}", bin.asset_id));
        }
    }
    batches.sort();
    Seen { blend_views, key: keys[0], pipelines, batches }
}

/// Runs until no pipeline waits and enough frames drew; every pipeline must have compiled.
fn settle(app: &mut App) {
    for frame in 0..20_000 {
        app.update();
        let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
        if frame > 30 && cache.waiting_pipelines().next().is_none() {
            for p in cache.pipelines() {
                assert!(!matches!(p.state, CachedPipelineState::Err(_)), "a pipeline failed: {:?}", p.state);
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("pipelines never settled");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn the_switch_gives_and_takes_the_view_s_ground_and_changes_only_pipelines() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((GpuInstanceBatchPlugin, TerrainPlugin::default()))
    .insert_resource(RenderErrorHandler(|error, _, _| panic!("render error: {error:?}")))
    .insert_resource(TerrainWorld::new(std::sync::Arc::new(Flat(WorldspaceId::new("flat")))));
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None));
    let cube = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::default());
    let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    let at = |x| Transform::from_xyz(x, 0.5, 0.0);
    app.world_mut().spawn((Camera3d::default(), TerrainCamera, RenderTarget::Image(target.into()), Transform::from_xyz(0.0, 3.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y)));
    app.world_mut().spawn((DirectionalLight::default(), Transform::from_xyz(1.0, 2.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let flagged = app.world_mut().spawn((Mesh3d(cube.clone()), MeshMaterial3d(material.clone()), at(-1.5), TerrainBlendReceiver)).id();
    let plain = app.world_mut().spawn((Mesh3d(cube.clone()), MeshMaterial3d(material.clone()), at(1.5))).id();
    let range = |first_slot, flags| GpuBatchedMeshRange { mesh: cube.clone(), first_index: 0, index_count: 0, first_slot, slot_count: 1, material: None, flags };
    let ranges = vec![range(0, MeshFlags::TERRAIN_BLEND.bits()), range(1, 0)];
    let batch = app.world_mut().spawn((GpuBatchedMesh3d { mesh: cube.clone(), max_capacity: 2, ranges }, MeshMaterial3d(material))).id();
    app.finish();
    app.cleanup();
    let limits = app.sub_app(RenderApp).world().resource::<RenderDevice>().limits();
    println!("adapter: {} sampled textures, {} samplers a stage", limits.max_sampled_textures_per_shader_stage, limits.max_samplers_per_shader_stage);

    let mut switch = |on: bool| {
        app.world_mut().resource_mut::<TerrainSettings>().blend.enabled = on;
        settle(&mut app);
        seen(&mut app)
    };
    let on = switch(true);
    let off = switch(false);
    let again = switch(true);
    println!("{} drawn entities, key {:#x} / {:#x}, {} batch groups", on.pipelines.len(), on.key.bits(), off.key.bits(), on.batches.len());

    assert_eq!((on.blend_views, off.blend_views), (1, 0), "the view holds the ground only while the switch is on");
    assert_eq!(on.key, off.key | MeshPipelineKey::TERRAIN_BLEND, "the view key differs by the one bit");
    assert!(!off.key.contains(MeshPipelineKey::TERRAIN_BLEND));
    assert_eq!(on.pipelines[&flagged], on.pipelines[&plain], "the instance flag makes no pipeline of its own");
    assert!(on.batches.iter().any(|b| b.starts_with("instances") && b.contains(&format!("{batch:?}"))), "the instance batch is drawn");
    assert_eq!(on.batches, off.batches, "bind groups, slabs and batches do not depend on the switch");
    let groups = |s: &Seen| {
        let mut by: BTreeMap<CachedRenderPipelineId, BTreeSet<Entity>> = BTreeMap::new();
        for (e, p) in &s.pipelines {
            by.entry(*p).or_default().insert(*e);
        }
        by.into_values().collect::<BTreeSet<_>>()
    };
    assert_eq!(groups(&on), groups(&off), "entities share pipelines as before");
    assert_ne!(on.pipelines, off.pipelines);
    assert_eq!(on, again, "back on is the first state, from the cache");
}
