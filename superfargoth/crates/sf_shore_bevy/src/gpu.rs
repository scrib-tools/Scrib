//! The GPU solver's resources and encode on raw `wgpu`, shared by the render world (`render.rs`) and the headless GPU
//! tests (`gpu_tests.rs`). A port of Swash `src/sim/Water.ts:159-215,341-452` and `src/gpu/textures.ts` at `339d120`
//! (MIT; synced from `3ff9796` 2026-12-19); bindings and layouts follow `shore-sim.md` "S1b design" decisions 3-5.
//!
//! Textures are raw `wgpu` textures (not `Image`s, decision "Textures"): `state` and `load` ping-pong `rgba32float` /
//! `r32float`; `sandHeight` (r32float static bed), `solids` (rgba16float) and `seepage` (r32float 1x1 zero) are uploaded
//! once and bound when the sand solver is off (`sand.rs` supplies the live height and seepage when it runs, S4a).
//! `params` and `swells` hold one slot per substep at the dynamic uniform offset alignment; `impulses` and `sources`
//! are bound zero with count 0. The ledger is the caller's 32 B storage buffer (the render world's `ShaderBuffer` asset,
//! the test's own buffer); its words 4..7 are cleared before the pass (`Water.ts:397`).

use std::num::NonZeroU64;

use bevy_render::render_resource::binding_types::{
    sampler, storage_buffer_sized, texture_2d, texture_storage_2d, uniform_buffer_sized,
};
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, SamplerBindingType, ShaderStages, StorageTextureAccess, TextureFormat,
    TextureSampleType,
};
use sf_shore::params::{IMPULSES_SIZE, MAX_SUBSTEPS, SOURCES_SIZE, SWELL_PARAMS_SIZE, WATER_PARAMS_SIZE};
use sf_shore::{FramePlan, RimTargets, ShoreSetup};

/// The three compute pipelines of the water pass (`water.wgsl`: `prepare`, `momentum`, `continuity`).
pub struct SolverPipelines<'a> {
    pub prepare: &'a wgpu::ComputePipeline,
    pub momentum: &'a wgpu::ComputePipeline,
    pub continuity: &'a wgpu::ComputePipeline,
}

/// The solver's explicit bind group layouts (`shore-sim.md` decision 4; bindings as `water.wgsl:55-74`).
pub struct SolverLayouts {
    pub prepare: wgpu::BindGroupLayout,
    pub momentum: wgpu::BindGroupLayout,
    pub continuity: wgpu::BindGroupLayout,
}

fn unfiltered() -> TextureSampleType {
    TextureSampleType::Float { filterable: false }
}

pub(crate) fn filtered() -> TextureSampleType {
    TextureSampleType::Float { filterable: true }
}

/// `prepare` layout: {0 P, 1 S0 unfilterable, 2 S1 rgba32float w, 3 sandHeight filterable, 4 solids unfilterable,
/// 5 loadOut r32float w, 6 sampler Filtering, 7 I, 8 loadIn unfilterable, 10 seepage filterable, 11 Q, 12 ledger rw}.
#[must_use]
pub fn prepare_layout() -> BindGroupLayoutDescriptor {
    let dynamic = |size: usize| uniform_buffer_sized(true, Some(NonZeroU64::new(size as u64).expect("size nonzero")));
    let fixed = |size: usize| uniform_buffer_sized(false, Some(NonZeroU64::new(size as u64).expect("size nonzero")));
    BindGroupLayoutDescriptor::new(
        "shore_water_prepare",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, dynamic(WATER_PARAMS_SIZE)),
                (1, texture_2d(unfiltered())),
                (2, texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly)),
                (3, texture_2d(filtered())),
                (4, texture_2d(unfiltered())),
                (5, texture_storage_2d(TextureFormat::R32Float, StorageTextureAccess::WriteOnly)),
                (6, sampler(SamplerBindingType::Filtering)),
                (7, fixed(IMPULSES_SIZE)),
                (8, texture_2d(unfiltered())),
                (9, dynamic(SWELL_PARAMS_SIZE)),
                (10, texture_2d(filtered())),
                (11, fixed(SOURCES_SIZE)),
                (12, storage_buffer_sized(false, None)),
            ),
        ),
    )
}

/// `momentum` layout: {0 P, 1 S0, 2 S1, 8 loadIn} (`shore-sim.md` decision 4).
#[must_use]
pub fn momentum_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_water_momentum",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer_sized(true, Some(NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero")))),
                (1, texture_2d(unfiltered())),
                (2, texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly)),
                (8, texture_2d(unfiltered())),
            ),
        ),
    )
}

/// `continuity` layout: {0 P, 1 S0, 2 S1, 9 U, 13 rimTargets} (`shore-sim.md` decision 4; J3 adds the targets).
#[must_use]
pub fn continuity_layout() -> BindGroupLayoutDescriptor {
    let dynamic = |size: usize| uniform_buffer_sized(true, Some(NonZeroU64::new(size as u64).expect("size nonzero")));
    BindGroupLayoutDescriptor::new(
        "shore_water_continuity",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, dynamic(WATER_PARAMS_SIZE)),
                (1, texture_2d(unfiltered())),
                (2, texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly)),
                (9, dynamic(SWELL_PARAMS_SIZE)),
                (13, texture_2d(unfiltered())),
            ),
        ),
    )
}

pub(crate) fn raw_layout(device: &wgpu::Device, desc: &BindGroupLayoutDescriptor) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &desc.entries })
}

pub(crate) fn tex_bind(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::TextureView(v)
}

fn p_dyn_bind(p: &wgpu::Buffer, size: NonZeroU64) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: p, offset: 0, size: Some(size) })
}

pub(crate) fn make_bind_group(device: &wgpu::Device, label: &'static str, layout: &wgpu::BindGroupLayout, list: Vec<(u32, wgpu::BindingResource<'_>)>) -> wgpu::BindGroup {
    let entries: Vec<wgpu::BindGroupEntry<'_>> = list.into_iter().map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries: &entries })
}

/// The surf pass's compute pipelines (`shore_surf.wesl`: damp, compose, spread, faces, foam, raft, reduce).
pub struct SurfPipelines<'a> {
    pub damp: &'a wgpu::ComputePipeline,
    pub compose: &'a wgpu::ComputePipeline,
    pub spread: &'a wgpu::ComputePipeline,
    pub faces: &'a wgpu::ComputePipeline,
    pub foam: &'a wgpu::ComputePipeline,
    pub raft: &'a wgpu::ComputePipeline,
    pub reduce: &'a wgpu::ComputePipeline,
    /// B1: the flow mip reduction (`shore_surf_flow_reduce.wesl` `reduce_flow`).
    pub reduce_flow: &'a wgpu::ComputePipeline,
}

/// The surf-sense pipelines (`shore_sense.wesl`, Swash `SurfSense.ts`): clear, then sense.
pub struct SensePipelines<'a> {
    pub clear: &'a wgpu::ComputePipeline,
    pub sense: &'a wgpu::ComputePipeline,
}

/// `SurfSense` layout (`surfsense.wgsl:3-7`): {0 SenseParams (16 B), 1 state unfilterable, 2 flow unfilterable,
/// 3 foam unfilterable, 4 sum atomic u32 x 32}.
#[must_use]
pub fn sense_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_sense",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer_sized(false, Some(NonZeroU64::new(16).expect("size nonzero")))),
                (1, texture_2d(unfiltered())),
                (2, texture_2d(unfiltered())),
                (3, texture_2d(unfiltered())),
                (4, storage_buffer_sized(false, None)),
            ),
        ),
    )
}

/// The surf pass's bind group layouts, one per kernel (the bindings its call graph uses, `surf.wgsl:13-44`).
pub struct SurfLayouts {
    pub damp: wgpu::BindGroupLayout,
    pub compose: wgpu::BindGroupLayout,
    pub spread: wgpu::BindGroupLayout,
    pub faces: wgpu::BindGroupLayout,
    pub foam: wgpu::BindGroupLayout,
    pub raft: wgpu::BindGroupLayout,
    pub reduce: wgpu::BindGroupLayout,
    /// B1: the flow mip chain reduction.
    pub flow_reduce: wgpu::BindGroupLayout,
}

fn storage_tex(format: TextureFormat) -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    texture_storage_2d(format, StorageTextureAccess::WriteOnly)
}

#[must_use]
pub fn surf_damp_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("shore_surf_damp", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, (
        (0, uniform_buffer_sized(true, Some(NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero")))),
        (1, texture_2d(unfiltered())),
        (7, sampler(SamplerBindingType::Filtering)),
        (9, texture_2d(filtered())),
        (10, texture_2d(unfiltered())),
        (27, texture_2d(unfiltered())),
        (28, storage_tex(TextureFormat::R32Float)),
        (32, texture_2d(unfiltered())),
        (33, storage_tex(TextureFormat::Rg32Float)),
    )))
}

#[must_use]
pub fn surf_compose_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("shore_surf_compose", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, (
        (0, uniform_buffer_sized(true, Some(NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero")))),
        (1, texture_2d(unfiltered())),
        (7, sampler(SamplerBindingType::Filtering)),
        (9, texture_2d(filtered())),
        (14, texture_2d(unfiltered())),
        (15, storage_tex(TextureFormat::Rg32Float)),
        (17, storage_tex(TextureFormat::Rgba16Float)),
        (34, texture_2d(unfiltered())),
    )))
}

#[must_use]
pub fn surf_spread_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("shore_surf_spread", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, (
        (0, uniform_buffer_sized(true, Some(NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero")))),
        (1, texture_2d(filtered())),
        (7, sampler(SamplerBindingType::Filtering)),
        (18, texture_2d(unfiltered())),
        (19, storage_tex(TextureFormat::Rgba16Float)),
        (23, texture_2d(filtered())),
        (29, texture_2d(filtered())),
        (30, storage_tex(TextureFormat::Rgba16Float)),
    )))
}

#[must_use]
pub fn surf_faces_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("shore_surf_faces", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, (
        (0, uniform_buffer_sized(true, Some(NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero")))),
        (1, texture_2d(unfiltered())),
        (7, sampler(SamplerBindingType::Filtering)),
        (9, texture_2d(filtered())),
        (11, storage_tex(TextureFormat::Rg32Float)),
        (13, storage_tex(TextureFormat::Rgba16Float)),
        (16, texture_2d(filtered())),
        (20, texture_2d(filtered())),
        (22, storage_tex(TextureFormat::Rg32Float)),
        (31, texture_2d(filtered())),
    )))
}

#[must_use]
pub fn surf_foam_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("shore_surf_foam", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, (
        (0, uniform_buffer_sized(true, Some(NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero")))),
        (1, texture_2d(filtered())),
        (2, texture_2d(filtered())),
        (3, storage_tex(TextureFormat::Rgba16Float)),
        (4, texture_2d(filtered())),
        (5, storage_tex(TextureFormat::Rgba32Float)),
        (6, storage_tex(TextureFormat::Rgba16Float)),
        (7, sampler(SamplerBindingType::Filtering)),
        (8, uniform_buffer_sized(false, Some(NonZeroU64::new(IMPULSES_SIZE as u64).expect("size nonzero")))),
        (9, texture_2d(filtered())),
        (10, texture_2d(unfiltered())),
        (12, texture_2d(unfiltered())),
        (16, texture_2d(filtered())),
        (24, texture_2d(filtered())),
        (31, texture_2d(filtered())),
    )))
}

#[must_use]
pub fn surf_raft_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("shore_surf_raft", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, (
        (1, texture_2d(unfiltered())),
        (25, storage_tex(TextureFormat::Rgba16Float)),
        (26, texture_2d(unfiltered())),
    )))
}

#[must_use]
pub fn surf_reduce_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("shore_surf_reduce", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, (
        (21, texture_2d(unfiltered())),
        (22, storage_tex(TextureFormat::Rg32Float)),
    )))
}

/// B1: the flow mip reduction (`shore_surf_flow_reduce.wesl`: `rgba16float` in, `rgba16float` out).
#[must_use]
pub fn surf_flow_reduce_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("shore_surf_flow_reduce", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, (
        (0, texture_2d(unfiltered())),
        (1, storage_tex(TextureFormat::Rgba16Float)),
    )))
}

/// The solver's resources for one square (`SolverGpu::new` uploads the bed, solids and a zero seepage texture).
#[allow(clippy::struct_excessive_bools)] // one ping-pong read parity per texture pair, independent
pub struct SolverGpu {
    pub cells: u32,
    pub dx: f32,
    pub state: [wgpu::Texture; 2],
    pub state_views: [wgpu::TextureView; 2],
    pub load: [wgpu::Texture; 2],
    pub load_views: [wgpu::TextureView; 2],
    pub sand_height: wgpu::Texture,
    pub sand_view: wgpu::TextureView,
    pub solids: wgpu::Texture,
    pub solids_view: wgpu::TextureView,
    pub seepage: wgpu::Texture,
    pub seepage_view: wgpu::TextureView,
    /// J3 (`water-seams.md` "Design 3"): the rim targets, `cells` x `cells` `rgba32float` (level, local u, local v,
    /// kind), read by `continuity`.
    pub rim_targets: wgpu::Texture,
    pub rim_view: wgpu::TextureView,
    /// J5-look: the held water's share `1 - S` over the square (`RimTargets::river_share`, `R8Unorm`, at most
    /// `sf_shore::SHARE_TEXELS` per side), read by the water level map's shore input. Zero (the sea's) until a host
    /// uploads held water.
    pub river_share: wgpu::Texture,
    pub river_share_view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub params: wgpu::Buffer,
    pub swells: wgpu::Buffer,
    pub impulses: wgpu::Buffer,
    pub sources: wgpu::Buffer,
    pub layouts: SolverLayouts,
    /// Dynamic uniform offset stride, bytes (`min_uniform_buffer_offset_alignment`).
    pub stride: u32,
    // Surf pass textures (`Water.ts:172-199`).
    pub front_block: u32,
    pub raft_block: u32,
    pub blocks: u32,
    pub raft_blocks: u32,
    pub foam: [wgpu::Texture; 2],
    pub foam_views: [wgpu::TextureView; 2],
    pub drift: [wgpu::Texture; 2],
    pub drift_views: [wgpu::TextureView; 2],
    pub damp: [wgpu::Texture; 2],
    pub damp_views: [wgpu::TextureView; 2],
    pub surface: wgpu::Texture,
    pub surface_levels: [wgpu::TextureView; 6],
    /// Level and depth of free water after accounting for the space occupied by solids (`Water.ts:91`).
    pub free_water: wgpu::Texture,
    pub free_water_view: wgpu::TextureView,
    pub surface_base: wgpu::Texture,
    pub surface_base_view: wgpu::TextureView,
    pub fronts: wgpu::Texture,
    pub fronts_view: wgpu::TextureView,
    pub zones: [wgpu::Texture; 2],
    pub zone_views: [wgpu::TextureView; 2],
    pub rollers: [wgpu::Texture; 2],
    pub roller_views: [wgpu::TextureView; 2],
    pub slope: wgpu::Texture,
    pub slope_view: wgpu::TextureView,
    pub flow: wgpu::Texture,
    pub flow_view: wgpu::TextureView,
    /// B1: the six flow mips (mip 0 is the full-resolution depth-averaged flow; 1..5 are reduced for readback).
    pub flow_levels: [wgpu::TextureView; 6],
    pub raft: wgpu::Texture,
    pub raft_view: wgpu::TextureView,
    pub surf_layouts: SurfLayouts,
    /// SurfSense (`SurfSense.ts:22-28`): 16 B `SenseParams` and its bind group layout.
    pub sense_params: wgpu::Buffer,
    pub sense_layout: wgpu::BindGroupLayout,
    pub(crate) state_read: bool,
    pub(crate) load_read: bool,
    pub(crate) foam_read: bool,
    pub(crate) drift_read: bool,
    pub(crate) damp_read: bool,
    pub(crate) zone_read: bool,
    pub(crate) roller_read: bool,
}

pub(crate) fn make_texture(device: &wgpu::Device, label: &str, width: u32, height: u32, format: TextureFormat, usage: wgpu::TextureUsages) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn zeroed_buffer(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, size: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    queue.write_buffer(&buffer, 0, &vec![0u8; size]);
    buffer
}

fn write_texels(queue: &wgpu::Queue, texture: &wgpu::Texture, cells: u32, bytes: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cells * 16), rows_per_image: Some(cells) },
        wgpu::Extent3d { width: cells, height: cells, depth_or_array_layers: 1 },
    );
}

/// The default rim targets: `rgba32float` (0, 0, 0, kind), kind 1 where the bed lies under the still sea, else 0.
fn upload_half_under_sea(queue: &wgpu::Queue, texture: &wgpu::Texture, cells: u32, bed: &[f32]) {
    let mut bytes = Vec::with_capacity(bed.len() * 16);
    for b in bed {
        for v in [0.0f32, 0.0, 0.0, if *b < 0.0 { 1.0 } else { 0.0 }] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    write_texels(queue, texture, cells, &bytes);
}

fn upload_f32_texture(queue: &wgpu::Queue, texture: &wgpu::Texture, cells: u32, data: &[f32]) {
    let mut bytes = Vec::with_capacity(data.len() * 4);
    for v in data {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cells * 4), rows_per_image: Some(cells) },
        wgpu::Extent3d { width: cells, height: cells, depth_or_array_layers: 1 },
    );
}

impl SolverGpu {
    /// Creates the textures, buffers and layouts for `setup` and uploads the bed, the solids and a zero seepage
    /// texture (`Water.ts:172-199`; decision 5). Needs the `FLOAT32_FILTERABLE` device feature for the filtered
    /// r32float reads (wire enforces it; tests request it).
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, setup: &ShoreSetup) -> Self {
        let cells = setup.cells;
        let dx = setup.dx;
        let sampled_storage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
        let [(state0, state0_view), (state1, state1_view)] = [0, 1].map(|i| make_texture(device, if i == 0 { "shore.state0" } else { "shore.state1" }, cells, cells, TextureFormat::Rgba32Float, sampled_storage));
        let [(load0, load0_view), (load1, load1_view)] = [0, 1].map(|i| make_texture(device, if i == 0 { "shore.load0" } else { "shore.load1" }, cells, cells, TextureFormat::R32Float, sampled_storage));
        let sampled = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC;
        // C2 `fill_bed` writes the bed on the GPU: storage binding on the solver's own bed texture.
        let (sand_height, sand_view) = make_texture(
            device,
            "shore.sandHeight",
            cells,
            cells,
            TextureFormat::R32Float,
            sampled | wgpu::TextureUsages::STORAGE_BINDING,
        );
        let (solids, solids_view) = make_texture(device, "shore.solids", cells, cells, TextureFormat::Rgba16Float, sampled);
        let (seepage, seepage_view) = make_texture(device, "shore.seepage", 1, 1, TextureFormat::R32Float, sampled);
        // J3: the rim targets, kind 1 (sea) where the static bed lies under the still sea and dry elsewhere until
        // a host uploads built targets: the same rim the solver ran before them (the kernel's sea-level gate holds).
        let (rim_targets, rim_view) = make_texture(device, "shore.rimTargets", cells, cells, TextureFormat::Rgba32Float, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        upload_half_under_sea(queue, &rim_targets, cells, &setup.bed);
        let share_side = sf_shore::SHARE_TEXELS.min(cells);
        let (river_share, river_share_view) = make_texture(device, "shore.riverShare", share_side, share_side, TextureFormat::R8Unorm, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        upload_f32_texture(queue, &sand_height, cells, &setup.bed);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &seepage, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &[0u8; 4],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(1) },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &solids, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &setup.solids.to_bytes(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cells * 8), rows_per_image: Some(cells) },
            wgpu::Extent3d { width: cells, height: cells, depth_or_array_layers: 1 },
        );
        let stride = device.limits().min_uniform_buffer_offset_alignment.max(1);
        let slots = u64::from(stride) * u64::from(MAX_SUBSTEPS);
        let dynamic = |label: &str| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: slots, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            queue.write_buffer(&buffer, 0, &vec![0u8; slots as usize]);
            buffer
        };
        let params = dynamic("shore.params");
        let swells = dynamic("shore.swells");
        let impulses = zeroed_buffer(device, queue, "shore.impulses", IMPULSES_SIZE, wgpu::BufferUsages::UNIFORM);
        let sources = zeroed_buffer(device, queue, "shore.sources", SOURCES_SIZE, wgpu::BufferUsages::UNIFORM);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shore.linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let layouts = SolverLayouts { prepare: raw_layout(device, &prepare_layout()), momentum: raw_layout(device, &momentum_layout()), continuity: raw_layout(device, &continuity_layout()) };
        let surf_usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
        let front_block = if cells >= 1536 { 8 } else { 4 };
        let blocks = cells.div_ceil(front_block);
        let raft_block = ((0.375 / dx).round() as u32).max(2);
        let raft_blocks = cells.div_ceil(raft_block);
        let [(foam0, foam0_view), (foam1, foam1_view)] = [0, 1].map(|i| make_texture(device, if i == 0 { "shore.foam0" } else { "shore.foam1" }, cells, cells, TextureFormat::Rgba16Float, surf_usage));
        let [(drift0, drift0_view), (drift1, drift1_view)] = [0, 1].map(|i| make_texture(device, if i == 0 { "shore.drift0" } else { "shore.drift1" }, cells, cells, TextureFormat::Rgba32Float, surf_usage));
        let [(damp0, damp0_view), (damp1, damp1_view)] = [0, 1].map(|i| make_texture(device, if i == 0 { "shore.damp0" } else { "shore.damp1" }, cells, cells, TextureFormat::R32Float, surf_usage));
        let surface = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shore.surface"),
            size: wgpu::Extent3d { width: cells, height: cells, depth_or_array_layers: 1 },
            mip_level_count: 6,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rg32Float,
            usage: surf_usage,
            view_formats: &[],
        });
        let surface_levels = std::array::from_fn(|m| surface.create_view(&wgpu::TextureViewDescriptor { base_mip_level: m as u32, mip_level_count: Some(1), ..wgpu::TextureViewDescriptor::default() }));
        let (free_water, free_water_view) = make_texture(device, "shore.free", cells, cells, TextureFormat::Rg32Float, surf_usage);
        let (surface_base, surface_base_view) = make_texture(device, "shore.surfaceBase", cells, cells, TextureFormat::Rg32Float, surf_usage);
        let (fronts, fronts_view) = make_texture(device, "shore.fronts", blocks, blocks, TextureFormat::Rgba16Float, surf_usage);
        let [(zone0, zone0_view), (zone1, zone1_view)] = [0, 1].map(|i| make_texture(device, if i == 0 { "shore.zones0" } else { "shore.zones1" }, blocks, blocks, TextureFormat::Rgba16Float, surf_usage));
        let [(roller0, roller0_view), (roller1, roller1_view)] = [0, 1].map(|i| make_texture(device, if i == 0 { "shore.rollers0" } else { "shore.rollers1" }, blocks, blocks, TextureFormat::Rgba16Float, surf_usage));
        let (slope, slope_view) = make_texture(device, "shore.slope", cells, cells, TextureFormat::Rgba16Float, surf_usage);
        let (flow, flow_view, flow_levels) = {
            let flow = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shore.flow"),
                size: wgpu::Extent3d { width: cells, height: cells, depth_or_array_layers: 1 },
                mip_level_count: 6,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: TextureFormat::Rgba16Float,
                usage: surf_usage,
                view_formats: &[],
            });
            let levels = std::array::from_fn(|m| {
                flow.create_view(&wgpu::TextureViewDescriptor { base_mip_level: m as u32, mip_level_count: Some(1), ..wgpu::TextureViewDescriptor::default() })
            });
            let base = flow.create_view(&wgpu::TextureViewDescriptor { base_mip_level: 0, mip_level_count: Some(1), ..wgpu::TextureViewDescriptor::default() });
            (flow, base, levels)
        };
        let (raft, raft_view) = make_texture(device, "shore.raft", raft_blocks, raft_blocks, TextureFormat::Rgba16Float, surf_usage);
        let surf_layouts = SurfLayouts {
            damp: raw_layout(device, &surf_damp_layout()),
            compose: raw_layout(device, &surf_compose_layout()),
            spread: raw_layout(device, &surf_spread_layout()),
            faces: raw_layout(device, &surf_faces_layout()),
            foam: raw_layout(device, &surf_foam_layout()),
            raft: raw_layout(device, &surf_raft_layout()),
            reduce: raw_layout(device, &surf_reduce_layout()),
            flow_reduce: raw_layout(device, &surf_flow_reduce_layout()),
        };
        let sense_params = zeroed_buffer(device, queue, "shore.senseParams", 16, wgpu::BufferUsages::UNIFORM);
        let sense_layout = raw_layout(device, &sense_layout());
        Self {
            cells, dx, state: [state0, state1],
            state_views: [state0_view, state1_view],
            load: [load0, load1],
            load_views: [load0_view, load1_view],
            sand_height, sand_view, solids, solids_view, seepage, seepage_view, rim_targets, rim_view, river_share, river_share_view, sampler, params, swells, impulses, sources, layouts, stride,
            state_read: false, load_read: false,
            front_block, raft_block, blocks, raft_blocks,
            foam: [foam0, foam1], foam_views: [foam0_view, foam1_view],
            drift: [drift0, drift1], drift_views: [drift0_view, drift1_view],
            damp: [damp0, damp1], damp_views: [damp0_view, damp1_view],
            surface, surface_levels, free_water, free_water_view, surface_base, surface_base_view, fronts, fronts_view,
            zones: [zone0, zone1], zone_views: [zone0_view, zone1_view],
            rollers: [roller0, roller1], roller_views: [roller0_view, roller1_view],
            slope, slope_view, flow, flow_view, flow_levels, raft, raft_view, surf_layouts,
            sense_params, sense_layout,
            foam_read: false, drift_read: false, damp_read: false, zone_read: false, roller_read: false,
        }
    }

    /// Uploads built rim targets (`water-seams.md` J2/J3): `cells` x `cells` `rgba32float`.
    pub fn upload_rim(&self, queue: &wgpu::Queue, targets: &RimTargets) {
        assert_eq!(targets.cells, self.cells, "the rim targets' grid must match the solver's");
        write_texels(queue, &self.rim_targets, self.cells, &targets.to_bytes());
        self.upload_river_share(queue, targets.share_cells, &targets.river_share);
    }

    /// Writes the river share (`1 - S`, J5-look): `share` over `side`² texels, or zeros (the sea's) when it is empty
    /// or not of the texture's size.
    fn upload_river_share(&self, queue: &wgpu::Queue, side: u32, share: &[f32]) {
        let size = self.river_share.size();
        let n = (size.width * size.height) as usize;
        let bytes: Vec<u8> = if side == size.width && share.len() == n { share.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect() } else { vec![0; n] };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &self.river_share, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.width), rows_per_image: Some(size.height) },
            size,
        );
    }

    /// Puts the default rim back: kind 1 (sea) where the static bed lies under the still sea, dry elsewhere.
    pub fn reset_rim(&self, queue: &wgpu::Queue, bed: &[f32]) {
        upload_half_under_sea(queue, &self.rim_targets, self.cells, bed);
        self.upload_river_share(queue, 0, &[]);
    }

    /// Writes this frame's substeps into the two dynamic uniforms at their slots (`Water.ts:368-378`).
    pub fn upload(&self, queue: &wgpu::Queue, plan: &FramePlan) {
        for (slot, p) in plan.params.iter().take(MAX_SUBSTEPS as usize).enumerate() {
            queue.write_buffer(&self.params, slot as u64 * u64::from(self.stride), &p.to_bytes());
        }
        for (slot, u) in plan.swells.iter().take(MAX_SUBSTEPS as usize).enumerate() {
            queue.write_buffer(&self.swells, slot as u64 * u64::from(self.stride), &u.to_bytes());
        }
    }

    fn bind_prepare(
        &self,
        device: &wgpu::Device,
        state_read: usize,
        load_read: usize,
        ledger: &wgpu::Buffer,
        height_view: &wgpu::TextureView,
        seepage_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        let p_size = NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero");
        let entries = [
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.params, offset: 0, size: Some(p_size) }) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.state_views[state_read]) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.state_views[state_read ^ 1]) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(height_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.solids_view) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.load_views[load_read ^ 1]) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            wgpu::BindGroupEntry { binding: 7, resource: self.impulses.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&self.load_views[load_read]) },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &self.swells,
                    offset: 0,
                    size: Some(NonZeroU64::new(SWELL_PARAMS_SIZE as u64).expect("size nonzero")),
                }),
            },
            wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(seepage_view) },
            wgpu::BindGroupEntry { binding: 11, resource: self.sources.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 12, resource: ledger.as_entire_binding() },
        ];
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("shore.prepare"), layout: &self.layouts.prepare, entries: &entries })
    }

    fn bind_momentum(&self, device: &wgpu::Device, state_read: usize, load_read: usize) -> wgpu::BindGroup {
        let p_size = NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero");
        let entries = [
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.params, offset: 0, size: Some(p_size) }) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.state_views[state_read]) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.state_views[state_read ^ 1]) },
            wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&self.load_views[load_read]) },
        ];
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("shore.momentum"), layout: &self.layouts.momentum, entries: &entries })
    }

    fn bind_continuity(&self, device: &wgpu::Device, state_read: usize) -> wgpu::BindGroup {
        let p_size = NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero");
        let u_size = NonZeroU64::new(SWELL_PARAMS_SIZE as u64).expect("size nonzero");
        let entries = [
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.params, offset: 0, size: Some(p_size) }) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.state_views[state_read]) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.state_views[state_read ^ 1]) },
            wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.swells, offset: 0, size: Some(u_size) }) },
            wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(&self.rim_view) },
        ];
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("shore.continuity"), layout: &self.layouts.continuity, entries: &entries })
    }

    /// Encodes one frame of the water pass (`Water.ts:396-431`): clears ledger words 4..7, runs `prepare` once, then
    /// `momentum` and `continuity` per substep with a ping-pong swap after each. Bind groups are rebuilt per frame by
    /// ping-pong parity (spec "Where we differ").
    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &SolverPipelines<'_>,
        ledger: &wgpu::Buffer,
        plan: &FramePlan,
        height_view: Option<&wgpu::TextureView>,
        seepage_view: Option<&wgpu::TextureView>,
    ) {
        let steps = plan.steps.min(MAX_SUBSTEPS).min(u32::try_from(plan.params.len()).unwrap_or(0)).min(u32::try_from(plan.swells.len()).unwrap_or(0));
        if steps == 0 {
            return;
        }
        encoder.clear_buffer(ledger, 16, Some(16));
        let mut sr = usize::from(self.state_read);
        let mut lr = usize::from(self.load_read);
        let hv = height_view.unwrap_or(&self.sand_view);
        let sv = seepage_view.unwrap_or(&self.seepage_view);
        let prepare = self.bind_prepare(device, sr, lr, ledger, hv, sv);
        sr ^= 1;
        lr ^= 1;
        let momentum = [self.bind_momentum(device, 0, lr), self.bind_momentum(device, 1, lr)];
        let continuity = [self.bind_continuity(device, 0), self.bind_continuity(device, 1)];
        let groups = self.cells.div_ceil(8);
        let stride = self.stride;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.water"), timestamp_writes: None });
        pass.set_pipeline(pipelines.prepare);
        // Binding 0 (`params`) and binding 9 (`swells`: the grid origin for the anchored position, D2), both at
        // slot 0; the origin is the same for every substep.
        pass.set_bind_group(0, &prepare, &[0, 0]);
        pass.dispatch_workgroups(groups, groups, 1);
        for s in 0..steps {
            let offset = s * stride;
            pass.set_pipeline(pipelines.momentum);
            pass.set_bind_group(0, &momentum[sr], &[offset]);
            pass.dispatch_workgroups(groups, groups, 1);
            sr ^= 1;
            pass.set_pipeline(pipelines.continuity);
            pass.set_bind_group(0, &continuity[sr], &[offset, offset]);
            pass.dispatch_workgroups(groups, groups, 1);
            sr ^= 1;
        }
        drop(pass);
        self.state_read = sr == 1;
        self.load_read = lr == 1;
    }

    /// Which `state` texture the next frame reads (0 or 1); the other is written first.
    #[must_use]
    pub fn state_read_index(&self) -> usize {
        usize::from(self.state_read)
    }

    /// Which `foam` texture the last surf pass wrote (0 or 1): the finished foam; before the first step it is
    /// index 0 (seed it there, the next pass reads it).
    #[must_use]
    pub fn foam_read_index(&self) -> usize {
        usize::from(self.foam_read)
    }

    /// Which `drift` texture the last surf pass wrote (0 or 1); before the first step it is index 0.
    #[must_use]
    pub fn drift_read_index(&self) -> usize {
        usize::from(self.drift_read)
    }

    /// Which `rollers` texture the last surf pass wrote (0 or 1): the finished roller velocity.
    #[must_use]
    pub fn roller_read_index(&self) -> usize {
        usize::from(self.roller_read)
    }

    /// Which `damp` texture the last surf pass wrote (0 or 1).
    #[must_use]
    pub fn damp_read_index(&self) -> usize {
        usize::from(self.damp_read)
    }

    /// Which `load` (pressure head) texture the last water pass wrote (0 or 1): the read side.
    #[must_use]
    pub fn load_read_index(&self) -> usize {
        usize::from(self.load_read)
    }

    /// Encodes the surf pass (`Water.ts:433-451`): `damp`, `compose`, `spread`, `faces`, `foam`, `raft` and `reduce`
    /// for mips 2..5, in that order, with a ping-pong swap after `damp`, `spread`, `foam`.
    #[allow(clippy::too_many_lines)]
    pub fn encode_surf(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, pipelines: &SurfPipelines<'_>, sand_height: Option<&wgpu::TextureView>) {
        let sand_height = sand_height.unwrap_or(&self.sand_view);
        let sr = usize::from(self.state_read);
        let lr = usize::from(self.load_read);
        let mut fr = usize::from(self.foam_read);
        let mut dr = usize::from(self.drift_read);
        let mut dar = usize::from(self.damp_read);
        let mut zr = usize::from(self.zone_read);
        let mut rr = usize::from(self.roller_read);
        let p_size = NonZeroU64::new(WATER_PARAMS_SIZE as u64).expect("size nonzero");
        let pb = || p_dyn_bind(&self.params, p_size);
        let damp = make_bind_group(device, "shore.damp", &self.surf_layouts.damp, vec![
            (0, pb()),
            (1, tex_bind(&self.state_views[sr])),
            (7, wgpu::BindingResource::Sampler(&self.sampler)),
            (9, tex_bind(sand_height)),
            (10, tex_bind(&self.load_views[lr])),
            (27, tex_bind(&self.damp_views[dar])),
            (28, tex_bind(&self.damp_views[dar ^ 1])),
            (32, tex_bind(&self.solids_view)),
            (33, tex_bind(&self.free_water_view)),
        ]);
        dar ^= 1;
        let compose = make_bind_group(device, "shore.compose", &self.surf_layouts.compose, vec![
            (0, pb()),
            (1, tex_bind(&self.state_views[sr])),
            (7, wgpu::BindingResource::Sampler(&self.sampler)),
            (9, tex_bind(sand_height)),
            (14, tex_bind(&self.free_water_view)),
            (15, tex_bind(&self.surface_base_view)),
            (17, tex_bind(&self.fronts_view)),
            (34, tex_bind(&self.surface_levels[0])),
        ]);
        let spread = make_bind_group(device, "shore.spread", &self.surf_layouts.spread, vec![
            (0, pb()),
            (1, tex_bind(&self.state_views[sr])),
            (7, wgpu::BindingResource::Sampler(&self.sampler)),
            (18, tex_bind(&self.fronts_view)),
            (19, tex_bind(&self.zone_views[zr ^ 1])),
            (23, tex_bind(&self.zone_views[zr])),
            (29, tex_bind(&self.roller_views[rr])),
            (30, tex_bind(&self.roller_views[rr ^ 1])),
        ]);
        zr ^= 1;
        rr ^= 1;
        let faces = make_bind_group(device, "shore.faces", &self.surf_layouts.faces, vec![
            (0, pb()),
            (1, tex_bind(&self.state_views[sr])),
            (7, wgpu::BindingResource::Sampler(&self.sampler)),
            (9, tex_bind(sand_height)),
            (11, tex_bind(&self.surface_levels[0])),
            (13, tex_bind(&self.slope_view)),
            (16, tex_bind(&self.surface_base_view)),
            (20, tex_bind(&self.zone_views[zr])),
            (22, tex_bind(&self.surface_levels[1])),
            (31, tex_bind(&self.roller_views[rr])),
        ]);
        let foam = make_bind_group(device, "shore.foam", &self.surf_layouts.foam, vec![
            (0, pb()),
            (1, tex_bind(&self.state_views[sr])),
            (2, tex_bind(&self.foam_views[fr])),
            (3, tex_bind(&self.foam_views[fr ^ 1])),
            (4, tex_bind(&self.drift_views[dr])),
            (5, tex_bind(&self.drift_views[dr ^ 1])),
            (6, tex_bind(&self.flow_view)),
            (7, wgpu::BindingResource::Sampler(&self.sampler)),
            (8, self.impulses.as_entire_binding()),
            (9, tex_bind(sand_height)),
            (10, tex_bind(&self.load_views[lr])),
            (12, tex_bind(&self.slope_view)),
            (16, tex_bind(&self.surface_base_view)),
            (24, tex_bind(&self.raft_view)),
            (31, tex_bind(&self.roller_views[rr])),
        ]);
        fr ^= 1;
        dr ^= 1;
        let raft = make_bind_group(device, "shore.raft", &self.surf_layouts.raft, vec![(1, tex_bind(&self.state_views[sr])), (25, tex_bind(&self.raft_view)), (26, tex_bind(&self.flow_view))]);
        let reduces: Vec<wgpu::BindGroup> = (2..6)
            .map(|m| make_bind_group(device, "shore.reduce", &self.surf_layouts.reduce, vec![(21, tex_bind(&self.surface_levels[m - 1])), (22, tex_bind(&self.surface_levels[m]))]))
            .collect();
        // B1: the flow mips 1..5, each a 2x2 average of the mip below (mip 0 was written by the foam pass above).
        let flow_reduces: Vec<wgpu::BindGroup> = (1..6)
            .map(|m| make_bind_group(device, "shore.flow_reduce", &self.surf_layouts.flow_reduce, vec![(0, tex_bind(&self.flow_levels[m - 1])), (1, tex_bind(&self.flow_levels[m]))]))
            .collect();
        let groups = self.cells.div_ceil(8);
        let block_groups = self.blocks.div_ceil(8);
        let raft_groups = self.raft_blocks.div_ceil(8);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.surf"), timestamp_writes: None });
        pass.set_pipeline(pipelines.damp);
        pass.set_bind_group(0, &damp, &[0]);
        pass.dispatch_workgroups(groups, groups, 1);
        pass.set_pipeline(pipelines.compose);
        pass.set_bind_group(0, &compose, &[0]);
        pass.dispatch_workgroups(groups, groups, 1);
        pass.set_pipeline(pipelines.spread);
        pass.set_bind_group(0, &spread, &[0]);
        pass.dispatch_workgroups(block_groups, block_groups, 1);
        pass.set_pipeline(pipelines.faces);
        pass.set_bind_group(0, &faces, &[0]);
        pass.dispatch_workgroups(groups, groups, 1);
        pass.set_pipeline(pipelines.foam);
        pass.set_bind_group(0, &foam, &[0]);
        pass.dispatch_workgroups(groups, groups, 1);
        pass.set_pipeline(pipelines.raft);
        pass.set_bind_group(0, &raft, &[]);
        pass.dispatch_workgroups(raft_groups, raft_groups, 1);
        for (m, group) in reduces.iter().enumerate() {
            let side = (self.cells >> (m + 2)).max(1);
            let side_groups = side.div_ceil(8);
            pass.set_pipeline(pipelines.reduce);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(side_groups, side_groups, 1);
        }
        for (m, group) in flow_reduces.iter().enumerate() {
            let side = (self.cells >> (m + 1)).max(1);
            let side_groups = side.div_ceil(8);
            pass.set_pipeline(pipelines.reduce_flow);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(side_groups, side_groups, 1);
        }
        drop(pass);
        self.foam_read = fr == 1;
        self.drift_read = dr == 1;
        self.damp_read = dar == 1;
        self.zone_read = zr == 1;
        self.roller_read = rr == 1;
    }

    /// Stride of `SurfSense` over the grid: `max(1, round(n / 512))` (`SurfSense.ts:34`).
    #[must_use]
    pub fn sense_stride(&self) -> u32 {
        ((self.cells as f32 / 512.0).round() as u32).max(1)
    }

    /// Writes `SenseParams` (`SurfSense.ts:22,34-36`): the listener in the shore's local frame, the domain and stride.
    pub fn upload_sense(&self, queue: &wgpu::Queue, listener: [f32; 2], domain: f32) {
        let mut bytes = Vec::with_capacity(16);
        bytes.extend_from_slice(&listener[0].to_le_bytes());
        bytes.extend_from_slice(&listener[1].to_le_bytes());
        bytes.extend_from_slice(&domain.to_le_bytes());
        bytes.extend_from_slice(&self.sense_stride().to_le_bytes());
        queue.write_buffer(&self.sense_params, 0, &bytes);
    }

    /// Encodes `SurfSense` (`SurfSense.ts:31-46`): `clear` the 128 B sum, then `sense` over `ceil(n / stride)` cells
    /// in 8x8 workgroups, reading the finished state, flow and foam.
    pub fn encode_sense(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, pipelines: &SensePipelines<'_>, sum: &wgpu::Buffer) {
        let stride = self.sense_stride();
        let cells = self.cells.div_ceil(stride);
        let groups = cells.div_ceil(8);
        let p_size = NonZeroU64::new(16).expect("size nonzero");
        let group = make_bind_group(
            device,
            "shore.sense",
            &self.sense_layout,
            vec![
                (0, p_dyn_bind(&self.sense_params, p_size)),
                (1, tex_bind(&self.state_views[usize::from(self.state_read)])),
                (2, tex_bind(&self.flow_view)),
                (3, tex_bind(&self.foam_views[usize::from(self.foam_read)])),
                (4, sum.as_entire_binding()),
            ],
        );
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("surf.sense"), timestamp_writes: None });
        pass.set_pipeline(pipelines.clear);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
        pass.set_pipeline(pipelines.sense);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(groups, groups, 1);
    }
}
