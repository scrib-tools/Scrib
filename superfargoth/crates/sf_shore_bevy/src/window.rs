//! The GPU side of the moving shore window (`shore-sim.md` "The window", D2): copy-shift and strip fill.
//!
//! When the window's grid moves by `m` water cells (`sf_shore::window::plan_move`), its centre moves `m * dx` metres
//! along the anchored local axes: cell `i` of the new grid holds what cell `i + m` held, so the carried textures are
//! copied at that offset and their read side flips (a ping-pong pair into its partner with `copy_texture_to_texture`,
//! a single texture through a [`ShiftScratch`] twin), then the entering strips the copy left empty are filled.
//!
//! Carried (`shore-sim.md` "Follow (copy-shift)"): the ping-pong pairs `state`, `load`, `foam`, `drift`, `damp`,
//! `zones`, `rollers`, the sand solver's `height`, `state` and `ground`, and the single maps `fronts`, `raft`,
//! `seepage`, `hidden`, `origin`, the solver's bed (`sandHeight`), `solids` and the sand body maps `under`/`fixed`,
//! plus the sand scene heights (`BedTextures::scene_height`) so `fill_bed`'s strips leave the carried cells intact,
//! and the sand scene map itself: the terrain path's jump flood rewrites it whole, but a level without a terrain fills
//! only its entering strips from the CPU, so its carried cells must move with the grid.
//! Not copied (written whole by the next frame): `surface` and its mips, `surfaceBase`, `freeWater`, `slope`, `flow`.
//!
//! Filled on the entering strips: the water (`reset_rect`: still water at the outside level from `sea_at`, bed and
//! solids exactly as `prepare`'s reset branch, foam/drift/damp/load cleared), the block maps (`clear`: zero), the
//! sand cells (`init_rect`: Swash's `init` from the scene map), the origin map and seepage (`bake_rect`), the coarse
//! ground (`fill_rect`). The caller's `middle` hook runs between the copies and the strips: the render world uses it
//! to run `fill_bed` on the entering strips (`shore-sim.md` C2) so the bed, the scene heights and the sand scene map
//! cover the new grid before the reset reads them. The objects' raster into `solids`/`under`/`fixed` on the strips
//! is part of that hook in D3.
//!
//! In one encoder: copies, hook, strips. Cost guess 1-2 ms per move at High (~0.2 GB copied; measured by the ignored
//! test `window_tests::a_move_costs_milliseconds` in `gpu_tests.rs`).

// D3 wires this module into `render.rs`; until then its entry points are exercised by the GPU tests of `gpu_tests.rs`.
#![allow(dead_code)]

use std::num::NonZeroU64;

use bevy_render::render_resource::binding_types::{sampler, texture_2d, texture_storage_2d, uniform_buffer_sized};
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, SamplerBindingType, ShaderStages, StorageTextureAccess, TextureFormat, TextureSampleType,
};
use sf_shore::params::{SWELL_PARAMS_SIZE, WATER_PARAMS_SIZE, SwellParams, WaterParams};
use sf_shore::sand::{GROUND, ORIGIN, SAND_PARAMS_SIZE, SEEP, SandParams};

use crate::bed::BedTextures;
use crate::gpu::{SolverGpu, make_bind_group, raw_layout, tex_bind};
use crate::sand::SandGpu;

pub(crate) use sf_shore::window::{Shift, entering_rects};
#[cfg(test)]
pub(crate) use sf_shore::window::entering_axis;

/// Where the overlapping copy from `src` to `dst` of a `side` square goes along one axis: `(src, dst, len)`.
fn overlap_axis(side: u32, m: i32) -> Option<(u32, u32, u32)> {
    let n = side as i32;
    let s0 = m.max(0);
    let s1 = (n + m).min(n);
    if s1 <= s0 {
        return None;
    }
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    Some((s0 as u32, (s0 - m) as u32, (s1 - s0) as u32))
}

/// Copies the overlapping region of `src` into `dst` shifted by `shift`: the cell at `c` of the new map holds the
/// value `src` had at `c + shift`.
fn copy_shifted(encoder: &mut wgpu::CommandEncoder, src: &wgpu::Texture, dst: &wgpu::Texture, side: u32, shift: Shift) {
    let (Some((sx, dx, w)), Some((sy, dy, h))) = (overlap_axis(side, shift.x), overlap_axis(side, shift.y)) else {
        return;
    };
    encoder.copy_texture_to_texture(
        wgpu::TexelCopyTextureInfo { texture: src, mip_level: 0, origin: wgpu::Origin3d { x: sx, y: sy, z: 0 }, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyTextureInfo { texture: dst, mip_level: 0, origin: wgpu::Origin3d { x: dx, y: dy, z: 0 }, aspect: wgpu::TextureAspect::All },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}

/// Copies one side of a ping-pong pair into its partner at the offset and flips the pair's read side.
fn shift_pair(encoder: &mut wgpu::CommandEncoder, textures: &[wgpu::Texture; 2], read: &mut bool, side: u32, shift: Shift) {
    let from = usize::from(*read);
    let to = from ^ 1;
    copy_shifted(encoder, &textures[from], &textures[to], side, shift);
    *read = to == 1;
}

/// Whole-texture copy info at `at`.
fn whole_tex(texture: &wgpu::Texture, at: wgpu::Origin3d) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: at, aspect: wgpu::TextureAspect::All }
}

/// Rotates a single carried texture through its scratch twin: copy out, then copy back at the offset.
fn shift_single(encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture, scratch: &wgpu::Texture, side: u32, shift: Shift) {
    encoder.copy_texture_to_texture(
        whole_tex(texture, wgpu::Origin3d::ZERO),
        whole_tex(scratch, wgpu::Origin3d::ZERO),
        wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
    );
    copy_shifted(encoder, scratch, texture, side, shift);
}

/// Scratch twins of the single carried textures (see the module docs).
pub(crate) struct ShiftScratch {
    fronts: wgpu::Texture,
    raft: wgpu::Texture,
    bed: wgpu::Texture,
    solids: wgpu::Texture,
    scene_height: Option<wgpu::Texture>,
    scene: Option<wgpu::Texture>,
    under: Option<wgpu::Texture>,
    fixed: Option<wgpu::Texture>,
    origin: Option<wgpu::Texture>,
    seepage: Option<wgpu::Texture>,
    hidden: Option<wgpu::Texture>,
}

fn scratch_tex(device: &wgpu::Device, label: &'static str, side: u32, format: TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

impl ShiftScratch {
    /// Scratch twins for `solver`, and for the sand solver when a square has one (`sand_scene_height`: also the
    /// `BedTextures` heights).
    #[must_use]
    pub(crate) fn new(device: &wgpu::Device, solver: &SolverGpu, sand: Option<&SandGpu>) -> Self {
        let sand_scratch = sand.map(|s| {
            (
                s.cells,
                scratch_tex(device, "shore.shift.sceneHeight", s.cells, TextureFormat::R32Float),
                scratch_tex(device, "shore.shift.under", s.cells, TextureFormat::Rg16Float),
                scratch_tex(device, "shore.shift.fixed", s.cells, TextureFormat::R16Float),
                scratch_tex(device, "shore.shift.origin", ORIGIN, TextureFormat::Rg32Float),
                scratch_tex(device, "shore.shift.seepage", SEEP, TextureFormat::R32Float),
                scratch_tex(device, "shore.shift.hidden", s.cells, TextureFormat::Rg32Float),
                scratch_tex(device, "shore.shift.scene", s.cells, TextureFormat::Rgba32Float),
            )
        });
        let (scene_height, under, fixed, origin, seepage, hidden, scene) = match sand_scratch {
            Some((_, a, b, c, d, e, f, g)) => (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g)),
            None => (None, None, None, None, None, None, None),
        };
        Self {
            fronts: scratch_tex(device, "shore.shift.fronts", solver.blocks, TextureFormat::Rgba16Float),
            raft: scratch_tex(device, "shore.shift.raft", solver.raft_blocks, TextureFormat::Rgba16Float),
            bed: scratch_tex(device, "shore.shift.bed", solver.cells, TextureFormat::R32Float),
            solids: scratch_tex(device, "shore.shift.solids", solver.cells, TextureFormat::Rgba16Float),
            scene_height,
            scene,
            under,
            fixed,
            origin,
            seepage,
            hidden,
        }
    }
}

fn unfiltered() -> TextureSampleType {
    TextureSampleType::Float { filterable: false }
}

fn filtered() -> TextureSampleType {
    TextureSampleType::Float { filterable: true }
}

fn rect_entry() -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    uniform_buffer_sized(false, NonZeroU64::new(16))
}

fn sand_entry() -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    uniform_buffer_sized(false, NonZeroU64::new(SAND_PARAMS_SIZE as u64))
}

fn write_tex(format: TextureFormat) -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    texture_storage_2d(format, StorageTextureAccess::WriteOnly)
}

/// Layout of `reset_rect` (`shore_window_water.wesl`): bindings 0..5, 7, 8, 9 (four storage textures at most).
#[must_use]
pub(crate) fn reset_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_window_reset",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer_sized(false, NonZeroU64::new(WATER_PARAMS_SIZE as u64))),
                (1, write_tex(TextureFormat::Rgba32Float)),
                (2, texture_2d(unfiltered())),
                (3, texture_2d(unfiltered())),
                (4, write_tex(TextureFormat::R32Float)),
                (5, write_tex(TextureFormat::Rgba16Float)),
                (7, write_tex(TextureFormat::R32Float)),
                (8, rect_entry()),
                (9, uniform_buffer_sized(false, NonZeroU64::new(SWELL_PARAMS_SIZE as u64))),
            ),
        ),
    )
}

/// Layout of `reset_drift_rect` (`shore_window_water.wesl`): binding 6 the drift map, binding 8 the strip rect.
#[must_use]
pub(crate) fn drift_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_window_drift",
        &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, ((6, write_tex(TextureFormat::Rgba32Float)), (8, rect_entry()))),
    )
}

/// Layout of `clear` (`shore_window_clear.wesl`): binding 0 rect, binding 1 the block map.
#[must_use]
pub(crate) fn clear_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("shore_window_clear", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, ((0, rect_entry()), (1, write_tex(TextureFormat::Rgba16Float)))))
}

/// Layout of `init_rect` (`shore_window_sand.wesl`): binding 0 SandParams, 1 rect, 2 scene, 3 sampler, 4..6 outputs.
#[must_use]
pub(crate) fn sand_init_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_window_sand",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, sand_entry()),
                (1, rect_entry()),
                (2, texture_2d(filtered())),
                (3, sampler(SamplerBindingType::Filtering)),
                (4, write_tex(TextureFormat::R32Float)),
                (5, write_tex(TextureFormat::Rgba16Float)),
                (6, write_tex(TextureFormat::Rg32Float)),
            ),
        ),
    )
}

/// Layout of `bake_rect` (`shore_window_bake.wesl`): binding 0 SandParams, 1 rect, 2 scene, 3 sampler, 4 origin, 5 seepage.
#[must_use]
pub(crate) fn sand_bake_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_window_bake",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, sand_entry()),
                (1, rect_entry()),
                (2, texture_2d(filtered())),
                (3, sampler(SamplerBindingType::Filtering)),
                (4, write_tex(TextureFormat::Rg32Float)),
                (5, write_tex(TextureFormat::R32Float)),
            ),
        ),
    )
}

/// Layout of `fill_rect` (`shore_window_ground.wesl`): binding 0 SandParams, 1 rect, 2 origin, 3 sampler, 4 ground.
#[must_use]
pub(crate) fn sand_fill_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_window_ground",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, sand_entry()),
                (1, rect_entry()),
                (2, texture_2d(filtered())),
                (3, sampler(SamplerBindingType::Filtering)),
                (4, write_tex(TextureFormat::Rgba32Float)),
            ),
        ),
    )
}

/// The strip kernels' bind group layouts.
pub(crate) struct StripLayouts {
    pub(crate) reset: wgpu::BindGroupLayout,
    pub(crate) drift: wgpu::BindGroupLayout,
    pub(crate) clear: wgpu::BindGroupLayout,
    pub(crate) sand_init: wgpu::BindGroupLayout,
    pub(crate) sand_bake: wgpu::BindGroupLayout,
    pub(crate) sand_fill: wgpu::BindGroupLayout,
}

impl StripLayouts {
    /// Builds the six layouts on `device`.
    #[must_use]
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        Self {
            reset: raw_layout(device, &reset_layout()),
            drift: raw_layout(device, &drift_layout()),
            clear: raw_layout(device, &clear_layout()),
            sand_init: raw_layout(device, &sand_init_layout()),
            sand_bake: raw_layout(device, &sand_bake_layout()),
            sand_fill: raw_layout(device, &sand_fill_layout()),
        }
    }
}

/// The strip fill pipelines (`shore_window_water.wesl` `reset_rect` and `reset_drift_rect`,
/// `shore_window_clear.wesl` `clear`, and the sand ones); the sand ones are optional for a water-only caller.
pub(crate) struct StripPipelines<'a> {
    pub(crate) reset: &'a wgpu::ComputePipeline,
    pub(crate) reset_drift: &'a wgpu::ComputePipeline,
    pub(crate) clear: &'a wgpu::ComputePipeline,
    pub(crate) sand: Option<SandStripPipelines<'a>>,
}

/// The sand strip kernels (`init_rect`, `bake_rect`, `fill_rect`).
#[derive(Clone, Copy)]
pub(crate) struct SandStripPipelines<'a> {
    pub(crate) init: &'a wgpu::ComputePipeline,
    pub(crate) bake: &'a wgpu::ComputePipeline,
    pub(crate) fill: &'a wgpu::ComputePipeline,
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

fn buf_bind(buffer: &wgpu::Buffer, size: usize) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer, offset: 0, size: NonZeroU64::new(size as u64) })
}

fn rect_uniform(device: &wgpu::Device, queue: &wgpu::Queue, rect: [u32; 4]) -> wgpu::Buffer {
    let bytes: Vec<u8> = rect.iter().flat_map(|v| v.to_le_bytes()).collect();
    uniform(device, queue, "shore.shift.rect", &bytes)
}

/// Encodes a window move of `shift` water cells (`shore-sim.md` "The window" D2): copies, the optional `middle` hook
/// (the render world's `fill_bed` on the entering strips), then the strip fills. `params` carries the move's sea
/// level and cell size; `swell` must carry the **new** grid origin (`SwellParams::origin`) for `sea_at` and the
/// anchored cell positions. See the module docs for the carried textures and the strip fills.
#[allow(clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)]
pub(crate) fn encode_shift(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    solver: &mut SolverGpu,
    mut sand: Option<&mut SandGpu>,
    bed_tex: Option<&BedTextures>,
    layouts: &StripLayouts,
    pipelines: &StripPipelines<'_>,
    scratch: &mut ShiftScratch,
    params: &WaterParams,
    swell: &SwellParams,
    shift: Shift,
    middle: Option<&mut dyn FnMut(&mut wgpu::CommandEncoder, &SolverGpu, Option<&SandGpu>, Option<&BedTextures>)>,
) {
    if shift.x == 0 && shift.y == 0 {
        return;
    }
    let cells = solver.cells;
    let block_shift = shift.blocks(solver.front_block);
    let raft_shift = shift.blocks(solver.raft_block);
    let sand_shifts = sand.as_deref().map(|s| (shift.scaled(cells, s.cells), shift.scaled(cells, ORIGIN), shift.scaled(cells, GROUND)));

    // 1. Copies of the carried textures, flipping the ping-pong read sides.
    shift_pair(encoder, &solver.state, &mut solver.state_read, cells, shift);
    shift_pair(encoder, &solver.load, &mut solver.load_read, cells, shift);
    shift_pair(encoder, &solver.foam, &mut solver.foam_read, cells, shift);
    shift_pair(encoder, &solver.drift, &mut solver.drift_read, cells, shift);
    shift_pair(encoder, &solver.damp, &mut solver.damp_read, cells, shift);
    shift_pair(encoder, &solver.zones, &mut solver.zone_read, solver.blocks, block_shift);
    shift_pair(encoder, &solver.rollers, &mut solver.roller_read, solver.blocks, block_shift);
    shift_single(encoder, &solver.fronts, &scratch.fronts, solver.blocks, block_shift);
    shift_single(encoder, &solver.raft, &scratch.raft, solver.raft_blocks, raft_shift);
    shift_single(encoder, &solver.sand_height, &scratch.bed, cells, shift);
    shift_single(encoder, &solver.solids, &scratch.solids, cells, shift);

    if let (Some(sand), Some((ms, mo, mg))) = (sand.as_deref_mut(), sand_shifts) {
        let scells = sand.cells;
        shift_pair(encoder, &sand.height, &mut sand.height_read, scells, ms);
        shift_pair(encoder, &sand.state, &mut sand.state_read, scells, ms);
        shift_pair(encoder, &sand.ground, &mut sand.ground_read, GROUND, mg);
        let origin_scratch = scratch.origin.as_ref().expect("sand scratch built with the sand solver");
        let seepage_scratch = scratch.seepage.as_ref().expect("sand scratch built with the sand solver");
        let hidden_scratch = scratch.hidden.as_ref().expect("sand scratch built with the sand solver");
        shift_single(encoder, &sand.origin, origin_scratch, ORIGIN, mo);
        shift_single(encoder, &sand.seepage, seepage_scratch, SEEP, mo);
        shift_single(encoder, &sand.hidden, hidden_scratch, scells, ms);
        if let Some(bed) = bed_tex {
            let scene_scratch = scratch.scene_height.as_ref().expect("sand scratch built with the sand solver");
            shift_single(encoder, &bed.scene_height, scene_scratch, scells, ms);
        }
        let scene_scratch = scratch.scene.as_ref().expect("sand scratch built with the sand solver");
        shift_single(encoder, &sand.scene, scene_scratch, scells, ms);
        let under_scratch = scratch.under.as_ref().expect("sand scratch built with the sand solver");
        let fixed_scratch = scratch.fixed.as_ref().expect("sand scratch built with the sand solver");
        shift_single(encoder, &sand.under, under_scratch, scells, ms);
        shift_single(encoder, &sand.fixed, fixed_scratch, scells, ms);
    }

    // 2. The caller's hook between copies and strips (`fill_bed` on the entering strips in the render world).
    if let Some(mid) = middle {
        mid(encoder, solver, sand.as_deref(), bed_tex);
    }

    // 3. Strip fills.
    // Water reset: still water at the outside level on the entering cells of the water grid.
    let p_buf = uniform(device, queue, "shore.shift.params", &params.to_bytes());
    let swell_buf = uniform(device, queue, "shore.shift.swell", &swell.to_bytes());
    let state_view = &solver.state_views[usize::from(solver.state_read)];
    let load_view = &solver.load_views[usize::from(solver.load_read)];
    let foam_view = &solver.foam_views[usize::from(solver.foam_read)];
    let drift_view = &solver.drift_views[usize::from(solver.drift_read)];
    let damp_view = &solver.damp_views[usize::from(solver.damp_read)];
    for rect in entering_rects(cells, shift) {
        let rect_buf = rect_uniform(device, queue, rect);
        let group = make_bind_group(
            device,
            "shore.window.reset",
            &layouts.reset,
            vec![
                (0, buf_bind(&p_buf, WATER_PARAMS_SIZE)),
                (1, wgpu::BindingResource::TextureView(state_view)),
                (2, wgpu::BindingResource::TextureView(&solver.sand_view)),
                (3, wgpu::BindingResource::TextureView(&solver.solids_view)),
                (4, wgpu::BindingResource::TextureView(load_view)),
                (5, wgpu::BindingResource::TextureView(foam_view)),
                (7, wgpu::BindingResource::TextureView(damp_view)),
                (8, buf_bind(&rect_buf, 16)),
                (9, buf_bind(&swell_buf, SWELL_PARAMS_SIZE)),
            ],
        );
        let drift_group = make_bind_group(
            device,
            "shore.window.drift",
            &layouts.drift,
            vec![(6, wgpu::BindingResource::TextureView(drift_view)), (8, buf_bind(&rect_buf, 16))],
        );
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.window.reset"), timestamp_writes: None });
        pass.set_pipeline(pipelines.reset);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups((rect[2] - rect[0]).div_ceil(8), (rect[3] - rect[1]).div_ceil(8), 1);
        pass.set_pipeline(pipelines.reset_drift);
        pass.set_bind_group(0, &drift_group, &[]);
        pass.dispatch_workgroups((rect[2] - rect[0]).div_ceil(8), (rect[3] - rect[1]).div_ceil(8), 1);
    }
    // Block maps: zero the entering strips of fronts, the active zones/rollers and raft.
    let zone_view = &solver.zone_views[usize::from(solver.zone_read)];
    let roller_view = &solver.roller_views[usize::from(solver.roller_read)];
    for view in [&solver.fronts_view, zone_view, roller_view] {
        clear_strips(device, queue, encoder, &layouts.clear, pipelines.clear, view, solver.blocks, block_shift);
    }
    clear_strips(device, queue, encoder, &layouts.clear, pipelines.clear, &solver.raft_view, solver.raft_blocks, raft_shift);

    // Sand: cell init, origin/seepage bake and ground fill on the entering strips.
    if let (Some(sand), Some(pipes), Some((ms, mo, mg))) = (sand, pipelines.sand, sand_shifts) {
        let domain = params.dx * cells as f32;
        let sand_params = SandParams::reset(domain, sand.cells, params.sea_level).with_world(sand.world);
        let sp_buf = uniform(device, queue, "shore.shift.sand", &sand_params.to_bytes());
        let height_view = &sand.height_views[usize::from(sand.height_read)];
        let sand_state_view = &sand.state_views[usize::from(sand.state_read)];
        let ground_view = &sand.ground_views[usize::from(sand.ground_read)];
        for rect in entering_rects(sand.cells, ms) {
            let rect_buf = rect_uniform(device, queue, rect);
            let group = make_bind_group(
                device,
                "shore.window.sand",
                &layouts.sand_init,
                vec![
                    (0, buf_bind(&sp_buf, SAND_PARAMS_SIZE)),
                    (1, buf_bind(&rect_buf, 16)),
                    (2, wgpu::BindingResource::TextureView(&sand.scene_view)),
                    (3, wgpu::BindingResource::Sampler(&sand.sampler)),
                    (4, wgpu::BindingResource::TextureView(height_view)),
                    (5, wgpu::BindingResource::TextureView(sand_state_view)),
                    (6, wgpu::BindingResource::TextureView(&sand.hidden_view)),
                ],
            );
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.window.sand"), timestamp_writes: None });
            pass.set_pipeline(pipes.init);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((rect[2] - rect[0]).div_ceil(8), (rect[3] - rect[1]).div_ceil(8), 1);
        }
        for rect in entering_rects(ORIGIN, mo) {
            let rect_buf = rect_uniform(device, queue, rect);
            let group = make_bind_group(
                device,
                "shore.window.bake",
                &layouts.sand_bake,
                vec![
                    (0, buf_bind(&sp_buf, SAND_PARAMS_SIZE)),
                    (1, buf_bind(&rect_buf, 16)),
                    (2, wgpu::BindingResource::TextureView(&sand.scene_view)),
                    (3, wgpu::BindingResource::Sampler(&sand.sampler)),
                    (4, wgpu::BindingResource::TextureView(&sand.origin_view)),
                    (5, wgpu::BindingResource::TextureView(&sand.seepage_view)),
                ],
            );
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.window.bake"), timestamp_writes: None });
            pass.set_pipeline(pipes.bake);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((rect[2] - rect[0]).div_ceil(8), (rect[3] - rect[1]).div_ceil(8), 1);
        }
        for rect in entering_rects(GROUND, mg) {
            let rect_buf = rect_uniform(device, queue, rect);
            let group = make_bind_group(
                device,
                "shore.window.ground",
                &layouts.sand_fill,
                vec![
                    (0, buf_bind(&sp_buf, SAND_PARAMS_SIZE)),
                    (1, buf_bind(&rect_buf, 16)),
                    (2, wgpu::BindingResource::TextureView(&sand.origin_view)),
                    (3, wgpu::BindingResource::Sampler(&sand.sampler)),
                    (4, wgpu::BindingResource::TextureView(ground_view)),
                ],
            );
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.window.ground"), timestamp_writes: None });
            pass.set_pipeline(pipes.fill);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((rect[2] - rect[0]).div_ceil(8), (rect[3] - rect[1]).div_ceil(8), 1);
        }
    }
}

/// Clears the entering strips of one block-resolution `rgba16float` map.
#[allow(clippy::too_many_arguments)]
fn clear_strips(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    layout: &wgpu::BindGroupLayout,
    pipeline: &wgpu::ComputePipeline,
    view: &wgpu::TextureView,
    side: u32,
    shift: Shift,
) {
    for rect in entering_rects(side, shift) {
        let rect_buf = rect_uniform(device, queue, rect);
        let group = make_bind_group(device, "shore.window.clear", layout, vec![(0, buf_bind(&rect_buf, 16)), (1, tex_bind(view))]);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.window.clear"), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups((rect[2] - rect[0]).div_ceil(8), (rect[3] - rect[1]).div_ceil(8), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_and_enter_rects_agree_and_flip_with_the_sign() {
        // m > 0: new[c] = old[c + m], so the copy keeps [0, n - m) and the entering strip is the high side.
        assert_eq!(overlap_axis(8, 2), Some((2, 0, 6)));
        assert_eq!(entering_axis(8, 2), Some((6, 8)));
        // m < 0: new[c] = old[c - |m|], the copy keeps [|m|, n) and the entering strip is the low side.
        assert_eq!(overlap_axis(8, -2), Some((0, 2, 6)));
        assert_eq!(entering_axis(8, -2), Some((0, 2)));
        assert_eq!(overlap_axis(8, 0), Some((0, 0, 8)));
        assert_eq!(entering_axis(8, 0), None);
        assert_eq!(entering_rects(8, Shift::new(2, 0)), vec![[6, 0, 8, 8]]);
        assert_eq!(entering_rects(8, Shift::new(0, -3)), vec![[0, 0, 8, 3]]);
        assert_eq!(entering_rects(8, Shift::new(2, -3)), vec![[6, 0, 8, 8], [0, 0, 8, 3]]);
        assert!(entering_rects(8, Shift::new(0, 0)).is_empty());
    }

    #[test]
    fn shifts_scale_exactly_for_the_quantum() {
        // High preset: 1536 water cells, 2048 sand, quantum 24 (`sf_shore::window::shift_quantum`).
        let s = Shift::new(24, -48);
        assert_eq!(s.scaled(1536, 2048), Shift::new(32, -64));
        assert_eq!(s.scaled(1536, 1024), Shift::new(16, -32));
        assert_eq!(s.scaled(1536, 512), Shift::new(8, -16));
        assert_eq!(s.blocks(8), Shift::new(3, -6));
        // Ultra: 2048 water and sand, raft block 11, quantum 88.
        assert_eq!(Shift::new(88, -88).blocks(11), Shift::new(8, -8));
        assert_eq!(Shift::new(88, -88).scaled(2048, 2048), Shift::new(88, -88));
        // A 128-cell test grid (sand 1024, quantum 4): block 4, raft 2.
        assert_eq!(Shift::new(4, -4).blocks(4), Shift::new(1, -1));
        assert_eq!(Shift::new(4, -4).blocks(2), Shift::new(2, -2));
    }
}
