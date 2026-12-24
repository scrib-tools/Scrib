//! Render world: the FFT compute chain (before the main pass), the snapshot of the opaque scene
//! (after the opaque pass, before the water draws in the transmissive pass, W-ORDER), the SSPR
//! compute of that snapshot (W-SSPR, between the two: `sf_water::sspr`), and the velocity redraw
//! (after the transparent pass, before post-processing); and the underwater post (U3, water.md
//! "Underwater"): on a view fully under the water, after the cloud/fog composite
//! (`PassStage::Medium`, render-order.md step 8b); on a view split by the surface, below the
//! waterline only, after the waterline grid's draw (U4a, water-underwater.md).

use std::collections::HashMap;

use bevy_app::App;
use bevy_asset::{load_embedded_asset, AssetId, Handle};
use bevy_camera::{MainPassResolutionOverride, Viewport};
use bevy_core_pipeline::core_3d::{main_transparent_pass_3d, CORE_3D_DEPTH_FORMAT};
use bevy_core_pipeline::prepass::ViewPrepassTextures;
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_core_pipeline::FullscreenShader;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::IntoSystemSet;
use bevy_image::Image;
use bevy_math::{Mat4, UVec2, UVec4, Vec4};
use bevy_pbr::{ViewLightsUniformOffset, ViewShadowBindings};
use bevy_render::camera::ExtractedCamera;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::{
    sampler, storage_buffer_read_only_sized, storage_buffer_sized, texture_2d, texture_2d_array, texture_depth_2d, texture_depth_2d_multisampled, texture_storage_2d,
    texture_storage_2d_array, uniform_buffer,
};
use bevy_render::render_resource::{
    BlendComponent, BlendFactor, BlendOperation, BlendState, WgpuFeatures,
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferDescriptor, BufferInitDescriptor, BufferUsages, CachedComputePipelineId, CompareFunction, ComputePipeline, DepthBiasState, DepthStencilState, IndexFormat, PrimitiveState, PrimitiveTopology, RenderPipeline, StencilState, Origin3d, TexelCopyTextureInfo, TextureAspect,
    CachedRenderPipelineId, ColorTargetState, ColorWrites, ComputePassDescriptor, ComputePipelineDescriptor, Extent3d, FragmentState, LoadOp,
    MultisampleState, Operations, PipelineCache, RenderPassColorAttachment, RenderPassDepthStencilAttachment, RenderPassDescriptor, RenderPipelineDescriptor, SamplerBindingType,
    ShaderStages, ShaderType, StorageTextureAccess, StoreOp, TextureFormat, TextureSampleType, TextureViewDescriptor, TextureViewDimension, UniformBuffer,
    FilterMode, Sampler, SamplerDescriptor, TextureDescriptor, TextureDimension, TextureUsages, TextureView,
    VertexState,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue, ViewQuery};
use bevy_render::sync_world::{MainEntity, RenderEntity};
use bevy_render::texture::GpuImage;
use bevy_render::view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use sf_render_order_bevy::PassStage;
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::{Shader, ShaderDefVal};

use crate::{UnderwaterUniform, WaterCamera, WaterGate, WaterImages, WaterParams, MAX_CASCADES, RESOLUTION};

/// The FFT chain's uniform (`water_fft.wesl` `FftParams`).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct FftUniform {
    pub sizes: Vec4,
    pub n: u32,
    pub log_n: u32,
    pub skip: u32,
    pub count: u32,
    pub cycles_t: f32,
    pub choppiness: f32,
    /// Weight of the sea state's `h0` layers against a transition's `from` layers (W-WIND; 1 = none).
    pub blend: f32,
}
/// The SSPR passes' uniform (`water_sspr.wesl` `Sspr`).
#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub(crate) struct SsprUniform {
    /// (plane level, texel scale, reflection width, reflection height).
    plane: Vec4,
}

/// SSPR this frame: the mirrored level (render-space Y) and the texel scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SsprState {
    pub level: f32,
    pub scale: u32,
}

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct VelocityUniform {
    clip_from_world: Mat4,
    prev_clip_from_world: Mat4,
    camera: Vec4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImageIds {
    h0: AssetId<Image>,
    pub(crate) displacement: AssetId<Image>,
    prev_displacement: AssetId<Image>,
    pub(crate) slopes: AssetId<Image>,
    snapshot_color: AssetId<Image>,
    snapshot_depth: AssetId<Image>,
    reflection: AssetId<Image>,
    pub(crate) shore: AssetId<Image>,
    pub(crate) shore_bed: AssetId<Image>,
    pub(crate) caustics: AssetId<Image>,
    /// The water level map's channels (M2-M4).
    pub(crate) level_map_a: AssetId<Image>,
    pub(crate) level_map_b: AssetId<Image>,
    pub(crate) whitecaps: AssetId<Image>,
}

impl ImageIds {
    pub(crate) fn new(i: &WaterImages) -> Self {
        Self {
            h0: i.h0.id(),
            displacement: i.displacement.id(),
            prev_displacement: i.prev_displacement.id(),
            slopes: i.slopes.id(),
            snapshot_color: i.snapshot_color.id(),
            snapshot_depth: i.snapshot_depth.id(),
            reflection: i.reflection.id(),
            shore: i.shore.id(),
            shore_bed: i.shore_bed.id(),
            caustics: i.caustics.id(),
            level_map_a: i.level_map_a.id(),
            level_map_b: i.level_map_b.id(),
            whitecaps: i.whitecaps.id(),
        }
    }
}

/// Main world → render world, once per frame.
#[derive(Resource, Clone, Debug, Default)]
#[allow(clippy::struct_excessive_bools)] // independent per-frame switches of the passes
pub(crate) struct WaterRender {
    pub active: bool,
    /// A camera sees water, or is in it: the passes a view needs run (snapshot, SSPR, velocity). Water only near it keeps the rest.
    pub seen: bool,
    /// `params` place a clipmap (the ocean's or a clipmap body's): the velocity redraw draws it.
    /// `false` while only mesh bodies show (`crate::WaterMeshSurface`: their motion vectors stay
    /// the bed's until a mesh redraw exists).
    pub clipmap: bool,
    /// The FFT and mips run this frame (the visibility gate idles them, CW-10a; always without it).
    pub fft_run: bool,
    /// Copy the displacement to `prev_displacement` before the FFT (`gate::FftPlan::copy_before`).
    pub fft_copy_before: bool,
    pub fft: FftUniform,
    /// The whitecaps' step (`None`: off, or no FFT this frame).
    pub whitecaps: Option<crate::whitecaps::FoldUniform>,
    /// Mip levels of the slopes, those of the displacement (1: `water.sea_far_waves` is off), and the cascades (array layers) written.
    pub mips: u32,
    pub displacement_levels: u32,
    pub layers: u32,
    pub params: WaterParams,
    /// SSPR plane and scale (`None`: off, or no body below the camera).
    pub sspr: Option<SsprState>,
    pub images: Option<ImageIds>,
    /// The reacting water's ticks (`crate::reactive`).
    pub reactive: Option<crate::reactive::ReactiveFrame>,
    /// The carried foam's ticks (`crate::foam_field`).
    pub foam: Option<crate::foam_field::FieldFrame>,
    /// The water level map's frame (`crate::level_map`, M2).
    pub level_map: Option<crate::level_map::LevelMapFrame>,
}

/// Render-world marker: this view draws the water.
#[derive(Component)]
pub(crate) struct WaterView;

#[derive(Component)]
pub(crate) struct WaterViewBindings {
    samples: u32,
    snapshot: BindGroup,
    velocity: BindGroup,
    /// The SSPR bind group and its dispatch size (reflection texels).
    sspr: Option<(BindGroup, [u32; 2])>,
    /// The visibility gate's probe (CW-10a): `None` without the gate, inside a water box, or while
    /// its pipelines compile; the passes then draw and dispatch directly.
    gate: Option<GateBindings>,
}

/// Render-world copy of the camera's [`WaterGate`] (present while the gate is on).
#[derive(Component)]
struct ViewGate(WaterGate);

/// One view's probe this frame: its pipelines, bind groups and buffers.
struct GateBindings {
    probe: RenderPipeline,
    args_pipeline: ComputePipeline,
    probe_group: BindGroup,
    args_group: BindGroup,
    query: wgpu::QuerySet,
    resolve: Buffer,
    args: Buffer,
    boxes: u32,
}

/// One view's persistent probe objects (re-created when the box count outgrows `boxes`).
struct GateGpu {
    query: wgpu::QuerySet,
    resolve: Buffer,
    args: Buffer,
    boxes: Buffer,
    capacity: u64,
}

/// The `args` buffer (u32 offsets ×4 = bytes): snapshot draw, the velocity redraw's two indexed draws (the cells every
/// ring has, then the finest ring's middle), SSPR dispatch (`water_gate.wesl`).
pub(crate) const GATE_ARGS_SNAPSHOT: u64 = 0;
pub(crate) const GATE_ARGS_VELOCITY: u64 = 16;
pub(crate) const GATE_ARGS_VELOCITY_MIDDLE: u64 = 36;
pub(crate) const GATE_ARGS_SSPR: u64 = 56;
const GATE_ARGS_BYTES: u64 = 72;
/// One box in the probe's storage buffer (`GateBox`: two `vec4<f32>`).
const GATE_BOX_BYTES: u64 = 32;
/// Vertices per box (one triangle strip, `water_gate.wesl` `strip_corner`).
pub(crate) const GATE_STRIP: u32 = 14;

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct GateCounts {
    /// (velocity indices of a ring, rings, SSPR groups x, SSPR groups y).
    counts: UVec4,
    /// (velocity indices of the finest ring's middle, 0, 0, 0).
    middle: UVec4,
}

/// The velocity redraw's index buffer (`mesh::ring_indices`).
struct VelocityGrid {
    quads: u32,
    indices: Buffer,
    /// Indices of the cells every ring draws, then of the finest ring's middle.
    ring: u32,
    middle: u32,
}

#[derive(Resource, Default)]
pub(crate) struct WaterGpu {
    /// The whitecaps' step (`None`: off).
    whitecaps: Option<BindGroup>,
    buffers: Option<(Buffer, Buffer)>,
    /// SSPR hash (one u32 key per reflection texel) and its size in bytes.
    hash: Option<(Buffer, u64)>,
    fft: Option<BindGroup>,
    /// Per wave image and level: (bind group, dispatch size).
    mips: Vec<(BindGroup, [u32; 3])>,
    /// Last frame's unjittered `clip_from_world` per view (motion vectors).
    prev: HashMap<Entity, Mat4>,
    velocity_grid: Option<VelocityGrid>,
    /// The visibility gate's probe objects per view (CW-10a).
    gates: HashMap<Entity, GateGpu>,
    /// The waterline grid per view under the water (U4a): its size and view (re-made on a resize).
    grids: HashMap<Entity, ((u32, u32), TextureView)>,
    /// The grid's bilinear clamp sampler.
    grid_sampler: Option<Sampler>,
    /// Snapshot draw arguments that always draw (`[3, 1, 0, 0]`): the replace pass (U4b) reads them on
    /// a view without a gate, whose snapshot draws unconditionally.
    snapshot_always: Option<Buffer>,
}

#[derive(Resource)]
pub(crate) struct WaterPipelines {
    whitecaps: BindGroupLayoutDescriptor,
    whitecaps_shader: Handle<Shader>,
    fft: BindGroupLayoutDescriptor,
    snapshot: [BindGroupLayoutDescriptor; 2],
    velocity: [BindGroupLayoutDescriptor; 2],
    sspr: BindGroupLayoutDescriptor,
    sspr_shader: Handle<Shader>,
    fft_shader: Handle<Shader>,
    snapshot_shader: Handle<Shader>,
    mips: BindGroupLayoutDescriptor,
    mips_shader: Handle<Shader>,
    velocity_shader: Handle<Shader>,
    /// The visibility gate (CW-10a): probe (view, boxes) and arguments (query, args, counts).
    gate_probe: BindGroupLayoutDescriptor,
    gate_args: BindGroupLayoutDescriptor,
    gate_shader: Handle<Shader>,
    /// The underwater post (U3): view, medium, depth (single-sample, multisampled).
    underwater: [BindGroupLayoutDescriptor; 2],
    /// The replace pass (U4b, single-sample split views): the post's entries + live colour, snapshot
    /// colour and depth, the snapshot's draw arguments.
    underwater_replace: BindGroupLayoutDescriptor,
    /// The caustics from below (U5d, `caustics_below::below_layout`): the post's group 1 under `CAUSTICS`.
    underwater_caustics: BindGroupLayoutDescriptor,
    /// The shafts volume (U6c, `shafts::post_layout`): the post's group under `SHAFTS` (1, or 2 after
    /// the caustics' group 1).
    underwater_shafts: BindGroupLayoutDescriptor,
    underwater_shader: Handle<Shader>,
    /// The waterline grid (U4a): view, params, medium, cascades + sampler, shore + sampler, bed.
    waterline: BindGroupLayoutDescriptor,
    waterline_shader: Handle<Shader>,
    fullscreen: FullscreenShader,
}

impl FromWorld for WaterPipelines {
    #[allow(clippy::too_many_lines)] // one long struct literal
    fn from_world(world: &mut World) -> Self {
        let unfiltered = TextureSampleType::Float { filterable: false };
        let filtered = TextureSampleType::Float { filterable: true };
        let snapshot = |ms: bool| {
            BindGroupLayoutDescriptor::new(
                "water_snapshot",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::FRAGMENT,
                    (texture_2d(unfiltered), if ms { texture_depth_2d_multisampled() } else { texture_depth_2d() }),
                ),
            )
        };
        let velocity = |ms: bool| {
            BindGroupLayoutDescriptor::new(
                "water_velocity",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::VERTEX_FRAGMENT,
                    (
                        uniform_buffer::<WaterParams>(false),
                        uniform_buffer::<VelocityUniform>(false),
                        texture_2d_array(filtered),
                        texture_2d_array(filtered),
                        sampler(SamplerBindingType::Filtering),
                        if ms { texture_depth_2d_multisampled() } else { texture_depth_2d() },
                        texture_2d(filtered),
                        sampler(SamplerBindingType::Filtering),
                        // The bed slope (W-GERSTNER-DEPTH), sampled with the shore sampler.
                        texture_2d(filtered),
                        // The water level map's channels A and B (M4): `textureLoad`, unfiltered.
                        texture_2d_array(unfiltered),
                        texture_2d_array(unfiltered),
                    ),
                ),
            )
        };
        Self {
            waterline: waterline_layout(),
            waterline_shader: load_embedded_asset!(world, "shaders/water_waterline.wesl"),
            fft: BindGroupLayoutDescriptor::new(
                "water_fft",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::COMPUTE,
                    (
                        uniform_buffer::<FftUniform>(false),
                        texture_2d_array(unfiltered),
                        storage_buffer_sized(false, None),
                        texture_storage_2d_array(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                        texture_storage_2d_array(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                    ),
                ),
            ),
            whitecaps: BindGroupLayoutDescriptor::new(
                "water_whitecaps",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::COMPUTE,
                    (
                        uniform_buffer::<crate::whitecaps::FoldUniform>(false),
                        texture_2d_array(filtered),
                        texture_2d_array(filtered),
                        sampler(SamplerBindingType::Filtering),
                        storage_buffer_sized(false, None),
                        texture_storage_2d_array(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                    ),
                ),
            ),
            whitecaps_shader: load_embedded_asset!(world, "shaders/water_whitecaps.wesl"),
            snapshot: [snapshot(false), snapshot(true)],
            sspr: BindGroupLayoutDescriptor::new(
                "water_sspr",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::COMPUTE,
                    (
                        uniform_buffer::<ViewUniform>(true),
                        uniform_buffer::<SsprUniform>(false),
                        texture_2d(unfiltered),
                        texture_2d(unfiltered),
                        storage_buffer_sized(false, None),
                        texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                    ),
                ),
            ),
            sspr_shader: load_embedded_asset!(world, "shaders/water_sspr.wesl"),
            velocity: [velocity(false), velocity(true)],
            fft_shader: load_embedded_asset!(world, "shaders/water_fft.wesl"),
            snapshot_shader: load_embedded_asset!(world, "shaders/water_snapshot.wesl"),
            mips: BindGroupLayoutDescriptor::new(
                "water_mips",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::COMPUTE,
                    (texture_2d_array(unfiltered), texture_storage_2d_array(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly)),
                ),
            ),
            mips_shader: load_embedded_asset!(world, "shaders/water_mips.wesl"),
            velocity_shader: load_embedded_asset!(world, "shaders/water_velocity.wesl"),
            gate_probe: BindGroupLayoutDescriptor::new(
                "water_gate_probe",
                &BindGroupLayoutEntries::sequential(ShaderStages::VERTEX, (uniform_buffer::<ViewUniform>(true), storage_buffer_read_only_sized(false, None))),
            ),
            gate_args: BindGroupLayoutDescriptor::new(
                "water_gate_args",
                &BindGroupLayoutEntries::with_indices(
                    ShaderStages::COMPUTE,
                    ((2, storage_buffer_read_only_sized(false, None)), (3, storage_buffer_sized(false, None)), (4, uniform_buffer::<GateCounts>(false))),
                ),
            ),
            gate_shader: load_embedded_asset!(world, "shaders/water_gate.wesl"),
            underwater: [underwater_layout(false), underwater_layout(true)],
            underwater_replace: underwater_replace_layout(),
            underwater_caustics: crate::caustics_below::below_layout(),
            underwater_shafts: crate::shafts::post_layout(),
            underwater_shader: load_embedded_asset!(world, "shaders/water_underwater.wesl"),
            fullscreen: world.resource::<FullscreenShader>().clone(),
        }
    }
}

const FFT_ENTRIES: [&str; 2] = ["fft_rows", "fft_cols"];
pub(crate) const SSPR_ENTRIES: [&str; 2] = ["project", "resolve"];
/// The SSPR passes' workgroup side (`water_sspr.wesl`).
pub(crate) const SSPR_GROUP: u32 = 8;

#[derive(Resource, Default)]
pub(crate) struct WaterPipelineIds {
    fft: Option<[CachedComputePipelineId; 2]>,
    whitecaps: Option<CachedComputePipelineId>,
    mips: Option<CachedComputePipelineId>,
    sspr: Option<[CachedComputePipelineId; 2]>,
    snapshot: HashMap<u32, CachedRenderPipelineId>,
    /// The velocity redraw per (MSAA samples, hardware depth test: `water.velocity.depth_test`).
    velocity: HashMap<(u32, bool), CachedRenderPipelineId>,
    gate_probe: HashMap<u32, CachedRenderPipelineId>,
    gate_args: Option<CachedComputePipelineId>,
    /// The underwater post per (MSAA samples, view target format, with the caustics from below, with
    /// the shafts volume).
    underwater: HashMap<(u32, TextureFormat, bool, bool), CachedRenderPipelineId>,
    /// The replace pass (U4b) per (view target format, with the caustics, with the shafts)
    /// (single-sample only).
    underwater_replace: HashMap<(TextureFormat, bool, bool), CachedRenderPipelineId>,
    /// The waterline grid (U4a; single-sample `R16Float`).
    waterline: Option<CachedRenderPipelineId>,
}

pub(crate) fn build(app: &mut App) {
    let report = app.world().get_resource::<crate::MainPassReport>().cloned().unwrap_or_default();
    let reactive_shader = crate::reactive_pass::ReactiveShader(load_embedded_asset!(app, "shaders/water_reactive.wesl"));
    let foam_shader = crate::foam_field_pass::FoamShader(load_embedded_asset!(app, "shaders/water_foam_field.wesl"));
    let level_map_shader = crate::level_map::LevelMapShader(load_embedded_asset!(app, "shaders/water_level_map.wesl"));
    let foam_bake_shader = crate::foam_swash::FoamSwashBakeShader(load_embedded_asset!(app, "shaders/water_foam_bake.wesl"));
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .insert_resource(report)
        .insert_resource(foam_shader)
        .insert_resource(reactive_shader)
        .insert_resource(level_map_shader)
        .insert_resource(foam_bake_shader)
        .init_resource::<crate::reactive_pass::ReactiveGpu>()
        .init_resource::<crate::foam_field_pass::FoamGpu>()
        .init_resource::<crate::level_map::LevelMapGpu>()
        .init_resource::<crate::level_map::LevelMapInputs>()
        .init_resource::<crate::foam_swash::FoamSwashBakeRender>()
        .init_resource::<WaterRender>()
        .init_resource::<crate::WaterPassSettings>()
        .init_resource::<WaterGpu>()
        .init_resource::<WaterPipelineIds>()
        .add_systems(ExtractSchedule, (extract, crate::foam_swash::extract))
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<WaterPipelines>)
        .add_systems(
            Render,
            (
                (queue_pipelines, queue_underwater, crate::reactive_pass::queue, crate::foam_field_pass::queue, crate::level_map::queue).in_set(RenderSystems::Queue),
                // After `PrepareViews`, where an upscaler (DLSS) sets the main pass resolution.
                report_main_pass.in_set(RenderSystems::PrepareResources),
                // `prepare_underwater` reads the views' `WaterViewBindings` (the caustics' snapshot args).
                (prepare, prepare_underwater, crate::reactive_pass::prepare, crate::foam_field_pass::prepare, crate::level_map::prepare, crate::foam_swash::prepare).chain().in_set(RenderSystems::PrepareBindGroups),
            ),
        )
        .add_systems(
            Core3d,
            (
                fft_pass.after(Core3dSystems::Prepass).before(Core3dSystems::MainPass),
                crate::level_map::level_map_pass.after(fft_pass).before(crate::reactive_pass::reactive_pass),
                crate::reactive_pass::reactive_pass.after(fft_pass).before(crate::foam_field_pass::foam_pass),
                crate::foam_field_pass::foam_pass.after(fft_pass).before(Core3dSystems::MainPass),
                velocity_pass.after(main_transparent_pass_3d).before(Core3dSystems::EarlyPostProcess),
            ),
        )
        .add_systems(RenderGraph, crate::foam_swash::run.in_set(RenderGraphSystems::Begin));
}

/// The snapshot ([`PassStage::Snapshot`]) and the SSPR ([`PassStage::Reflection`]) go after the
/// opaque pass and before the water draws in Bevy's transmissive pass; the sky, clouds and fog
/// run after the water (render-order.md "Frame graph", W-ORDER).
pub(crate) fn finish(app: &mut App) {
    let mine = [fft_pass.into_system_set().intern(), velocity_pass.into_system_set().intern(), crate::caustics::caustics_pass.into_system_set().intern()];
    sf_render_order_bevy::add_pass(app, PassStage::Snapshot, snapshot_pass.into_system_set().intern(), &mine, snapshot_pass);
    // SSPR (W-SSPR): after the snapshot it reads, before the water samples it.
    sf_render_order_bevy::add_pass(app, PassStage::Reflection, sspr_pass.into_system_set().intern(), &mine, sspr_pass);
    // The underwater post (U3): after the composite (which skips an underwater view), so it fogs
    // the finished opaque + water image; before the transparent pass (render-order.md step 8b).
    // The shafts volume (U6b1) first: the post applies it (U6c).
    let shafts = crate::shafts::shafts_pass;
    sf_render_order_bevy::add_pass(app, PassStage::Medium, shafts.into_system_set().intern(), &mine, shafts.before(underwater_pass));
    sf_render_order_bevy::add_pass(app, PassStage::Medium, underwater_pass.into_system_set().intern(), &mine, underwater_pass);
}

/// Reports each water view's main pass size to the main world ([`crate::MainPassReport`]): the
/// snapshot and SSPR targets are main-world images, and an upscaler's render resolution
/// (`MainPassResolutionOverride`) exists only here (`water.targets.render_resolution`).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn report_main_pass(views: Query<(&MainEntity, &ExtractedCamera, Option<&MainPassResolutionOverride>), With<WaterView>>, report: Res<crate::MainPassReport>) {
    for (main, camera, resolution) in &views {
        let target = camera.physical_target_size.unwrap_or(UVec2::ONE);
        report.set(crate::MainPassSize { camera: main.id(), target, extent: crate::main_pass_extent(camera.viewport.as_ref(), resolution, target) });
    }
}

#[allow(clippy::type_complexity)]
fn extract(
    mut commands: Commands,
    state: Extract<Res<WaterRender>>,
    passes: Extract<Res<crate::WaterPassSettings>>,
    cameras: Extract<Query<(RenderEntity, Has<WaterCamera>, Option<&WaterGate>), With<bevy_camera::Camera3d>>>,
) {
    commands.insert_resource(state.clone());
    commands.insert_resource(**passes);
    for (entity, water, gate) in &cameras {
        let mut e = commands.entity(entity);
        if water && state.active {
            e.insert(WaterView);
        } else {
            e.remove::<(WaterView, WaterViewBindings)>();
        }
        match gate {
            Some(g) if water => e.insert(ViewGate(g.clone())),
            _ => e.remove::<ViewGate>(),
        };
    }
}

impl WaterPipelines {
    #[allow(clippy::unused_self)] // a method so pipelines read alike
    fn compute(&self, layout: &BindGroupLayoutDescriptor, shader: &Handle<Shader>, entry: &'static str) -> ComputePipelineDescriptor {
        ComputePipelineDescriptor {
            label: Some(format!("water_{entry}").into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some(entry.into()),
            zero_initialize_workgroup_memory: false,
            ..ComputePipelineDescriptor::default()
        }
    }

    fn snapshot_descriptor(&self, samples: u32) -> RenderPipelineDescriptor {
        let ms = samples > 1;
        let target = |format| Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL });
        RenderPipelineDescriptor {
            label: Some(format!("water_snapshot_{samples}").into()),
            layout: vec![self.snapshot[usize::from(ms)].clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.snapshot_shader.clone(),
                shader_defs: if ms { vec!["MULTISAMPLED".into()] } else { Vec::new() },
                entry_point: Some("snapshot".into()),
                targets: vec![target(TextureFormat::Rgba16Float), target(TextureFormat::R32Float)],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }

    /// The gate's probe: boxes depth-tested (reverse Z, no write) against the view's depth, no colour.
    fn gate_probe_descriptor(&self, samples: u32) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some(format!("water_gate_probe_{samples}").into()),
            layout: vec![self.gate_probe.clone()],
            vertex: VertexState { shader: self.gate_shader.clone(), shader_defs: Vec::new(), entry_point: Some("probe".into()), buffers: Vec::new(), constants: Vec::default() },
            primitive: PrimitiveState { topology: PrimitiveTopology::TriangleStrip, cull_mode: None, ..PrimitiveState::default() },
            depth_stencil: Some(DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState { count: samples, ..MultisampleState::default() },
            fragment: None,
            ..RenderPipelineDescriptor::default()
        }
    }

    /// The velocity redraw; `depth_test`: against the view's depth as a read-only attachment
    /// (reverse Z, no write) with [`VELOCITY_DEPTH_BIAS`], a superset of the shader's own test, so
    /// hidden water is rejected before its fragment runs and every pixel the shader keeps still draws.
    fn velocity_descriptor(&self, samples: u32, depth_test: bool) -> RenderPipelineDescriptor {
        let ms = samples > 1;
        let defs = if ms { vec!["MULTISAMPLED".into()] } else { Vec::new() };
        RenderPipelineDescriptor {
            label: Some(format!("water_velocity_{samples}{}", if depth_test { "_z" } else { "" }).into()),
            layout: vec![self.velocity[usize::from(ms)].clone()],
            vertex: VertexState {
                shader: self.velocity_shader.clone(),
                shader_defs: defs.clone(),
                entry_point: Some("vertex".into()),
                buffers: Vec::new(),
                constants: Vec::default(),
            },
            fragment: Some(FragmentState {
                shader: self.velocity_shader.clone(),
                shader_defs: defs,
                entry_point: Some("fragment".into()),
                targets: vec![Some(ColorTargetState { format: TextureFormat::Rg16Float, blend: None, write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            depth_stencil: depth_test.then(|| DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: StencilState::default(),
                bias: DepthBiasState { constant: VELOCITY_DEPTH_BIAS, slope_scale: 1.0, clamp: 0.0 },
            }),
            multisample: MultisampleState { count: samples, ..MultisampleState::default() },
            ..RenderPipelineDescriptor::default()
        }
    }
}

/// The velocity redraw's constant depth bias toward the camera (reverse Z: + is nearer), so the
/// hardware test passes every fragment the shader's own test keeps (`water_velocity.wesl`: the
/// scene at most 2 % nearer than the redraw, `scene <= z·1.02 + 1e-7`; the two draws differ by the
/// jitter). On a float depth buffer the bias is `constant · 2^(e − 23)`, `e` the exponent of the
/// primitive's largest depth (D3D "Depth Bias", Vulkan "Depth Bias": r = 2^(e − n), n = 23), so
/// 2^20 adds at least z/16 = 6.25 % of the fragment's own depth: a superset of the 2 % up to
/// z = 2.4e-6 (42 km at the game's 0.1 m near plane; the clipmap's skirt ends at 32 km). The slope
/// term (1 × the depth slope) covers the jitter's half texel on a grazing surface.
pub(crate) const VELOCITY_DEPTH_BIAS: i32 = 1 << 20; // tunables: const (maths: derived from the shader's 2 % tolerance)

fn queue_pipelines(views: Query<&Msaa, With<WaterView>>, pipelines: Option<Res<WaterPipelines>>, cache: Res<PipelineCache>, mut ids: ResMut<WaterPipelineIds>) {
    let Some(p) = pipelines else { return };
    // Warm-up: the compute pipelines and the single-sample render pipelines are queued at startup,
    // not when a water view first appears, so they have compiled (1-2 s on DX12) by the time the
    // world has loaded and the sea is never flat on arrival.
    if ids.fft.is_none() {
        ids.fft = Some(FFT_ENTRIES.map(|e| cache.queue_compute_pipeline(p.compute(&p.fft, &p.fft_shader, e))));
    }
    if ids.whitecaps.is_none() {
        ids.whitecaps = Some(cache.queue_compute_pipeline(p.compute(&p.whitecaps, &p.whitecaps_shader, "whitecap_fold")));
    }
    if ids.mips.is_none() {
        ids.mips = Some(cache.queue_compute_pipeline(p.compute(&p.mips, &p.mips_shader, "downsample")));
    }
    if ids.sspr.is_none() {
        ids.sspr = Some(SSPR_ENTRIES.map(|e| cache.queue_compute_pipeline(p.compute(&p.sspr, &p.sspr_shader, e))));
    }
    let warm = std::iter::once(1);
    for s in views.iter().map(Msaa::samples).chain(warm) {
        ids.snapshot.entry(s).or_insert_with(|| cache.queue_render_pipeline(p.snapshot_descriptor(s)));
        for z in [false, true] {
            ids.velocity.entry((s, z)).or_insert_with(|| cache.queue_render_pipeline(p.velocity_descriptor(s, z)));
        }
        ids.gate_probe.entry(s).or_insert_with(|| cache.queue_render_pipeline(p.gate_probe_descriptor(s)));
    }
    if ids.gate_args.is_none() {
        ids.gate_args = Some(cache.queue_compute_pipeline(p.compute(&p.gate_args, &p.gate_shader, "gate_args")));
    }
}

// FLICKER-1: `OriginRebase` (O_new - O_old, render space) on origin-shift frames; zero otherwise.
type ViewItem<'a> = (Entity, &'a ExtractedView, &'a ViewTarget, &'a ViewDepthStencilTexture, &'a Msaa, Option<&'a bevy_render::view::OriginRebase>, Option<&'a ViewGate>);

/// The clipmap's quads across a ring this frame.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn clip_quads(state: &WaterRender) -> u32 {
    state.params.clip.y as u32
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)] // one bind group after another
fn prepare(
    mut commands: Commands,
    views: Query<ViewItem, With<WaterView>>,
    state: Res<WaterRender>,
    pipelines: Option<Res<WaterPipelines>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    images: Res<RenderAssets<GpuImage>>,
    view_uniforms: Res<ViewUniforms>,
    mut gpu: ResMut<WaterGpu>,
    pipeline_ids: Res<WaterPipelineIds>,
) {
    gpu.fft = None;
    let Some(pipelines) = pipelines else { return };
    let Some(ids) = state.images.filter(|_| state.active) else { return };
    let (Some(h0), Some(disp), Some(prev), Some(slopes), Some(snap_color), Some(snap_depth)) = (
        images.get(ids.h0),
        images.get(ids.displacement),
        images.get(ids.prev_displacement),
        images.get(ids.slopes),
        images.get(ids.snapshot_color),
        images.get(ids.snapshot_depth),
    ) else {
        return;
    };
    let (Some(shore), Some(shore_bed)) = (images.get(ids.shore), images.get(ids.shore_bed)) else { return };
    let (Some(map_a), Some(map_b)) = (images.get(ids.level_map_a), images.get(ids.level_map_b)) else { return };
    let n = RESOLUTION as u64;
    let caps = images.get(ids.whitecaps);
    let px = u64::from(crate::whitecaps::WHITECAP_PX);
    let (spec, foam) = gpu.buffers.get_or_insert_with(|| {
        let buffer = |label, size| device.create_buffer(&BufferDescriptor { label: Some(label), size, usage: BufferUsages::STORAGE, mapped_at_creation: false });
        (buffer("water_spectrum", MAX_CASCADES as u64 * n * n * 32), buffer("water_whitecaps", px * px * 4))
    });
    let (spec, foam) = (spec.clone(), foam.clone());
    let mut fft_uniform = UniformBuffer::from(state.fft);
    fft_uniform.write_buffer(&device, &queue);
    let Some(fft_binding) = fft_uniform.binding() else { return };
    // Single-level views: storage bindings take one mip; the mip chain reads level k−1, writes k.
    let level = |t: &GpuImage, mip: u32| {
        t.texture.create_view(&TextureViewDescriptor {
            label: Some("water_wave_level"),
            dimension: Some(TextureViewDimension::D2Array),
            base_mip_level: mip,
            mip_level_count: Some(1),
            ..TextureViewDescriptor::default()
        })
    };
    let (disp0, slopes0) = (level(disp, 0), level(slopes, 0));
    gpu.fft = Some(device.create_bind_group(
        "water_fft",
        &cache.get_bind_group_layout(&pipelines.fft),
        &BindGroupEntries::sequential((fft_binding, &h0.texture_view, spec.as_entire_binding(), &disp0, &slopes0)),
    ));
    gpu.whitecaps = None;
    let caps = caps.zip(state.whitecaps);
    if let Some((caps, fold)) = caps {
        let mut fold = UniformBuffer::from(fold);
        fold.write_buffer(&device, &queue);
        if let Some(fold) = fold.binding() {
            let layout = cache.get_bind_group_layout(&pipelines.whitecaps);
            gpu.whitecaps = Some(device.create_bind_group("water_whitecaps", &layout, &BindGroupEntries::sequential((fold, &disp0, &slopes0, &disp.sampler, foam.as_entire_binding(), &level(caps, 0)))));
        }
    }
    gpu.mips.clear();
    let wave = |t, levels: u32| (t, levels.min(slopes.texture.mip_level_count()), state.layers.max(1));
    for (t, levels, layers) in [wave(slopes, state.mips), wave(disp, state.displacement_levels)].into_iter().chain(caps.map(|(c, _)| (c, c.texture.mip_level_count(), 1))) {
        let size = t.texture.width();
        for mip in 1..levels {
            let group = device.create_bind_group(
                "water_mips",
                &cache.get_bind_group_layout(&pipelines.mips),
                &BindGroupEntries::sequential((&level(t, mip - 1), &level(t, mip))),
            );
            let s = (size >> mip).max(1);
            gpu.mips.push((group, [s.div_ceil(8), s.div_ceil(8), layers]));
        }
    }
    let quads = clip_quads(&state);
    if gpu.velocity_grid.as_ref().is_none_or(|g| g.quads != quads) {
        let (indices, ring) = crate::mesh::ring_indices(quads);
        let bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let buffer = device.create_buffer_with_data(&BufferInitDescriptor { label: Some("water_velocity_indices"), contents: &bytes, usage: BufferUsages::INDEX });
        gpu.velocity_grid = Some(VelocityGrid { quads, indices: buffer, ring, middle: u32::try_from(indices.len()).unwrap_or(u32::MAX) - ring });
    }
    let mut params = UniformBuffer::from(state.params);
    params.write_buffer(&device, &queue);
    let sspr = sspr_bindings(&state, &pipelines, &cache, &device, &queue, &images, &view_uniforms, &mut gpu, (snap_color, snap_depth));
    let ids_gate = (pipeline_ids.gate_probe.clone(), pipeline_ids.gate_args);
    for (entity, view, target, depth, msaa, rebase, gate) in &views {
        let Some(depth_view) = depth.attachment.depth_stencil_views().depth_only_view() else { continue };
        let ms = usize::from(msaa.samples() > 1);
        let snapshot = device.create_bind_group(
            "water_snapshot",
            &cache.get_bind_group_layout(&pipelines.snapshot[ms]),
            &BindGroupEntries::sequential((target.main_texture_view(), depth_view)),
        );
        let clip_from_world = view.clip_from_view * view.world_from_view.to_matrix().inverse();
        let prev_clip = gpu.prev.insert(entity, clip_from_world).unwrap_or(clip_from_world);
        // Water writes previous = current in this frame's render space; last frame's matrix is in the old
        // one, so shift by the origin delta on a shift frame (FLICKER-1) instead of resetting history.
        let prev_clip = prev_clip * Mat4::from_translation(rebase.map_or(bevy_math::Vec3::ZERO, |r| r.0));
        let mut velocity_uniform =
            UniformBuffer::from(VelocityUniform { clip_from_world, prev_clip_from_world: prev_clip, camera: view.world_from_view.translation().extend(1.0) });
        velocity_uniform.write_buffer(&device, &queue);
        let (Some(params_binding), Some(velocity_binding)) = (params.binding(), velocity_uniform.binding()) else { continue };
        let velocity = device.create_bind_group(
            "water_velocity",
            &cache.get_bind_group_layout(&pipelines.velocity[ms]),
            &BindGroupEntries::sequential((params_binding, velocity_binding, &disp.texture_view, &prev.texture_view, &disp.sampler, depth_view, &shore.texture_view, &shore.sampler, &shore_bed.texture_view, &map_a.texture_view, &map_b.texture_view)),
        );
        let gate = match gate {
            _ if !state.seen => {
                commands.entity(entity).remove::<WaterViewBindings>();
                continue;
            }
            // The frustum term closed this camera: none of its passes is queued (`prev` stays current).
            Some(g) if !g.0.in_frustum() => {
                commands.entity(entity).remove::<WaterViewBindings>();
                continue;
            }
            Some(g) if !g.0.forced => gate_bindings(entity, &g.0, msaa.samples(), &state, sspr.as_ref().map(|s| s.1), &pipelines, &ids_gate, &cache, &device, &queue, &view_uniforms, &mut gpu),
            _ => None,
        };
        commands.entity(entity).insert(WaterViewBindings { samples: msaa.samples(), snapshot, velocity, sspr: sspr.clone(), gate });
    }
}

/// One view's probe (CW-10a, `gate.rs`): its boxes uploaded, the query and argument buffers, and
/// both bind groups. `None` while a gate pipeline compiles (the passes then run directly).
#[allow(clippy::too_many_arguments)]
fn gate_bindings(
    entity: Entity,
    gate: &WaterGate,
    samples: u32,
    state: &WaterRender,
    sspr_groups: Option<[u32; 2]>,
    pipelines: &WaterPipelines,
    (probe_ids, args_id): &(HashMap<u32, CachedRenderPipelineId>, Option<CachedComputePipelineId>),
    cache: &PipelineCache,
    device: &RenderDevice,
    queue: &RenderQueue,
    view_uniforms: &ViewUniforms,
    gpu: &mut WaterGpu,
) -> Option<GateBindings> {
    let probe = cache.get_render_pipeline(*probe_ids.get(&samples)?)?.clone();
    let args_pipeline = cache.get_compute_pipeline((*args_id)?)?.clone();
    let count = u32::try_from(gate.boxes.len()).ok().filter(|n| *n > 0)?;
    let bytes = u64::from(count) * GATE_BOX_BYTES;
    if gpu.gates.get(&entity).is_none_or(|g| g.capacity < bytes) {
        let capacity = bytes.next_power_of_two().max(64 * GATE_BOX_BYTES);
        let buffer = |label, size, usage| device.create_buffer(&BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        let query = device.wgpu_device().create_query_set(&wgpu::QuerySetDescriptor { label: Some("water_gate"), ty: wgpu::QueryType::Occlusion, count: 1 });
        gpu.gates.insert(
            entity,
            GateGpu {
                query,
                resolve: buffer("water_gate_resolve", wgpu::QUERY_SIZE.into(), BufferUsages::QUERY_RESOLVE | BufferUsages::STORAGE),
                args: buffer("water_gate_args", GATE_ARGS_BYTES, BufferUsages::STORAGE | BufferUsages::INDIRECT),
                boxes: buffer("water_gate_boxes", capacity, BufferUsages::STORAGE | BufferUsages::COPY_DST),
                capacity,
            },
        );
    }
    let g = gpu.gates.get(&entity)?;
    let data: Vec<u8> = gate.boxes.iter().flat_map(|[lo, hi]| [lo.x, lo.y, lo.z, 1.0, hi.x, hi.y, hi.z, 1.0]).flat_map(f32::to_le_bytes).collect();
    queue.write_buffer(&g.boxes, 0, &data);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rings = state.params.clip.z as u32;
    let (ring, middle) = gpu.velocity_grid.as_ref().map(|v| (v.ring, v.middle))?;
    let [gx, gy] = sspr_groups.unwrap_or([0, 0]);
    let mut counts = UniformBuffer::from(GateCounts { counts: UVec4::new(ring, rings, gx, gy), middle: UVec4::new(middle, 0, 0, 0) });
    counts.write_buffer(device, queue);
    let probe_group = device.create_bind_group(
        "water_gate_probe",
        &cache.get_bind_group_layout(&pipelines.gate_probe),
        &BindGroupEntries::sequential((view_uniforms.uniforms.binding()?, g.boxes.as_entire_binding())),
    );
    let args_group = device.create_bind_group(
        "water_gate_args",
        &cache.get_bind_group_layout(&pipelines.gate_args),
        &BindGroupEntries::with_indices(((2, g.resolve.as_entire_binding()), (3, g.args.as_entire_binding()), (4, counts.binding()?))),
    );
    crate::gate::PROBES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Some(GateBindings { probe, args_pipeline, probe_group, args_group, query: g.query.clone(), resolve: g.resolve.clone(), args: g.args.clone(), boxes: count })
}

/// The SSPR bind group (one for every water view: the bindings are the view-independent
/// snapshot, hash and output; the view uniform comes by dynamic offset), and its dispatch size.
#[allow(clippy::too_many_arguments)]
fn sspr_bindings(
    state: &WaterRender,
    pipelines: &WaterPipelines,
    cache: &PipelineCache,
    device: &RenderDevice,
    queue: &RenderQueue,
    images: &RenderAssets<GpuImage>,
    view_uniforms: &ViewUniforms,
    gpu: &mut WaterGpu,
    (color, depth): (&GpuImage, &GpuImage),
) -> Option<(BindGroup, [u32; 2])> {
    let sspr = state.sspr?;
    let out = images.get(state.images?.reflection)?;
    let (w, h) = (out.texture.width(), out.texture.height());
    if w <= 1 && h <= 1 {
        return None;
    }
    let bytes = u64::from(w) * u64::from(h) * 4;
    if gpu.hash.as_ref().is_none_or(|(_, size)| *size != bytes) {
        let buffer = device.create_buffer(&BufferDescriptor { label: Some("water_sspr_hash"), size: bytes, usage: BufferUsages::STORAGE | BufferUsages::COPY_DST, mapped_at_creation: false });
        gpu.hash = Some((buffer, bytes));
    }
    let (hash, _) = gpu.hash.as_ref()?;
    #[allow(clippy::cast_precision_loss)]
    let mut uniform = UniformBuffer::from(SsprUniform { plane: Vec4::new(sspr.level, sspr.scale as f32, w as f32, h as f32) });
    uniform.write_buffer(device, queue);
    let group = device.create_bind_group(
        "water_sspr",
        &cache.get_bind_group_layout(&pipelines.sspr),
        &BindGroupEntries::sequential((view_uniforms.uniforms.binding()?, uniform.binding()?, &depth.texture_view, &color.texture_view, hash.as_entire_binding(), &out.texture_view)),
    );
    Some((group, [w.div_ceil(SSPR_GROUP), h.div_ceil(SSPR_GROUP)]))
}

/// SSPR (water.md "Water pass" step 2, `water_sspr.wesl`): clear the hash, project the snapshot's
/// pixels above the plane to their mirror texels, resolve colour + confidence. GPU-timed as
/// `render/water_sspr/elapsed_gpu`.
fn sspr_pass(view: ViewQuery<(&WaterViewBindings, &ViewUniformOffset)>, gpu: Res<WaterGpu>, ids: Res<WaterPipelineIds>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let (bindings, offset) = view.into_inner();
    let Some((group, groups)) = bindings.sspr.as_ref() else { return };
    let Some((hash, _)) = gpu.hash.as_ref() else { return };
    let Some(pipelines) = ids.sspr.and_then(|ids| {
        let p: Option<Vec<_>> = ids.iter().map(|id| cache.get_compute_pipeline(*id)).collect();
        p
    }) else {
        return;
    };
    // 0 = empty (keys are inverted heights, `sf_water::sspr::height_key`).
    ctx.command_encoder().clear_buffer(hash, 0, None);
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_sspr"), timestamp_writes: None });
    let span = diagnostics.pass_span(&mut pass, "water_sspr");
    pass.set_bind_group(0, group, &[offset.offset]);
    // Each dispatch is its own usage scope: the resolve sees every projection's atomics.
    for pipeline in &pipelines {
        pass.set_pipeline(pipeline);
        match &bindings.gate {
            Some(g) => pass.dispatch_workgroups_indirect(&g.args, GATE_ARGS_SSPR),
            None => pass.dispatch_workgroups(groups[0], groups[1], 1),
        }
    }
    span.end(&mut pass);
}

/// GPU-timed compute pass (`render/<label>/elapsed_gpu`).
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn fft_pass(_view: ViewQuery<&WaterView>, gpu: Res<WaterGpu>, state: Res<WaterRender>, ids: Res<WaterPipelineIds>, cache: Res<PipelineCache>, images: Res<RenderAssets<GpuImage>>, mut ctx: RenderContext) {
    // The visibility gate idles the FFT while no camera sees water (CW-10a; always runs without it).
    if !state.fft_run {
        return;
    }
    let Some(group) = gpu.fft.as_ref() else { return };
    let Some(pipelines) = ids.fft.and_then(|ids| {
        let p: Option<Vec<_>> = ids.iter().map(|id| cache.get_compute_pipeline(*id)).collect();
        p
    }) else {
        return;
    };
    let Some(image_ids) = state.images else { return };
    let (Some(disp), Some(prev)) = (images.get(image_ids.displacement), images.get(image_ids.prev_displacement)) else { return };
    // Last frame's displacement (the levels a vertex reads), for the motion vectors: what was drawn, so an
    // amortised cascade that is not re-evaluated this frame correctly has no motion.
    let n = state.fft.n;
    if disp.texture.width() != n || prev.texture.width() != n {
        return;
    }
    let copy_displacement = |ctx: &mut RenderContext| {
        for mip_level in 0..state.displacement_levels.clamp(1, disp.texture.mip_level_count().min(prev.texture.mip_level_count())) {
            let side = (n >> mip_level).max(1);
            let extent = Extent3d { width: side, height: side, depth_or_array_layers: MAX_CASCADES as u32 };
            let of = |t| TexelCopyTextureInfo { texture: t, mip_level, origin: Origin3d::ZERO, aspect: TextureAspect::All };
            ctx.command_encoder().copy_texture_to_texture(of(&disp.texture), of(&prev.texture), extent);
        }
    };
    // After a frame without FFT (the gate idled it) `prev` would be older than a frame: copy after
    // the FFT and its mips instead, so the first frame back has no wave motion rather than a too-long one.
    if state.fft_copy_before {
        copy_displacement(&mut ctx);
    }
    FFT_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let cascades = state.fft.count;
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_fft"), timestamp_writes: None });
    let span = diagnostics.pass_span(&mut pass, "water_fft");
    if cascades > 0 {
        pass.set_bind_group(0, group, &[]);
        for pipeline in &pipelines {
            pass.set_pipeline(pipeline);
            pass.dispatch_workgroups(n, cascades, 1);
        }
    }
    span.end(&mut pass);
    drop(pass);
    // The whitecaps, from the waves just made.
    if let Some((group, pipeline)) = gpu.whitecaps.as_ref().zip(ids.whitecaps.and_then(|id| cache.get_compute_pipeline(id))) {
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_whitecaps"), timestamp_writes: None });
        let span = diagnostics.pass_span(&mut pass, "water_whitecaps");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        let groups = crate::whitecaps::WHITECAP_PX.div_ceil(8);
        pass.dispatch_workgroups(groups, groups, 1);
        span.end(&mut pass);
    }
    // Mip chains of the slopes, the displacement and the whitecaps (level k from k−1).
    if let Some(mips) = ids.mips.and_then(|id| cache.get_compute_pipeline(id)) {
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_mips"), timestamp_writes: None });
        let span = diagnostics.pass_span(&mut pass, "water_mips");
        pass.set_pipeline(mips);
        for (group, size) in &gpu.mips {
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(size[0], size[1], size[2]);
        }
        span.end(&mut pass);
    }
    if !state.fft_copy_before {
        copy_displacement(&mut ctx);
    }
}

fn snapshot_pass(
    view: ViewQuery<(&WaterViewBindings, &ExtractedCamera, Option<&MainPassResolutionOverride>, &ViewDepthStencilTexture, &ViewUniformOffset)>,
    state: Res<WaterRender>,
    ids: Res<WaterPipelineIds>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
) {
    let (bindings, camera, resolution, view_depth, offset) = view.into_inner();
    // The gate's probe first: the SSPR and velocity passes read the arguments it writes.
    if let Some(g) = bindings.gate.as_ref() {
        gate_probe(&mut ctx, g, view_depth, offset, camera, resolution);
    }
    let Some(image_ids) = state.images else { return };
    let (Some(color), Some(depth)) = (images.get(image_ids.snapshot_color), images.get(image_ids.snapshot_depth)) else { return };
    let Some(pipeline) = ids.snapshot.get(&bindings.samples).and_then(|id| cache.get_render_pipeline(*id)) else { return };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    #[allow(clippy::default_trait_access)]
    let load = if camera.viewport.is_none() {
        LoadOp::Clear(Default::default())
    } else {
        LoadOp::Load
    };
    let attach = |view| Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations { load, store: StoreOp::Store } });
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("water_snapshot"),
        color_attachments: &[attach(&color.texture_view), attach(&depth.texture_view)],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "water_snapshot");
    if let Some(v) = Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution) {
        // Within the targets: sized from the render world's report (`water.targets.render_resolution`),
        // they lag a resolution change by a frame or two, and a viewport past the attachment is invalid.
        let Some((at, size)) = fit_viewport(v.physical_position, v.physical_size, UVec2::new(color.texture.width(), color.texture.height())) else {
            span.end(&mut pass);
            return;
        };
        #[allow(clippy::cast_precision_loss)]
        pass.set_viewport(at.x as f32, at.y as f32, size.x as f32, size.y as f32, v.depth.start, v.depth.end);
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bindings.snapshot, &[]);
    match &bindings.gate {
        Some(g) => pass.draw_indirect(&g.args, GATE_ARGS_SNAPSHOT),
        None => pass.draw(0..3, 0..1),
    }
    span.end(&mut pass);
}

/// The part of the viewport at `at` of `size` inside an attachment of `dims` (`None`: nothing).
pub(crate) fn fit_viewport(at: UVec2, size: UVec2, dims: UVec2) -> Option<(UVec2, UVec2)> {
    let end = (at + size).min(dims);
    (end.x > at.x && end.y > at.y).then(|| (at, end - at))
}

/// The gate's probe (CW-10a, `water_gate.wesl`): the view's water boxes depth-tested against its
/// depth after the opaque pass in an occlusion query, the query resolved on the GPU and turned into
/// the indirect arguments of the snapshot, SSPR and velocity passes. GPU-timed as `water_gate`.
fn gate_probe(ctx: &mut RenderContext, g: &GateBindings, depth: &ViewDepthStencilTexture, offset: &ViewUniformOffset, camera: &ExtractedCamera, resolution: Option<&MainPassResolutionOverride>) {
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("water_gate"),
        color_attachments: &[],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: Some(&g.query),
        multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "water_gate");
    if let Some(v) = Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution) {
        #[allow(clippy::cast_precision_loss)]
        pass.set_viewport(v.physical_position.x as f32, v.physical_position.y as f32, v.physical_size.x as f32, v.physical_size.y as f32, v.depth.start, v.depth.end);
    }
    pass.set_pipeline(&g.probe);
    pass.set_bind_group(0, &g.probe_group, &[offset.offset]);
    pass.begin_occlusion_query(0);
    pass.draw(0..GATE_STRIP, 0..g.boxes);
    pass.end_occlusion_query();
    span.end(&mut pass);
    drop(pass);
    let encoder = ctx.command_encoder();
    encoder.resolve_query_set(&g.query, 0..1, &g.resolve, 0);
    let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("water_gate_args"), timestamp_writes: None });
    pass.set_pipeline(&g.args_pipeline);
    pass.set_bind_group(0, &g.args_group, &[]);
    pass.dispatch_workgroups(1, 1, 1);
}

#[allow(clippy::type_complexity)]
fn velocity_pass(
    view: ViewQuery<(&WaterViewBindings, &ExtractedCamera, Option<&MainPassResolutionOverride>, Option<&ViewPrepassTextures>, &ViewDepthStencilTexture)>,
    state: Res<WaterRender>,
    passes: Res<crate::WaterPassSettings>,
    ids: Res<WaterPipelineIds>,
    cache: Res<PipelineCache>,
    gpu: Res<WaterGpu>,
    mut ctx: RenderContext,
) {
    let (bindings, camera, resolution, prepass, depth) = view.into_inner();
    if !state.clipmap {
        return;
    }
    let Some(grid) = gpu.velocity_grid.as_ref() else { return };
    let Some(motion) = prepass.and_then(|p| p.motion_vectors.as_ref()) else { return };
    let pipeline = |z: bool| ids.velocity.get(&(bindings.samples, z)).and_then(|id| cache.get_render_pipeline(*id));
    // The hardware depth test (`water.velocity.depth_test`): the view's depth read-only, which the
    // bind group also samples (WebGPU allows a read-only depth attachment to be bound as a texture
    // in the same pass); the plain pipeline while the tested one compiles or with the switch off.
    let tested = passes.velocity_depth_test.then(|| pipeline(true).zip(depth.attachment.depth_stencil_views().depth_only_view())).flatten();
    let (pipeline, depth_stencil_attachment) = match tested {
        Some((p, view)) => (p, Some(RenderPassDepthStencilAttachment { view, depth_ops: None, stencil_ops: None })),
        None => match pipeline(false) {
            Some(p) => (p, None),
            None => return,
        },
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rings = state.params.clip.z as u32;
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("water_velocity"),
        color_attachments: &[Some(motion.get_attachment())],
        depth_stencil_attachment,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "water_velocity");
    if let Some(v) = Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution) {
        #[allow(clippy::cast_precision_loss)]
        pass.set_viewport(v.physical_position.x as f32, v.physical_position.y as f32, v.physical_size.x as f32, v.physical_size.y as f32, v.depth.start, v.depth.end);
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bindings.velocity, &[]);
    pass.set_index_buffer(*grid.indices.slice(..), IndexFormat::Uint32);
    if let Some(g) = &bindings.gate {
        pass.draw_indexed_indirect(&g.args, GATE_ARGS_VELOCITY);
        pass.draw_indexed_indirect(&g.args, GATE_ARGS_VELOCITY_MIDDLE);
    } else {
        pass.draw_indexed(0..grid.ring, 0, 0..rings);
        pass.draw_indexed(grid.ring..grid.ring + grid.middle, 0, 0..1);
    }
    span.end(&mut pass);
}

// -- underwater post (U3) ---------------------------------------------------------------

/// One underwater view's post this frame: its bind group and pipeline, and on a camera split by a
/// wavy surface the waterline grid's draw (U4a). Present only while the camera is under or split
/// and the post is on (`medium.rs` `post_on`, which removes it with the [`UnderwaterUniform`]), so
/// [`underwater_pass`] runs for no other view.
#[derive(Component)]
pub(crate) struct UnderwaterBindings {
    group: BindGroup,
    /// Without and with the shafts volume (U6c: `SHAFTS`; the plain one where it is not queued).
    pipeline: [CachedRenderPipelineId; 2],
    grid: Option<GridDraw>,
    /// The replace path (U4b) when the view takes it: its bind group is made in the pass (the live
    /// colour is `post_process_write`'s source); without a snapshot the pass falls back to the blend.
    replace: Option<ReplaceDraw>,
    /// The medium uniform and the waterline grid of a split view (U4a), the lens drops' mask
    /// (W-LENS2); `None` when the whole view is under (no line).
    line: Option<(Buffer, TextureView)>,
    /// The caustics from below (U5d): group 1 and the view's lights offset; `Some` exactly when
    /// `pipeline` (and the replace draw's) is the `CAUSTICS` variant.
    caustics: Option<(BindGroup, u32)>,
}

impl UnderwaterBindings {
    /// The medium uniform and waterline grid the lens drops are masked by, on a split view.
    pub(crate) fn line_mask(&self) -> Option<(&Buffer, &TextureView)> {
        self.line.as_ref().map(|(b, t)| (b, t))
    }
}

/// What the replace pass (U4b) binds besides the frame's textures: its pipeline, the medium
/// uniform, the waterline grid and its sampler.
struct ReplaceDraw {
    /// Without and with the shafts volume (U6c), as [`UnderwaterBindings::pipeline`].
    pipeline: [CachedRenderPipelineId; 2],
    medium: Buffer,
    grid: TextureView,
    sampler: Sampler,
}

/// The waterline grid's draw (U4a): its pipeline, bind group and target.
struct GridDraw {
    pipeline: CachedRenderPipelineId,
    group: BindGroup,
    target: TextureView,
}

/// The post's bind group layout (`water_underwater.wesl` group 0): view, medium, depth (single-sample
/// or multisampled), the waterline grid (U4a) and its bilinear sampler.
pub(crate) fn underwater_layout(ms: bool) -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "water_underwater",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<ViewUniform>(true),
                uniform_buffer::<UnderwaterUniform>(false),
                if ms { texture_depth_2d_multisampled() } else { texture_depth_2d() },
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    )
}

/// The replace pass's bind group layout (`water_underwater.wesl` with `REPLACE`, U4b): the
/// single-sample post's entries, then the live colour (filterable: U4c's refraction samples it), the snapshot's colour and depth
/// (`R32Float`, unfilterable) and its draw arguments (read-only storage).
pub(crate) fn underwater_replace_layout() -> BindGroupLayoutDescriptor {
    let unfiltered = TextureSampleType::Float { filterable: false };
    BindGroupLayoutDescriptor::new(
        "water_underwater_replace",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<ViewUniform>(true),
                uniform_buffer::<UnderwaterUniform>(false),
                texture_depth_2d(),
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                // The live colour, filtered: the meniscus refraction (U4c) reads it between pixels.
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(unfiltered),
                texture_2d(unfiltered),
                storage_buffer_read_only_sized(false, None),
            ),
        ),
    )
}

/// The waterline grid's bind group layout (`water_waterline.wesl` group 0): view, the passes' params,
/// the medium, the cascades + sampler, the shore field + sampler, the bed slope.
pub(crate) fn waterline_layout() -> BindGroupLayoutDescriptor {
    let filtered = TextureSampleType::Float { filterable: true };
    BindGroupLayoutDescriptor::new(
        "water_waterline",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<ViewUniform>(true),
                uniform_buffer::<WaterParams>(false),
                uniform_buffer::<UnderwaterUniform>(false),
                texture_2d_array(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d(filtered),
                sampler(SamplerBindingType::Filtering),
                // The bed slope (W-GERSTNER-DEPTH), sampled with the shore sampler.
                texture_2d(filtered),
                // The water level map's channels A and B (M4): `textureLoad`, unfiltered.
                texture_2d_array(TextureSampleType::Float { filterable: false }),
                texture_2d_array(TextureSampleType::Float { filterable: false }),
            ),
        ),
    )
}

/// The waterline grid's texture format (water-underwater.md U4a "Grid"): half floats are most
/// precise near the line (s ≈ 0), and `R16Float` is a render attachment on every adapter (a storage
/// texture only with an optional feature, so the grid is a fragment pass, not a compute dispatch).
pub(crate) const GRID_FORMAT: TextureFormat = TextureFormat::R16Float; // tunables: const (format: texture format)

/// Dual-source blending lets the post multiply the scene by a per-channel transmittance (as Bevy's
/// `render_sky`); without it the mean transmittance goes in alpha.
fn dual_source(device: &RenderDevice) -> bool {
    device.features().contains(WgpuFeatures::DUAL_SOURCE_BLENDING)
}

impl WaterPipelines {
    /// The post: a fullscreen triangle over the view target, `colour = inscatter + scene × T`.
    /// With `caustics`, the caustics from below (U5d: `CAUSTICS`, group 1); with `shafts`, the shafts
    /// volume (U6c: `SHAFTS`, the next group).
    fn underwater_descriptor(&self, samples: u32, format: TextureFormat, dual: bool, (caustics, shafts): (bool, bool)) -> RenderPipelineDescriptor {
        let ms = samples > 1;
        let mut shader_defs = Vec::new();
        if ms {
            shader_defs.push("MULTISAMPLED".into());
        }
        if dual {
            shader_defs.push("DUAL_SOURCE_BLENDING".into());
        }
        let mut layout = vec![self.underwater[usize::from(ms)].clone()];
        self.post_variants(&mut shader_defs, &mut layout, caustics, shafts);
        let dst_factor = if dual { BlendFactor::Src1 } else { BlendFactor::SrcAlpha };
        RenderPipelineDescriptor {
            label: Some(format!("water_underwater_{samples}").into()),
            layout,
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.underwater_shader.clone(),
                shader_defs,
                entry_point: Some("underwater".into()),
                targets: vec![Some(ColorTargetState {
                    format,
                    blend: Some(BlendState {
                        color: BlendComponent { src_factor: BlendFactor::One, dst_factor, operation: BlendOperation::Add },
                        alpha: BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add },
                    }),
                    write_mask: ColorWrites::ALL,
                })],
                ..FragmentState::default()
            }),
            multisample: MultisampleState { count: samples, ..MultisampleState::default() },
            ..RenderPipelineDescriptor::default()
        }
    }
}

impl WaterPipelines {
    /// The post's optional groups after group 0, in order: the caustics from below (`CAUSTICS`) and
    /// the shafts volume (`SHAFTS`, group 1 alone, group 2 beside the caustics; `underwater_pass`
    /// binds it at `1 + caustics`).
    fn post_variants(&self, shader_defs: &mut Vec<ShaderDefVal>, layout: &mut Vec<BindGroupLayoutDescriptor>, caustics: bool, shafts: bool) {
        if caustics {
            shader_defs.push("CAUSTICS".into());
            layout.push(self.underwater_caustics.clone());
        }
        if shafts {
            shader_defs.push("SHAFTS".into());
            layout.push(self.underwater_shafts.clone());
        }
    }

    /// The replace pass (U4b): a fullscreen triangle writing every pixel of the
    /// `post_process_write` destination, no blending, single-sample.
    /// With `caustics`, the caustics from below (U5d: `CAUSTICS`, group 1); with `shafts`, the shafts
    /// volume (U6c: `SHAFTS`, the next group).
    fn underwater_replace_descriptor(&self, format: TextureFormat, (caustics, shafts): (bool, bool)) -> RenderPipelineDescriptor {
        let mut shader_defs = vec!["REPLACE".into()];
        let mut layout = vec![self.underwater_replace.clone()];
        self.post_variants(&mut shader_defs, &mut layout, caustics, shafts);
        RenderPipelineDescriptor {
            label: Some("water_underwater_replace".into()),
            layout,
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.underwater_shader.clone(),
                shader_defs,
                entry_point: Some("underwater_replace".into()),
                targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }

    /// The waterline grid (U4a): a fullscreen triangle over the `R16Float` grid, no blending.
    fn waterline_descriptor(&self) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("water_waterline".into()),
            layout: vec![self.waterline.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.waterline_shader.clone(),
                entry_point: Some("waterline_grid".into()),
                targets: vec![Some(ColorTargetState { format: GRID_FORMAT, blend: None, write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }
}

/// The post's pipeline per (samples, target format) of the views under water, and the
/// single-sample HDR one at startup (warm-up: diving never waits for a compile); the waterline
/// grid's at startup too; the replace pass (U4b) per single-sample target format, HDR warmed too.
/// Each with and without the caustics from below (U5d) and the shafts volume (U6c), so a switch never
/// waits for a compile.
fn queue_underwater(
    views: Query<(&Msaa, &ViewTarget), With<UnderwaterUniform>>,
    pipelines: Option<Res<WaterPipelines>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    mut ids: ResMut<WaterPipelineIds>,
) {
    let Some(p) = pipelines else { return };
    let dual = dual_source(&device);
    let warm = std::iter::once((1, TextureFormat::Rgba16Float));
    for (samples, format) in views.iter().map(|(msaa, target)| (msaa.samples(), target.main_texture_format())).chain(warm) {
        for v @ (caustics, shafts) in [(false, false), (true, false), (false, true), (true, true)] {
            ids.underwater.entry((samples, format, caustics, shafts)).or_insert_with(|| cache.queue_render_pipeline(p.underwater_descriptor(samples, format, dual, v)));
            if samples == 1 {
                ids.underwater_replace.entry((format, caustics, shafts)).or_insert_with(|| cache.queue_render_pipeline(p.underwater_replace_descriptor(format, v)));
            }
        }
    }
    if ids.waterline.is_none() {
        ids.waterline = Some(cache.queue_render_pipeline(p.waterline_descriptor()));
    }
}

/// The view's waterline grid texture, `(w, h)` texels (re-made when the size changes).
fn grid_view(device: &RenderDevice, grids: &mut HashMap<Entity, ((u32, u32), TextureView)>, entity: Entity, dims: (u32, u32)) -> TextureView {
    if let Some((d, view)) = grids.get(&entity)
        && *d == dims
    {
        return view.clone();
    }
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("water_waterline_grid"),
        size: Extent3d { width: dims.0, height: dims.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: GRID_FORMAT,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&TextureViewDescriptor::default());
    grids.insert(entity, (dims, view.clone()));
    view
}

/// The post's uniform and bind group on each view under or split by the water; on a split view
/// over waves (`UnderwaterUniform::uses_grid`) also the waterline grid's draw (U4a), from the
/// passes' params (the ocean's: `WaterRender::params`) and the shared wave, shore and bed images.
/// A split view whose grid cannot draw yet (pipeline compiling, images loading) gets no post.
/// The caustics from below (U5d) join where they apply and every input is ready (their pipelines
/// compiled, the view's snapshot bindings, lights and shadow maps), else the post runs without.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_underwater(
    mut commands: Commands,
    views: Query<UnderwaterPrepareItem>,
    pipelines: Option<Res<WaterPipelines>>,
    ids: Res<WaterPipelineIds>,
    (cache, state, images): (Res<PipelineCache>, Res<WaterRender>, Res<RenderAssets<GpuImage>>),
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    view_uniforms: Res<ViewUniforms>,
    mut gpu: ResMut<WaterGpu>,
    below: crate::caustics_below::BelowInputs,
) {
    let Some(p) = pipelines else { return };
    let gpu = &mut *gpu;
    let grid_sampler = gpu
        .grid_sampler
        .get_or_insert_with(|| device.create_sampler(&SamplerDescriptor { label: Some("water_waterline_grid"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..SamplerDescriptor::default() }))
        .clone();
    gpu.snapshot_always.get_or_insert_with(|| {
        let always: Vec<u8> = [3u32, 1, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
        device.create_buffer_with_data(&BufferInitDescriptor { label: Some("water_snapshot_always"), contents: &always, usage: BufferUsages::STORAGE })
    });
    let mut seen = Vec::new();
    // The passes' params, uploaded once for the views that read them (grid, caustics).
    let mut params: Option<UniformBuffer<WaterParams>> = None;
    for (entity, uniform, target, depth, msaa, view, camera, (caustics, water_view, lights_offset, shadows)) in &views {
        let samples = msaa.samples();
        let format = target.main_texture_format();
        let pipeline = ids.underwater.get(&(samples, format, false, false)).copied();
        let (Some(pipeline), Some(depth_view), Some(view_binding)) = (pipeline, depth.attachment.depth_stencil_views().depth_only_view(), view_uniforms.uniforms.binding()) else {
            commands.entity(entity).remove::<UnderwaterBindings>();
            continue;
        };
        #[allow(clippy::cast_precision_loss)]
        let aspect = view.viewport.z as f32 / view.viewport.w.max(1) as f32;
        let (uniform, dims) = uniform.with_grid(aspect);
        let mut buffer = UniformBuffer::from(uniform);
        buffer.write_buffer(&device, &queue);
        let Some(binding) = buffer.binding() else { continue };
        seen.push(entity);
        let target_view = grid_view(&device, &mut gpu.grids, entity, dims);
        let grid = if uniform.uses_grid() {
            let ready = ids.waterline.filter(|id| cache.get_render_pipeline(*id).is_some());
            let textures = state.images.filter(|_| state.active).and_then(|i| Some((images.get(i.displacement)?, images.get(i.shore)?, images.get(i.shore_bed)?, images.get(i.level_map_a)?, images.get(i.level_map_b)?)));
            let (Some(grid_pipeline), Some((disp, shore, bed, map_a, map_b))) = (ready, textures) else {
                commands.entity(entity).remove::<UnderwaterBindings>();
                continue;
            };
            let Some(params_binding) = passes_params(&mut params, &state, &device, &queue) else { continue };
            let group = device.create_bind_group(
                "water_waterline",
                &cache.get_bind_group_layout(&p.waterline),
                &BindGroupEntries::sequential((view_binding.clone(), params_binding, binding.clone(), &disp.texture_view, &disp.sampler, &shore.texture_view, &shore.sampler, &bed.texture_view, &map_a.texture_view, &map_b.texture_view)),
            );
            Some(GridDraw { pipeline: grid_pipeline, group, target: target_view.clone() })
        } else {
            None
        };
        // The replace path (U4b "Source"): a split view, single-sample, drawing the whole target (no
        // camera sub-viewport: the destination outside it would lose another camera's pixels).
        let replaces = samples == 1 && uniform.line.x != crate::LINE_WHOLE && camera.viewport.is_none();
        // The caustics from below (U5d): both pipelines this view may take compiled, then group 1.
        let compiled = |id: Option<&CachedRenderPipelineId>| id.is_some_and(|id| cache.get_render_pipeline(*id).is_some());
        let caustics_ready = compiled(ids.underwater.get(&(samples, format, true, false))) && (!replaces || compiled(ids.underwater_replace.get(&(format, true, false))));
        let caustics = caustics
            .zip(water_view)
            .zip(lights_offset.zip(shadows))
            .zip(state.images)
            .filter(|(((c, _), _), _)| caustics_ready && c.applies(&state.params))
            .and_then(|(((c, w), (offset, shadows)), i)| {
                let args = w.gate.as_ref().map(|g| &g.args).or(gpu.snapshot_always.as_ref())?;
                let params = passes_params(&mut params, &state, &device, &queue)?;
                let group = below.group((&device, &queue, &cache), &p.underwater_caustics, c, params, (i.caustics, i.slopes, i.snapshot_depth), shadows, args)?;
                Some((group, offset.offset))
            });
        let with = caustics.is_some();
        let pipeline = if with { ids.underwater.get(&(samples, format, true, false)).copied().unwrap_or(pipeline) } else { pipeline };
        // U6c: beside each, its `SHAFTS` variant; the pass takes it on a view the volume ran for
        // (`ShaftsBindings`, made in the same prepare set) once compiled.
        let pipeline = [pipeline, ids.underwater.get(&(samples, format, with, true)).copied().unwrap_or(pipeline)];
        let replace = replaces
            .then(|| {
                let plain = ids.underwater_replace.get(&(format, with, false)).copied()?;
                Some([plain, ids.underwater_replace.get(&(format, with, true)).copied().unwrap_or(plain)])
            })
            .flatten()
            .zip(buffer.buffer().cloned())
            .map(|(pipeline, medium)| ReplaceDraw { pipeline, medium, grid: target_view.clone(), sampler: grid_sampler.clone() });
        let line = (uniform.line.x != crate::LINE_WHOLE).then(|| buffer.buffer().cloned().map(|b| (b, target_view.clone()))).flatten();
        let group = device.create_bind_group(
            "water_underwater",
            &cache.get_bind_group_layout(&p.underwater[usize::from(samples > 1)]),
            &BindGroupEntries::sequential((view_binding, binding, depth_view, &target_view, &grid_sampler)),
        );
        commands.entity(entity).insert(UnderwaterBindings { group, pipeline, grid, replace, line, caustics });
    }
    gpu.grids.retain(|e, _| seen.contains(e));
}

/// What [`prepare_underwater`] reads of a view.
type UnderwaterPrepareItem = (Entity, &'static UnderwaterUniform, &'static ViewTarget, &'static ViewDepthStencilTexture, &'static Msaa, &'static ExtractedView, &'static ExtractedCamera, UnderwaterCausticsItem);

/// What [`prepare_underwater`] reads of a view for the caustics from below (U5d).
type UnderwaterCausticsItem = (Option<&'static crate::UnderwaterCaustics>, Option<&'static WaterViewBindings>, Option<&'static ViewLightsUniformOffset>, Option<&'static ViewShadowBindings>);

/// The passes' params (`WaterRender::params`) as a uniform binding, uploaded on first use this frame.
fn passes_params<'a>(params: &'a mut Option<UniformBuffer<WaterParams>>, state: &WaterRender, device: &RenderDevice, queue: &RenderQueue) -> Option<bevy_render::render_resource::BindingResource<'a>> {
    let buffer = params.get_or_insert_with(|| {
        let mut b = UniformBuffer::from(state.params);
        b.write_buffer(device, queue);
        b
    });
    buffer.binding()
}

/// What the underwater pass reads of its view.
type UnderwaterViewItem<'a> = (
    &'a UnderwaterBindings,
    &'a ViewTarget,
    &'a ExtractedCamera,
    Option<&'a MainPassResolutionOverride>,
    &'a ViewUniformOffset,
    &'a ViewDepthStencilTexture,
    Option<&'a WaterViewBindings>,
    Option<&'a crate::shafts::ShaftsBindings>,
);

/// The underwater post (U3; `water_underwater.wesl`): spectral Beer-Lambert extinction and
/// in-scatter by depth, blended onto the view's target: over the whole view under the water, below
/// the waterline on a split view (U4a), whose grid is drawn first (GPU-timed as `water_waterline`).
/// On a single-sample split view whose snapshot ran (U4b) it replaces the target instead
/// (`post_process_write`), fogging below-line pixels from the snapshot where nothing nearer was drawn.
/// Runs only on a view with [`UnderwaterBindings`]; GPU-timed as `water_underwater`.
#[allow(clippy::too_many_arguments)]
fn underwater_pass(
    view: ViewQuery<UnderwaterViewItem>,
    cache: Res<PipelineCache>,
    pipelines: Option<Res<WaterPipelines>>,
    (state, ids, images): (Res<WaterRender>, Res<WaterPipelineIds>, Res<RenderAssets<GpuImage>>),
    view_uniforms: Res<ViewUniforms>,
    gpu: Res<WaterGpu>,
    mut ctx: RenderContext,
) {
    let (bindings, target, camera, resolution, offset, depth, water_view, shafts) = view.into_inner();
    // U6c: the `SHAFTS` variant of a path's pipeline where the volume ran for this view and that
    // variant is compiled (else the plain one: the post's analytic term, as before the volume).
    let pick = |ids: [CachedRenderPipelineId; 2]| {
        let with = shafts.is_some() && ids[1] != ids[0] && cache.get_render_pipeline(ids[1]).is_some();
        (ids[usize::from(with)], with)
    };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    if let Some(grid) = &bindings.grid {
        let Some(grid_pipeline) = cache.get_render_pipeline(grid.pipeline) else { return };
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("water_waterline"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &grid.target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(wgpu::Color::BLACK), store: StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let span = diagnostics.pass_span(&mut pass, "water_waterline");
        pass.set_pipeline(grid_pipeline);
        pass.set_bind_group(0, &grid.group, &[offset.offset]);
        pass.draw(0..3, 0..1);
        span.end(&mut pass);
    }
    // The replace path (U4b): only where this view's snapshot pass ran (its bindings, the snapshot
    // images and pipeline: `snapshot_pass`'s own conditions); the gate's arguments say whether it
    // drew this frame, a view without a gate always draws it.
    let snapshot = state.images.and_then(|i| Some((images.get(i.snapshot_color)?, images.get(i.snapshot_depth)?)));
    let replace = bindings.replace.as_ref().zip(water_view).zip(snapshot).zip(pipelines).and_then(|(((r, w), (colour, snap_depth)), p)| {
        ids.snapshot.get(&w.samples).and_then(|id| cache.get_render_pipeline(*id))?;
        let args = w.gate.as_ref().map(|g| &g.args).or(gpu.snapshot_always.as_ref())?;
        let (id, with) = pick(r.pipeline);
        Some(((cache.get_render_pipeline(id)?, with), r, args, colour, snap_depth, p, view_uniforms.uniforms.binding()?, depth.attachment.depth_stencil_views().depth_only_view()?))
    });
    let ((pipeline, with_shafts), group, attachment) = if let Some((pipeline, r, args, colour, snap_depth, p, view_binding, depth_view)) = replace {
        let post = target.post_process_write();
        let group = ctx.render_device().create_bind_group(
            "water_underwater_replace",
            &cache.get_bind_group_layout(&p.underwater_replace),
            &BindGroupEntries::sequential((
                view_binding,
                r.medium.as_entire_binding(),
                depth_view,
                &r.grid,
                &r.sampler,
                post.source,
                &colour.texture_view,
                &snap_depth.texture_view,
                args.as_entire_binding(),
            )),
        );
        #[allow(clippy::default_trait_access)]
        let ops = Operations { load: LoadOp::Clear(Default::default()), store: StoreOp::Store };
        (pipeline, group, RenderPassColorAttachment { view: post.destination, depth_slice: None, resolve_target: None, ops })
    } else {
        // The blend path.
        let (id, with) = pick(bindings.pipeline);
        let Some(pipeline) = cache.get_render_pipeline(id) else { return };
        ((pipeline, with), bindings.group.clone(), target.get_color_attachment())
    };
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("water_underwater"),
        color_attachments: &[Some(attachment)],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "water_underwater");
    if let Some(v) = Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution) {
        #[allow(clippy::cast_precision_loss)]
        pass.set_viewport(v.physical_position.x as f32, v.physical_position.y as f32, v.physical_size.x as f32, v.physical_size.y as f32, v.depth.start, v.depth.end);
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[offset.offset]);
    if let Some((caustics, lights_offset)) = &bindings.caustics {
        pass.set_bind_group(1, caustics, &[*lights_offset]);
    }
    // U6c: the shafts volume, the group after the caustics' (`post_variants`).
    if let Some(s) = shafts.filter(|_| with_shafts) {
        pass.set_bind_group(1 + u32::from(bindings.caustics.is_some()), &s.post, &[]);
    }
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}

/// FFT dispatches so far (diagnostics; the golden waits for the pipelines to compile).
pub(crate) static FFT_FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
