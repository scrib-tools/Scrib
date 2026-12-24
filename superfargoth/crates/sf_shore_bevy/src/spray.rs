//! Everything that flies: splashes, drops torn from breakers, mist, drips and thrown sand (`shore-sim.md` slice S5).
//!
//! A port of Swash `src/render/spray/Spray.ts`, `optics.ts`, `veil.ts` and their shaders at commit `3ff9796` (MIT,
//! Copyright (c) 2026 Zicore; `superfargoth/THIRD_PARTY_NOTICES.md` "Swash"). Raw `wgpu` resources and encode on the
//! GPU, shared by the render world (`render.rs`) and the headless GPU tests (`spray_tests.rs`). The particles live in
//! two storage buffers, 48 bytes each (`SprayParticle`), compacted every frame by the compute passes `begin`, `move`,
//! `emit`, `surf` and `finish`; bursts from the CPU come through [`sf_shore::splash::Splashes`] (orders and sheets),
//! and the surf's own emission (`spray_surf`) reads the solver's `surface`, `flow`, `slope`, `rollers`, `solids` and
//! `sandHeight` textures. The drops draw as camera-facing quads from `drops.wgsl`; rings and specks land in the
//! landing map (`landing.wgsl`); the veil texture is baked at start (`veil.wgsl`); the phase table is `optics.ts`'s.

#![allow(clippy::too_many_arguments)]

use std::num::NonZeroU64;

use bevy_render::render_resource::binding_types::{
    sampler, storage_buffer_read_only_sized, storage_buffer_sized, texture_2d, texture_2d_array, texture_depth_2d,
    texture_storage_2d, uniform_buffer_sized,
};
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, SamplerBindingType, ShaderStages, StorageTextureAccess, TextureFormat,
    TextureSampleType,
};
use sf_shore::splash::{ORDER_FLOATS, SHEET_FLOATS, Splashes};

/// Most particles in the air at once, 48 bytes each and twice (`Spray.ts:183` default `capacity`).
pub const CAPACITY: u32 = 49152; // tunables: const (capacity: Swash SprayOptions default)
/// Pixels of the landing map (`Spray.ts:158` default).
pub const LANDING_SIZE: u32 = 2048; // tunables: const (capacity: Swash SprayOptions default)
/// Metres of the landing map's window (`Spray.ts:158` default).
pub const LANDING_EXTENT: f32 = 9.0; // tunables: const (Swash SprayOptions default)
/// Landing rings on water (`Spray.ts:96`).
pub const RINGS: u32 = 3072; // tunables: const (capacity: landing rings in the buffer)
/// Landing specks on sand (`Spray.ts:97`).
pub const SPECKS: u32 = 5120;
/// Samples per side of the emission grid (`Spray.ts:98`).
pub const GRID: u32 = 256;
/// Vertices of a crown sheet: 160 x 14 quads (`Spray.ts:100`).
pub const SHEET_VERTICES: u32 = 160 * 14 * 6;
/// Frames a counter needs at most to travel back to the CPU (`Spray.ts:102`).
pub const LATENCY: u32 = 8;
/// Seconds after the last sheaf of sand that its clouds may still throw shadows (`Spray.ts:104`).
pub const SHEAF_LIFE: f32 = 3.0;
/// Pixels of the phase table (`optics.ts:13`).
pub const PHASE_SIZE: usize = 512; // tunables: const (texture format: baked map edge)
/// Side of the veil texture (`veil.ts:6`).
pub const VEIL_SIZE: u32 = 512; // tunables: const (texture format: baked map edge)
/// `SprayFrame` size, bytes (WGSL uniform layout of `Spray.ts:169-172`).
pub const SPRAY_FRAME_SIZE: usize = 80; // tunables: const (layout: uniform size in bytes)
/// `SprayView` size, bytes (`Spray.ts:173`).
pub const SPRAY_VIEW_SIZE: usize = 432; // tunables: const (layout: uniform size in bytes)
/// `SprayLandingFrame` size, bytes (`Spray.ts:174`).
pub const SPRAY_LANDING_FRAME_SIZE: usize = 32; // tunables: const (layout: uniform size in bytes)

// ---------------------------------------------------------------------------------------------------------------
// Uniforms: the WGSL structs of `shore_spray_sim.wesl` and `shore_spray_drops.wesl`, byte for byte
// (Swash `gpu/struct.ts` lays fields out as WGSL's uniform address space).
// ---------------------------------------------------------------------------------------------------------------

fn put_f32(b: &mut [u8], o: usize, v: f32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_u32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_vec2(b: &mut [u8], o: usize, v: [f32; 2]) {
    put_f32(b, o, v[0]);
    put_f32(b, o + 4, v[1]);
}
fn put_vec3(b: &mut [u8], o: usize, v: [f32; 3]) {
    put_f32(b, o, v[0]);
    put_f32(b, o + 4, v[1]);
    put_f32(b, o + 8, v[2]);
}
fn put_mat4(b: &mut [u8], o: usize, m: &bevy_math::Mat4) {
    let a = m.to_cols_array();
    for (k, v) in a.iter().enumerate() {
        put_f32(b, o + k * 4, *v);
    }
}

/// `SprayFrame` (`Spray.ts:169-172`; 80 B).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SprayFrame {
    pub eye: [f32; 3],
    pub dt: f32,
    pub window: [f32; 3],
    pub time: f32,
    pub wind: [f32; 2],
    pub domain: f32,
    pub gain: f32,
    pub capacity: u32,
    pub ring_capacity: u32,
    pub speck_capacity: u32,
    pub seed: u32,
    pub order_count: u32,
    pub order_total: u32,
    pub grid: u32,
}

impl SprayFrame {
    #[must_use]
    pub fn to_bytes(&self) -> [u8; SPRAY_FRAME_SIZE] {
        let mut b = [0u8; SPRAY_FRAME_SIZE];
        put_vec3(&mut b, 0, self.eye);
        put_f32(&mut b, 12, self.dt);
        put_vec3(&mut b, 16, self.window);
        put_f32(&mut b, 28, self.time);
        put_vec2(&mut b, 32, self.wind);
        put_f32(&mut b, 40, self.domain);
        put_f32(&mut b, 44, self.gain);
        put_u32(&mut b, 48, self.capacity);
        put_u32(&mut b, 52, self.ring_capacity);
        put_u32(&mut b, 56, self.speck_capacity);
        put_u32(&mut b, 60, self.seed);
        put_u32(&mut b, 64, self.order_count);
        put_u32(&mut b, 68, self.order_total);
        put_u32(&mut b, 72, self.grid);
        b
    }
}

/// `SprayView` (`Spray.ts:173`; 432 B).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SprayView {
    pub view_proj: bevy_math::Mat4,
    pub inv_view_proj: bevy_math::Mat4,
    pub shadow0: bevy_math::Mat4,
    pub shadow1: bevy_math::Mat4,
    pub eye: [f32; 3],
    pub focal: f32,
    pub sun: [f32; 3],
    pub shutter: f32,
    pub illuminance: [f32; 3],
    pub reactive: f32,
    pub ambient: [f32; 3],
    pub time: f32,
    pub ground: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub eye_velocity: [f32; 3],
    pub lens: [f32; 2],
    pub size: [f32; 2],
    pub shadow_extents: [f32; 2],
    pub scene_offset: [f32; 2],
    pub domain: f32,
    /// Smallest radius in pixels a drop is drawn at (`shore.spray.min_px`); the 12 B after `domain` were padding.
    pub min_px: f32,
}

impl SprayView {
    #[must_use]
    pub fn to_bytes(&self) -> [u8; SPRAY_VIEW_SIZE] {
        let mut b = [0u8; SPRAY_VIEW_SIZE];
        put_mat4(&mut b, 0, &self.view_proj);
        put_mat4(&mut b, 64, &self.inv_view_proj);
        put_mat4(&mut b, 128, &self.shadow0);
        put_mat4(&mut b, 192, &self.shadow1);
        put_vec3(&mut b, 256, self.eye);
        put_f32(&mut b, 268, self.focal);
        put_vec3(&mut b, 272, self.sun);
        put_f32(&mut b, 284, self.shutter);
        put_vec3(&mut b, 288, self.illuminance);
        put_f32(&mut b, 300, self.reactive);
        put_vec3(&mut b, 304, self.ambient);
        put_f32(&mut b, 316, self.time);
        put_vec3(&mut b, 320, self.ground);
        put_vec3(&mut b, 336, self.right);
        put_vec3(&mut b, 352, self.up);
        put_vec3(&mut b, 368, self.eye_velocity);
        put_vec2(&mut b, 384, self.lens);
        put_vec2(&mut b, 392, self.size);
        put_vec2(&mut b, 400, self.shadow_extents);
        put_vec2(&mut b, 408, self.scene_offset);
        put_f32(&mut b, 416, self.domain);
        put_f32(&mut b, 420, self.min_px);
        b
    }
}

/// `SprayLandingFrame` (`Spray.ts:174`; 32 B).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SprayLandingFrame {
    pub window: [f32; 3],
    pub time: f32,
    pub ring_capacity: u32,
}

impl SprayLandingFrame {
    #[must_use]
    pub fn to_bytes(&self) -> [u8; SPRAY_LANDING_FRAME_SIZE] {
        let mut b = [0u8; SPRAY_LANDING_FRAME_SIZE];
        put_vec3(&mut b, 0, self.window);
        put_f32(&mut b, 12, self.time);
        put_u32(&mut b, 16, self.ring_capacity);
        b
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Bind group layouts (as Swash's `Kernel` derives them from each entry point's call graph, `gpu/kernel.ts:58-88`).
// ---------------------------------------------------------------------------------------------------------------

fn unfiltered() -> TextureSampleType {
    TextureSampleType::Float { filterable: false }
}
fn filtered() -> TextureSampleType {
    TextureSampleType::Float { filterable: true }
}
fn fixed(size: usize) -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    uniform_buffer_sized(false, Some(NonZeroU64::new(size as u64).expect("size nonzero")))
}

/// The sim pass without its indirect args: `{0 F, 1 source, 2 dest, 3 counts, 5 landings, 6 orders, 7 smp, 8 surface,
/// 9 flow, 10 solids, 11 sand, 12 sandState, 13 slope, 14 rollers}` (`sim.wgsl:12-27`). `move` dispatches indirectly
/// from `args`, so its bind group must not bind `args` as storage (wgpu refuses a buffer read as indirect and bound
/// storage in one dispatch; Swash's `Kernel` derives layouts per call graph, `gpu/kernel.ts:58-88`).
#[must_use]
pub fn sim_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_sim",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, fixed(SPRAY_FRAME_SIZE)),
                (1, storage_buffer_read_only_sized(false, None)),
                (2, storage_buffer_sized(false, None)),
                (3, storage_buffer_sized(false, None)),
                (5, storage_buffer_sized(false, None)),
                (6, storage_buffer_read_only_sized(false, None)),
                (7, sampler(SamplerBindingType::Filtering)),
                (8, texture_2d(filtered())),
                (9, texture_2d(filtered())),
                (10, texture_2d(filtered())),
                (11, texture_2d(filtered())),
                (12, texture_2d(filtered())),
                (13, texture_2d(filtered())),
                (14, texture_2d(filtered())),
            ),
        ),
    )
}

/// `spray_begin` and `spray_finish`: `{0 F, 3 counts, 4 args}` (`sim.wgsl:81-101`).
#[must_use]
pub fn sim_args_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_sim_args",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, fixed(SPRAY_FRAME_SIZE)),
                (3, storage_buffer_sized(false, None)),
                (4, storage_buffer_sized(false, None)),
            ),
        ),
    )
}

/// The landing marks: `{0 L, 1 landings}` (`landing.wgsl:8-9`).
#[must_use]
pub fn landing_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_landing",
        &BindGroupLayoutEntries::with_indices(ShaderStages::VERTEX, ((0, fixed(SPRAY_LANDING_FRAME_SIZE)), (1, storage_buffer_read_only_sized(false, None)))),
    )
}

/// `veil_make`: `{0 veilOut}` (`veil.wgsl:4-5`).
#[must_use]
pub fn veil_make_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_veil_make",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            ((0, texture_storage_2d(TextureFormat::Rgba8Unorm, StorageTextureAccess::WriteOnly)),),
        ),
    )
}

/// `veil_shrink`: `{0 veilOut, 1 veilIn}` (`veil.wgsl:66-67`).
#[must_use]
pub fn veil_shrink_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_veil_shrink",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, texture_storage_2d(TextureFormat::Rgba8Unorm, StorageTextureAccess::WriteOnly)),
                (1, texture_2d(unfiltered())),
            ),
        ),
    )
}

/// `spray_copy`: `{0 full, 1 fullSmp}` (`drops.wgsl:702-703`).
#[must_use]
pub fn copy_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_copy",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::FRAGMENT,
            ((0, texture_2d(filtered())), (1, sampler(SamplerBindingType::Filtering))),
        ),
    )
}

/// `spray_drop`: `{0 V, 1 particles, 2 phase, 3 smp, 4 shadowMap, 5 depthScene, 6 depthWater, 7 sheets, 8 background,
/// 9 surface, 10 veil, 11 tiling, 12 sandHeight}` (`drops.wgsl:4-16`).
#[must_use]
pub fn drop_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_drop",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::VERTEX_FRAGMENT,
            (
                (0, fixed(SPRAY_VIEW_SIZE)),
                (1, storage_buffer_read_only_sized(false, None)),
                (2, texture_2d(filtered())),
                (3, sampler(SamplerBindingType::Filtering)),
                (4, texture_2d_array(TextureSampleType::Depth)),
                (5, texture_depth_2d()),
                (6, texture_depth_2d()),
                (7, storage_buffer_read_only_sized(false, None)),
                (8, texture_2d(filtered())),
                (9, texture_2d(filtered())),
                (10, texture_2d(filtered())),
                (11, sampler(SamplerBindingType::Filtering)),
                (12, texture_2d(filtered())),
            ),
        ),
    )
}

/// `spray_sheet`: bindings `[0, 3, 4, 5, 6, 7, 8, 9]` of `drops.wgsl` (`Spray.ts:404`).
#[must_use]
pub fn sheet_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_sheet",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::VERTEX_FRAGMENT,
            (
                (0, fixed(SPRAY_VIEW_SIZE)),
                (3, sampler(SamplerBindingType::Filtering)),
                (4, texture_2d_array(TextureSampleType::Depth)),
                (5, texture_depth_2d()),
                (6, texture_depth_2d()),
                (7, storage_buffer_read_only_sized(false, None)),
                (8, texture_2d(filtered())),
                (9, texture_2d(filtered())),
            ),
        ),
    )
}

/// `spray_shade`: bindings `[0, 1, 3, 4, 5, 6, 9, 12]` of `drops.wgsl` (`Spray.ts:367-385`).
#[must_use]
pub fn shade_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_shade",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::VERTEX_FRAGMENT,
            (
                (0, fixed(SPRAY_VIEW_SIZE)),
                (1, storage_buffer_read_only_sized(false, None)),
                (3, sampler(SamplerBindingType::Filtering)),
                (4, texture_2d_array(TextureSampleType::Depth)),
                (5, texture_depth_2d()),
                (6, texture_depth_2d()),
                (9, texture_2d(filtered())),
                (12, texture_2d(filtered())),
            ),
        ),
    )
}

/// `spray_shadow`: `{0 V, 13 shadeMap}` of `drops.wgsl` (`Spray.ts:391-396`).
#[must_use]
pub fn shadow_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_spray_shadow",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::FRAGMENT,
            ((0, fixed(SPRAY_VIEW_SIZE)), (13, texture_2d(unfiltered()))),
        ),
    )
}

fn raw_layout(device: &wgpu::Device, desc: &BindGroupLayoutDescriptor) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &desc.entries })
}

/// The spray's explicit raw bind group layouts.
pub struct SprayLayouts {
    pub sim: wgpu::BindGroupLayout,
    pub sim_args: wgpu::BindGroupLayout,
    pub landing: wgpu::BindGroupLayout,
    pub veil_make: wgpu::BindGroupLayout,
    pub veil_shrink: wgpu::BindGroupLayout,
    pub copy: wgpu::BindGroupLayout,
    pub drop: wgpu::BindGroupLayout,
    pub sheet: wgpu::BindGroupLayout,
    pub shade: wgpu::BindGroupLayout,
    pub shadow: wgpu::BindGroupLayout,
}

/// The five compute pipelines of `spray.sim` (`Spray.ts:297-306`).
pub struct SprayComputePipelines<'a> {
    pub begin: &'a wgpu::ComputePipeline,
    pub move_: &'a wgpu::ComputePipeline,
    pub emit: &'a wgpu::ComputePipeline,
    pub surf: &'a wgpu::ComputePipeline,
    pub finish: &'a wgpu::ComputePipeline,
}

/// The two veil bake kernels (`veil.ts:14-15`).
pub struct SprayVeilPipelines<'a> {
    pub make: &'a wgpu::ComputePipeline,
    pub shrink: &'a wgpu::ComputePipeline,
}

/// The two landing mark pipelines (`Spray.ts:175-186`).
pub struct SprayLandingPipelines<'a> {
    pub ring: &'a wgpu::RenderPipeline,
    pub speck: &'a wgpu::RenderPipeline,
}

/// The draw pipelines (`Spray.ts:297-324`), one set per colour target format.
pub struct SprayDrawPipelines<'a> {
    pub copy: &'a wgpu::RenderPipeline,
    pub drop: &'a wgpu::RenderPipeline,
    pub sheet: &'a wgpu::RenderPipeline,
    pub shade: &'a wgpu::RenderPipeline,
    pub shadow: &'a wgpu::RenderPipeline,
}

// ---------------------------------------------------------------------------------------------------------------
// Phase table and texture (port of `optics.ts:15-56`, verbatim)
// ---------------------------------------------------------------------------------------------------------------

const PHASE_INDEX: [f64; 3] = [1.3312, 1.3340, 1.3395];

/// `phaseTable()` (`optics.ts:15-51`): radiance of a water ball per unit illuminance against the sun angle, RGB.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
pub fn phase_table(rays: usize) -> Vec<f32> {
    let size = PHASE_SIZE;
    let mut out = vec![0.0f32; size * 4];
    for (channel, n) in PHASE_INDEX.iter().enumerate() {
        let n = *n;
        let mut energy = vec![0.0f64; size];
        for k in 0..rays {
            let b = ((k as f64 + 0.5) / rays as f64).sqrt();
            let i = b.asin();
            let r = (b / n).asin();
            let c = i.cos();
            let t = r.cos();
            let fresnel = [((c - n * t) / (c + n * t)).powi(2), ((n * c - t) / (n * c + t)).powi(2)];
            for p in 0..4usize {
                let mut share = 0.0;
                for f in fresnel {
                    share += 0.5 * if p == 0 { f } else { (1.0 - f).powi(2) * f.powi(p as i32 - 1) };
                }
                let angle = if p == 0 {
                    std::f64::consts::PI - 2.0 * i
                } else {
                    (2.0 * (i - r) + (p as f64 - 1.0) * (std::f64::consts::PI - 2.0 * r)).abs() % (2.0 * std::f64::consts::PI)
                };
                let angle = if angle > std::f64::consts::PI { 2.0 * std::f64::consts::PI - angle } else { angle };
                let at = ((angle / std::f64::consts::PI) * size as f64).floor().min(size as f64 - 1.0) as usize;
                energy[at] += share / rays as f64;
            }
        }
        let raw: Vec<f64> = (0..size)
            .map(|j| {
                let lo = (j as f64 * std::f64::consts::PI) / size as f64;
                let hi = ((j + 1) as f64 * std::f64::consts::PI) / size as f64;
                energy[j] / (2.0 * std::f64::consts::PI * (lo.cos() - hi.cos()))
            })
            .collect();
        // Real drops wobble and differ in size: soften by about 1.6 degrees and add a little light from the side.
        let sigma = (1.6 / 180.0) * size as f64;
        let span = (3.0 * sigma).ceil() as i64;
        for j in 0..size as i64 {
            let mut sum = 0.0;
            let mut weight = 0.0;
            let mut d = -span;
            while d <= span {
                let w = (-0.5 * (d * d) as f64 / (sigma * sigma)).exp();
                let q = j + d;
                let a = usize::try_from(q.unsigned_abs()).unwrap_or(usize::MAX);
                let idx = if a >= size { usize::try_from(2 * size as i64 - 1 - q).unwrap_or(0) } else { a };
                let idx = idx.min(size - 1);
                sum += w * raw[idx];
                weight += w;
                d += 1;
            }
            out[j as usize * 4 + channel] = (sum / weight + 0.006) as f32;
        }
    }
    for j in 0..size {
        out[j * 4 + 3] = 1.0;
    }
    out
}

fn make_texture(device: &wgpu::Device, label: &str, width: u32, height: u32, depth_or_layers: u32, mips: u32, format: TextureFormat, usage: wgpu::TextureUsages) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: depth_or_layers },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn write_f16_texture(queue: &wgpu::Queue, texture: &wgpu::Texture, width: u32, height: u32, data: &[f32]) {
    let mut bytes = Vec::with_capacity(data.len() * 2);
    for v in data {
        bytes.extend_from_slice(&sf_shore::solids::f16_bits(*v).to_le_bytes());
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 8), rows_per_image: Some(height) },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
}

// ---------------------------------------------------------------------------------------------------------------
// The GPU spray (port of `Spray.ts:106-484`)
// ---------------------------------------------------------------------------------------------------------------

/// Solver textures the spray reads (`SprayInputs.water` of `Spray.ts:29-31` and `solids`, `sandHeight`, `sandState`).
pub struct SprayInputs<'a> {
    pub dt: f32,
    pub time: f32,
    pub eye: [f32; 3],
    pub forward: [f32; 3],
    pub wind: [f32; 2],
    pub domain: f32,
    pub surface: &'a wgpu::TextureView,
    pub flow: &'a wgpu::TextureView,
    pub slope: &'a wgpu::TextureView,
    pub rollers: &'a wgpu::TextureView,
    pub solids: &'a wgpu::TextureView,
    pub sand_height: &'a wgpu::TextureView,
    pub sand_state: Option<&'a wgpu::TextureView>,
}

/// Where the spray draws (`SprayTargets` of `Spray.ts:42-51`): the finished water image, its depth, the opaque depth
/// behind it, the surface and the bed for the sheet and shade passes. No motion target yet (Bevy's TAA vectors
/// come with the water draw, S3).
pub struct SprayTargets<'a> {
    pub color_view: &'a wgpu::TextureView,
    pub color_format: TextureFormat,
    /// The pixels the view covers from the target's corner: the whole target, or an upscaler's smaller picture.
    pub width: u32,
    pub height: u32,
    pub depth_scene_view: &'a wgpu::TextureView,
    pub depth_water_view: &'a wgpu::TextureView,
    pub scene_offset: [i32; 2],
    pub surface_view: &'a wgpu::TextureView,
    pub sand_view: &'a wgpu::TextureView,
}

/// `SprayCamera` (`Spray.ts:53-58`), with the shore's local-to-world matrix: the particles live in the shore's local
/// frame (`ShoreFrame`), the renderer's camera in the world.
#[derive(Clone, Copy, Debug)]
pub struct SprayCamera {
    pub view_proj: bevy_math::Mat4,
    pub position: bevy_math::Vec3,
    pub world_from_local: bevy_math::Mat4,
}

/// `SprayLight` (`Spray.ts:60-69`). `illuminance` and `ambient` in 10 klx. `shadow` is not yet wired to Bevy's
/// cascades (no sun disc/shadows in this slice's draw); `None` means fully lit, as Swash's `spray_visibility`
/// returns 1 when `shadowExtents.x <= 0`.
#[derive(Clone, Copy, Debug)]
pub struct SprayLight {
    pub sun: bevy_math::Vec3,
    pub illuminance: [f32; 3],
    pub ambient: [f32; 3],
    pub ground: Option<[f32; 3]>,
}

/// The spray's GPU resources and per-frame encode. Owned by the render world (`render.rs`) and by the headless GPU
/// tests; `new` uploads the phase table and allocates everything but the draw targets (sized in `encode_draw`).
pub struct SprayGpu {
    pub capacity: u32,
    pub landing_size: u32,
    pub landing_extent: f32,
    pub pool: [wgpu::Buffer; 2],
    pub counts: wgpu::Buffer,
    pub args: wgpu::Buffer,
    pub landings: wgpu::Buffer,
    pub orders: wgpu::Buffer,
    pub sheets: wgpu::Buffer,
    pub frame_uniform: wgpu::Buffer,
    pub view_uniform: wgpu::Buffer,
    pub land_uniform: wgpu::Buffer,
    pub landing: wgpu::Texture,
    pub landing_view: wgpu::TextureView,
    pub phase: wgpu::Texture,
    pub phase_view: wgpu::TextureView,
    pub veil: wgpu::Texture,
    pub veil_view: wgpu::TextureView,
    pub veil_levels: [wgpu::TextureView; 5],
    pub no_shadow: wgpu::Texture,
    pub no_shadow_view: wgpu::TextureView,
    pub dry_state: wgpu::Texture,
    pub dry_state_view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub tiling: wgpu::Sampler,
    pub layouts: SprayLayouts,
    pub splashes: Splashes,
    /// Scales the spray that the surf makes on its own, 0 turns it off (`Spray.ts:116`).
    pub surf_gain: f32,
    /// Seconds that the virtual shutter stays open, sets the length of the streaks (`Spray.ts:118`).
    pub shutter: f32,
    /// Smallest radius in pixels a drop is drawn at (`shore.spray.min_px`).
    pub min_px: f32,
    /// Ring slope xz, foam, wetness in a window around the viewer (`Spray.ts:112`, `[cx, cz, extent]`).
    pub landing_window: [f32; 3],
    /// Ping-pong index of the buffer the last step wrote (`Spray.ts:124`).
    pub flip: usize,
    pub index: u32,
    pub clock: f32,
    pub last_sheaf: f32,
    pub last_order: u32,
    pub last_landing: f32,
    pub landed: i64,
    pub landing_drawn: f32,
    /// Particles in the air from the last counts readback (`Spray.ts:198`).
    pub alive: u32,
    pub eye_velocity: [f32; 3],
    last_eye: Option<[f32; 3]>,
    pub veil_made: bool,
    last_domain: f32,
    surface_ready: bool,
    background: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    shade_map: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
}

impl SprayGpu {
    /// Allocates the particle buffers, the landing map, the phase table, the veil and the dry stand-ins
    /// (`Spray.ts:146-196`).
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, phase_rays: usize) -> Self {
        let storage_copy = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        let buffer = |label: &str, bytes: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: bytes, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
        };
        let pool = [
            buffer("spray.a", u64::from(CAPACITY) * 48, storage_copy),
            buffer("spray.b", u64::from(CAPACITY) * 48, storage_copy),
        ];
        let counts = buffer("spray.counts", 16, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST);
        queue.write_buffer(&counts, 0, &[0u8; 16]);
        let args = buffer("spray.args", 64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_SRC);
        queue.write_buffer(&args, 0, &[0u8; 64]);
        let landings = buffer("spray.landings", u64::from(RINGS + SPECKS) * 16, wgpu::BufferUsages::STORAGE);
        let orders = buffer("spray.orders", (sf_shore::splash::MAX_ORDERS * ORDER_FLOATS * 4) as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
        let sheets = buffer("spray.sheets", (sf_shore::splash::MAX_SHEETS * SHEET_FLOATS * 4) as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
        let uniform = |label: &str, bytes: u64| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: bytes, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
        };
        let frame_uniform = uniform("spray.frame", SPRAY_FRAME_SIZE as u64);
        let view_uniform = uniform("spray.view", SPRAY_VIEW_SIZE as u64);
        let land_uniform = uniform("spray.land", SPRAY_LANDING_FRAME_SIZE as u64);

        let (landing, landing_view) = make_texture(device, "spray.landing", LANDING_SIZE, LANDING_SIZE, 1, 1, TextureFormat::Rgba16Float, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let (phase, phase_view) = make_texture(device, "spray.phase", PHASE_SIZE as u32, 1, 1, 1, TextureFormat::Rgba16Float, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        write_f16_texture(queue, &phase, PHASE_SIZE as u32, 1, &phase_table(phase_rays));
        let veil = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("spray.veil"),
            size: wgpu::Extent3d { width: VEIL_SIZE, height: VEIL_SIZE, depth_or_array_layers: 1 },
            mip_level_count: 5,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let veil_view = veil.create_view(&wgpu::TextureViewDescriptor::default());
        let veil_levels = std::array::from_fn(|m| veil.create_view(&wgpu::TextureViewDescriptor { base_mip_level: m as u32, mip_level_count: Some(1), ..wgpu::TextureViewDescriptor::default() }));
        let (no_shadow, no_shadow_view) = make_texture(device, "spray.noShadow", 1, 1, 2, 1, TextureFormat::Depth32Float, wgpu::TextureUsages::TEXTURE_BINDING);
        let (dry_state, dry_state_view) = make_texture(device, "spray.dryState", 1, 1, 1, 1, TextureFormat::Rgba16Float, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &dry_state, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &[0u8; 8],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: Some(1) },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("spray.sampler"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..wgpu::SamplerDescriptor::default() });
        let tiling = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("spray.tiling"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..wgpu::SamplerDescriptor::default()
        });
        let layouts = SprayLayouts {
            sim: raw_layout(device, &sim_layout()),
            sim_args: raw_layout(device, &sim_args_layout()),
            landing: raw_layout(device, &landing_layout()),
            veil_make: raw_layout(device, &veil_make_layout()),
            veil_shrink: raw_layout(device, &veil_shrink_layout()),
            copy: raw_layout(device, &copy_layout()),
            drop: raw_layout(device, &drop_layout()),
            sheet: raw_layout(device, &sheet_layout()),
            shade: raw_layout(device, &shade_layout()),
            shadow: raw_layout(device, &shadow_layout()),
        };
        Self {
            capacity: CAPACITY,
            landing_size: LANDING_SIZE,
            landing_extent: LANDING_EXTENT,
            pool, counts, args, landings, orders, sheets, frame_uniform, view_uniform, land_uniform,
            landing, landing_view, phase, phase_view, veil, veil_view, veil_levels, no_shadow, no_shadow_view, dry_state, dry_state_view,
            sampler, tiling, layouts,
            splashes: Splashes::new(f64::from((CAPACITY >> 1).min(12_000))),
            surf_gain: 1.0,
            shutter: 1.0 / 110.0,
            min_px: sf_shore::tunables::SPRAY_MIN_PX.default_value(),
            landing_window: [0.0, 0.0, LANDING_EXTENT],
            flip: 0,
            index: 0,
            clock: 0.0,
            last_sheaf: -99.0,
            last_order: 0,
            last_landing: -99.0,
            landed: -1,
            landing_drawn: -99.0,
            alive: 0,
            eye_velocity: [0.0; 3],
            last_eye: None,
            veil_made: false,
            last_domain: 72.0,
            surface_ready: false,
            background: None,
            shade_map: None,
        }
    }

    /// True while there is something to draw (`Spray.ts:201`).
    #[must_use]
    pub fn active(&self) -> bool {
        self.alive > 0 || self.splashes.busy() || self.index.saturating_sub(self.last_order) < LATENCY
    }

    /// D3: a shore-window move changed the local frame. Clears the landing map and forgets the eye, so the next
    /// frame's spray neither draws marks in the old frame nor takes a jump for velocity.
    pub fn reset_after_move(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("spray.landing.clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.landing_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.last_eye = None;
    }

    /// Updates the counters from a completed readback (`Spray.ts:198`; `drawLanding`, `Spray.ts:255-262`).
    pub fn note_counts(&mut self, next: u32, rings: u32, specks: u32, current: u32, time: f32) {
        self.alive = next.min(self.capacity);
        let landed = i64::from(rings) + i64::from(specks);
        if landed != self.landed {
            self.landed = landed;
            self.last_landing = time;
        }
        let _ = current;
    }

    /// Bakes the veil texture's five mips (`veil.ts:19-31`); call once when the pipelines are ready.
    pub fn encode_veil(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, pipelines: &SprayVeilPipelines<'_>) {
        if self.veil_made {
            return;
        }
        let make = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spray.veil_make"),
            layout: &self.layouts.veil_make,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&self.veil_levels[0]) }],
        });
        let shrinks: Vec<wgpu::BindGroup> = (1..5)
            .map(|i| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("spray.veil_shrink"),
                    layout: &self.layouts.veil_shrink,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&self.veil_levels[i]) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.veil_levels[i - 1]) },
                    ],
                })
            })
            .collect();
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("spray.veil"), timestamp_writes: None });
        pass.set_pipeline(pipelines.make);
        pass.set_bind_group(0, &make, &[]);
        pass.dispatch_workgroups(VEIL_SIZE / 8, VEIL_SIZE / 8, 1);
        pass.set_pipeline(pipelines.shrink);
        for (k, group) in shrinks.iter().enumerate() {
            let side = VEIL_SIZE >> (k + 1);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(side / 8, side / 8, 1);
        }
        drop(pass);
        self.veil_made = true;
    }

    /// Moves and emits, then draws the landing marks if due (`Spray.ts:257-334`). `readback`, when given, receives the
    /// 16 B counters for the host's readback ring.
    #[allow(clippy::too_many_lines)]
    pub fn encode_sim(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &SprayComputePipelines<'_>,
        landing_pipelines: &SprayLandingPipelines<'_>,
        inputs: &SprayInputs<'_>,
        readback: Option<&wgpu::Buffer>,
    ) {
        let dt = inputs.dt;
        if dt <= 0.0 {
            return;
        }
        let step = dt.min(0.05);
        if let Some(last) = self.last_eye {
            let v = [(inputs.eye[0] - last[0]) / dt, (inputs.eye[1] - last[1]) / dt, (inputs.eye[2] - last[2]) / dt];
            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            self.eye_velocity = if len > 15.0 { [0.0; 3] } else { v };
        }
        self.last_eye = Some(inputs.eye);
        self.splashes.collect(f64::from(step));
        if self.splashes.total > 0 {
            let n = self.splashes.order_count * ORDER_FLOATS;
            let bytes: Vec<u8> = self.splashes.orders[..n].iter().flat_map(|v| v.to_le_bytes()).collect();
            queue.write_buffer(&self.orders, 0, &bytes);
            self.last_order = self.index;
        }
        self.clock = inputs.time;
        self.last_domain = inputs.domain;
        if self.splashes.sheaves > 0 {
            self.last_sheaf = inputs.time;
        }
        if self.splashes.sheet_count > 0 {
            let n = self.splashes.sheet_count * SHEET_FLOATS;
            let bytes: Vec<u8> = self.splashes.sheets[..n].iter().flat_map(|v| v.to_le_bytes()).collect();
            queue.write_buffer(&self.sheets, 0, &bytes);
        }
        // The landing map's window follows the eye, snapped to 32 texels (`Spray.ts:268-279`).
        let extent = self.landing_window[2];
        let texel = extent / self.landing_size as f32;
        let flat = inputs.forward[0].hypot(inputs.forward[2]).max(f32::MIN_POSITIVE);
        let ahead = extent * 0.27;
        let snap = |v: f32| (v / texel / 32.0).round() * texel * 32.0;
        let window = [
            snap(inputs.eye[0] + inputs.forward[0] / flat * ahead),
            snap(inputs.eye[2] + inputs.forward[2] / flat * ahead),
            extent,
        ];
        let moved = window[0] != self.landing_window[0] || window[1] != self.landing_window[1];
        self.landing_window = window;

        let frame = SprayFrame {
            eye: inputs.eye,
            dt: step,
            window,
            time: inputs.time,
            wind: inputs.wind,
            domain: inputs.domain,
            gain: self.surf_gain,
            capacity: self.capacity,
            ring_capacity: RINGS,
            speck_capacity: SPECKS,
            seed: self.index.wrapping_mul(7919),
            order_count: self.splashes.order_count as u32,
            order_total: self.splashes.total,
            grid: GRID,
        };
        queue.write_buffer(&self.frame_uniform, 0, &frame.to_bytes());
        let source = self.flip;
        let dest = 1 - self.flip;
        let sand_state = inputs.sand_state.unwrap_or(&self.dry_state_view);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spray.sim"),
            layout: &self.layouts.sim,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.frame_uniform, offset: 0, size: Some(NonZeroU64::new(SPRAY_FRAME_SIZE as u64).expect("nonzero")) }) },
                wgpu::BindGroupEntry { binding: 1, resource: self.pool[source].as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.pool[dest].as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: self.counts.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: self.landings.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: self.orders.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(inputs.surface) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(inputs.flow) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(inputs.solids) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(inputs.sand_height) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(sand_state) },
                wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(inputs.slope) },
                wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::TextureView(inputs.rollers) },
            ],
        });
        let args_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spray.sim_args"),
            layout: &self.layouts.sim_args,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.frame_uniform, offset: 0, size: Some(NonZeroU64::new(SPRAY_FRAME_SIZE as u64).expect("nonzero")) }) },
                wgpu::BindGroupEntry { binding: 3, resource: self.counts.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: self.args.as_entire_binding() },
            ],
        });
        let busy = self.active();
        let total = self.splashes.total;
        let surf_gain = self.surf_gain;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("spray.sim"), timestamp_writes: None });
        pass.set_pipeline(pipelines.begin);
        pass.set_bind_group(0, &args_group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
        if busy {
            pass.set_pipeline(pipelines.move_);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups_indirect(&self.args, 0);
        }
        if total > 0 {
            pass.set_pipeline(pipelines.emit);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(total.div_ceil(64), 1, 1);
        }
        if surf_gain > 0.0 {
            pass.set_pipeline(pipelines.surf);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(GRID.div_ceil(8), GRID.div_ceil(8), 1);
        }
        pass.set_pipeline(pipelines.finish);
        pass.set_bind_group(0, &args_group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
        drop(pass);
        self.flip = dest;
        if let Some(rb) = readback {
            encoder.copy_buffer_to_buffer(&self.counts, 0, rb, 0, 16);
        }
        self.surface_ready = true;
        self.draw_landing(device, queue, encoder, inputs.time, moved, landing_pipelines);
        self.index = self.index.wrapping_add(1);
    }

    fn draw_landing(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, time: f32, moved: bool, pipelines: &SprayLandingPipelines<'_>) {
        let since = time - self.last_landing;
        // Rings need every frame; afterwards only the specks dry, slowly (`Spray.ts:256-260`).
        let due = since < 1.6 || (since < 66.0 && (moved || time - self.landing_drawn > 0.4));
        if !due {
            return;
        }
        self.landing_drawn = time;
        let land = SprayLandingFrame { window: self.landing_window, time, ring_capacity: RINGS };
        queue.write_buffer(&self.land_uniform, 0, &land.to_bytes());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spray.landing"),
            layout: &self.layouts.landing,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.land_uniform, offset: 0, size: Some(NonZeroU64::new(SPRAY_LANDING_FRAME_SIZE as u64).expect("nonzero")) }) },
                wgpu::BindGroupEntry { binding: 1, resource: self.landings.as_entire_binding() },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("spray.landing"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.landing_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        for (pipeline, offset) in [(pipelines.ring, 32u64), (pipelines.speck, 48u64)] {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw_indirect(&self.args, offset);
        }
    }

    fn background(&mut self, device: &wgpu::Device, width: u32, height: u32) -> &wgpu::TextureView {
        let (w, h) = (width.max(1) >> 1, height.max(1) >> 1);
        let (w, h) = (w.max(1), h.max(1));
        let stale = !matches!(&self.background, Some((bw, bh, _, _)) if *bw == w && *bh == h);
        if stale {
            self.background = None;
            let (t, v) = make_texture(device, "spray.background", w, h, 1, 1, TextureFormat::Rgba16Float, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
            self.background = Some((w, h, t, v));
        }
        &self.background.as_ref().expect("just made").3
    }

    fn shade_map(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let stale = !matches!(&self.shade_map, Some((sw, sh, _, _)) if *sw == width && *sh == height);
        if stale {
            self.shade_map = None;
            let (t, v) = make_texture(device, "spray.shadeMap", width, height, 1, 1, TextureFormat::R8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
            self.shade_map = Some((width, height, t, v));
        }
    }

    /// Draws onto the finished water image, before anything that filters over time (`Spray.ts:339-418`).
    #[allow(clippy::too_many_lines)]
    pub fn encode_draw(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, targets: &SprayTargets<'_>, camera: &SprayCamera, light: &SprayLight, pipelines: &SprayDrawPipelines<'_>) {
        if !self.active() || !self.surface_ready {
            return;
        }
        let view_proj = camera.view_proj * camera.world_from_local;
        let m = view_proj.to_cols_array();
        let row = |i: usize| bevy_math::Vec3::new(m[i], m[i + 4], m[i + 8]);
        let eye = camera.world_from_local.inverse().transform_point3(camera.position);
        let forward = row(3).normalize();
        let level = |v: bevy_math::Vec3| v - forward * v.dot(forward);
        let right_raw = level(row(0));
        let up_raw = level(row(1));
        let right = right_raw.normalize_or_zero();
        let up_len = up_raw.length();
        let up = if up_len > 0.0 { up_raw / up_len } else { up_raw };
        let depth = row(2);
        let size = [targets.width as f32, targets.height as f32];
        let ground = light.ground.unwrap_or_else(|| {
            let a = 0.30f32;
            let b = 0.265f32;
            let c = 0.205f32;
            let e = light.illuminance;
            let am = light.ambient;
            let sy = light.sun.y.max(0.0);
            [
                a * (e[0] * sy + am[0]) / std::f32::consts::PI,
                b * (e[1] * sy + am[1]) / std::f32::consts::PI,
                c * (e[2] * sy + am[2]) / std::f32::consts::PI,
            ]
        });
        let view = SprayView {
            view_proj,
            inv_view_proj: view_proj.inverse(),
            shadow0: bevy_math::Mat4::IDENTITY,
            shadow1: bevy_math::Mat4::IDENTITY,
            eye: [eye.x, eye.y, eye.z],
            focal: up_len * size[1] * 0.5,
            sun: [light.sun.x, light.sun.y, light.sun.z],
            shutter: self.shutter,
            illuminance: light.illuminance,
            reactive: 8.0,
            ambient: light.ambient,
            time: self.clock,
            ground,
            right: [right.x, right.y, right.z],
            up: [up.x, up.y, up.z],
            eye_velocity: self.eye_velocity,
            lens: [depth.dot(forward), depth.dot(eye) + m[14]],
            size,
            shadow_extents: [0.0, 0.0],
            scene_offset: [targets.scene_offset[0] as f32, targets.scene_offset[1] as f32],
            domain: self.last_domain,
            min_px: self.min_px,
        };
        queue.write_buffer(&self.view_uniform, 0, &view.to_bytes());

        // Half size copy of the scene for refraction (`Spray.ts:374`).
        let background_view = self.background(device, targets.width, targets.height).clone();
        let copy = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spray.copy"),
            layout: &self.layouts.copy,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(targets.color_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("spray.copy"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &background_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipelines.copy);
            pass.set_bind_group(0, &copy, &[]);
            pass.draw(0..3, 0..1);
        }

        let shading = self.clock - self.last_sheaf < SHEAF_LIFE;
        if shading {
            self.shade_map(device, targets.width, targets.height);
        }
        let shade_view = if shading { Some(self.shade_map.as_ref().expect("made above").3.clone()) } else { None };
        let particles = &self.pool[self.flip];
        let v_bind = wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.view_uniform, offset: 0, size: Some(NonZeroU64::new(SPRAY_VIEW_SIZE as u64).expect("nonzero")) });
        let shadow_map: &wgpu::TextureView = &self.no_shadow_view;
        if let Some(sv) = &shade_view {
            // The clouds' shadows first, into their own map (`Spray.ts:379-384`).
            let shade = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("spray.shade"),
                layout: &self.layouts.shade,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: v_bind.clone() },
                    wgpu::BindGroupEntry { binding: 1, resource: particles.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(shadow_map) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(targets.depth_scene_view) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(targets.depth_water_view) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(targets.surface_view) },
                    wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(targets.sand_view) },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("spray.shade"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: sv,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipelines.shade);
            pass.set_bind_group(0, &shade, &[]);
            pass.draw_indirect(&self.args, 16);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("spray.draw"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: targets.color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        // The view's own part of the target (smaller than it under an upscaler).
        pass.set_viewport(0.0, 0.0, size[0], size[1], 0.0, 1.0);
        if let Some(sv) = &shade_view {
            let shadow = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("spray.shadow"),
                layout: &self.layouts.shadow,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: v_bind.clone() },
                    wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(sv) },
                ],
            });
            pass.set_pipeline(pipelines.shadow);
            pass.set_bind_group(0, &shadow, &[]);
            pass.draw(0..3, 0..1);
        }
        if self.splashes.sheet_count > 0 {
            let sheet = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("spray.sheet"),
                layout: &self.layouts.sheet,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: v_bind.clone() },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(shadow_map) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(targets.depth_scene_view) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(targets.depth_water_view) },
                    wgpu::BindGroupEntry { binding: 7, resource: self.sheets.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&background_view) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(targets.surface_view) },
                ],
            });
            pass.set_pipeline(pipelines.sheet);
            pass.set_bind_group(0, &sheet, &[]);
            pass.draw(0..SHEET_VERTICES, 0..self.splashes.sheet_count as u32);
        }
        let drop = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spray.drop"),
            layout: &self.layouts.drop,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: v_bind },
                wgpu::BindGroupEntry { binding: 1, resource: particles.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.phase_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(shadow_map) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(targets.depth_scene_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(targets.depth_water_view) },
                wgpu::BindGroupEntry { binding: 7, resource: self.sheets.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&background_view) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(targets.surface_view) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&self.veil_view) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(&self.tiling) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(targets.sand_view) },
            ],
        });
        pass.set_pipeline(pipelines.drop);
        pass.set_bind_group(0, &drop, &[]);
        pass.draw_indirect(&self.args, 16);
    }
}
