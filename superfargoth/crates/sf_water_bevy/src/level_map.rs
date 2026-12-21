//! The water level map on the GPU (`water-seams.md` "1. The map", M2): one camera-centred toroidal
//! clipmap of `levels` levels of `texels`² texels (`sf_water::LevelMapLayout`, M1), channel A
//! `Rgba32Float` = (level, ground, weight, mesh share) relative to the sea level uniform, channel B
//! `Rgba16Float` = (flow x, flow z, foam, sea share `S`). The compose pass writes the sea's default
//! texel (weight 0: the sea's analytic function answers; ground from the sea's shore field until the
//! terrain's base height is an input, C2) over the strips a move leaves dirty, carries each moved
//! level's texels toroidally (`LevelMapLayout::toroidal_shift`), and then runs the registered
//! [`LevelMapInput`] passes in ascending priority (live inputs such as the shore window, M3).
//!
//! The render graph runs it before the water draw (`rust` `Core3d`: after the FFT, before the reacting
//! water and the carried foam). The CPU side keeps only this frame's eye (`LevelMap`): the render
//! world remembers where the map was last composed, so a move while the pass was off still refreshes
//! every strip.

use std::sync::atomic::{AtomicBool, Ordering};

use bevy_app::App;
use bevy_asset::{AssetId, Assets, Handle};
use bevy_image::Image;
use bevy_ecs::prelude::*;
use bevy_math::{DVec2, IVec3, UVec4, Vec4};
use bevy_render::RenderApp;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::{sampler, texture_2d, texture_storage_2d_array, uniform_buffer};
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindingResource, CachedComputePipelineId, ComputePassDescriptor, ComputePipelineDescriptor, Extent3d, Origin3d, PipelineCache, SamplerBindingType, ShaderStages, ShaderType, StorageTextureAccess, TexelCopyTextureInfo, TextureAspect, TextureDescriptor,
    TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::texture::GpuImage;
use bevy_shader::Shader;
use bevy_transform::components::GlobalTransform;
use sf_water::level_map::{Axis, LevelMapLayout, Strip};

use crate::foam_field::origin_of;
use crate::render::{WaterRender, WaterView};
use crate::{WaterCamera, WaterFrame, WaterImages, WaterParams};

/// Levels the uniform's origin table holds (the `water.level_map.levels` maximum).
pub const MAX_LEVELS: usize = 14; // tunables: const (format: the uniform's array bound, the tunables' maximum)
/// Compute workgroup side of both kernels (`water_level_map.wesl`).
const WORKGROUP: u32 = 8; // tunables: const (format: the shader's `@workgroup_size`)

/// The water level map's settings, bound from `water.level_map.*` (M1) by the host; live both ways
/// (the render world rebuilds the textures when the layout changes). Defaults: `LevelMapLayout::default`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LevelMapSettings {
    pub levels: u32,
    pub texels: u32,
    pub finest_m: f32,
}

impl Default for LevelMapSettings {
    fn default() -> Self {
        let l = LevelMapLayout::default();
        #[allow(clippy::cast_possible_truncation)] // 0.05 m exactly enough in f32
        let finest_m = l.finest as f32;
        Self { levels: l.levels, texels: l.texels, finest_m }
    }
}

impl LevelMapSettings {
    /// The layout these settings make (`levels` clamped to [`MAX_LEVELS`], `texels` to at least 2).
    #[must_use]
    pub fn layout(&self) -> LevelMapLayout {
        LevelMapLayout {
            levels: self.levels.clamp(1, u32::try_from(MAX_LEVELS).unwrap_or(u32::MAX)),
            texels: self.texels.max(2),
            finest: f64::from(self.finest_m.max(1e-4)),
        }
    }
}

/// What the render world composes the map from this frame (main world → render world in [`WaterRender`]).
#[derive(Clone, Debug, PartialEq)]
pub struct LevelMapFrame {
    /// The layout this frame (the textures are rebuilt when it changes).
    pub layout: LevelMapLayout,
    /// World XZ of the eye (the water camera).
    pub eye: DVec2,
    /// Floating-origin grid cell (`WaterFrame::origin_cell`).
    pub origin_cell: IVec3,
    /// Render-space Y of the sea level uniform (`WaterFrame::level`): levels and ground are stored relative to it.
    pub sea_level: f32,
}

/// The compose pass's uniform (`water_level_map.wesl` `LevelMapUniform`).
#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub struct LevelMapUniform {
    /// Per level: render-space XZ of the low corner of local texel (0, 0), its texel size in metres, its side in metres.
    pub origins: [Vec4; MAX_LEVELS],
    /// (levels, texels, finest m, sea level render-space Y).
    pub shape: Vec4,
}

/// One strip's job (`water_level_map.wesl` `LevelMapStrip`).
#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub(crate) struct LevelMapStrip {
    /// (level, axis: 0 = X, 1 = Z, start, count).
    pub(crate) job: UVec4,
}

/// One moved level's shift (`water_level_map.wesl` `LevelMapShift`).
#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub(crate) struct LevelMapShift {
    /// (level, delta x texels, delta z texels, 0).
    pub(crate) job: bevy_math::IVec4,
}

/// What an input's `prepare` gives back for this frame: its bind group and compute dispatch size in workgroups.
pub struct LevelMapWork {
    pub bind_group: BindGroup,
    pub dispatch: [u32; 3],
    /// The texels this work writes, `(level, [x0, z0, x1, z1])` in the level's local texels (exclusive end), when it
    /// writes a bounded part of the map: the map recomposes once the texels a later frame's work no longer covers
    /// (S4). Only read of live inputs; a [`LevelMapRefresh::Strips`] input leaves it empty.
    pub covers: Vec<(u32, [u32; 4])>,
}

/// When an input writes its texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelMapRefresh {
    /// Its water changes every frame (the shore window): `prepare` runs once per frame.
    Live,
    /// Its water stands still (the rest bodies): `prepare` runs once per strip the sea default rewrites this frame
    /// (entered by the eye's move, left by a live input, or every level whole after a change), never for the rest of
    /// the map. With a still camera it writes nothing.
    Strips,
}

/// What an input's `prepare` sees this frame.
#[derive(Clone)]
pub struct LevelMapPrepare<'a> {
    pub device: &'a RenderDevice,
    /// The pipeline cache: `get_bind_group_layout(&input.layout)` gives the layout its pipeline uses (M3).
    pub cache: &'a PipelineCache,
    pub frame: &'a LevelMapFrame,
    pub uniform: &'a LevelMapUniform,
    /// The map uniform's binding (binding 0 of the default layout; an input shader that reads
    /// `LevelMapUniform` binds the same buffer).
    pub map_binding: BindingResource<'a>,
    /// The map's channel A (level, ground, weight, mesh share), `Rgba32Float` 2D array; write storage.
    pub map_a: &'a TextureView,
    /// The map's channel B (flow x, flow z, foam, sea share), `Rgba16Float` 2D array; write storage.
    pub map_b: &'a TextureView,
    /// The frame's water params uniform (binding 1 of the default layout), for an input that computes
    /// the map default's ground from the sea's shore field (J4's rest bodies, `water_level_map.wesl`
    /// `level_map_ground`).
    pub water_binding: BindingResource<'a>,
    /// The sea's shore field and its sampler (bindings 2-3 of the default layout).
    pub shore: &'a TextureView,
    pub shore_sampler: &'a bevy_render::render_resource::Sampler,
    /// The shore's bed slope texture (binding 4 of the default layout).
    pub bed: &'a TextureView,
    /// The strip to write and its uniform's binding (`LevelMapStrip`: level, axis 0 = X / 1 = Z, start, count) for a
    /// [`LevelMapRefresh::Strips`] input; `None` for a live one.
    pub strip: Option<(Strip, BindingResource<'a>)>,
}

/// One input pass of the water level map (`water-seams.md` "1. The map": live inputs such as the shore
/// window, M3, and later rest bodies and volume tops). The compose runs inputs in ascending `priority` (higher
/// overwrites lower) after the sea default, as often as their `refresh` says; each writes whole texels (both
/// channels) where its own mask says, through the map's write-storage views.
pub struct LevelMapInput {
    /// Name for the pipeline label and logs.
    pub name: String,
    /// Higher runs later and overwrites lower.
    pub priority: i32,
    /// Every frame, or only the strips the sea default rewrites.
    pub refresh: LevelMapRefresh,
    /// The compute shader.
    pub shader: Handle<Shader>,
    /// Its compute entry point.
    pub entry_point: String,
    /// Its bind group layout (`group(0)`).
    pub layout: BindGroupLayoutDescriptor,
    /// Builds this frame's bind group and dispatch (`None`: skip this input this frame).
    pub prepare: PrepareFn,
}

/// An input's per-frame preparation closure.
pub type PrepareFn = Box<dyn for<'a> FnMut(&LevelMapPrepare<'a>) -> Option<LevelMapWork> + Send + Sync>;

/// The render-world registry of the map's inputs, run in ascending `priority`.
#[derive(Resource, Default)]
pub struct LevelMapInputs {
    pub inputs: Vec<LevelMapInput>,
}

/// Registers an input pass of the water level map in the render world (M2; M3 registers the shore
/// window). Call after the render plugins exist (the render world is a sub-app of `app`).
pub fn add_level_map_input(app: &mut App, input: LevelMapInput) {
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app.world_mut().get_resource_or_init::<LevelMapInputs>().inputs.push(input);
    }
}

/// The compose shader, kept loaded (render world).
#[derive(Resource)]
pub(crate) struct LevelMapShader(pub Handle<Shader>);

/// The map's scratch textures: one layer each, copied from the level being shifted (a texture cannot be
/// sampled and written in one pass). The map's own channels A and B are the GPU textures of the Bevy images
/// `WaterImages::level_map_a/b` (M4, so the water draw's material binds the same textures the map writes).
struct MapBuffers {
    /// One layer each, copied from the level being shifted.
    a: bevy_render::render_resource::Texture,
    a_view: TextureView,
    b: bevy_render::render_resource::Texture,
    b_view: TextureView,
}

impl MapBuffers {
    #[allow(clippy::similar_names)]
    fn new(device: &RenderDevice, layout: LevelMapLayout) -> Self {
        let scratch_usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        let flat = |label: &str, format: TextureFormat| {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width: layout.texels, height: layout.texels, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: scratch_usage,
                view_formats: &[],
            });
            let view = texture.create_view(&TextureViewDescriptor::default());
            (texture, view)
        };
        let (a, a_view) = flat("water_level_map_scratch_a", TextureFormat::Rgba32Float);
        let (b, b_view) = flat("water_level_map_scratch_b", TextureFormat::Rgba16Float);
        Self { a, a_view, b, b_view }
    }
}

/// The map's render-world state: pipelines, the scratch textures, where the map was last composed, and
/// this frame's work.
#[derive(Resource, Default)]
pub(crate) struct LevelMapGpu {
    pipeline: Option<CachedComputePipelineId>,
    shift_pipeline: Option<CachedComputePipelineId>,
    input_pipelines: Vec<CachedComputePipelineId>,
    buffers: Option<MapBuffers>,
    layout: Option<LevelMapLayout>,
    /// The map images' ids the last composed frame wrote; a change means new, blank textures.
    map_ids: Option<(AssetId<Image>, AssetId<Image>)>,
    /// (world eye, layout) of the last frame that composed; `None`: the textures are new.
    shown: Option<(DVec2, LevelMapLayout)>,
    /// What the still texels were last composed from: a change refreshes the map whole.
    key: Option<StillKey>,
    /// Moved levels this frame: (level, bind group).
    shifts: Vec<(u32, BindGroup)>,
    steps: Vec<(BindGroup, [u32; 3])>,
    input_steps: Vec<(usize, BindGroup, [u32; 3])>,
    /// Per input: the eye and the texel rectangles its last work covered (S4).
    covered: Vec<(DVec2, Vec<CoveredRect>)>,
    ran: AtomicBool,
}

/// What the texels that no live input writes depend on besides the eye and the layout. The map keeps them from frame
/// to frame, so a change of any of these refreshes the map whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StillKey {
    /// The rest bodies' revision (J4): a body that changed or left leaves no texels behind.
    pub(crate) rest: u64,
    /// The sea's shore field and bed slope images (the default's ground).
    pub(crate) shore: (AssetId<Image>, AssetId<Image>),
    /// World Y of the sea level: levels and ground are stored relative to it.
    pub(crate) sea_level: f64,
}

impl StillKey {
    /// Whether texels composed for `self` still hold for `now` (the sea level within a millimetre: a floating origin
    /// shift rounds it).
    pub(crate) fn holds(&self, now: &Self) -> bool {
        const SAME_LEVEL_M: f64 = 1e-3; // tunables: const (maths: f32 rounding of a render-space height)
        self.rest == now.rest && self.shore == now.shore && (self.sea_level - now.sea_level).abs() < SAME_LEVEL_M
    }
}

/// The strips whose still texels are written this frame: every level whole when `fresh`, else what the eye's move
/// brought in plus what the live inputs left. Empty for a still camera.
pub(crate) fn still_strips(layout: &LevelMapLayout, fresh: bool, old_eye: DVec2, eye: DVec2, uncovered: Vec<Strip>) -> Vec<Strip> {
    if fresh {
        return (0..layout.levels).map(|level| Strip { level, axis: Axis::X, start: 0, count: layout.texels }).collect();
    }
    let mut strips = layout.dirty_strips(old_eye, eye);
    strips.extend(uncovered);
    strips
}

/// The compute dispatch over one strip: its texels across, the level's side along.
pub(crate) fn strip_dispatch(strip: &Strip, texels: u32) -> [u32; 3] {
    [strip.count.div_ceil(WORKGROUP), texels.div_ceil(WORKGROUP), 1]
}

/// The strip as its uniform.
pub(crate) fn strip_job(strip: &Strip) -> LevelMapStrip {
    let axis = match strip.axis {
        Axis::X => 0,
        Axis::Z => 1,
    };
    LevelMapStrip { job: UVec4::new(strip.level, axis, strip.start, strip.count) }
}

/// A texel rectangle an input covered: (level, `[x0, z0, x1, z1]` local texels, exclusive end).
type CoveredRect = (u32, [u32; 4]);

/// The compose default's bind group layout (`group(0)`, bindings 0-7).
pub(crate) fn default_layout() -> BindGroupLayoutDescriptor {
    let filtered = TextureSampleType::Float { filterable: true };
    BindGroupLayoutDescriptor::new(
        "water_level_map_default",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<LevelMapUniform>(false),
                uniform_buffer::<WaterParams>(false),
                texture_2d(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d(filtered),
                texture_storage_2d_array(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly),
                texture_storage_2d_array(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                uniform_buffer::<LevelMapStrip>(false),
            ),
        ),
    )
}

/// The toroidal shift's bind group layout (`group(0)`, bindings 8-12; disjoint from the default's so
/// both entry points share one shader module).
pub(crate) fn shift_layout() -> BindGroupLayoutDescriptor {
    let unfiltered = TextureSampleType::Float { filterable: false };
    BindGroupLayoutDescriptor::new(
        "water_level_map_shift",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (8, uniform_buffer::<LevelMapShift>(false)),
                (9, texture_2d(unfiltered)),
                (10, texture_storage_2d_array(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly)),
                (11, texture_2d(unfiltered)),
                (12, texture_storage_2d_array(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly)),
            ),
        ),
    )
}

/// The uniform for a frame: each level's render-space low corner of local texel (0, 0) (under the
/// floating origin: world XZ minus `origin_cell` × `GRID_CELL`), its texel size, and the shape.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn uniform_for(layout: LevelMapLayout, eye_world: DVec2, origin_cell: IVec3, sea_level: f32) -> LevelMapUniform {
    let cell = f64::from(sf_coords::GRID_CELL);
    let o = DVec2::new(f64::from(origin_cell.x) * cell, f64::from(origin_cell.z) * cell);
    let mut origins = [Vec4::ZERO; MAX_LEVELS];
    for level in 0..layout.levels.min(u32::try_from(MAX_LEVELS).unwrap_or(u32::MAX)) {
        let t = layout.texel_size(level);
        let origin = layout.origin(level, eye_world);
        let low = DVec2::new(origin[0] as f64 * t, origin[1] as f64 * t) - o;
        origins[level as usize] = Vec4::new(low.x as f32, low.y as f32, t as f32, layout.side(level) as f32);
    }
    LevelMapUniform { origins, shape: Vec4::new(layout.levels as f32, layout.texels as f32, layout.finest as f32, sea_level) }
}

/// The order the inputs run in: ascending priority (higher overwrites lower); ties keep registration order.
pub(crate) fn run_order(inputs: &[LevelMapInput]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..inputs.len()).collect();
    order.sort_by_key(|&i| inputs[i].priority);
    order
}

/// Queues the compose pipelines (the default once, the inputs whenever the registry changes).
pub(crate) fn queue(shader: Option<Res<LevelMapShader>>, cache: Res<PipelineCache>, inputs: Res<LevelMapInputs>, mut gpu: ResMut<LevelMapGpu>) {
    if let Some(shader) = shader {
        if gpu.pipeline.is_none() {
            gpu.pipeline = Some(cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some("water_level_map_default".into()),
                layout: vec![default_layout()],
                shader: shader.0.clone(),
                entry_point: Some("compose_default".into()),
                zero_initialize_workgroup_memory: false,
                ..ComputePipelineDescriptor::default()
            }));
        }
        if gpu.shift_pipeline.is_none() {
            gpu.shift_pipeline = Some(cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some("water_level_map_shift".into()),
                layout: vec![shift_layout()],
                shader: shader.0.clone(),
                entry_point: Some("shift_level".into()),
                zero_initialize_workgroup_memory: false,
                ..ComputePipelineDescriptor::default()
            }));
        }
    }
    if gpu.input_pipelines.len() != inputs.inputs.len() {
        gpu.input_pipelines = inputs
            .inputs
            .iter()
            .map(|i| {
                cache.queue_compute_pipeline(ComputePipelineDescriptor {
                    label: Some(format!("water_level_map_{}", i.name).into()),
                    layout: vec![i.layout.clone()],
                    shader: i.shader.clone(),
                    entry_point: Some(i.entry_point.clone().into()),
                    zero_initialize_workgroup_memory: false,
                    ..ComputePipelineDescriptor::default()
                })
            })
            .collect();
    }
}

/// The main-world frame source: this frame's eye; `None` when the map does not run.
#[derive(Resource, Default)]
pub(crate) struct LevelMap {
    pub(crate) frame: Option<LevelMapFrame>,
}

/// Re-makes the map's image handles when `LevelMapSettings` changes the layout (the water draw's material
/// binds those images, M4; the render world's textures follow the handles).
pub(crate) fn size_images(settings: Res<LevelMapSettings>, images: Option<ResMut<WaterImages>>, mut assets: ResMut<Assets<Image>>) {
    let Some(mut images) = images else { return };
    let layout = settings.layout();
    if images.level_map_layout == layout {
        return;
    }
    images.level_map_a = assets.add(crate::level_map_image(layout, TextureFormat::Rgba32Float));
    images.level_map_b = assets.add(crate::level_map_image(layout, TextureFormat::Rgba16Float));
    images.level_map_layout = layout;
}

/// Keeps the map's eye at the water camera (`WaterSystems::Drive` chain, before `drive`; does not run
/// while the water is off or no camera sees it, so the map resumes with the move's strips).
pub(crate) fn follow(settings: Res<LevelMapSettings>, frame: Res<WaterFrame>, images: Option<Res<WaterImages>>, cameras: Query<&GlobalTransform, With<WaterCamera>>, drawn: Option<Res<WaterRender>>, mut map: ResMut<LevelMap>) {
    map.frame = None;
    if images.is_none() || !frame.enabled {
        return;
    }
    let Some(camera) = cameras.iter().next() else { return };
    if drawn.is_some_and(|d| !d.active) {
        return;
    }
    let eye = camera.translation().as_dvec3() + origin_of(&frame);
    map.frame = Some(LevelMapFrame {
        layout: settings.layout(),
        eye: DVec2::new(eye.x, eye.z),
        origin_cell: frame.origin_cell,
        sea_level: frame.level,
    });
}

/// Prepares this frame's work: the shift of each moved level, the default strips, and the inputs.
/// Only advances the map's remembered eye when the work is sure to run (pipelines, textures, a view).
#[allow(clippy::too_many_lines, clippy::type_complexity, clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub(crate) fn prepare(
    state: Res<WaterRender>,
    views: Query<(), With<WaterView>>,
    (cache, device, queue): (Res<PipelineCache>, Res<RenderDevice>, Res<RenderQueue>),
    images: Res<RenderAssets<GpuImage>>,
    mut inputs: ResMut<LevelMapInputs>,
    mut gpu: ResMut<LevelMapGpu>,
    rest: Option<Res<crate::rest::RestMapState>>,
) {
    let gpu = &mut *gpu;
    gpu.shifts.clear();
    gpu.steps.clear();
    gpu.input_steps.clear();
    *gpu.ran.get_mut() = false;
    let (Some(frame), Some(ids)) = (state.level_map.as_ref(), state.images.filter(|_| state.active && !views.is_empty())) else { return };
    let key = StillKey {
        rest: rest.map_or(0, |r| r.revision()),
        shore: (ids.shore, ids.shore_bed),
        sea_level: f64::from(frame.sea_level) + f64::from(frame.origin_cell.y) * f64::from(sf_coords::GRID_CELL),
    };
    if gpu.key.is_none_or(|k| !k.holds(&key)) {
        gpu.key = Some(key);
        gpu.shown = None;
    }
    if gpu.pipeline.and_then(|id| cache.get_compute_pipeline(id)).is_none() || gpu.shift_pipeline.and_then(|id| cache.get_compute_pipeline(id)).is_none() {
        return;
    }
    if gpu.input_pipelines.len() != inputs.inputs.len() || gpu.input_pipelines.iter().any(|id| cache.get_compute_pipeline(*id).is_none()) {
        return;
    }
    let (Some(shore), Some(bed)) = (images.get(ids.shore), images.get(ids.shore_bed)) else { return };
    let (Some(map_a), Some(map_b)) = (images.get(ids.level_map_a), images.get(ids.level_map_b)) else { return };
    let layout = frame.layout;
    if gpu.layout != Some(layout) || gpu.buffers.is_none() {
        gpu.buffers = Some(MapBuffers::new(&device, layout));
        gpu.layout = Some(layout);
        gpu.shown = None;
    }
    let map_ids = (ids.level_map_a, ids.level_map_b);
    if gpu.map_ids != Some(map_ids) {
        gpu.map_ids = Some(map_ids);
        gpu.shown = None;
    }
    let fresh = gpu.shown.is_none();
    let old_eye = gpu.shown.map_or(frame.eye, |(eye, _)| eye);
    let n = i64::from(layout.texels);
    // Moved levels (less than a whole side): copy-shift their stored texels toroidally first.
    let mut moved: Vec<(u32, [i64; 2])> = Vec::new();
    if !fresh {
        for level in 0..layout.levels {
            let d = layout.shift(level, old_eye, frame.eye);
            if d != [0, 0] && d[0].abs() < n && d[1].abs() < n {
                moved.push((level, d));
            }
        }
    }
    let uniform = uniform_for(layout, frame.eye, frame.origin_cell, frame.sea_level);
    let mut map_buffer = UniformBuffer::from(uniform);
    map_buffer.write_buffer(&device, &queue);
    let mut water_buffer = UniformBuffer::from(state.params);
    water_buffer.write_buffer(&device, &queue);
    let (Some(map_binding), Some(water_binding)) = (map_buffer.binding(), water_buffer.binding()) else { return };
    let current = gpu.buffers.as_ref().expect("textures made above");

    if !moved.is_empty() {
        let shift_layout = cache.get_bind_group_layout(&shift_layout());
        for (level, d) in &moved {
            let mut job = UniformBuffer::from(LevelMapShift { job: bevy_math::IVec4::new(i32::try_from(*level).unwrap_or(0), i32::try_from(d[0]).unwrap_or(0), i32::try_from(d[1]).unwrap_or(0), 0) });
            job.write_buffer(&device, &queue);
            let Some(job_binding) = job.binding() else { continue };
            let group = device.create_bind_group(
                "water_level_map_shift",
                &shift_layout,
                &BindGroupEntries::with_indices(((8, job_binding), (9, &current.a_view), (10, &map_a.texture_view), (11, &current.b_view), (12, &map_b.texture_view))),
            );
            gpu.shifts.push((*level, group));
        }
    }
    let ctx = LevelMapPrepare {
        device: &device,
        cache: &cache,
        frame,
        uniform: &uniform,
        map_binding: map_binding.clone(),
        map_a: &map_a.texture_view,
        map_b: &map_b.texture_view,
        water_binding: water_binding.clone(),
        shore: &shore.texture_view,
        shore_sampler: &shore.sampler,
        bed: &bed.texture_view,
        strip: None,
    };
    // The live inputs first: the texels they stop covering this frame are recomposed below (S4).
    gpu.covered.resize_with(inputs.inputs.len(), || (frame.eye, Vec::new()));
    let mut uncovered: Vec<Strip> = Vec::new();
    for (i, input) in inputs.inputs.iter_mut().enumerate().filter(|(_, input)| input.refresh == LevelMapRefresh::Live) {
        let work = (input.prepare)(&ctx);
        let covers = work.as_ref().map_or_else(Vec::new, |w| w.covers.clone());
        let (old_eye_i, old_covers) = std::mem::replace(&mut gpu.covered[i], (frame.eye, covers));
        if !fresh {
            uncovered.extend(layout.uncovered_strips(old_eye_i, frame.eye, &old_covers, &gpu.covered[i].1));
        }
        if let Some(work) = work {
            gpu.input_steps.push((i, work.bind_group, work.dispatch));
        }
    }
    // Then the strips: the sea default, and every still input over the same ones.
    let default_layout = cache.get_bind_group_layout(&default_layout());
    for strip in still_strips(&layout, fresh, old_eye, frame.eye, uncovered) {
        let mut job = UniformBuffer::from(strip_job(&strip));
        job.write_buffer(&device, &queue);
        let Some(job_binding) = job.binding() else { continue };
        for (i, input) in inputs.inputs.iter_mut().enumerate().filter(|(_, input)| input.refresh == LevelMapRefresh::Strips) {
            if let Some(work) = (input.prepare)(&LevelMapPrepare { strip: Some((strip, job_binding.clone())), ..ctx.clone() }) {
                gpu.input_steps.push((i, work.bind_group, work.dispatch));
            }
        }
        let group = device.create_bind_group(
            "water_level_map_default",
            &default_layout,
            &BindGroupEntries::sequential((
                map_binding.clone(),
                water_binding.clone(),
                &shore.texture_view,
                &shore.sampler,
                &bed.texture_view,
                &map_a.texture_view,
                &map_b.texture_view,
                job_binding,
            )),
        );
        gpu.steps.push((group, strip_dispatch(&strip, layout.texels)));
    }
    let rank = run_order(&inputs.inputs);
    gpu.input_steps.sort_by_key(|(i, ..)| rank.iter().position(|r| r == i));
    if gpu.shifts.is_empty() && gpu.steps.is_empty() && gpu.input_steps.is_empty() {
        return;
    }
    gpu.shown = Some((frame.eye, layout));
}

/// GPU-timed as `water_level_map`: the toroidal shifts, the default strips, then the inputs in priority order.
pub(crate) fn level_map_pass(_view: ViewQuery<&WaterView>, state: Res<WaterRender>, images: Res<RenderAssets<GpuImage>>, gpu: Res<LevelMapGpu>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    if (gpu.shifts.is_empty() && gpu.steps.is_empty() && gpu.input_steps.is_empty()) || gpu.ran.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(ids) = state.images else { return };
    let (Some(map_a), Some(map_b)) = (images.get(ids.level_map_a), images.get(ids.level_map_b)) else { return };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "water_level_map");
    if !gpu.shifts.is_empty()
        && let (Some(pipeline), Some(buffers), Some(layout)) = (gpu.shift_pipeline.and_then(|id| cache.get_compute_pipeline(id)), gpu.buffers.as_ref(), gpu.layout)
    {
        let n = layout.texels.div_ceil(WORKGROUP);
        let size = Extent3d { width: layout.texels, height: layout.texels, depth_or_array_layers: 1 };
        for (level, group) in &gpu.shifts {
            for (tex, scratch) in [(&map_a.texture, &buffers.a), (&map_b.texture, &buffers.b)] {
                ctx.command_encoder().copy_texture_to_texture(
                    TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: Origin3d { x: 0, y: 0, z: *level }, aspect: TextureAspect::All },
                    TexelCopyTextureInfo { texture: scratch, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All },
                    size,
                );
            }
            let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_level_map_shift"), timestamp_writes: None });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(n, n, 1);
        }
    }
    if !gpu.steps.is_empty()
        && let Some(pipeline) = gpu.pipeline.and_then(|id| cache.get_compute_pipeline(id))
    {
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_level_map_default"), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        for (group, dispatch) in &gpu.steps {
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(dispatch[0], dispatch[1], dispatch[2]);
        }
    }
    for (i, group, dispatch) in &gpu.input_steps {
        let Some(pipeline) = gpu.input_pipelines.get(*i).and_then(|id| cache.get_compute_pipeline(*id)) else { continue };
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_level_map_input"), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(dispatch[0], dispatch[1], dispatch[2]);
    }
    span.end(ctx.command_encoder());
}
