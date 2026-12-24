//! The sand look's baked maps (`shore-sim.md` C4; Swash `src/render/sand/SandMaps.ts` and `bake.wgsl` at 339d120,
//! MIT). Swash bakes six tiling textures on the GPU once at start-up and never stores them; the terrain material
//! (`TerrainMaterial` bindings 117-123, def `SAND_LOOK`) samples them in `terrain_sand.wesl`:
//!
//! - `grain_color` / `grain_shape`: rgba8unorm 2048², 0.5 m tile, colour + height, slope + grain id + cavity;
//! - `detail_color` / `detail_shape`: rgba8unorm 2048², 2.6 m tile;
//! - `noise`: rgba16float 1024² (clouds, film threshold, smooth clouds, streaks);
//! - `ripple`: rgba16float 512² (complex ripple envelope: wind, waves), no mips.
//!
//! The bake runs once in the render world (`RenderGraphSystems::Begin`), in one compute pass over the entry points
//! of `shaders/sand_bake.wesl` (the 1300-step ripple relaxation included). Its images (and the terrain material's
//! other bindings) are created with the terrain in `setup_terrain` and kept for the process.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    clippy::similar_names
)]

use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use bevy_asset::{AssetId, Assets, Handle, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_render::MainWorld;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::{storage_buffer_read_only_sized, storage_buffer_sized, texture_2d, texture_storage_2d, uniform_buffer_sized};
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferDescriptor, BufferInitDescriptor,
    BufferUsages, CachedComputePipelineId, CachedPipelineState, ComputePassDescriptor, ComputePipelineDescriptor, Extent3d, PipelineCache, ShaderStages,
    StorageTextureAccess, Texture, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor,
};
use bevy_render::renderer::{RenderContext, RenderDevice};
use bevy_render::texture::GpuImage;
use bevy_shader::Shader;

/// Edge of the grain maps, texels (Swash `SandMaps.ts`: 2048, 1024 on small GPUs).
pub const SAND_GRAIN_SIZE: u32 = 2048; // tunables: const (texture format: baked map edge)
/// Edge of the detail maps, texels.
pub const SAND_DETAIL_SIZE: u32 = 2048; // tunables: const (texture format: baked map edge)
/// Edge of the noise map, texels.
pub const SAND_NOISE_SIZE: u32 = 1024; // tunables: const (texture format: baked map edge)
/// Edge of the ripple map, texels.
pub const SAND_RIPPLE_SIZE: u32 = 512; // tunables: const (texture format: baked map edge)
/// Side of the ripple relaxation's field grid, cells (`RIPPLE_GRID`).
const RIPPLE_GRID: u32 = 128;
/// `BakeParams` size, bytes (seven 4-byte fields, padded to 16).
const BAKE_PARAMS_SIZE: usize = 32; // tunables: const (layout: uniform size in bytes)
/// Every bake entry point of `shaders/sand_bake.wesl`, in the order the bake runs them.
const ENTRIES: [&str; 12] = [
    "bake_grainTile",
    "bake_finish",
    "bake_detailTile",
    "bake_shrink8",
    "bake_shrink16",
    "bake_noiseTile",
    "bake_measure",
    "bake_summarise",
    "bake_balance",
    "bake_rippleSeed",
    "bake_rippleRelax",
    "bake_ripplePack",
];
const GRAIN: usize = 0;
const FINISH: usize = 1;
const DETAIL: usize = 2;
const SHRINK8: usize = 3;
const SHRINK16: usize = 4;
const NOISE: usize = 5; // tunables: const (layout: pass index)
const MEASURE: usize = 6;
const SUMMARISE: usize = 7;
const BALANCE: usize = 8;
const RIPPLE_SEED: usize = 9;
const RIPPLE_RELAX: usize = 10;
const RIPPLE_PACK: usize = 11;

/// The six baked sand map handles, shared with [`crate::TerrainMaterial`].
#[derive(Clone, Debug, Default)]
pub struct SandMapHandles {
    pub grain_color: Handle<Image>,
    pub grain_shape: Handle<Image>,
    pub detail_color: Handle<Image>,
    pub detail_shape: Handle<Image>,
    pub noise: Handle<Image>,
    pub ripple: Handle<Image>,
}

/// Main world: the sand maps' images, made once when the first terrain is set up; `ready` turns true once the render
/// world's startup bake finished (the terrain material samples the images regardless).
#[derive(Resource, Clone, Debug)]
pub struct SandMaps {
    pub handles: SandMapHandles,
    pub created: bool,
    pub rev: u64,
    pub ready: Arc<AtomicBool>,
    pub bake_ms: f32,
    /// Relaxation steps of the wind ripple field and in all with the wave field's (`terrain.sand_look.wind_steps`,
    /// `terrain.sand_look.ripple_steps`), read from the settings when the maps are made: the bake runs once.
    pub wind_steps: u32,
    pub ripple_steps: u32,
}

impl Default for SandMaps {
    fn default() -> Self {
        Self {
            handles: SandMapHandles::default(),
            created: false,
            rev: Default::default(),
            ready: Arc::default(),
            bake_ms: Default::default(),
            wind_steps: crate::TERRAIN_SAND_WIND_STEPS.default_value(),
            ripple_steps: crate::TERRAIN_SAND_RIPPLE_STEPS.default_value(),
        }
    }
}

impl SandMaps {
    /// The sand map handles, making the images in `images` on first call.
    pub fn ensure(&mut self, images: &mut Assets<Image>) -> SandMapHandles {
        if !self.created {
            let tiled = |size: u32, format: TextureFormat| {
                let mut image = Image::new_uninit(
                    Extent3d { width: size, height: size, depth_or_array_layers: 1 },
                    TextureDimension::D2,
                    format,
                    RenderAssetUsages::RENDER_WORLD,
                );
                image.texture_descriptor.mip_level_count = size.ilog2() + 1;
                // COPY_SRC: a probe reads the baked maps back (`swash_lab_probe_tests`, the look is not a flat colour).
                image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC;
                image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    mag_filter: ImageFilterMode::Linear,
                    min_filter: ImageFilterMode::Linear,
                    mipmap_filter: ImageFilterMode::Linear,
                    // tunables: const (Swash SandMaps.ts: anisotropy 8)
                    anisotropy_clamp: 8,
                    ..ImageSamplerDescriptor::default()
                });
                image
            };
            let ripple = |size: u32| {
                let mut image = tiled(size, TextureFormat::Rgba16Float);
                image.texture_descriptor.mip_level_count = 1;
                image
            };
            self.handles = SandMapHandles {
                grain_color: images.add(tiled(SAND_GRAIN_SIZE, TextureFormat::Rgba8Unorm)),
                grain_shape: images.add(tiled(SAND_GRAIN_SIZE, TextureFormat::Rgba8Unorm)),
                detail_color: images.add(tiled(SAND_DETAIL_SIZE, TextureFormat::Rgba8Unorm)),
                detail_shape: images.add(tiled(SAND_DETAIL_SIZE, TextureFormat::Rgba8Unorm)),
                noise: images.add(tiled(SAND_NOISE_SIZE, TextureFormat::Rgba16Float)),
                ripple: images.add(ripple(SAND_RIPPLE_SIZE)),
            };
            self.created = true;
            self.rev += 1;
        }
        self.handles.clone()
    }
}

/// The bake shader's handle, in the render world.
#[derive(Resource, Clone, Debug)]
pub struct SandBakeShader(pub Handle<Shader>);

#[derive(Clone)]
struct SandBakeMain {
    rev: u64,
    shader: Handle<Shader>,
    ids: [AssetId<Image>; 6],
    ready: Arc<AtomicBool>,
    wind_steps: u32,
    ripple_steps: u32,
}

struct SandBakeGpu {
    grain_params: Buffer,
    detail_params: Buffer,
    noise_params: Buffer,
    ripple_wind: Buffer,
    ripple_wave: Buffer,
    ripple_pack: Buffer,
    field_a: Buffer,
    field_b: Buffer,
    bins: Buffer,
    stats: Buffer,
    scratch_a: TextureView,
    scratch_b: TextureView,
    raw_noise: TextureView,
    sampled_dummy: [TextureView; 2],
    storage16_dummy: [TextureView; 2],
    storage8_dummy: [TextureView; 2],
    grain_color_mips: Vec<TextureView>,
    grain_shape_mips: Vec<TextureView>,
    detail_color_mips: Vec<TextureView>,
    detail_shape_mips: Vec<TextureView>,
    noise_mips: Vec<TextureView>,
    ripple_view: TextureView,
    bgl: BindGroupLayout,
    started: Instant,
}

/// Render world state of the startup bake.
#[derive(Resource, Default)]
pub(crate) struct SandBakeRender {
    main: Option<SandBakeMain>,
    rev: Option<u64>,
    pipelines: Option<[CachedComputePipelineId; 12]>,
    status: String,
    done: bool,
    gpu: Option<SandBakeGpu>,
}

/// The bake's bind group layout: every entry point shares it (group 0: 0 `BakeParams`, 1/2 source textures, 3/4
/// rgba16float and 5/6 rgba8unorm write targets, 7/8 `read_write` buffers, 9 read-only buffer, 10 `read_write` buffer).
fn layout() -> BindGroupLayoutDescriptor {
    let filtered = TextureSampleType::Float { filterable: true };
    let storage16 = texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly);
    let storage8 = texture_storage_2d(TextureFormat::Rgba8Unorm, StorageTextureAccess::WriteOnly);
    BindGroupLayoutDescriptor::new(
        "terrain_sand_bake",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer_sized(false, NonZeroU64::new(BAKE_PARAMS_SIZE as u64))),
                (1, texture_2d(filtered)),
                (2, texture_2d(filtered)),
                (3, storage16),
                (4, storage16),
                (5, storage8),
                (6, storage8),
                (7, storage_buffer_sized(false, None)),
                (8, storage_buffer_sized(false, None)),
                (9, storage_buffer_read_only_sized(false, None)),
                (10, storage_buffer_sized(false, None)),
            ),
        ),
    )
}

pub(crate) fn extract(main: ResMut<MainWorld>, mut bake: ResMut<SandBakeRender>, shader: Option<Res<SandBakeShader>>) {
    let shader = shader.map(|s| s.0.clone());
    let maps = main.get_resource::<SandMaps>();
    match (maps, shader) {
        (Some(maps), Some(shader)) if maps.created => {
            let h = &maps.handles;
            bake.main = Some(SandBakeMain {
                rev: maps.rev,
                shader,
                ids: [h.grain_color.id(), h.grain_shape.id(), h.detail_color.id(), h.detail_shape.id(), h.noise.id(), h.ripple.id()],
                ready: maps.ready.clone(),
                wind_steps: maps.wind_steps,
                ripple_steps: maps.ripple_steps,
            });
        }
        _ => bake.main = None,
    }
}

fn put_f32(out: &mut [u8; BAKE_PARAMS_SIZE], at: usize, x: f32) {
    out[at..at + 4].copy_from_slice(&x.to_le_bytes());
}

fn params_bytes(tile: f32, height_range: f32, slope_range: f32, tone_scale: f32, reach: f32, count: u32, wind_on: f32) -> [u8; BAKE_PARAMS_SIZE] {
    let mut out = [0u8; BAKE_PARAMS_SIZE];
    put_f32(&mut out, 0, tile);
    put_f32(&mut out, 4, height_range);
    put_f32(&mut out, 8, slope_range);
    put_f32(&mut out, 12, tone_scale);
    put_f32(&mut out, 16, reach);
    out[20..24].copy_from_slice(&count.to_le_bytes());
    put_f32(&mut out, 24, wind_on);
    out
}

fn uniform(device: &RenderDevice, label: &'static str, bytes: [u8; BAKE_PARAMS_SIZE]) -> Buffer {
    device.create_buffer_with_data(&BufferInitDescriptor { label: Some(label), contents: &bytes, usage: BufferUsages::UNIFORM })
}

fn raw_texture(device: &RenderDevice, label: &'static str, size: u32, format: TextureFormat) -> TextureView {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&TextureViewDescriptor::default())
}

fn mip_views(texture: &Texture, mips: u32) -> Vec<TextureView> {
    (0..mips)
        .map(|m| {
            texture.create_view(&TextureViewDescriptor {
                base_mip_level: m,
                mip_level_count: Some(1),
                ..TextureViewDescriptor::default()
            })
        })
        .collect()
}

impl SandBakeGpu {
    fn new(device: &RenderDevice, bgl: &BindGroupLayout, images: &RenderAssets<GpuImage>, main: &SandBakeMain) -> Option<Self> {
        let get = |k: usize| images.get(main.ids[k]).map(|g| (g.texture.clone(), g.texture_descriptor.mip_level_count));
        let grain = get(0)?;
        let grain_shape = get(1)?;
        let detail = get(2)?;
        let detail_shape = get(3)?;
        let noise = get(4)?;
        let ripple = get(5)?;
        let mips = |(t, n): (Texture, u32)| mip_views(&t, n);
        let grain_color_mips = mips(grain);
        let grain_shape_mips = mips(grain_shape);
        let detail_color_mips = mips(detail);
        let detail_shape_mips = mips(detail_shape);
        let noise_mips = mips(noise);
        let ripple_view = mip_views(&ripple.0, 1).remove(0);
        let scratch_a = raw_texture(device, "terrain_sand_scratch_a", SAND_GRAIN_SIZE, TextureFormat::Rgba16Float);
        let scratch_b = raw_texture(device, "terrain_sand_scratch_b", SAND_GRAIN_SIZE, TextureFormat::Rgba16Float);
        let raw_noise = raw_texture(device, "terrain_sand_raw_noise", SAND_NOISE_SIZE, TextureFormat::Rgba16Float);
        let sampled_dummy = [
            raw_texture(device, "terrain_sand_sampled_dummy_0", 1, TextureFormat::Rgba16Float),
            raw_texture(device, "terrain_sand_sampled_dummy_1", 1, TextureFormat::Rgba16Float),
        ];
        let storage16_dummy = [
            raw_texture(device, "terrain_sand_storage16_dummy_0", 1, TextureFormat::Rgba16Float),
            raw_texture(device, "terrain_sand_storage16_dummy_1", 1, TextureFormat::Rgba16Float),
        ];
        let storage8_dummy = [
            raw_texture(device, "terrain_sand_storage8_dummy_0", 1, TextureFormat::Rgba8Unorm),
            raw_texture(device, "terrain_sand_storage8_dummy_1", 1, TextureFormat::Rgba8Unorm),
        ];
        let storage = |label: &'static str, bytes: u64| {
            device.create_buffer(&BufferDescriptor { label: Some(label), size: bytes, usage: BufferUsages::STORAGE, mapped_at_creation: false })
        };
        let field_bytes = u64::from(RIPPLE_GRID) * u64::from(RIPPLE_GRID) * 16;
        Some(Self {
            // tunables: const (Swash sand.wgsl constants: the bake params; verbatim)
            grain_params: uniform(device, "terrain_sand_grain_params", params_bytes(0.5, 0.0024, 1.6, 0.5, 1.0, 0, 0.0)),
            detail_params: uniform(device, "terrain_sand_detail_params", params_bytes(2.6, 0.006, 0.5, 0.5, 1.0, 0, 0.0)),
            noise_params: uniform(device, "terrain_sand_noise_params", params_bytes(0.0, 0.0, 0.0, 0.0, 0.0, SAND_NOISE_SIZE * SAND_NOISE_SIZE, 0.0)),
            ripple_wind: uniform(device, "terrain_sand_ripple_wind", params_bytes(0.0, 0.0, 0.0, 0.0, 0.0, RIPPLE_GRID, 1.0)),
            ripple_wave: uniform(device, "terrain_sand_ripple_wave", params_bytes(0.0, 0.0, 0.0, 0.0, 0.0, RIPPLE_GRID, 0.0)),
            ripple_pack: uniform(device, "terrain_sand_ripple_pack", params_bytes(0.0, 0.0, 0.0, 0.0, 0.0, RIPPLE_GRID, 0.0)),
            field_a: storage("terrain_sand_field_a", field_bytes),
            field_b: storage("terrain_sand_field_b", field_bytes),
            bins: storage("terrain_sand_bins", 2048 * 4),
            stats: storage("terrain_sand_stats", 520 * 16),
            scratch_a,
            scratch_b,
            raw_noise,
            sampled_dummy,
            storage16_dummy,
            storage8_dummy,
            grain_color_mips,
            grain_shape_mips,
            detail_color_mips,
            detail_shape_mips,
            noise_mips,
            ripple_view,
            bgl: bgl.clone(),
            started: Instant::now(),
        })
    }

    /// One bind group of the shared layout: every binding is filled, unused ones with a dummy of the right kind.
    #[allow(clippy::too_many_arguments)]
    fn group(
        &self,
        device: &RenderDevice,
        params: &Buffer,
        src_a: &TextureView,
        src_b: &TextureView,
        out_a: &TextureView,
        out_b: &TextureView,
        out8_a: &TextureView,
        out8_b: &TextureView,
        read: &Buffer,
        write: &Buffer,
    ) -> BindGroup {
        device.create_bind_group(
            "terrain_sand_bake",
            &self.bgl,
            &BindGroupEntries::sequential((
                params.as_entire_binding(),
                src_a,
                src_b,
                out_a,
                out_b,
                out8_a,
                out8_b,
                self.bins.as_entire_binding(),
                self.stats.as_entire_binding(),
                read.as_entire_binding(),
                write.as_entire_binding(),
            )),
        )
    }
}

pub(crate) fn prepare(mut bake: ResMut<SandBakeRender>, device: Res<RenderDevice>, cache: Res<PipelineCache>, images: Res<RenderAssets<GpuImage>>) {
    let bake = &mut *bake;
    let Some(main) = bake.main.clone() else {
        bake.pipelines = None;
        bake.rev = None;
        bake.gpu = None;
        return;
    };
    if bake.rev != Some(main.rev) {
        let ids: [CachedComputePipelineId; 12] = std::array::from_fn(|i| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some(format!("terrain_sand_{}", ENTRIES[i]).into()),
                layout: vec![layout()],
                shader: main.shader.clone(),
                entry_point: Some(ENTRIES[i].into()),
                ..ComputePipelineDescriptor::default()
            })
        });
        bake.pipelines = Some(ids);
        bake.rev = Some(main.rev);
        bake.done = false;
        bake.gpu = None;
        bake.status.clear();
        main.ready.store(false, Ordering::Relaxed);
    }
    let Some(ids) = bake.pipelines else { return };
    let mut ready = true;
    for id in ids {
        match cache.get_compute_pipeline_state(id) {
            CachedPipelineState::Ok(_) => {}
            CachedPipelineState::Err(e) => {
                ready = false;
                if !matches!(
                    e,
                    bevy_shader::ShaderCacheError::ShaderNotLoaded(_) | bevy_shader::ShaderCacheError::ShaderImportNotYetAvailable
                ) {
                    let line = format!("terrain sand maps: pipeline error: {e}");
                    if bake.status != line {
                        log::error!("{line}");
                        bake.status = line;
                    }
                }
            }
            _ => ready = false,
        }
    }
    if !ready {
        return;
    }
    if bake.gpu.is_none() {
        let bgl = cache.get_bind_group_layout(&layout());
        let Some(gpu) = SandBakeGpu::new(&device, &bgl, &images, &main) else { return };
        if bake.status != "ready" {
            log::info!("terrain sand maps: pipeline ready, baking");
            bake.status = "ready".into();
        }
        bake.gpu = Some(gpu);
    }
}

pub(crate) fn run(mut bake: ResMut<SandBakeRender>, device: Res<RenderDevice>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let Some(ids) = bake.pipelines else { return };
    if bake.done {
        return;
    }
    let Some(gpu) = bake.gpu.as_ref() else { return };
    let (steps, wind_steps) = bake.main.as_ref().map_or((0, 0), |m| (m.ripple_steps, m.wind_steps.min(m.ripple_steps)));
    let mut pipes = Vec::with_capacity(12);
    for id in ids {
        let Some(p) = cache.get_compute_pipeline(id) else { return };
        pipes.push(p);
    }
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("terrain_sand_bake"), timestamp_writes: None });
    let span = diagnostics.pass_span(&mut pass, "terrain_sand_bake");
    {
    let mut dispatch = |entry: usize, group: &BindGroup, x: u32, y: u32| {
        pass.set_pipeline(pipes[entry]);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(x, y, 1);
    };
    let d: &RenderDevice = &device;
    let s = |size: u32| size.div_ceil(8);
    let [sd0, sd1] = &gpu.sampled_dummy;
    let [st0, st1] = &gpu.storage16_dummy;
    let [se0, se1] = &gpu.storage8_dummy;
    // 1. Grains and centimetre relief.
    let grains = s(SAND_GRAIN_SIZE);
    let group = gpu.group(d, &gpu.grain_params, sd0, sd1, &gpu.scratch_a, &gpu.scratch_b, se0, se1, &gpu.field_a, &gpu.field_b);
    dispatch(GRAIN, &group, grains, grains);
    let group = gpu.group(d, &gpu.grain_params, &gpu.scratch_a, &gpu.scratch_b, st0, st1, &gpu.grain_color_mips[0], &gpu.grain_shape_mips[0], &gpu.field_a, &gpu.field_b);
    dispatch(FINISH, &group, grains, grains);
    for mips in [&gpu.grain_color_mips, &gpu.grain_shape_mips] {
        for m in 1..mips.len() {
            let size = SAND_GRAIN_SIZE >> m;
            let group = gpu.group(d, &gpu.grain_params, &mips[m - 1], sd1, st0, st1, &mips[m], se1, &gpu.field_a, &gpu.field_b);
            dispatch(SHRINK8, &group, s(size), s(size));
        }
    }
    let group = gpu.group(d, &gpu.detail_params, sd0, sd1, &gpu.scratch_a, &gpu.scratch_b, se0, se1, &gpu.field_a, &gpu.field_b);
    dispatch(DETAIL, &group, grains, grains);
    let group = gpu.group(d, &gpu.detail_params, &gpu.scratch_a, &gpu.scratch_b, st0, st1, &gpu.detail_color_mips[0], &gpu.detail_shape_mips[0], &gpu.field_a, &gpu.field_b);
    dispatch(FINISH, &group, grains, grains);
    for mips in [&gpu.detail_color_mips, &gpu.detail_shape_mips] {
        for m in 1..mips.len() {
            let size = SAND_DETAIL_SIZE >> m;
            let group = gpu.group(d, &gpu.detail_params, &mips[m - 1], sd1, st0, st1, &mips[m], se1, &gpu.field_a, &gpu.field_b);
            dispatch(SHRINK8, &group, s(size), s(size));
        }
    }
    // 2. Noise, normalised by its own histogram.
    let noise = s(SAND_NOISE_SIZE);
    let group = gpu.group(d, &gpu.noise_params, sd0, sd1, &gpu.raw_noise, st1, se0, se1, &gpu.field_a, &gpu.field_b);
    dispatch(NOISE, &group, noise, noise);
    let group = gpu.group(d, &gpu.noise_params, &gpu.raw_noise, sd1, st0, st1, se0, se1, &gpu.field_a, &gpu.field_b);
    dispatch(MEASURE, &group, noise, noise);
    let group = gpu.group(d, &gpu.noise_params, sd0, sd1, st0, st1, se0, se1, &gpu.field_a, &gpu.field_b);
    dispatch(SUMMARISE, &group, 1, 1);
    let group = gpu.group(d, &gpu.noise_params, &gpu.raw_noise, sd1, &gpu.noise_mips[0], st1, se0, se1, &gpu.field_a, &gpu.field_b);
    dispatch(BALANCE, &group, noise, noise);
    for m in 1..gpu.noise_mips.len() {
        let size = SAND_NOISE_SIZE >> m;
        let group = gpu.group(d, &gpu.noise_params, &gpu.noise_mips[m - 1], sd1, &gpu.noise_mips[m], st1, se0, se1, &gpu.field_a, &gpu.field_b);
        dispatch(SHRINK16, &group, s(size), s(size));
    }
    // 3. Ripple envelope: seed, the relaxation steps (1300 by default), then pack.
    let grid = s(RIPPLE_GRID);
    let group = gpu.group(d, &gpu.ripple_wind, sd0, sd1, st0, st1, se0, se1, &gpu.field_b, &gpu.field_a);
    dispatch(RIPPLE_SEED, &group, grid, grid);
    for i in 0..steps {
        let params = if i < wind_steps { &gpu.ripple_wind } else { &gpu.ripple_wave };
        let (read, write) = if i % 2 == 0 { (&gpu.field_a, &gpu.field_b) } else { (&gpu.field_b, &gpu.field_a) };
        let group = gpu.group(d, params, sd0, sd1, st0, st1, se0, se1, read, write);
        dispatch(RIPPLE_RELAX, &group, grid, grid);
    }
    let ripple = s(SAND_RIPPLE_SIZE);
    // The last step wrote `field_a` after an even count, `field_b` after an odd one.
    let (last, other) = if steps % 2 == 0 { (&gpu.field_a, &gpu.field_b) } else { (&gpu.field_b, &gpu.field_a) };
    let group = gpu.group(d, &gpu.ripple_pack, sd0, sd1, &gpu.ripple_view, st1, se0, se1, last, other);
    dispatch(RIPPLE_PACK, &group, ripple, ripple);
    }
    span.end(&mut pass);
    drop(pass);
    let ms = gpu.started.elapsed().as_secs_f32() * 1e3;
    let ready_arc = bake.main.as_ref().map(|m| m.ready.clone());
    if let Some(ready) = ready_arc {
        ready.store(true, Ordering::Relaxed);
    }
    log::info!("terrain sand maps: baked in {ms:.1} ms");
    bake.done = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bake's step counts default to Swash's (1300 in all, 420 of them the wind's), come from the settings when the
    /// maps are made, and the pack reads the buffer the last step wrote whatever the parity.
    #[test]
    fn the_ripple_bake_steps_default_to_swash_and_follow_the_settings() {
        let maps = SandMaps::default();
        assert_eq!((maps.ripple_steps, maps.wind_steps), (1300, 420));
        let s = crate::TerrainSettings::default();
        assert_eq!((s.sand_ripple_steps, s.sand_wind_steps), (1300, 420));
        let mut store = sf_tunables::Tunables::default();
        store.register_any(&crate::TERRAIN_SAND_RIPPLE_STEPS).expect("registers");
        let id = store.id_of(&crate::TERRAIN_SAND_RIPPLE_STEPS).expect("registered");
        store.write(id, 801, sf_tunables::SetBy::User).expect("in range");
        let tuned = crate::TerrainSettings { sand_ripple_steps: store.read(id), ..s };
        assert_eq!(tuned.sand_ripple_steps, 801);
        assert_eq!(crate::TERRAIN_SAND_RIPPLE_STEPS.meta().lifetime, sf_tunables::Lifetime::Restart);
    }

    /// The images are made once per process with Swash's formats, mip chains, usage and sampler (`SandMaps.ts`).
    #[test]
    fn sand_map_images_have_swash_formats_mips_storage_and_sampler() {
        let mut images = Assets::<Image>::default();
        let mut maps = SandMaps::default();
        let h = maps.ensure(&mut images);
        assert!(maps.created && maps.rev == 1);
        let again = maps.ensure(&mut images);
        assert_eq!(again.grain_color.id(), h.grain_color.id(), "made once");
        assert_eq!(maps.rev, 1);
        let cases = [
            (&h.grain_color, TextureFormat::Rgba8Unorm, 12, SAND_GRAIN_SIZE),
            (&h.grain_shape, TextureFormat::Rgba8Unorm, 12, SAND_GRAIN_SIZE),
            (&h.detail_color, TextureFormat::Rgba8Unorm, 12, SAND_DETAIL_SIZE),
            (&h.detail_shape, TextureFormat::Rgba8Unorm, 12, SAND_DETAIL_SIZE),
            (&h.noise, TextureFormat::Rgba16Float, 11, SAND_NOISE_SIZE),
            (&h.ripple, TextureFormat::Rgba16Float, 1, SAND_RIPPLE_SIZE),
        ];
        for (handle, format, mips, size) in cases {
            let image = images.get(handle).expect("image");
            let d = &image.texture_descriptor;
            assert_eq!((d.format, d.mip_level_count, d.size.width), (format, mips, size));
            assert!(d.usage.contains(TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING));
            match &image.sampler {
                ImageSampler::Descriptor(s) => {
                    assert_eq!((s.address_mode_u, s.min_filter, s.mipmap_filter), (ImageAddressMode::Repeat, ImageFilterMode::Linear, ImageFilterMode::Linear));
                    assert_eq!(s.anisotropy_clamp, 8);
                }
                ImageSampler::Default => panic!("default sampler"),
            }
        }
    }

    /// `BakeParams` bytes sit at the WGSL uniform offsets (0..4 floats, count u32 at 20, windOn at 24, size 32).
    #[test]
    fn bake_params_layout_matches_the_shader() {
        let b = params_bytes(0.5, 0.0024, 1.6, 0.5, 1.0, 1024 * 1024, 1.0);
        assert_eq!(b.len(), 32);
        let w = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        assert_eq!(w(0), 0.5f32.to_bits());
        assert_eq!(w(4), 0.0024f32.to_bits());
        assert_eq!(w(8), 1.6f32.to_bits());
        assert_eq!(w(12), 0.5f32.to_bits());
        assert_eq!(w(16), 1.0f32.to_bits());
        assert_eq!(w(20), 1024 * 1024);
        assert_eq!(w(24), 1.0f32.to_bits());
        assert_eq!(w(28), 0.0f32.to_bits());
    }
}
