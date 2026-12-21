//! `fill_bed` (`shore-sim.md` C2): the solver's bed and the sand solver's scene map from the terrain's base height
//! function (`sf_terrain_bevy` `shaders/base_height.wesl`), on the GPU. `fill_water` and `fill_scene` evaluate the
//! terrain height at the window's water-grid and sand-grid cell centres; the signed shore distance of the sand scene
//! map comes from a GPU jump flood over the filled sand-grid heights (in place of `sf_shore::sand`'s CPU chamfer).
//!
//! Bindings of the fill layout: 0 `BedParams`, 1 the height output (storage `r32float`), then the terrain clipmap
//! bindings of `sf_terrain_bevy::shaders::common` in its group-0 form (`TERRAIN_BLEND`): 100 params, 101 heights,
//! 102 layer ids, 103 layer weights, 106 albedo/height, 107 layer sampler.

use std::num::NonZeroU64;

use bevy_render::render_resource::binding_types::{
    sampler, storage_buffer_read_only_sized, texture_2d, texture_2d_array, texture_storage_2d, uniform_buffer_sized,
};
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, SamplerBindingType, ShaderStages, StorageTextureAccess, TextureFormat, TextureSampleType,
};
use sf_shore::ShoreFrame;

use crate::gpu::{make_texture, raw_layout};

/// `BedParams` size, bytes (five `vec4`s).
pub(crate) const BED_PARAMS_SIZE: usize = 80; // tunables: const (layout: uniform size in bytes)
/// `StepParams` size, bytes (one `vec4<u32>`).
pub(crate) const STEP_PARAMS_SIZE: usize = 16; // tunables: const (layout: uniform size in bytes)
/// Most jump-flood passes: log2(2048) + 1.
const MAX_JFA_PASSES: usize = 16; // tunables: const (maths: log2 of the 2048 jump-flood grid plus one)

/// The window frame and grid rectangle the fill kernels read (`shore_bed_fill.wesl` `BedParams`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BedParams {
    /// World XZ of the window centre, the still sea level (world Y), the window side (m).
    pub at: [f32; 4],
    /// Local +X of the window in world XZ.
    pub ex: [f32; 4],
    /// Local +Z of the window in world XZ.
    pub ez: [f32; 4],
    /// Cell rectangle (x0, z0, x1, z1), exclusive end.
    pub rect: [u32; 4],
    /// Grid side (cells), cell size (m), the window centre in the terrain's render space XZ.
    pub grid: [f32; 4],
}

impl BedParams {
    /// The params of one grid: `frame` in world, `sea_level` world Y, `render_at` the window centre minus the
    /// terrain origin, `rect` in this grid's cells, `side` cells per side.
    #[must_use]
    pub(crate) fn new(frame: &ShoreFrame, sea_level: f32, render_at: [f32; 2], rect: [u32; 4], side: u32) -> Self {
        #[allow(clippy::cast_precision_loss)]
        let side_f = side as f32;
        Self {
            at: [frame.at.x, frame.at.y, sea_level, frame.size],
            ex: [frame.ex.x, frame.ex.y, 0.0, 0.0],
            ez: [frame.ez.x, frame.ez.y, 0.0, 0.0],
            rect,
            grid: [side_f, frame.size / side_f, render_at[0], render_at[1]],
        }
    }

    /// Bytes in WGSL order (five `vec4`s: f32 fields, then `rect` u32).
    #[must_use]
    pub(crate) fn to_bytes(self) -> [u8; BED_PARAMS_SIZE] {
        let mut out = [0u8; BED_PARAMS_SIZE];
        let mut put = |slot: usize, words: [u32; 4]| {
            for (k, w) in words.into_iter().enumerate() {
                out[slot * 16 + k * 4..slot * 16 + k * 4 + 4].copy_from_slice(&w.to_le_bytes());
            }
        };
        put(0, self.at.map(f32::to_bits));
        put(1, self.ex.map(f32::to_bits));
        put(2, self.ez.map(f32::to_bits));
        put(3, self.rect);
        put(4, self.grid.map(f32::to_bits));
        out
    }
}

/// The terrain clipmap resources `base_height` reads (resolved from `RenderAssets` by the caller).
pub(crate) struct TerrainBindings<'a> {
    pub params: &'a wgpu::Buffer,
    pub heights: &'a wgpu::TextureView,
    pub layer_ids: &'a wgpu::TextureView,
    pub layer_weights: &'a wgpu::TextureView,
    pub albedo_height: &'a wgpu::TextureView,
    pub layer_sampler: &'a wgpu::Sampler,
}

/// Bind group layout of the fill kernels (group 0: 0 params, 1 height output, 100..107 terrain clipmaps).
pub(crate) fn fill_layout() -> BindGroupLayoutDescriptor {
    let unfiltered = TextureSampleType::Float { filterable: false };
    let filtered = TextureSampleType::Float { filterable: true };
    BindGroupLayoutDescriptor::new(
        "shore_bed_fill",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer_sized(false, NonZeroU64::new(BED_PARAMS_SIZE as u64))),
                (1, texture_storage_2d(TextureFormat::R32Float, StorageTextureAccess::WriteOnly)),
                (100, storage_buffer_read_only_sized(false, None)),
                (101, texture_2d_array(unfiltered)),
                (102, texture_2d_array(TextureSampleType::Uint)),
                (103, texture_2d_array(filtered)),
                (106, texture_2d_array(filtered)),
                (107, sampler(SamplerBindingType::Filtering)),
            ),
        ),
    )
}

/// Bind group layout of the jump flood's seed pass.
pub(crate) fn seed_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_bed_seed",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer_sized(false, NonZeroU64::new(BED_PARAMS_SIZE as u64))),
                (1, texture_2d(TextureSampleType::Float { filterable: false })),
                (2, texture_storage_2d(TextureFormat::R32Uint, StorageTextureAccess::WriteOnly)),
            ),
        ),
    )
}

/// Bind group layout of one jump flood step.
pub(crate) fn step_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_bed_step",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer_sized(false, NonZeroU64::new(BED_PARAMS_SIZE as u64))),
                (1, texture_2d(TextureSampleType::Uint)),
                (2, texture_storage_2d(TextureFormat::R32Uint, StorageTextureAccess::WriteOnly)),
                (3, uniform_buffer_sized(false, NonZeroU64::new(STEP_PARAMS_SIZE as u64))),
            ),
        ),
    )
}

/// Bind group layout of the jump flood's finalize pass (sand scene map output).
pub(crate) fn finalize_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_bed_finalize",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer_sized(false, NonZeroU64::new(BED_PARAMS_SIZE as u64))),
                (1, texture_2d(TextureSampleType::Uint)),
                (2, texture_2d(TextureSampleType::Float { filterable: false })),
                (3, texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly)),
            ),
        ),
    )
}

/// Raw layouts of the four fill passes.
pub(crate) struct BedLayouts {
    fill: wgpu::BindGroupLayout,
    seed: wgpu::BindGroupLayout,
    step: wgpu::BindGroupLayout,
    finalize: wgpu::BindGroupLayout,
}

/// The fill's intermediate textures at the sand grid: the filled heights the jump flood seeds and distances from,
/// and the seed ping-pong pair (`r32uint`: packed cell index or `NO_SEED`).
pub(crate) struct BedTextures {
    #[allow(dead_code)] // kept alive for its view (and read back by the tests)
    pub scene_height: wgpu::Texture,
    pub scene_height_view: wgpu::TextureView,
    #[allow(dead_code)] // kept alive for their views
    pub jfa: [wgpu::Texture; 2],
    pub jfa_views: [wgpu::TextureView; 2],
    pub layouts: BedLayouts,
}

impl BedTextures {
    /// Creates the sand-grid height and jump flood textures and the pass layouts.
    #[must_use]
    pub(crate) fn new(device: &wgpu::Device, sand_cells: u32) -> Self {
        let sampled = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
        let (scene_height, scene_height_view) = make_texture(device, "shore.bedHeight", sand_cells, sand_cells, TextureFormat::R32Float, sampled);
        let [(jfa0, jfa0_view), (jfa1, jfa1_view)] = [0, 1].map(|i| {
            make_texture(device, if i == 0 { "shore.bedJfa0" } else { "shore.bedJfa1" }, sand_cells, sand_cells, TextureFormat::R32Uint, sampled)
        });
        Self {
            scene_height,
            scene_height_view,
            jfa: [jfa0, jfa1],
            jfa_views: [jfa0_view, jfa1_view],
            layouts: BedLayouts {
                fill: raw_layout(device, &fill_layout()),
                seed: raw_layout(device, &seed_layout()),
                step: raw_layout(device, &step_layout()),
                finalize: raw_layout(device, &finalize_layout()),
            },
        }
    }
}

/// The fill pipelines (`shore_bed_*.wesl`).
pub(crate) struct BedPipelines<'a> {
    pub fill_water: &'a wgpu::ComputePipeline,
    pub fill_scene: &'a wgpu::ComputePipeline,
    pub seed: &'a wgpu::ComputePipeline,
    pub step: &'a wgpu::ComputePipeline,
    pub finalize: &'a wgpu::ComputePipeline,
}

fn uniform(device: &wgpu::Device, queue: &wgpu::Queue, label: &'static str, bytes: &[u8]) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes.len() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, bytes);
    buffer
}

fn full_binding(buffer: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer, offset: 0, size: None })
}

fn texture_binding(view: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::TextureView(view)
}

/// The terrain clipmap bindings in group 0 (`common.wesl` with `TERRAIN_BLEND`).
fn terrain_entries<'a>(terrain: &TerrainBindings<'a>) -> [wgpu::BindGroupEntry<'a>; 6] {
    [
        wgpu::BindGroupEntry { binding: 100, resource: full_binding(terrain.params) },
        wgpu::BindGroupEntry { binding: 101, resource: texture_binding(terrain.heights) },
        wgpu::BindGroupEntry { binding: 102, resource: texture_binding(terrain.layer_ids) },
        wgpu::BindGroupEntry { binding: 103, resource: texture_binding(terrain.layer_weights) },
        wgpu::BindGroupEntry { binding: 106, resource: texture_binding(terrain.albedo_height) },
        wgpu::BindGroupEntry { binding: 107, resource: wgpu::BindingResource::Sampler(terrain.layer_sampler) },
    ]
}

/// The jump flood's steps for a square of `side` cells: `side / 2` halving to 1, then one more step of 1 (JFA+1).
fn jfa_steps(side: u32) -> Vec<u32> {
    let mut steps = Vec::new();
    let mut step = (side / 2).max(1);
    loop {
        steps.push(step);
        if step == 1 {
            break;
        }
        step /= 2;
    }
    steps.push(1);
    steps
}

/// Encodes `fill_bed`: fills the solver's bed over `water_rects`, fills the sand-grid heights over `scene_rects`,
/// then runs the jump flood and writes the sand scene map (`scene_out`: height and signed shore distance). One
/// encoder, so a move's strip calls it with the entering rectangles; the jump flood always covers the whole grid.
/// `water` and `scene` carry the frame and grid; their `rect` fields are replaced by each rect in the lists.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn encode_fill_bed(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    pipelines: &BedPipelines<'_>,
    textures: &BedTextures,
    water: &BedParams,
    water_rects: &[[u32; 4]],
    scene: &BedParams,
    scene_rects: &[[u32; 4]],
    terrain: &TerrainBindings<'_>,
    bed_out: &wgpu::TextureView,
    scene_out: &wgpu::TextureView,
) {
    let groups = |rect: [u32; 4]| -> (u32, u32) {
        (rect[2].saturating_sub(rect[0]).div_ceil(8).max(1), rect[3].saturating_sub(rect[1]).div_ceil(8).max(1))
    };
    // The fill: the terrain height at the cell centres of both grids, one bind group per rectangle.
    let mut water_groups = Vec::with_capacity(water_rects.len());
    for rect in water_rects {
        let mut p = *water;
        p.rect = *rect;
        let buf = uniform(device, queue, "shore.bed.water", &p.to_bytes());
        let mut entries = vec![
            wgpu::BindGroupEntry { binding: 0, resource: full_binding(&buf) },
            wgpu::BindGroupEntry { binding: 1, resource: texture_binding(bed_out) },
        ];
        entries.extend(terrain_entries(terrain));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("shore.bed.water"), layout: &textures.layouts.fill, entries: &entries });
        water_groups.push((buf, group, groups(*rect)));
    }
    let mut scene_groups = Vec::with_capacity(scene_rects.len());
    for rect in scene_rects {
        let mut p = *scene;
        p.rect = *rect;
        let buf = uniform(device, queue, "shore.bed.scene", &p.to_bytes());
        let mut entries = vec![
            wgpu::BindGroupEntry { binding: 0, resource: full_binding(&buf) },
            wgpu::BindGroupEntry { binding: 1, resource: texture_binding(&textures.scene_height_view) },
        ];
        entries.extend(terrain_entries(terrain));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("shore.bed.scene"), layout: &textures.layouts.fill, entries: &entries });
        scene_groups.push((buf, group, groups(*rect)));
    }
    let scene_buf = uniform(device, queue, "shore.bed.sceneJfa", &scene.to_bytes());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.bed.fill"), timestamp_writes: None });
        for (_, group, (gx, gy)) in &water_groups {
            pass.set_pipeline(pipelines.fill_water);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(*gx, *gy, 1);
        }
        for (_, group, (gx, gy)) in &scene_groups {
            pass.set_pipeline(pipelines.fill_scene);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(*gx, *gy, 1);
        }
    }
    // The jump flood over the whole sand grid: seed the waterline, halve the step to 1 (plus one), finalize.
    #[allow(clippy::cast_possible_truncation)]
    let side = scene.grid[0] as u32;
    let groups = side.div_ceil(8);
    let seed_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shore.bed.seed"),
        layout: &textures.layouts.seed,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: full_binding(&scene_buf) },
            wgpu::BindGroupEntry { binding: 1, resource: texture_binding(&textures.scene_height_view) },
            wgpu::BindGroupEntry { binding: 2, resource: texture_binding(&textures.jfa_views[0]) },
        ],
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.bed.seed"), timestamp_writes: None });
        pass.set_pipeline(pipelines.seed);
        pass.set_bind_group(0, &seed_group, &[]);
        pass.dispatch_workgroups(groups, groups, 1);
    }
    let steps = jfa_steps(side);
    assert!(steps.len() <= MAX_JFA_PASSES, "JFA passes {} exceed {MAX_JFA_PASSES}", steps.len());
    let align = device.limits().min_uniform_buffer_offset_alignment.max(STEP_PARAMS_SIZE as u32);
    let step_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shore.bed.steps"),
        size: u64::from(align) * steps.len() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    for (pass_index, &step) in steps.iter().enumerate() {
        let bytes = [step, 0, 0, 0].map(u32::to_le_bytes).concat();
        queue.write_buffer(&step_buf, pass_index as u64 * u64::from(align), &bytes);
    }
    let mut src = 0usize;
    let size = NonZeroU64::new(STEP_PARAMS_SIZE as u64).expect("size nonzero");
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.bed.jfa"), timestamp_writes: None });
        pass.set_pipeline(pipelines.step);
        for pass_index in 0..steps.len() {
            let dst = src ^ 1;
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shore.bed.step"),
                layout: &textures.layouts.step,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: full_binding(&scene_buf) },
                    wgpu::BindGroupEntry { binding: 1, resource: texture_binding(&textures.jfa_views[src]) },
                    wgpu::BindGroupEntry { binding: 2, resource: texture_binding(&textures.jfa_views[dst]) },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &step_buf,
                            offset: pass_index as u64 * u64::from(align),
                            size: Some(size),
                        }),
                    },
                ],
            });
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(groups, groups, 1);
            src = dst;
        }
    }
    let finalize_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shore.bed.finalize"),
        layout: &textures.layouts.finalize,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: full_binding(&scene_buf) },
            wgpu::BindGroupEntry { binding: 1, resource: texture_binding(&textures.jfa_views[src]) },
            wgpu::BindGroupEntry { binding: 2, resource: texture_binding(&textures.scene_height_view) },
            wgpu::BindGroupEntry { binding: 3, resource: texture_binding(scene_out) },
        ],
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.bed.finalize"), timestamp_writes: None });
        pass.set_pipeline(pipelines.finalize);
        pass.set_bind_group(0, &finalize_group, &[]);
        pass.dispatch_workgroups(groups, groups, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The jump flood's steps: halving from `side / 2` to 1, plus one more at 1; 1024 and 2048 fit the buffer.
    #[test]
    fn jfa_steps_halve_to_one() {
        assert_eq!(jfa_steps(1024), vec![512, 256, 128, 64, 32, 16, 8, 4, 2, 1, 1]);
        assert_eq!(jfa_steps(2048).len(), 12);
        assert!(jfa_steps(2048).len() <= MAX_JFA_PASSES);
    }
}
