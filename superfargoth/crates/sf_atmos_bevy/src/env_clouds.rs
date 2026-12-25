//! Clouds in the sky's environment map (sky-lighting.md "Clouds in the environment map"): an overcast sky lights the
//! ground and shows in water, wet ground and metal.
//!
//! Bevy writes the clear sky into the camera's environment cube every frame and `sf_sky_bevy` filters it every few frames.
//! Here the low clouds are marched into a small layer of their own, one cube face per frame ([`march`], all six on
//! the first frame), and laid over the cube right before it is filtered ([`apply`]). Off: no pass, no texture.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

use bevy_app::App;
use bevy_asset::{load_embedded_asset, Assets, Handle};
use bevy_core_pipeline::FullscreenShader;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_pbr::generate::{downsampling_system, RenderEnvironmentMap};
use bevy_pbr::AtmosphereEnvironmentMap;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_resource::binding_types::{sampler, texture_2d};
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendComponent, BlendFactor, BlendOperation, BlendState,
    CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FilterMode, FragmentState, LoadOp, Operations, PipelineCache, RenderPassColorAttachment,
    RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages, StoreOp, TextureDescriptor, TextureDimension,
    TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension,
};
use bevy_render::renderer::{RenderContext, RenderDevice};
use bevy_render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::Shader;
use sf_tunables_bevy::TunablesAppExt;

/// Faces of a cube.
pub(crate) const FACES: u32 = 6; // tunables: const (a cube)

/// `sky.clouds.env.enabled`: [`EnvClouds::enabled`].
pub const CLOUDS_ENV: sf_tunables::Def<bool> = sf_tunables::def!(bool "sky.clouds.env.enabled" = false)
    .help("Clouds are part of the light and the reflections that come from the sky; off = both show a clear sky under any weather")
    .source(sf_tunables::Source::Industry("UE5 Sky Light real time capture: the volumetric clouds are in the captured cube, its faces spread over frames"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.clouds.env.size`: [`EnvClouds::size`].
pub const CLOUDS_ENV_SIZE: sf_tunables::Def<i64> = sf_tunables::def!(int "sky.clouds.env.size" = 64)
    .range(16, 512)
    .help("Pixels along a side of the cube the reflected clouds are drawn in: more = sharper clouds in still water, for more GPU time")
    .source(sf_tunables::Source::Guess)
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.clouds.env.steps`: [`EnvClouds::steps`].
pub const CLOUDS_ENV_STEPS: sf_tunables::Def<i64> = sf_tunables::def!(int "sky.clouds.env.steps" = 24)
    .range(8, 128)
    .help("Samples along each ray through the reflected clouds: fewer = cheaper and coarser")
    .source(sf_tunables::Source::Guess)
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// The feature switch on [`CLOUDS_ENV`].
pub const CLOUDS_ENV_SWITCH: sf_tunables::FeatureSwitch = sf_tunables::FeatureSwitch::new(&CLOUDS_ENV)
    .label("Clouds in the sky's light and reflections")
    .category(sf_tunables::Category::Sky)
    .effect(sf_tunables::Effect::Hides)
    .cost(&[sf_tunables::Cost::Gpu("clouds_env"), sf_tunables::Cost::Gpu("clouds_env_apply")])
    .at(file!(), line!());

/// Clouds in the environment map: the switch and its cost (bound from `sky.clouds.env.*`).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvClouds {
    pub enabled: bool,
    /// Pixels along a side of a face.
    pub size: u32,
    /// Samples along a ray.
    pub steps: u32,
}

impl Default for EnvClouds {
    fn default() -> Self {
        Self { enabled: CLOUDS_ENV.default_value(), size: whole(CLOUDS_ENV_SIZE.default_value()), steps: whole(CLOUDS_ENV_STEPS.default_value()) }
    }
}

/// A tunable's count (their ranges start above 0).
fn whole(v: i64) -> u32 {
    u32::try_from(v).unwrap_or(1).max(1)
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<EnvClouds>().add_observer(let_clouds_draw);
    let _bound = app.add_tunable(&CLOUDS_ENV).bind_resource(|e: &mut EnvClouds, on| e.enabled = on);
    let _bound = app.add_tunable(&CLOUDS_ENV_SIZE).bind_resource(|e: &mut EnvClouds, v| e.size = whole(v));
    let _bound = app.add_tunable(&CLOUDS_ENV_STEPS).bind_resource(|e: &mut EnvClouds, v| e.steps = whole(v));
    app.add_feature_switch(&CLOUDS_ENV_SWITCH);
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<EnvLayers>()
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<ApplyPipeline>)
        .add_systems(Render, apply.after(RenderSystems::PrepareBindGroups).before(downsampling_system));
}

/// Bevy makes the cube for its compute pass only; the clouds are blended onto it, so it is a render target too. An
/// observer: the image has not reached the GPU yet when the cube is given to the camera.
fn let_clouds_draw(insert: On<Insert<AtmosphereEnvironmentMap>>, maps: Query<&AtmosphereEnvironmentMap>, mut images: ResMut<Assets<Image>>) {
    let Ok(map) = maps.get(insert.entity) else { return };
    let ready = |i: &Image| i.texture_descriptor.usage.contains(TextureUsages::RENDER_ATTACHMENT);
    // Looked at first: `get_mut` alone would send a kept cube to the GPU again.
    if images.get(&map.environment_map).is_some_and(|i| !ready(i))
        && let Some(mut image) = images.get_mut(&map.environment_map)
    {
        image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
    }
}

/// The clouds seen from one camera, a view per cube face, kept between frames.
pub(crate) struct EnvLayer {
    faces: Vec<TextureView>,
    size: u32,
    next: u32,
    /// The faces marched so far, a bit each.
    marched: AtomicU8,
    /// The camera's passes ran, so Bevy has written the clear sky into the cube since the last [`apply`].
    fresh: AtomicBool,
}

impl EnvLayer {
    pub(crate) fn face(&self, face: u32) -> &TextureView {
        &self.faces[face as usize]
    }

    pub(crate) fn done(&self, face: u32) {
        self.marched.fetch_or(1 << face, Ordering::Relaxed);
    }

    pub(crate) fn frame_done(&self) {
        self.fresh.store(true, Ordering::Relaxed);
    }

    pub(crate) fn whole(&self) -> bool {
        self.marched.load(Ordering::Relaxed) == (1 << FACES) - 1
    }
}

/// The layer of each camera that has one.
#[derive(Resource, Default)]
pub(crate) struct EnvLayers(HashMap<Entity, Arc<EnvLayer>>);

impl EnvLayers {
    /// The camera's layer at `size` and the faces to march this frame: the next one, all while some were never marched.
    pub(crate) fn next(&mut self, device: &RenderDevice, view: Entity, size: u32) -> (Arc<EnvLayer>, Vec<u32>) {
        let old = self.0.remove(&view).filter(|l| l.size == size);
        let layer = match old {
            Some(l) => EnvLayer {
                faces: l.faces.clone(),
                size,
                next: (l.next + 1) % FACES,
                marched: AtomicU8::new(l.marched.load(Ordering::Relaxed)),
                fresh: AtomicBool::new(l.fresh.load(Ordering::Relaxed)),
            },
            None => EnvLayer { faces: faces(device, size), size, next: 0, marched: AtomicU8::new(0), fresh: AtomicBool::new(false) },
        };
        let due = if layer.whole() { vec![layer.next] } else { (0..FACES).collect() };
        let layer = Arc::new(layer);
        self.0.insert(view, layer.clone());
        (layer, due)
    }

    /// Only the cameras in `live` keep theirs.
    pub(crate) fn keep(&mut self, live: &[Entity]) {
        self.0.retain(|e, _| live.contains(e));
    }
}

fn faces(device: &RenderDevice, size: u32) -> Vec<TextureView> {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("clouds_env_layer"),
        size: Extent3d { width: size, height: size, depth_or_array_layers: FACES },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: crate::render::HDR,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    (0..FACES).map(|f| texture.create_view(&face_view(f))).collect()
}

fn face_view(face: u32) -> TextureViewDescriptor<'static> {
    TextureViewDescriptor {
        label: Some("clouds_env_face"),
        dimension: Some(TextureViewDimension::D2),
        base_array_layer: face,
        array_layer_count: Some(1),
        ..TextureViewDescriptor::default()
    }
}

#[derive(Resource)]
struct ApplyPipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    fullscreen: FullscreenShader,
    shader: Handle<Shader>,
}

impl FromWorld for ApplyPipeline {
    fn from_world(world: &mut World) -> Self {
        Self {
            layout: BindGroupLayoutDescriptor::new(
                "clouds_env_apply",
                &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (texture_2d(TextureSampleType::default()), sampler(SamplerBindingType::Filtering))),
            ),
            sampler: world.resource::<RenderDevice>().create_sampler(&SamplerDescriptor {
                label: Some("clouds_env_apply"),
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                ..SamplerDescriptor::default()
            }),
            fullscreen: world.resource::<FullscreenShader>().clone(),
            shader: load_embedded_asset!(world, "shaders/cloud_env_apply.wesl"),
        }
    }
}

impl ApplyPipeline {
    fn descriptor(&self) -> RenderPipelineDescriptor {
        // The layer's light is already dimmed by its own cover: added, and the sky behind it x its transmittance.
        let over = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::SrcAlpha, operation: BlendOperation::Add };
        RenderPipelineDescriptor {
            label: Some("clouds_env_apply".into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                entry_point: Some("env_apply".into()),
                targets: vec![Some(ColorTargetState {
                    format: crate::render::HDR,
                    blend: Some(BlendState { color: over, alpha: BlendComponent::REPLACE }),
                    write_mask: ColorWrites::COLOR,
                })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }
}

/// Lays the clouds over each cube that is filtered this frame (`RenderEnvironmentMap` is only there then). The cube
/// holds the clear sky the camera's passes wrote last frame: without them ([`EnvLayer::fresh`]) it has its clouds already.
fn apply(
    maps: Query<(Entity, &RenderEnvironmentMap)>,
    layers: Res<EnvLayers>,
    pipeline: Option<Res<ApplyPipeline>>,
    mut id: Local<Option<CachedRenderPipelineId>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let Some(pipeline) = pipeline.filter(|_| !layers.0.is_empty()) else { return };
    let id = *id.get_or_insert_with(|| cache.queue_render_pipeline(pipeline.descriptor()));
    let Some(ready) = cache.get_render_pipeline(id) else { return };
    for (entity, map) in &maps {
        let cube = &map.environment_map;
        let Some(layer) = layers.0.get(&entity).filter(|l| l.whole()) else { continue };
        if !cube.texture_descriptor.usage.contains(TextureUsages::RENDER_ATTACHMENT) || !layer.fresh.swap(false, Ordering::Relaxed) {
            continue;
        }
        let groups: Vec<BindGroup> = (0..FACES)
            .map(|f| device.create_bind_group("clouds_env_apply", &cache.get_bind_group_layout(&pipeline.layout), &BindGroupEntries::sequential((layer.face(f), &pipeline.sampler))))
            .collect();
        let diagnostics = ctx.diagnostic_recorder();
        let diagnostics = diagnostics.as_deref();
        let time = diagnostics.time_span(ctx.command_encoder(), "clouds_env_apply");
        for (face, group) in (0..FACES).zip(&groups) {
            let target = cube.texture.create_view(&face_view(face));
            let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
                label: Some("clouds_env_apply"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(ready);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        time.end(ctx.command_encoder());
    }
}
