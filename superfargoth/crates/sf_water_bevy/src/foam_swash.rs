//! Swash's foam look and its start-up bakes (`shore-sim.md` F1; Swash `src/render/foam/foamTextures.ts`,
//! `src/render/foam/foamBake.wgsl` and `src/shaders/foam.wgsl` at 339d120, MIT).
//!
//! Swash bakes four tiling look-up textures on the GPU once at start-up and never stores them:
//!
//! - `lace`: rgba16float 2048² (Gaussian rank of the lace field, its gradient per metre, its square), full mips;
//! - `raft`: rgba8unorm 2048² (bubble height, position inside the bubble, pop order), full mips;
//! - `dome`: rgba16float 1024² (offset from the bubble centre in mm, distance to the edge in mm, pop order), full mips;
//! - `response`: rgba16float 64 x 16 (average white, film, pit and dim share for a thickness and its spread), no mips.
//!
//! The bake (`shaders/water_foam_bake.wesl`) runs once in the render world (`RenderGraphSystems::Begin`), one compute
//! pass over its entry points (the disc packings and ranking included). The look itself is `shaders/water_foam_swash.wesl`
//! (Swash `foam.wgsl` verbatim maths), sampled by `water_material.wesl` under `water.foam.style = swash`.
//!
//! Inside the shore window the look reads the solver's full-resolution `foam`, `drift`, `slope` and `rollers` textures
//! through the look images of [`FoamLookImages`]: `sf_shore_bevy` copies them into the Bevy images each frame (the
//! water material binds the images) and publishes [`WaterFoamLook`] (the grid's frame, the fade and the drift phase mix).

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    clippy::similar_names,
    clippy::many_single_char_names
)]

use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use bevy_asset::{AssetId, Assets, Handle, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_math::Vec2;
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

/// Texels per edge of the small bubble (`raft`) and lace maps (Swash `foamTextures.ts`: 2048, 1024 on low settings).
pub const FOAM_SWASH_SIZE: u32 = 2048; // tunables: const (texture format: baked map edge)
/// Texels per edge of the large bubbles (`dome`).
pub const FOAM_SWASH_DOME_SIZE: u32 = 1024; // tunables: const (texture format: baked map edge)
/// The response table's size, texels (thickness x spread).
pub const FOAM_SWASH_RESPONSE: (u32, u32) = (64, 16);
/// Histogram bins of a rank bake (Swash `BINS`).
const BINS: u32 = 4096;
/// `FoamBake` uniform size, bytes (3 x u32 + 13 x f32).
const BAKE_PARAMS_SIZE: usize = 64; // tunables: const (layout: uniform size in bytes)

/// Every bake entry point of `shaders/water_foam_bake.wesl`, in the order the bake runs them.
const ENTRIES: [&str; 15] = [
    "seed", "relax", "separate", "raster_raft", "finish_raft", "raster_dome", "raster_lace", "histogram", "cumulate", "rank_lace", "finish_lace",
    "mip8", "mip16", "respond", "respond_table",
];
const SEED: usize = 0;
const RELAX: usize = 1;
const SEPARATE: usize = 2; // tunables: const (layout: pass index)
const RASTER_RAFT: usize = 3;
const FINISH_RAFT: usize = 4;
const RASTER_DOME: usize = 5;
const RASTER_LACE: usize = 6;
const HISTOGRAM: usize = 7;
const CUMULATE: usize = 8;
const RANK_LACE: usize = 9;
const FINISH_LACE: usize = 10;
const MIP8: usize = 11;
const MIP16: usize = 12;
const RESPOND: usize = 13;
const RESPOND_TABLE: usize = 14;

/// One bake layer's parameters (`foamTextures.ts` `layers`; the `FoamBake` uniform of `water_foam_bake.wesl`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BakeLayer {
    pub(crate) grid: u32,
    pub(crate) size: u32,
    pub(crate) salt: u32,
    pub(crate) tile: f32,
    pub(crate) r_min: f32,
    pub(crate) r_max: f32,
    pub(crate) r_pow: f32,
    pub(crate) keep: f32,
    pub(crate) contact: f32,
    pub(crate) attract: f32,
    pub(crate) reach: f32,
    pub(crate) roam: f32,
    pub(crate) cluster: f32,
    pub(crate) cluster_freq: f32,
    pub(crate) smoothing: f32,
    pub(crate) solid_only: f32,
}

// tunables: const (fixtures: Swash foamTextures.ts layer tables, verbatim)
/// The raft layer: dense small bubbles (6.5 mm cells, bubbles 3.4 to 8.6 mm).
pub(crate) fn raft_layer() -> BakeLayer {
    BakeLayer {
        grid: 120, size: FOAM_SWASH_SIZE, salt: 1, tile: 0.78, r_min: 0.26, r_max: 0.66, r_pow: 1.7, keep: 0.95, contact: 0.80, attract: 0.15, reach: 0.4,
        roam: 1.6, cluster: 0.0, cluster_freq: 8.0, smoothing: 0.0, solid_only: 1.0,
    }
}
/// The dome layer: sparse large bubbles (2.7 cm cells, bubbles 9 to 33 mm).
pub(crate) fn dome_layer() -> BakeLayer {
    BakeLayer {
        grid: 52, size: FOAM_SWASH_DOME_SIZE, salt: 2, tile: 1.4, r_min: 0.16, r_max: 0.62, r_pow: 1.3, keep: 0.9, contact: 1.0, attract: 0.35, reach: 0.5,
        roam: 1.2, cluster: 0.4, cluster_freq: 9.0, smoothing: 0.0, solid_only: 0.0,
    }
}
/// The lace layer: holes of 5 to 38 cm (13 cm cells) in foam.
pub(crate) fn lace_layer() -> BakeLayer {
    BakeLayer {
        grid: 48, size: FOAM_SWASH_SIZE, salt: 3, tile: 6.4, r_min: 0.20, r_max: 1.45, r_pow: 2.2, keep: 1.0, contact: 0.97, attract: 0.1, reach: 0.3,
        roam: 1.2, cluster: 0.4, cluster_freq: 8.0, smoothing: 12.0, solid_only: 0.0,
    }
}

/// The `FoamBake` uniform bytes for `layer` (field order of the WGSL struct).
pub(crate) fn bake_params(layer: &BakeLayer) -> [u8; BAKE_PARAMS_SIZE] {
    let mut out = [0u8; BAKE_PARAMS_SIZE];
    out[0..4].copy_from_slice(&layer.grid.to_le_bytes());
    out[4..8].copy_from_slice(&layer.size.to_le_bytes());
    out[8..12].copy_from_slice(&layer.salt.to_le_bytes());
    let mut at = 12;
    for v in [
        layer.tile, layer.r_min, layer.r_max, layer.r_pow, layer.keep, layer.contact, layer.attract, layer.reach, layer.roam, layer.cluster,
        layer.cluster_freq, layer.smoothing, layer.solid_only,
    ] {
        out[at..at + 4].copy_from_slice(&v.to_le_bytes());
        at += 4;
    }
    out
}

/// The baked foam look-up map handles, shared with [`crate::WaterExt`].
#[derive(Clone, Debug, Default)]
pub struct FoamSwashHandles {
    pub lace: Handle<Image>,
    pub raft: Handle<Image>,
    pub dome: Handle<Image>,
    pub response: Handle<Image>,
}

impl FoamSwashHandles {
    /// 1x1 stand-ins for a host drawing water without the bake (the placeholders of [`crate::WaterImages`]).
    #[must_use]
    pub fn placeholder(assets: &mut Assets<Image>) -> Self {
        let one = |assets: &mut Assets<Image>, format: TextureFormat| {
            let mut image = Image::new_uninit(
                Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                TextureDimension::D2,
                format,
                RenderAssetUsages::all(),
            );
            image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
            image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                mag_filter: ImageFilterMode::Linear,
                min_filter: ImageFilterMode::Linear,
                mipmap_filter: ImageFilterMode::Linear,
                ..ImageSamplerDescriptor::default()
            });
            assets.add(image)
        };
        Self {
            lace: one(assets, TextureFormat::Rgba16Float),
            raft: one(assets, TextureFormat::Rgba8Unorm),
            dome: one(assets, TextureFormat::Rgba16Float),
            response: one(assets, TextureFormat::Rgba16Float),
        }
    }
}

/// Main world: the baked foam look-up maps, made once when the water plugin starts; `ready` turns true once the
/// render world's start-up bake finished (the material samples the images regardless).
#[derive(Resource, Clone, Debug, Default)]
pub struct FoamSwashMaps {
    pub handles: FoamSwashHandles,
    pub created: bool,
    pub rev: u64,
    pub ready: Arc<AtomicBool>,
    pub bake_ms: f32,
}

fn tiled_image(size: u32, height: u32, format: TextureFormat, mips: u32) -> Image {
    let mut image = Image::new_uninit(
        Extent3d { width: size, height, depth_or_array_layers: 1 },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = mips;
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        // tunables: const (Swash foamTextures.ts: anisotropy 8)
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::default()
    });
    image
}

impl FoamSwashMaps {
    /// The baked map handles, making the images in `images` on first call.
    pub fn ensure(&mut self, images: &mut Assets<Image>) -> FoamSwashHandles {
        if !self.created {
            let full = FOAM_SWASH_SIZE.ilog2() + 1;
            self.handles = FoamSwashHandles {
                lace: images.add(tiled_image(FOAM_SWASH_SIZE, FOAM_SWASH_SIZE, TextureFormat::Rgba16Float, full)),
                raft: images.add(tiled_image(FOAM_SWASH_SIZE, FOAM_SWASH_SIZE, TextureFormat::Rgba8Unorm, full)),
                dome: images.add(tiled_image(FOAM_SWASH_DOME_SIZE, FOAM_SWASH_DOME_SIZE, TextureFormat::Rgba16Float, FOAM_SWASH_DOME_SIZE.ilog2() + 1)),
                response: images.add(tiled_image(FOAM_SWASH_RESPONSE.0, FOAM_SWASH_RESPONSE.1, TextureFormat::Rgba16Float, 1)),
            };
            self.created = true;
            self.rev += 1;
        }
        self.handles.clone()
    }
}

/// The solver-look images the water material binds for the Swash foam style inside the shore window: the solver's
/// `foam`, `drift`, `slope` (cells²) and `rollers` (blocks²), copied into these Bevy images by `sf_shore_bevy`.
#[derive(Clone, Debug, Default)]
pub struct FoamLookImages {
    pub foam: Handle<Image>,
    pub drift: Handle<Image>,
    pub slope: Handle<Image>,
    pub rollers: Handle<Image>,
    /// Side of the grid the current images were made for (0: none yet).
    pub cells: u32,
    /// Side of the rollers block map.
    pub blocks: u32,
}

/// The handles of the look images at one grid size.
#[derive(Clone, Debug)]
pub struct FoamLookHandles {
    pub foam: Handle<Image>,
    pub drift: Handle<Image>,
    pub slope: Handle<Image>,
    pub rollers: Handle<Image>,
}

fn sim_look_image(size: u32, format: TextureFormat) -> Image {
    let mut image = Image::new_uninit(
        Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = 1;
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    // Swash's simulation sampler: linear, clamp (`Water.ts`).
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::default()
    });
    image
}

impl FoamLookImages {
    /// A 1x1 stand-in set for a host that draws water with no shore running.
    #[must_use]
    pub fn placeholder(assets: &mut Assets<Image>) -> Self {
        let one = |assets: &mut Assets<Image>, format: TextureFormat| {
            let mut image = Image::new_uninit(
                Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                TextureDimension::D2,
                format,
                RenderAssetUsages::all(),
            );
            image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
            image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::ClampToEdge,
                address_mode_v: ImageAddressMode::ClampToEdge,
                mag_filter: ImageFilterMode::Linear,
                min_filter: ImageFilterMode::Linear,
                ..ImageSamplerDescriptor::default()
            });
            assets.add(image)
        };
        Self {
            foam: one(assets, TextureFormat::Rgba16Float),
            drift: one(assets, TextureFormat::Rgba32Float),
            slope: one(assets, TextureFormat::Rgba16Float),
            rollers: one(assets, TextureFormat::Rgba16Float),
            cells: 0,
            blocks: 0,
        }
    }

    /// The look handles, equal to the fields.
    #[must_use]
    pub fn handles(&self) -> FoamLookHandles {
        FoamLookHandles { foam: self.foam.clone(), drift: self.drift.clone(), slope: self.slope.clone(), rollers: self.rollers.clone() }
    }
}

/// Makes (or keeps, when the sizes match) the solver-look images of a `cells`² grid with a `blocks`² roller map in
/// `water_images`, returning their handles. Called by the shore's host each frame while its window runs.
pub fn ensure_look_images(cells: u32, blocks: u32, images: &mut Assets<Image>, water_images: &mut crate::WaterImages) -> FoamLookHandles {
    if water_images.foam_look.cells != cells || water_images.foam_look.blocks != blocks {
        water_images.foam_look = FoamLookImages {
            foam: images.add(sim_look_image(cells, TextureFormat::Rgba16Float)),
            drift: images.add(sim_look_image(cells, TextureFormat::Rgba32Float)),
            slope: images.add(sim_look_image(cells, TextureFormat::Rgba16Float)),
            rollers: images.add(sim_look_image(blocks, TextureFormat::Rgba16Float)),
            cells,
            blocks,
        };
    }
    water_images.foam_look.handles()
}

/// `WaterFoamLook` (published by the shore each frame while its window runs; `None` without one): the grid's frame in
/// world XZ, its side m, cells per side, the fade 0..1 into the map and the drift phase B blend weight (`DriftTick::mix`).
/// The water draw uses it to read the simulation's foam, drift, slope and roller textures for the Swash foam style.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct WaterFoamLook {
    /// The grid's centre, world (x, z).
    pub at: Vec2,
    /// Local +X and +Z of the grid in world (x, z), unit.
    pub ex: Vec2,
    pub ez: Vec2,
    /// Side of the grid, m.
    pub size: f32,
    /// Cells per side of the solver grid.
    pub cells: f32,
    /// Map weight 0..1 (0 during warm-up).
    pub fade: f32,
    /// Blend weight of drift phase B (`DriftTick::mix`).
    pub drift_mix: f32,
}

/// The bake shader's handle, in the render world.
#[derive(Resource, Clone, Debug)]
pub struct FoamSwashBakeShader(pub Handle<Shader>);

#[derive(Clone)]
struct BakeMain {
    rev: u64,
    shader: Handle<Shader>,
    ids: [AssetId<Image>; 4],
    ready: Arc<AtomicBool>,
}

struct BakeGpu {
    bgl: BindGroupLayout,
    params: [Buffer; 3],
    discs: [[Buffer; 2]; 3],
    bins: [Buffer; 2],
    cdf: [Buffer; 2],
    curve: Buffer,
    /// The placeholder buffer the call sites pass for unused storage bindings, and the per-access dummies it maps to
    /// (one read-only, four read-write: a dispatch may not bind one buffer read-write and read-only, nor twice writable).
    dummy_storage: Buffer,
    dummy_bufs: [Buffer; 5],
    raft_mips: Vec<TextureView>,
    dome_mips: Vec<TextureView>,
    lace_mips: Vec<TextureView>,
    response_view: TextureView,
    raw_raft: TextureView,
    raw_lace: TextureView,
    raw_lace_ranked: TextureView,
    dummy_raw: TextureView,
    dummy_raw_out: TextureView,
    dummy_dst16: TextureView,
    dummy_dst8: TextureView,
    started: Instant,
}

/// Render world state of the start-up bake.
#[derive(Resource, Default)]
pub(crate) struct FoamSwashBakeRender {
    main: Option<BakeMain>,
    rev: Option<u64>,
    pipelines: Option<[CachedComputePipelineId; 15]>,
    status: String,
    done: bool,
    gpu: Option<BakeGpu>,
}

/// The bake's bind group layout, shared by every entry point (group 0: 0 `FoamBake` uniform, 1/2 discs read/write
/// storage, 3 raw texture, 4 raw storage, 5 bins, 6 cdf write, 7 cdf read, 8 rgba16float storage, 9 rgba8unorm
/// storage, 10 curve write, 11 curve read).
fn layout() -> BindGroupLayoutDescriptor {
    let raw_type = TextureSampleType::Float { filterable: false };
    let storage16 = texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly);
    let storage8 = texture_storage_2d(TextureFormat::Rgba8Unorm, StorageTextureAccess::WriteOnly);
    let storage_raw = texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly);
    BindGroupLayoutDescriptor::new(
        "water_foam_bake",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer_sized(false, NonZeroU64::new(BAKE_PARAMS_SIZE as u64))),
                (1, storage_buffer_read_only_sized(false, None)),
                (2, storage_buffer_sized(false, None)),
                (3, texture_2d(raw_type)),
                (4, storage_raw),
                (5, storage_buffer_sized(false, None)),
                (6, storage_buffer_sized(false, None)),
                (7, storage_buffer_read_only_sized(false, None)),
                (8, storage16),
                (9, storage8),
                (10, storage_buffer_sized(false, None)),
                (11, storage_buffer_read_only_sized(false, None)),
            ),
        ),
    )
}

pub(crate) fn extract(main: ResMut<MainWorld>, mut bake: ResMut<FoamSwashBakeRender>, shader: Option<Res<FoamSwashBakeShader>>) {
    let shader = shader.map(|s| s.0.clone());
    let maps = main.get_resource::<FoamSwashMaps>();
    match (maps, shader) {
        (Some(maps), Some(shader)) if maps.created => {
            let h = &maps.handles;
            bake.main = Some(BakeMain {
                rev: maps.rev,
                shader,
                ids: [h.lace.id(), h.raft.id(), h.dome.id(), h.response.id()],
                ready: maps.ready.clone(),
            });
        }
        _ => bake.main = None,
    }
}

fn uniform(device: &RenderDevice, label: &'static str, contents: [u8; BAKE_PARAMS_SIZE]) -> Buffer {
    device.create_buffer_with_data(&BufferInitDescriptor { label: Some(label), contents: &contents, usage: BufferUsages::UNIFORM })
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

impl BakeGpu {
    fn new(device: &RenderDevice, bgl: &BindGroupLayout, images: &RenderAssets<GpuImage>, main: &BakeMain) -> Option<Self> {
        let get = |k: usize| images.get(main.ids[k]).map(|g| (g.texture.clone(), g.texture_descriptor.mip_level_count));
        let lace = get(0)?;
        let raft = get(1)?;
        let dome = get(2)?;
        let response = get(3)?;
        let mips = |(t, n): (Texture, u32)| mip_views(&t, n);
        let storage = |label: &'static str, bytes: u64, zero: bool| {
            if zero {
                device.create_buffer(&BufferDescriptor { label: Some(label), size: bytes, usage: BufferUsages::STORAGE | BufferUsages::COPY_DST, mapped_at_creation: false })
            } else {
                device.create_buffer(&BufferDescriptor { label: Some(label), size: bytes, usage: BufferUsages::STORAGE, mapped_at_creation: false })
            }
        };
        let discs = |label: &'static str, grid: u32| {
            let bytes = u64::from(grid) * u64::from(grid) * 16;
            [storage(label, bytes, false), storage(label, bytes, false)]
        };
        let layers = [raft_layer(), dome_layer(), lace_layer()];
        let params = [
            uniform(device, "foam_bake_raft", bake_params(&layers[0])),
            uniform(device, "foam_bake_dome", bake_params(&layers[1])),
            uniform(device, "foam_bake_lace", bake_params(&layers[2])),
        ];
        let discs_buf = [
            discs("foam.discs.raft", layers[0].grid),
            discs("foam.discs.dome", layers[1].grid),
            discs("foam.discs.lace", layers[2].grid),
        ];
        // The histogram's bins must start at zero; fresh buffers are zero-initialised, and we hand out separate ones
        // for the two rank bakes and reset them before each bake (the bake runs once).
        let bins = [storage("foam.bins.raft", u64::from(BINS) * 4, true), storage("foam.bins.lace", u64::from(BINS) * 4, true)];
        let cdf_bytes = u64::from(BINS + 1) * 4;
        let cdf = [storage("foam.cdf.raft", cdf_bytes, false), storage("foam.cdf.lace", cdf_bytes, false)];
        let curve = storage("foam.curve", 64 * 64 * 16, false);
        let dummy_storage = storage("foam.bake.dummy", 16, false);
        let dummy_bufs = std::array::from_fn(|k| storage(["foam.bake.dummy_ro", "foam.bake.dummy_rw0", "foam.bake.dummy_rw1", "foam.bake.dummy_rw2", "foam.bake.dummy_rw3"][k], 16, false));
        let response_view = mip_views(&response.0, 1).remove(0);
        Some(Self {
            bgl: bgl.clone(),
            params,
            discs: discs_buf,
            bins,
            cdf,
            curve,
            dummy_storage,
            dummy_bufs,
            raft_mips: mips(raft),
            dome_mips: mips(dome),
            lace_mips: mips(lace),
            response_view,
            raw_raft: raw_texture(device, "foam.raft.raw", FOAM_SWASH_SIZE, TextureFormat::Rgba32Float),
            raw_lace: raw_texture(device, "foam.lace.raw", FOAM_SWASH_SIZE, TextureFormat::Rgba32Float),
            raw_lace_ranked: raw_texture(device, "foam.lace.ranked", FOAM_SWASH_SIZE, TextureFormat::Rgba32Float),
            dummy_raw: raw_texture(device, "foam.dummy.raw", 1, TextureFormat::Rgba32Float),
            dummy_raw_out: raw_texture(device, "foam.dummy.rawout", 1, TextureFormat::Rgba32Float),
            dummy_dst16: raw_texture(device, "foam.dummy.dst16", 1, TextureFormat::Rgba16Float),
            dummy_dst8: raw_texture(device, "foam.dummy.dst8", 1, TextureFormat::Rgba8Unorm),
            started: Instant::now(),
        })
    }

    /// One bind group of the shared layout: every binding is filled, unused ones with a dummy of the right kind.
    #[allow(clippy::too_many_arguments)]
    fn group(
        &self,
        device: &RenderDevice,
        params: &Buffer,
        discs_in: &Buffer,
        discs_out: &Buffer,
        raw: &TextureView,
        raw_out: &TextureView,
        bins: &Buffer,
        cdf_out: &Buffer,
        cdf: &Buffer,
        dst16: &TextureView,
        dst8: &TextureView,
        curve_out: &Buffer,
        curve: &Buffer,
    ) -> BindGroup {
        fn pick<'a>(b: &'a Buffer, dummy: &'a Buffer, bufs: &'a [Buffer; 5], slot: usize) -> &'a Buffer {
            if std::ptr::eq(b, dummy) { &bufs[slot] } else { b }
        }
        let pick = |b, slot| pick(b, &self.dummy_storage, &self.dummy_bufs, slot);
        device.create_bind_group(
            "water_foam_bake",
            &self.bgl,
            &BindGroupEntries::sequential((
                params.as_entire_binding(),
                pick(discs_in, 0).as_entire_binding(),
                pick(discs_out, 1).as_entire_binding(),
                raw,
                raw_out,
                pick(bins, 2).as_entire_binding(),
                pick(cdf_out, 3).as_entire_binding(),
                pick(cdf, 0).as_entire_binding(),
                dst16,
                dst8,
                pick(curve_out, 4).as_entire_binding(),
                pick(curve, 0).as_entire_binding(),
            )),
        )
    }
}

pub(crate) fn prepare(mut bake: ResMut<FoamSwashBakeRender>, device: Res<RenderDevice>, cache: Res<PipelineCache>, images: Res<RenderAssets<GpuImage>>) {
    let bake = &mut *bake;
    let Some(main) = bake.main.clone() else {
        bake.pipelines = None;
        bake.rev = None;
        bake.gpu = None;
        return;
    };
    if bake.rev != Some(main.rev) {
        let ids: [CachedComputePipelineId; 15] = std::array::from_fn(|i| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some(format!("water_foam_bake_{}", ENTRIES[i]).into()),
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
                    let line = format!("water foam maps: pipeline error: {e}");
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
        let Some(gpu) = BakeGpu::new(&device, &bgl, &images, &main) else { return };
        if bake.status != "ready" {
            log::info!("water foam maps: pipeline ready, baking");
            bake.status = "ready".into();
        }
        bake.gpu = Some(gpu);
    }
}

pub(crate) fn run(mut bake: ResMut<FoamSwashBakeRender>, device: Res<RenderDevice>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let Some(ids) = bake.pipelines else { return };
    if bake.done {
        return;
    }
    let Some(gpu) = bake.gpu.as_ref() else { return };
    let mut pipes = Vec::with_capacity(15);
    for id in ids {
        let Some(p) = cache.get_compute_pipeline(id) else { return };
        pipes.push(p);
    }
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_foam_bake"), timestamp_writes: None });
    let span = diagnostics.pass_span(&mut pass, "water_foam_bake");
    {
        let mut dispatch = |entry: usize, group: &BindGroup, x: u32, y: u32| {
            pass.set_pipeline(pipes[entry]);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(x, y, 1);
        };
        let d: &RenderDevice = &device;
        let s = |n: u32| n.div_ceil(8);
        let [raft_p, dome_p, lace_p] = &gpu.params;
        let [[raft_a, raft_b], [dome_a, dome_b], [lace_a, lace_b]] = &gpu.discs;
        let [bins_raft, bins_lace] = &gpu.bins;
        let [cdf_raft, cdf_lace] = &gpu.cdf;
        let dummy = &gpu.dummy_storage;
        let raw_dummy = &gpu.dummy_raw;
        let raw_out_dummy = &gpu.dummy_raw_out;
        let dst16_dummy = &gpu.dummy_dst16;
        let dst8_dummy = &gpu.dummy_dst8;
        // A helper for the common case: bind only the needed buffers/textures, the rest dummies.
        macro_rules! go {
            ($entry:expr, $params:expr, $din:expr, $dout:expr, $raw:expr, $rawout:expr, $bins:expr, $cdfout:expr, $cdf:expr, $dst16:expr, $dst8:expr, $cout:expr, $cin:expr, $x:expr, $y:expr) => {{
                let grp = gpu.group(d, $params, $din, $dout, $raw, $rawout, $bins, $cdfout, $cdf, $dst16, $dst8, $cout, $cin);
                dispatch($entry, &grp, $x, $y);
            }};
        }

        // ---- raft: pack 120² discs (24 relax steps), raster, rank, finish, mips
        {
            let n = s(raft_layer().grid);
            go!(SEED, raft_p, dummy, raft_a, raw_dummy, raw_out_dummy, dummy, dummy, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
            let (mut a, mut b) = (raft_a, raft_b);
            for _ in 0..24 {
                go!(RELAX, raft_p, a, b, raw_dummy, raw_out_dummy, dummy, dummy, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
                std::mem::swap(&mut a, &mut b);
            }
            let n = s(FOAM_SWASH_SIZE);
            go!(RASTER_RAFT, raft_p, a, b, raw_dummy, &gpu.raw_raft, dummy, dummy, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
            go!(HISTOGRAM, raft_p, dummy, dummy, &gpu.raw_raft, raw_out_dummy, bins_raft, cdf_raft, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
            go!(CUMULATE, raft_p, dummy, dummy, raw_dummy, raw_out_dummy, bins_raft, cdf_raft, dummy, dst16_dummy, dst8_dummy, dummy, dummy, 1, 1);
            go!(FINISH_RAFT, raft_p, dummy, dummy, &gpu.raw_raft, raw_out_dummy, dummy, dummy, cdf_raft, dst16_dummy, &gpu.raft_mips[0], dummy, dummy, n, n);
            for m in 1..gpu.raft_mips.len() {
                let side = (FOAM_SWASH_SIZE >> m).max(1);
                go!(MIP8, raft_p, dummy, dummy, &gpu.raft_mips[m - 1], raw_out_dummy, dummy, dummy, dummy, dst16_dummy, &gpu.raft_mips[m], dummy, dummy, s(side), s(side));
            }
        }
        // ---- dome: pack 52² discs (60 relax steps + separate), raster, mips
        {
            let n = s(dome_layer().grid);
            go!(SEED, dome_p, dummy, dome_a, raw_dummy, raw_out_dummy, dummy, dummy, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
            let (mut a, mut b) = (dome_a, dome_b);
            for _ in 0..60 {
                go!(RELAX, dome_p, a, b, raw_dummy, raw_out_dummy, dummy, dummy, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
                std::mem::swap(&mut a, &mut b);
            }
            go!(SEPARATE, dome_p, a, b, raw_dummy, raw_out_dummy, dummy, dummy, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
            // `separate` writes into `b` (the call above passed a -> b), so the packed discs are in b.
            let n = s(FOAM_SWASH_DOME_SIZE);
            go!(RASTER_DOME, dome_p, b, a, raw_dummy, raw_out_dummy, dummy, dummy, dummy, &gpu.dome_mips[0], dst8_dummy, dummy, dummy, n, n);
            for m in 1..gpu.dome_mips.len() {
                let side = (FOAM_SWASH_DOME_SIZE >> m).max(1);
                go!(MIP16, dome_p, dummy, dummy, &gpu.dome_mips[m - 1], raw_out_dummy, dummy, dummy, dummy, &gpu.dome_mips[m], dst8_dummy, dummy, dummy, s(side), s(side));
            }
        }
        // ---- lace: pack 48² discs (60 relax steps), raster, rank, finish, mips
        {
            let n = s(lace_layer().grid);
            go!(SEED, lace_p, dummy, lace_a, raw_dummy, raw_out_dummy, dummy, dummy, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
            let (mut a, mut b) = (lace_a, lace_b);
            for _ in 0..60 {
                go!(RELAX, lace_p, a, b, raw_dummy, raw_out_dummy, dummy, dummy, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
                std::mem::swap(&mut a, &mut b);
            }
            let n = s(FOAM_SWASH_SIZE);
            go!(RASTER_LACE, lace_p, a, b, raw_dummy, &gpu.raw_lace, dummy, dummy, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
            go!(HISTOGRAM, lace_p, dummy, dummy, &gpu.raw_lace, raw_out_dummy, bins_lace, cdf_lace, dummy, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
            go!(CUMULATE, lace_p, dummy, dummy, raw_dummy, raw_out_dummy, bins_lace, cdf_lace, dummy, dst16_dummy, dst8_dummy, dummy, dummy, 1, 1);
            go!(RANK_LACE, lace_p, dummy, dummy, &gpu.raw_lace, &gpu.raw_lace_ranked, dummy, dummy, cdf_lace, dst16_dummy, dst8_dummy, dummy, dummy, n, n);
            go!(FINISH_LACE, lace_p, dummy, dummy, &gpu.raw_lace_ranked, raw_out_dummy, dummy, dummy, dummy, &gpu.lace_mips[0], dst8_dummy, dummy, dummy, n, n);
            for m in 1..gpu.lace_mips.len() {
                let side = (FOAM_SWASH_SIZE >> m).max(1);
                go!(MIP16, lace_p, dummy, dummy, &gpu.lace_mips[m - 1], raw_out_dummy, dummy, dummy, dummy, &gpu.lace_mips[m], dst8_dummy, dummy, dummy, s(side), s(side));
            }
        }
        // ---- response: average the millimetre look over the raft for each thickness and spread
        {
            let n = s(64);
            go!(RESPOND, raft_p, dummy, dummy, &gpu.raft_mips[0], raw_out_dummy, dummy, dummy, dummy, dst16_dummy, dst8_dummy, &gpu.curve, dummy, n, n);
            let (tx, ty) = (FOAM_SWASH_RESPONSE.0.div_ceil(4), FOAM_SWASH_RESPONSE.1.div_ceil(4));
            go!(RESPOND_TABLE, raft_p, dummy, dummy, raw_dummy, raw_out_dummy, dummy, dummy, dummy, &gpu.response_view, dst8_dummy, dummy, &gpu.curve, tx, ty);
        }
    }
    span.end(&mut pass);
    drop(pass);
    let ms = gpu.started.elapsed().as_secs_f32() * 1e3;
    let ready_arc = bake.main.as_ref().map(|m| m.ready.clone());
    if let Some(ready) = ready_arc {
        ready.store(true, Ordering::Relaxed);
    }
    log::info!("water foam maps: baked in {ms:.1} ms");
    bake.done = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The baked images are made once per process with Swash's formats, mip chains, usage and sampler.
    #[test]
    fn foam_swash_map_images_have_swash_formats_mips_storage_and_sampler() {
        let mut images = Assets::<Image>::default();
        let mut maps = FoamSwashMaps::default();
        let h = maps.ensure(&mut images);
        assert!(maps.created && maps.rev == 1);
        let again = maps.ensure(&mut images);
        assert_eq!(again.lace.id(), h.lace.id(), "made once");
        assert_eq!(maps.rev, 1);
        let cases = [
            (&h.lace, TextureFormat::Rgba16Float, 12, FOAM_SWASH_SIZE, FOAM_SWASH_SIZE),
            (&h.raft, TextureFormat::Rgba8Unorm, 12, FOAM_SWASH_SIZE, FOAM_SWASH_SIZE),
            (&h.dome, TextureFormat::Rgba16Float, 11, FOAM_SWASH_DOME_SIZE, FOAM_SWASH_DOME_SIZE),
            (&h.response, TextureFormat::Rgba16Float, 1, FOAM_SWASH_RESPONSE.0, FOAM_SWASH_RESPONSE.1),
        ];
        for (handle, format, mips, w, ht) in cases {
            let image = images.get(handle).expect("image");
            let d = &image.texture_descriptor;
            assert_eq!((d.format, d.mip_level_count, d.size.width, d.size.height), (format, mips, w, ht));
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

    /// The look images are sized to the grid and made once per size; the placeholders are 1x1.
    #[test]
    fn foam_look_images_take_the_grid_size_and_are_reused() {
        let mut images = Assets::<Image>::default();
        let placeholder = FoamLookImages::placeholder(&mut images);
        assert_eq!(placeholder.cells, 0);
        let mut water = crate::WaterImages::placeholder(&mut images);
        water.foam_look = placeholder;
        let a = ensure_look_images(128, 16, &mut images, &mut water);
        let same = ensure_look_images(128, 16, &mut images, &mut water);
        assert_eq!((a.foam.id(), a.drift.id(), a.slope.id(), a.rollers.id()), (same.foam.id(), same.drift.id(), same.slope.id(), same.rollers.id()));
        let d = &images.get(&a.foam).unwrap().texture_descriptor;
        assert_eq!((d.size.width, d.format, d.mip_level_count), (128, TextureFormat::Rgba16Float, 1));
        let d = &images.get(&a.drift).unwrap().texture_descriptor;
        assert_eq!((d.size.width, d.format), (128, TextureFormat::Rgba32Float));
        let d = &images.get(&a.rollers).unwrap().texture_descriptor;
        assert_eq!(d.size.width, 16);
        let b = ensure_look_images(64, 8, &mut images, &mut water);
        assert_ne!(a.foam.id(), b.foam.id(), "a new grid size makes new images");
        assert_eq!(water.foam_look.cells, 64);
    }

    /// `FoamBake` bytes sit at the shader's field offsets (grid, size, salt u32, then the floats; 64 bytes).
    #[test]
    fn foam_bake_params_layout_matches_the_shader() {
        let b = bake_params(&raft_layer());
        assert_eq!(b.len(), BAKE_PARAMS_SIZE);
        let w = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        assert_eq!(w(0), 120);
        assert_eq!(w(4), FOAM_SWASH_SIZE);
        assert_eq!(w(8), 1);
        assert_eq!(w(12), 0.78f32.to_bits());
        assert_eq!(w(16), 0.26f32.to_bits());
        assert_eq!(w(60), 1.0f32.to_bits());
    }
}
