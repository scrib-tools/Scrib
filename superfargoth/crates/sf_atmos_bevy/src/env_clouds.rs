// spec: superfargoth/docs/specs/clouds-in-sky-light.md
//! Clouds in the sky's environment map (`docs/specs/clouds-in-sky-light.md`): an overcast sky lights the
//! ground and shows in water, wet ground and metal.
//!
//! Bevy writes the clear sky into the camera's environment cube every frame and `sf_sky_bevy` filters it every few frames.
//! Here the low clouds are marched into a small layer of their own, one cube face per frame ([`march`], all six on
//! the first frame), and laid over the cube right before it is filtered ([`apply`]). From then on the deck's flat stand-in light
//! (`sf_sky::fill::CloudAmbient`) is taken off the surfaces that camera sees ([`thin_flat_light`]): they have the
//! deck's real light from the cube. Off: no pass, no texture, the flat light as it was.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

use bevy_app::App;
use bevy_asset::{load_embedded_asset, Assets, Handle};
use bevy_core_pipeline::FullscreenShader;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_pbr::generate::{downsampling_system, RenderEnvironmentMap};
use bevy_light::AmbientLight;
use bevy_pbr::{prepare_lights, AtmosphereEnvironmentMap};
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_resource::binding_types::{sampler, texture_2d};
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendComponent, BlendFactor, BlendOperation, BlendState,
    CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FilterMode, FragmentState, LoadOp, Operations, PipelineCache, RenderPassColorAttachment,
    RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages, StoreOp, TextureDescriptor, TextureDimension,
    TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension,
};
use bevy_render::renderer::{RenderContext, RenderDevice};
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::Shader;
use sf_sky_bevy::sf_sky::SkyState;
use sf_sky_bevy::CurrentSky;
use sf_tunables_bevy::TunablesAppExt;

/// Faces of a cube.
pub(crate) const FACES: u32 = 6; // tunables: const (a cube)

/// `sky.clouds.env.enabled`: [`EnvClouds::enabled`].
// spec: superfargoth/docs/specs/clouds-in-sky-light.md
pub const CLOUDS_ENV: sf_tunables::Def<bool> = sf_tunables::def!(bool "sky.clouds.env.enabled" = false)
    .help("Clouds are part of the light and the reflections that come from the sky; off = both show a clear sky under any weather")
    .source(sf_tunables::Source::Industry("Unity HDRP: the volumetric clouds are blended over the sky cube before it is filtered (HDRenderPipeline.VolumetricCloudsSky.cs)"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.clouds.env.size`: [`EnvClouds::size`].
pub const CLOUDS_ENV_SIZE: sf_tunables::Def<i64> = sf_tunables::def!(int "sky.clouds.env.size" = 64)
    .range(16, 512)
    .help("Pixels along a side of the cube the reflected clouds are drawn in: more = sharper clouds in still water, for more GPU time")
    .source(sf_tunables::Source::Industry("Unity HDRP: a 256 sky cube (GlobalLightLoopSettings.cs:198), its clouds traced at a quarter of that"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.clouds.env.steps`: [`EnvClouds::steps`].
pub const CLOUDS_ENV_STEPS: sf_tunables::Def<i64> = sf_tunables::def!(int "sky.clouds.env.steps" = 24)
    .range(8, 128)
    .help("Samples along each ray through the reflected clouds: fewer = cheaper and coarser")
    .source(sf_tunables::Source::Guess)
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.clouds.env.flat_share`: [`EnvClouds::flat_share`].
pub const CLOUDS_ENV_FLAT_SHARE: sf_tunables::Def<f32> = sf_tunables::def!(float "sky.clouds.env.flat_share" = 0.0)
    .range(0.0, 1.0)
    .unit(sf_tunables::Unit::Ratio)
    .help("While the clouds are in the sky's light: how much of the flat light that stood in for them stays on surfaces (0: none, days under clouds are darker; 1: both)")
    .source(sf_tunables::Source::Industry("Unity HDRP: the ambient probe is made from the cube with the clouds in it, no flat light beside it (SkyManager.cs:1218-1223)"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// The feature switch on [`CLOUDS_ENV`].
// spec: superfargoth/docs/specs/clouds-in-sky-light.md
pub const CLOUDS_ENV_SWITCH: sf_tunables::FeatureSwitch = sf_tunables::FeatureSwitch::new(&CLOUDS_ENV)
    .label("Clouds in the sky's light and reflections")
    .category(sf_tunables::Category::Sky)
    .effect(sf_tunables::Effect::Hides)
    .cost(&[sf_tunables::Cost::Gpu("clouds_env"), sf_tunables::Cost::Gpu("clouds_env_apply")])
    .at(file!(), line!());

/// Clouds in the environment map: the switch and its cost (bound from `sky.clouds.env.*`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct EnvClouds {
    pub enabled: bool,
    /// Pixels along a side of a face.
    pub size: u32,
    /// Samples along a ray.
    pub steps: u32,
    /// The share of the deck's flat light that stays on surfaces lit by the cube.
    pub flat_share: f32,
}

impl Default for EnvClouds {
    fn default() -> Self {
        Self {
            enabled: CLOUDS_ENV.default_value(),
            size: whole(CLOUDS_ENV_SIZE.default_value()),
            steps: whole(CLOUDS_ENV_STEPS.default_value()),
            flat_share: CLOUDS_ENV_FLAT_SHARE.default_value(),
        }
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
    let _bound = app.add_tunable(&CLOUDS_ENV_FLAT_SHARE).bind_resource(|e: &mut EnvClouds, v| e.flat_share = v);
    app.add_feature_switch(&CLOUDS_ENV_SWITCH);
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<EnvLayers>()
        .init_resource::<FlatLeft>()
        .add_systems(ExtractSchedule, extract_flat_left)
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<ApplyPipeline>)
        .add_systems(Render, apply.after(RenderSystems::PrepareBindGroups).before(downsampling_system))
        .add_systems(Render, thin_flat_light.after(RenderSystems::ExtractCommands).before(prepare_lights));
}

/// How much of a camera's flat ambient is left for surfaces whose sky map holds the clouds, `[0, 1]`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct FlatLeft(pub f32);

impl Default for FlatLeft {
    fn default() -> Self {
        Self(1.0)
    }
}

/// The part of [`SkyState::flat_ambient`] left with `share` of the deck's light: the night floor always stays.
pub(crate) fn flat_left(sky: &SkyState, share: f32) -> f32 {
    let whole = sky.flat_ambient();
    if whole > 0.0 { ((sky.ambient + sky.cloud_ambient * share.clamp(0.0, 1.0)) / whole).clamp(0.0, 1.0) } else { 1.0 }
}

fn extract_flat_left(sky: Extract<Option<Res<CurrentSky>>>, env: Extract<Res<EnvClouds>>, mut left: ResMut<FlatLeft>) {
    left.set_if_neq(FlatLeft(sky.as_ref().map_or(1.0, |s| flat_left(&s.0, env.flat_share))));
}

/// Surfaces add the flat ambient to the sky map's light, so a deck that is in the map would light them twice. Only in the
/// render world, where the ambient is copied anew each frame: fog, the water's inside, spray and particles read the
/// camera's own `AmbientLight`, have no sky map, and keep the whole of it.
pub(crate) fn thin_flat_light(left: Res<FlatLeft>, layers: Res<EnvLayers>, mut lights: Query<(Entity, &mut AmbientLight)>) {
    if left.0 >= 1.0 || layers.0.is_empty() {
        return;
    }
    for (entity, mut light) in &mut lights {
        if layers.0.get(&entity).is_some_and(|l| l.laid.load(Ordering::Relaxed)) {
            light.brightness *= left.0;
        }
    }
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
    /// The clouds are in the filtered map: laid over the cube at least once.
    laid: AtomicBool,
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
                laid: AtomicBool::new(l.laid.load(Ordering::Relaxed)),
            },
            None => EnvLayer { faces: faces(device, size), size, next: 0, marched: AtomicU8::new(0), fresh: AtomicBool::new(false), laid: AtomicBool::new(false) },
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
        layer.laid.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::system::RunSystemOnce;

    use super::*;

    /// A camera's ambient after the thinning, with a layer that is `laid` over its cube or not.
    fn thinned(laid: Option<bool>, sky: &SkyState, share: f32) -> f32 {
        let mut world = World::new();
        let camera = world.spawn(AmbientLight { brightness: sky.flat_ambient(), ..AmbientLight::default() }).id();
        let mut layers = EnvLayers::default();
        if let Some(laid) = laid {
            let layer = EnvLayer { faces: Vec::new(), size: 64, next: 0, marched: AtomicU8::new(0), fresh: AtomicBool::new(false), laid: AtomicBool::new(laid) };
            layers.0.insert(camera, Arc::new(layer));
        }
        world.insert_resource(layers);
        world.insert_resource(FlatLeft(flat_left(sky, share)));
        world.run_system_once(thin_flat_light).expect("runs");
        world.get::<AmbientLight>(camera).expect("kept").brightness
    }

    #[test]
    fn the_deck_lights_surfaces_once() {
        let day = SkyState { ambient: 10.0, cloud_ambient: 3000.0, ..SkyState::default() };
        let near = |a: f32, b: f32| (a - b).abs() < 1e-2;
        assert!(near(thinned(Some(true), &day, 0.0), 10.0), "in the cube: the floor alone is left");
        assert!(near(thinned(Some(true), &day, 0.5), 1510.0), "the share that stays");
        assert!(near(thinned(Some(true), &day, 1.0), 3010.0));
        assert!(near(thinned(Some(false), &day, 0.0), 3010.0), "not laid yet: the flat light still stands in");
        assert!(near(thinned(None, &day, 0.0), 3010.0), "a camera without clouds in its sky map");
        let night = SkyState { ambient: 4.0, cloud_ambient: 0.0, ..SkyState::default() };
        assert!(near(thinned(Some(true), &night, 0.0), 4.0), "the night floor is no cloud");
        assert!(near(flat_left(&SkyState { ambient: 0.0, cloud_ambient: 0.0, ..SkyState::default() }, 0.0), 1.0));
    }
}
