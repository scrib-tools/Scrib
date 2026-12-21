//! The sand solver on the GPU (`shore-sim.md` S4a): a port of Swash `src/sim/sand/SandNext.ts` at `339d120`
//! (MIT; synced from `3ff9796` 2026-12-19),
//! raw `wgpu` resources and encode shared by the render world (`render.rs`) and the headless GPU tests
//! (`sand_tests.rs`), as `gpu.rs` does for the water.
//!
//! Textures (`SandNext.ts:87-95`): `height` r32float ping-pong, `state` rgba16float ping-pong, `ground` rgba32float
//! ping-pong at 512, `origin` rg32float at 1024, `seepage` r32float at 1024 (read by the water's `prepare`),
//! `hidden` rg32float; plus our `scene` rgba32float at the sand grid (x the level's undisturbed bed, y signed shore
//! distance, z/w unused, in place of Swash's analytic scene functions; C2 `fill_bed` writes it on the GPU, storage
//! needs a 4-channel float format) and the fixed bodies' top-down maps `under` (rg16float:
//! lowest surface, 1000 where none) and `fixed` (r16float: negated top, 1000 where none) from [`ShoreSetup`].
//! Buffers (`SandNext.ts:97-109`): tile flags, needs, hidden, list, indirect args, the transit grids `excess`, the
//! tool `feel` slots (bound zero with count 0: no tools until S10), and the mover lists (empty: S4a has fixed stones
//! only). The detail field (`DetailField.ts`), the tools and the moving-body maps are left for later slices
//! (`shore-sim.md` S4a, map §1.6); `hidden` is written and unused until the detail field arrives.

use std::num::NonZeroU64;

use bevy_render::render_resource::binding_types::{
    sampler, storage_buffer_read_only_sized, storage_buffer_sized, texture_2d, texture_storage_2d, uniform_buffer_sized,
};
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, SamplerBindingType, ShaderStages, StorageTextureAccess, TextureFormat,
};
use sf_shore::sand::{EMPTY_BODY, GROUND, ORIGIN, SAND_PARAMS_SIZE, SEEP, TILE, SandParams, transit_side};
use sf_shore::solids::f16_bits;
use sf_shore::ShoreSetup;

use crate::gpu::{filtered, make_bind_group, make_texture, raw_layout, tex_bind};

/// `SandTools` uniform size, bytes: `array<vec4f, 48>` + count, 16-aligned (`Tools.ts:7,66`).
pub const TOOLS_SIZE: usize = 784; // tunables: const (layout: uniform size in bytes)
/// Most movable bodies (`BodyMaps.ts:15`), empty here: bound zero with `moverCount` 0.
pub const MAX_MOVERS: usize = 256; // tunables: const (capacity: movable bodies in the uniform)
/// Most tool operations per step (`Tools.ts:7`), bound zero with count 0 until S10.
pub const MAX_OPS: usize = 16; // tunables: const (capacity: tool operations in the uniform)

/// The sand pass's compute pipelines (`shore_sand_ground.wesl`: bake, fill, soak, seep; `shore_sand_grid.wesl`:
/// init, scan, list, evolve).
pub struct SandPipelines<'a> {
    pub bake: &'a wgpu::ComputePipeline,
    pub fill: &'a wgpu::ComputePipeline,
    pub soak: &'a wgpu::ComputePipeline,
    pub seep: &'a wgpu::ComputePipeline,
    pub init: &'a wgpu::ComputePipeline,
    pub scan: &'a wgpu::ComputePipeline,
    pub list: &'a wgpu::ComputePipeline,
    pub evolve: &'a wgpu::ComputePipeline,
}

/// The sand solver's explicit bind group layouts, one per kernel (the bindings its call graph uses).
pub struct SandLayouts {
    pub bake: wgpu::BindGroupLayout,
    pub fill: wgpu::BindGroupLayout,
    pub soak: wgpu::BindGroupLayout,
    pub seep: wgpu::BindGroupLayout,
    pub init: wgpu::BindGroupLayout,
    pub scan: wgpu::BindGroupLayout,
    pub list: wgpu::BindGroupLayout,
    pub evolve: wgpu::BindGroupLayout,
}

fn params() -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    uniform_buffer_sized(false, Some(NonZeroU64::new(SAND_PARAMS_SIZE as u64).expect("nonzero")))
}

fn tools() -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    uniform_buffer_sized(false, Some(NonZeroU64::new(TOOLS_SIZE as u64).expect("nonzero")))
}

fn tex() -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    texture_2d(filtered())
}

fn stex(format: TextureFormat) -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    texture_storage_2d(format, StorageTextureAccess::WriteOnly)
}

fn rw() -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    storage_buffer_sized(false, None)
}

fn ro() -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    storage_buffer_read_only_sized(false, None)
}

fn smp() -> bevy_render::render_resource::BindGroupLayoutEntryBuilder {
    sampler(SamplerBindingType::Filtering)
}

/// `bake` layout: {0 P, 1 originOut rg32float w, 9 smp, 28 sceneTex}.
#[must_use]
pub fn sand_bake_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_sand_bake",
        &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, ((0, params()), (1, stex(TextureFormat::Rg32Float)), (9, smp()), (28, tex()))),
    )
}

/// `fill` layout: {0 P, 2 originTex, 4 groundOut rgba32float w, 9 smp}.
#[must_use]
pub fn sand_fill_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_sand_fill",
        &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, ((0, params()), (2, tex()), (4, stex(TextureFormat::Rgba32Float)), (9, smp()))),
    )
}

/// `soak` layout: {0 P, 2 originTex, 3 groundIn, 4 groundOut, 5 heightIn, 6 stateIn, 7 waterTex, 8 flowTex, 9 smp,
/// 11 solidTex}.
#[must_use]
pub fn sand_soak_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_sand_soak",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, params()),
                (2, tex()),
                (3, tex()),
                (4, stex(TextureFormat::Rgba32Float)),
                (5, tex()),
                (6, tex()),
                (7, tex()),
                (8, tex()),
                (9, smp()),
                (11, tex()),
            ),
        ),
    )
}

/// `seep` layout: {0 P, 3 groundIn, 5 heightIn, 6 stateIn, 7 waterTex, 9 smp, 10 seepOut r32float w}.
#[must_use]
pub fn sand_seep_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_sand_seep",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            ((0, params()), (3, tex()), (5, tex()), (6, tex()), (7, tex()), (9, smp()), (10, stex(TextureFormat::R32Float))),
        ),
    )
}

/// `init` layout: {0 P, 3 heightOut r32float w, 5 stateOut rgba16float w, 12 smp, 28 sceneTex}.
#[must_use]
pub fn sand_init_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_sand_init",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            ((0, params()), (3, stex(TextureFormat::R32Float)), (5, stex(TextureFormat::Rgba16Float)), (12, smp()), (28, tex())),
        ),
    )
}

/// `scan` layout: {0 P, 1 O, 2 heightIn, 7 waterTex, 9 solidTex, 12 smp, 13 tileFlags rw, 14 tileNeeds rw,
/// 22 movers read}.
#[must_use]
pub fn sand_scan_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_sand_scan",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            ((0, params()), (1, tools()), (2, tex()), (7, tex()), (9, tex()), (12, smp()), (13, rw()), (14, rw()), (22, ro())),
        ),
    )
}

/// `list` layout: {0 P, 14 tileNeeds rw, 15 tileArgs rw, 16 tileList rw}.
#[must_use]
pub fn sand_list_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_sand_list",
        &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, ((0, params()), (14, rw()), (15, rw()), (16, rw()))),
    )
}

/// `evolve` layout: the bindings `evolve` and the functions it calls use (`grid.wgsl:17-43`).
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn sand_evolve_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_sand_evolve",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, params()),
                (1, tools()),
                (2, tex()),
                (3, stex(TextureFormat::R32Float)),
                (4, tex()),
                (5, stex(TextureFormat::Rgba16Float)),
                (6, stex(TextureFormat::Rg32Float)),
                (7, tex()),
                (8, tex()),
                (9, tex()),
                (10, tex()),
                (11, tex()),
                (12, smp()),
                (13, rw()),
                (17, ro()),
                (19, ro()),
                (20, tex()),
                (22, ro()),
                (23, ro()),
                (24, rw()),
                (25, rw()),
                (26, tex()),
                (27, ro()),
            ),
        ),
    )
}

/// The sand solver's GPU state for one square. `SandGpu::new` uploads the scene map and the fixed body maps.
pub struct SandGpu {
    pub cells: u32,
    pub dx: f32,
    pub domain: f32,
    pub sea_level: f32,
    /// Where the grid lies in the world (`SandParams::world`): the render world sets it from the grid's frame before
    /// a reset, a move or a step, so the ground's patterns stay with the ground.
    pub world: [f32; 6],
    pub height: [wgpu::Texture; 2],
    pub height_views: [wgpu::TextureView; 2],
    pub state: [wgpu::Texture; 2],
    pub state_views: [wgpu::TextureView; 2],
    pub ground: [wgpu::Texture; 2],
    pub ground_views: [wgpu::TextureView; 2],
    pub origin: wgpu::Texture,
    pub origin_view: wgpu::TextureView,
    pub seepage: wgpu::Texture,
    pub seepage_view: wgpu::TextureView,
    pub hidden: wgpu::Texture,
    pub hidden_view: wgpu::TextureView,
    pub scene: wgpu::Texture,
    pub scene_view: wgpu::TextureView,
    pub under: wgpu::Texture,
    pub under_view: wgpu::TextureView,
    pub fixed: wgpu::Texture,
    pub fixed_view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub params: wgpu::Buffer,
    pub tools: wgpu::Buffer,
    pub feel: wgpu::Buffer,
    pub movers: wgpu::Buffer,
    pub motions: wgpu::Buffer,
    pub tile_flags: wgpu::Buffer,
    pub tile_needs: wgpu::Buffer,
    pub tile_hidden: wgpu::Buffer,
    pub tile_list: wgpu::Buffer,
    pub tile_args: wgpu::Buffer,
    pub args_start: wgpu::Buffer,
    pub excess: [wgpu::Buffer; 2],
    pub layouts: SandLayouts,
    pub(crate) height_read: bool,
    pub(crate) state_read: bool,
    pub(crate) ground_read: bool,
}

fn zeroed(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, size: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, &vec![0u8; size]);
    buffer
}

/// Uploads a scene map (`sceneHeight, sceneShore` interleaved) into the `rgba32float` scene texture.
fn upload_scene(queue: &wgpu::Queue, texture: &wgpu::Texture, cells: u32, data: &[f32]) {
    let mut bytes = Vec::with_capacity(data.len() * 8);
    for pair in data.as_chunks::<2>().0 {
        for v in [pair[0], pair[1], 0.0, 0.0] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cells * 16), rows_per_image: Some(cells) },
        wgpu::Extent3d { width: cells, height: cells, depth_or_array_layers: 1 },
    );
}

fn upload_under(queue: &wgpu::Queue, texture: &wgpu::Texture, cells: u32, under: &[u16]) {
    let empty = f16_bits(EMPTY_BODY).to_le_bytes();
    let mut bytes = Vec::with_capacity(under.len() * 4);
    for &v in under {
        bytes.extend_from_slice(&v.to_le_bytes());
        bytes.extend_from_slice(&empty);
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cells * 4), rows_per_image: Some(cells) },
        wgpu::Extent3d { width: cells, height: cells, depth_or_array_layers: 1 },
    );
}

fn upload_r16(queue: &wgpu::Queue, texture: &wgpu::Texture, cells: u32, data: &[u16]) {
    let mut bytes = Vec::with_capacity(data.len() * 2);
    for &v in data {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cells * 2), rows_per_image: Some(cells) },
        wgpu::Extent3d { width: cells, height: cells, depth_or_array_layers: 1 },
    );
}

/// [`SandGpu::world`] of a grid framed by `frame` (`ShoreFrame`: centre and axes in world XZ).
#[must_use]
pub fn sand_world(frame: &sf_shore::ShoreFrame) -> [f32; 6] {
    [frame.at.x, frame.at.y, frame.ex.x, frame.ex.y, frame.ez.x, frame.ez.y]
}

impl SandGpu {
    /// Creates the textures, buffers and layouts for `setup` and uploads the scene and fixed body maps.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, setup: &ShoreSetup) -> Self {
        let cells = setup.sand_cells;
        let n = cells as usize;
        assert!(cells >= 256 && cells.is_multiple_of(TILE), "Sand: size {cells} must be a multiple of {TILE} and at least 256");
        let dx = setup.frame.size / cells as f32;
        let pingpong = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
        let sampled = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC;
        let [(height0, height0_view), (height1, height1_view)] = [0, 1].map(|i| {
            make_texture(device, if i == 0 { "shore.sandHeight0" } else { "shore.sandHeight1" }, cells, cells, TextureFormat::R32Float, pingpong)
        });
        let [(state0, state0_view), (state1, state1_view)] = [0, 1].map(|i| {
            make_texture(device, if i == 0 { "shore.sandState0" } else { "shore.sandState1" }, cells, cells, TextureFormat::Rgba16Float, pingpong)
        });
        let [(ground0, ground0_view), (ground1, ground1_view)] = [0, 1].map(|i| {
            make_texture(device, if i == 0 { "shore.sandGround0" } else { "shore.sandGround1" }, GROUND, GROUND, TextureFormat::Rgba32Float, pingpong)
        });
        let (origin, origin_view) = make_texture(device, "shore.sandOrigin", ORIGIN, ORIGIN, TextureFormat::Rg32Float, pingpong);
        let (seepage, seepage_view) = make_texture(device, "shore.sandSeepage", SEEP, SEEP, TextureFormat::R32Float, pingpong);
        let (hidden, hidden_view) = make_texture(
            device,
            "shore.sandHidden",
            cells,
            cells,
            TextureFormat::Rg32Float,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        );
        let scene_usage =
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
        let (scene, scene_view) = make_texture(device, "shore.sandScene", cells, cells, TextureFormat::Rgba32Float, scene_usage);
        let (under, under_view) = make_texture(device, "shore.sandUnder", cells, cells, TextureFormat::Rg16Float, sampled);
        let (fixed, fixed_view) = make_texture(device, "shore.sandFixed", cells, cells, TextureFormat::R16Float, sampled);
        assert_eq!(setup.sand_scene.len(), 2 * n * n, "sand scene size");
        assert_eq!(setup.sand_under.len(), n * n, "sand under size");
        assert_eq!(setup.sand_fixed.len(), n * n, "sand fixed size");
        upload_scene(queue, &scene, cells, &setup.sand_scene);
        upload_under(queue, &under, cells, &setup.sand_under);
        upload_r16(queue, &fixed, cells, &setup.sand_fixed);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shore.sandLinear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let storage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC;
        let tiles = (cells / TILE).pow(2) as usize;
        let tile_flags = zeroed(device, queue, "shore.sandTileFlags", tiles * 4, storage);
        let tile_needs = zeroed(device, queue, "shore.sandTileNeeds", tiles * 4, storage);
        let tile_hidden = zeroed(device, queue, "shore.sandTileHidden", tiles * 4, storage);
        let tile_list = zeroed(device, queue, "shore.sandTileList", tiles * 4, storage);
        let mut args_usage = storage;
        args_usage |= wgpu::BufferUsages::INDIRECT;
        let tile_args = zeroed(device, queue, "shore.sandTileArgs", 12, args_usage);
        let args_start = zeroed(device, queue, "shore.sandArgsStart", 12, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC);
        queue.write_buffer(&args_start, 0, &[0u32, 1, 1].map(u32::to_le_bytes).concat());
        let side = transit_side(cells) as usize;
        let excess_bytes = side * side * 4;
        let excess = [0, 1].map(|i| zeroed(device, queue, if i == 0 { "shore.sandExcess0" } else { "shore.sandExcess1" }, excess_bytes, storage));
        let tools = zeroed(device, queue, "shore.sandTools", TOOLS_SIZE, wgpu::BufferUsages::UNIFORM);
        let feel = zeroed(device, queue, "shore.sandFeel", MAX_OPS * 16, storage);
        let movers = zeroed(device, queue, "shore.sandMovers", MAX_MOVERS * 16, storage);
        let motions = zeroed(device, queue, "shore.sandMotions", MAX_MOVERS * 16, storage);
        let params = zeroed(device, queue, "shore.sandParams", SAND_PARAMS_SIZE, wgpu::BufferUsages::UNIFORM);
        let layouts = SandLayouts {
            bake: raw_layout(device, &sand_bake_layout()),
            fill: raw_layout(device, &sand_fill_layout()),
            soak: raw_layout(device, &sand_soak_layout()),
            seep: raw_layout(device, &sand_seep_layout()),
            init: raw_layout(device, &sand_init_layout()),
            scan: raw_layout(device, &sand_scan_layout()),
            list: raw_layout(device, &sand_list_layout()),
            evolve: raw_layout(device, &sand_evolve_layout()),
        };
        Self {
            cells,
            dx,
            domain: setup.frame.size,
            sea_level: 0.0,
            world: sand_world(&setup.frame),
            height: [height0, height1],
            height_views: [height0_view, height1_view],
            state: [state0, state1],
            state_views: [state0_view, state1_view],
            ground: [ground0, ground1],
            ground_views: [ground0_view, ground1_view],
            origin,
            origin_view,
            seepage,
            seepage_view,
            hidden,
            hidden_view,
            scene,
            scene_view,
            under,
            under_view,
            fixed,
            fixed_view,
            sampler,
            params,
            tools,
            feel,
            movers,
            motions,
            tile_flags,
            tile_needs,
            tile_hidden,
            tile_list,
            tile_args,
            args_start,
            excess,
            layouts,
            height_read: false,
            state_read: false,
            ground_read: false,
        }
    }

    /// The height texture the water, surf and spray read (the read side of the ping-pong).
    #[must_use]
    pub fn height_view(&self) -> &wgpu::TextureView {
        &self.height_views[usize::from(self.height_read)]
    }

    /// The state texture (moisture, film, ripples, packing) the spray reads.
    #[must_use]
    pub fn state_view(&self) -> &wgpu::TextureView {
        &self.state_views[usize::from(self.state_read)]
    }

    /// The seepage texture the water's `prepare` reads.
    #[must_use]
    pub fn seepage_view(&self) -> &wgpu::TextureView {
        &self.seepage_view
    }

    /// Which height texture the last step left as the read side (0 or 1).
    #[must_use]
    pub fn height_read_index(&self) -> usize {
        usize::from(self.height_read)
    }

    /// Which state texture the last step left as the read side (0 or 1).
    #[must_use]
    pub fn state_read_index(&self) -> usize {
        usize::from(self.state_read)
    }

    /// Encodes `Sand.reset` (`SandNext.ts:146-169`): clear the tile flags, hidden flags and transit grids, bake the
    /// origin map from the scene, then twice `init` and `fill`, swapping the ping-pong pairs after each.
    pub fn encode_reset(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, pipelines: &SandPipelines<'_>) {
        let params = SandParams::reset(self.domain, self.cells, self.sea_level).with_world(self.world);
        queue.write_buffer(&self.params, 0, &params.to_bytes());
        encoder.clear_buffer(&self.tile_flags, 0, None);
        encoder.clear_buffer(&self.tile_hidden, 0, None);
        encoder.clear_buffer(&self.excess[0], 0, None);
        encoder.clear_buffer(&self.excess[1], 0, None);
        let mut hr = usize::from(self.height_read);
        let mut sr = usize::from(self.state_read);
        let mut gr = usize::from(self.ground_read);
        let n = self.cells;
        let groups = n.div_ceil(8);
        let ground_groups = GROUND.div_ceil(8);
        let origin_groups = ORIGIN.div_ceil(8);
        let p = || wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.params, offset: 0, size: Some(NonZeroU64::new(SAND_PARAMS_SIZE as u64).expect("nonzero")) });
        let bake = make_bind_group(device, "shore.sand.bake", &self.layouts.bake, vec![
            (0, p()),
            (1, tex_bind(&self.origin_view)),
            (9, wgpu::BindingResource::Sampler(&self.sampler)),
            (28, tex_bind(&self.scene_view)),
        ]);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.sand.reset"), timestamp_writes: None });
        pass.set_pipeline(pipelines.bake);
        pass.set_bind_group(0, &bake, &[]);
        pass.dispatch_workgroups(origin_groups, origin_groups, 1);
        for _ in 0..2 {
            let init = make_bind_group(device, "shore.sand.init", &self.layouts.init, vec![
                (0, p()),
                (3, tex_bind(&self.height_views[hr ^ 1])),
                (5, tex_bind(&self.state_views[sr ^ 1])),
                (12, wgpu::BindingResource::Sampler(&self.sampler)),
                (28, tex_bind(&self.scene_view)),
            ]);
            pass.set_pipeline(pipelines.init);
            pass.set_bind_group(0, &init, &[]);
            pass.dispatch_workgroups(groups, groups, 1);
            hr ^= 1;
            sr ^= 1;
            let fill = make_bind_group(device, "shore.sand.fill", &self.layouts.fill, vec![
                (0, p()),
                (2, tex_bind(&self.origin_view)),
                (4, tex_bind(&self.ground_views[gr ^ 1])),
                (9, wgpu::BindingResource::Sampler(&self.sampler)),
            ]);
            pass.set_pipeline(pipelines.fill);
            pass.set_bind_group(0, &fill, &[]);
            pass.dispatch_workgroups(ground_groups, ground_groups, 1);
            gr ^= 1;
        }
        drop(pass);
        self.height_read = hr == 1;
        self.state_read = sr == 1;
        self.ground_read = gr == 1;
    }

    /// Encodes one `sand` step (`SandNext.ts:183-223`): one compute pass with `soak`, `scan`, `list`, `evolve`
    /// (indirect, one 16 x 16 workgroup per awake tile) and `seep`, after the water and surf passes of this frame.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn encode_step(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &SandPipelines<'_>,
        sand: &SandParams,
        water_state: &wgpu::TextureView,
        water_flow: &wgpu::TextureView,
        water_solids: &wgpu::TextureView,
    ) {
        queue.write_buffer(&self.params, 0, &sand.with_world(self.world).to_bytes());
        let n = self.cells;
        let hr = usize::from(self.height_read);
        let sr = usize::from(self.state_read);
        let gr = usize::from(self.ground_read);
        let excess_in = (sand.frame & 1) as usize;
        let excess_out = 1 - excess_in;
        encoder.clear_buffer(&self.excess[excess_out], 0, None);
        encoder.copy_buffer_to_buffer(&self.args_start, 0, &self.tile_args, 0, 12);
        let p_size = NonZeroU64::new(SAND_PARAMS_SIZE as u64).expect("nonzero");
        let tools_size = NonZeroU64::new(TOOLS_SIZE as u64).expect("nonzero");
        let pb = || wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.params, offset: 0, size: Some(p_size) });
        let soak = make_bind_group(device, "shore.sand.soak", &self.layouts.soak, vec![
            (0, pb()),
            (2, tex_bind(&self.origin_view)),
            (3, tex_bind(&self.ground_views[gr])),
            (4, tex_bind(&self.ground_views[gr ^ 1])),
            (5, tex_bind(&self.height_views[hr])),
            (6, tex_bind(&self.state_views[sr])),
            (7, tex_bind(water_state)),
            (8, tex_bind(water_flow)),
            (9, wgpu::BindingResource::Sampler(&self.sampler)),
            (11, tex_bind(water_solids)),
        ]);
        let gr_next = gr ^ 1;
        let scan = make_bind_group(device, "shore.sand.scan", &self.layouts.scan, vec![
            (0, pb()),
            (1, wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.tools, offset: 0, size: Some(tools_size) })),
            (2, tex_bind(&self.height_views[hr])),
            (7, tex_bind(water_state)),
            (9, tex_bind(water_solids)),
            (12, wgpu::BindingResource::Sampler(&self.sampler)),
            (13, self.tile_flags.as_entire_binding()),
            (14, self.tile_needs.as_entire_binding()),
            (22, self.movers.as_entire_binding()),
        ]);
        let list = make_bind_group(device, "shore.sand.list", &self.layouts.list, vec![
            (0, pb()),
            (14, self.tile_needs.as_entire_binding()),
            (15, self.tile_args.as_entire_binding()),
            (16, self.tile_list.as_entire_binding()),
        ]);
        let evolve = make_bind_group(device, "shore.sand.evolve", &self.layouts.evolve, vec![
            (0, pb()),
            (1, wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.tools, offset: 0, size: Some(tools_size) })),
            (2, tex_bind(&self.height_views[hr])),
            (3, tex_bind(&self.height_views[hr ^ 1])),
            (4, tex_bind(&self.state_views[sr])),
            (5, tex_bind(&self.state_views[sr ^ 1])),
            (6, tex_bind(&self.hidden_view)),
            (7, tex_bind(water_state)),
            (8, tex_bind(water_flow)),
            (9, tex_bind(water_solids)),
            (10, tex_bind(&self.ground_views[gr_next])),
            (11, tex_bind(&self.origin_view)),
            (12, wgpu::BindingResource::Sampler(&self.sampler)),
            (13, self.tile_flags.as_entire_binding()),
            (17, self.tile_list.as_entire_binding()),
            (19, self.feel.as_entire_binding()),
            (20, tex_bind(&self.under_view)),
            (22, self.movers.as_entire_binding()),
            (23, self.excess[excess_in].as_entire_binding()),
            (24, self.excess[excess_out].as_entire_binding()),
            (25, self.tile_hidden.as_entire_binding()),
            (26, tex_bind(&self.fixed_view)),
            (27, self.motions.as_entire_binding()),
        ]);
        let hr_next = hr ^ 1;
        let sr_next = sr ^ 1;
        let seep = make_bind_group(device, "shore.sand.seep", &self.layouts.seep, vec![
            (0, pb()),
            (3, tex_bind(&self.ground_views[gr_next])),
            (5, tex_bind(&self.height_views[hr_next])),
            (6, tex_bind(&self.state_views[sr_next])),
            (7, tex_bind(water_state)),
            (9, wgpu::BindingResource::Sampler(&self.sampler)),
            (10, tex_bind(&self.seepage_view)),
        ]);
        let tiles = n / TILE;
        let tile_groups = tiles.div_ceil(8);
        let ground_groups = GROUND.div_ceil(8);
        let seep_groups = SEEP.div_ceil(8);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("shore.sand"), timestamp_writes: None });
        pass.set_pipeline(pipelines.soak);
        pass.set_bind_group(0, &soak, &[]);
        pass.dispatch_workgroups(ground_groups, ground_groups, 1);
        pass.set_pipeline(pipelines.scan);
        pass.set_bind_group(0, &scan, &[]);
        pass.dispatch_workgroups(tile_groups, tile_groups, 1);
        pass.set_pipeline(pipelines.list);
        pass.set_bind_group(0, &list, &[]);
        pass.dispatch_workgroups(tile_groups, tile_groups, 1);
        pass.set_pipeline(pipelines.evolve);
        pass.set_bind_group(0, &evolve, &[]);
        pass.dispatch_workgroups_indirect(&self.tile_args, 0);
        pass.set_pipeline(pipelines.seep);
        pass.set_bind_group(0, &seep, &[]);
        pass.dispatch_workgroups(seep_groups, seep_groups, 1);
        drop(pass);
        self.height_read = hr_next == 1;
        self.state_read = sr_next == 1;
        self.ground_read = gr_next == 1;
    }
}
