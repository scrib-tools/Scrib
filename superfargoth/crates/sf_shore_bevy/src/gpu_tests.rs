//! The water pass (`shore_water.wesl`: prepare, momentum, continuity) as real GPU runs on a raw wgpu device, in the
//! style of `sf_water_bevy`'s foam field tests (shared adapter, WESL through `shader_tests::compile`, readbacks).
//! `shore-sim.md` S1b: a still sea stays still (mass and level within a bound), a swell enters at the rim, runs up the
//! slope and drains back, nothing NaN, the ledger's deepest equals the max depth.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::borrow::Cow;
use std::sync::OnceLock;

use sf_shore::params::{SwellParams, WaterParams};
use sf_shore::{FramePlan, Outside, PlanInput, RimTargets, SeaShape, ShoreFrame, ShorePlacement, ShorePlanner, ShoreSettings, ShoreSetup, SolidMap, swell_for};
use sf_tunables::Tunables;
use wgpu::util::DeviceExt as _;

use crate::gpu::{SolverGpu, SolverPipelines, SurfPipelines};

pub(crate) const CELLS: u32 = 128;
const DOMAIN: f32 = 72.0;
const SHELF: f32 = 2.4;
const FAR: f32 = 9.9;
const DT: f64 = 1.0 / 30.0;

/// The GPU every test of this crate shares (as `sf_water_bevy::foam_gpu_tests::adapter`). `WGPU_FORCE_FALLBACK_ADAPTER=1`
/// (the variable Bevy's renderer reads) takes the software adapter first: CI's runners have no other.
pub(crate) fn adapter() -> Option<wgpu::Adapter> {
    static SHARED: OnceLock<(wgpu::Instance, Option<wgpu::Adapter>)> = OnceLock::new();
    let (_, adapter) = SHARED.get_or_init(|| {
        let software = std::env::var_os("WGPU_FORCE_FALLBACK_ADAPTER").is_some_and(|v| v == "1");
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = [software, true].into_iter().find_map(|fallback| {
            let options = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::LowPower, force_fallback_adapter: fallback, compatible_surface: None, ..wgpu::RequestAdapterOptions::default() };
            futures_lite::future::block_on(instance.request_adapter(&options)).ok()
        });
        (instance, adapter)
    });
    adapter.clone()
}

/// The shared GPU for a test that runs a simulation or the renderer: a real one with `FLOAT32_FILTERABLE`. On a
/// software adapter it prints a line and returns None, and the test skips: there the first dispatch of a solver takes
/// minutes to compile, and WARP runs the sand's `evolve` wrong (`docs/wiki/engine/water-shore.md` "Tests").
pub(crate) fn real_gpu(what: &str) -> Option<wgpu::Adapter> {
    let adapter = adapter();
    let real = adapter.as_ref().filter(|a| a.get_info().device_type != wgpu::DeviceType::Cpu && a.features().contains(wgpu::Features::FLOAT32_FILTERABLE));
    if real.is_none() {
        eprintln!("SKIPPED {what}: it needs a real GPU with FLOAT32_FILTERABLE, found {:?}", adapter.as_ref().map(|a| a.get_info().name));
    }
    real.cloned()
}

fn compiled() -> String {
    static WGSL: OnceLock<String> = OnceLock::new();
    WGSL.get_or_init(|| crate::shader_tests::compile("sf_shore_bevy::shaders::shore_water", &["SHORE_SOLVER"]).expect("shore_water links")).clone()
}

/// A 1:20 beach rising towards +Z, open sea towards -Z: the same section as the beach lab's shore square (bed -2.4 m
/// at the seaward rim, waterline at local z 12, +1.2 m at the landward rim).
pub(crate) fn beach_setup() -> ShoreSetup {
    let frame = ShoreFrame::new(glam::Vec2::ZERO, DOMAIN, glam::Vec2::new(0.0, -1.0));
    let placement = ShorePlacement { shelf: SHELF, far: FAR };
    let cells = CELLS;
    let dx = DOMAIN / cells as f32;
    let n = cells as usize;
    let bed_of = |z: f32| -SHELF + (z + 0.5 * DOMAIN) / 20.0;
    let mut bed = vec![0.0f32; n * n];
    for j in 0..n {
        let z = (j as f32 + 0.5 - 0.5 * cells as f32) * dx;
        for i in 0..n {
            bed[j * n + i] = bed_of(z);
        }
    }
    let clear: Vec<u16> = sf_shore::CLEAR.iter().map(|v| sf_shore::solids::f16_bits(*v)).collect();
    let solids = SolidMap { cells, pixels: clear.iter().copied().cycle().take(n * n * 4).collect() };
    let mut setup = ShoreSetup {
        frame,
        placement,
        sea_level: 0.0,
        toward: glam::Vec2::X,
        cells,
        dx,
        bed,
        solids,
        sand_cells: 0,
        sand_scene: Vec::new(),
        sand_under: Vec::new(),
        sand_fixed: Vec::new(),
    };
    setup.fill_sand_from_bed();
    setup
}

/// A flat bed 1 m under the still sea (open sea all round): a uniform current stays uniform.
fn flat_setup() -> ShoreSetup {
    let frame = ShoreFrame::new(glam::Vec2::ZERO, DOMAIN, glam::Vec2::new(0.0, -1.0));
    let placement = ShorePlacement { shelf: 1.0, far: 1.0 };
    let n = CELLS as usize;
    let clear: Vec<u16> = sf_shore::CLEAR.iter().map(|v| sf_shore::solids::f16_bits(*v)).collect();
    let solids = SolidMap { cells: CELLS, pixels: clear.iter().copied().cycle().take(n * n * 4).collect() };
    let mut setup = ShoreSetup {
        frame,
        placement,
        sea_level: 0.0,
        toward: glam::Vec2::X,
        cells: CELLS,
        dx: DOMAIN / CELLS as f32,
        bed: vec![-1.0; n * n],
        solids,
        sand_cells: 0,
        sand_scene: Vec::new(),
        sand_under: Vec::new(),
        sand_fixed: Vec::new(),
    };
    setup.fill_sand_from_bed();
    setup
}

/// A resting post 1.5 m out of the water at local (x, z) (two by two cells), solid by `SolidMap`'s resting rule.
fn add_post(setup: &mut ShoreSetup, i0: u32, j0: u32) {
    let f = |v: f32| sf_shore::solids::f16_bits(v);
    for j in j0..j0 + 2 {
        for i in i0..i0 + 2 {
            let at = ((j * CELLS + i) * 4) as usize;
            setup.solids.pixels[at..at + 4].copy_from_slice(&[f(1.5), f(1.5), f(-1000.0), f(-1000.0)]);
        }
    }
}

/// The bench of Swash's water lab (`lab/water/tests.ts:17-46`): a closed still pool over `bed`, with the initial
/// state `[depth(x, z, b), 0, 0, b]` per cell. A stone whose top rises above the bed raises that cell's bed to its
/// top and writes a resting solid `(top, top, -1000, bed)`: its underside is the bed it rests on (`SolidMap.ts`).
struct Bench {
    setup: ShoreSetup,
    state: Vec<[f32; 4]>,
}

fn bench(bed: impl Fn(f32, f32) -> f32, depth: impl Fn(f32, f32, f32) -> f32, stone: impl Fn(f32, f32) -> f32) -> Bench {
    let frame = ShoreFrame::new(glam::Vec2::ZERO, DOMAIN, glam::Vec2::new(0.0, -1.0));
    let placement = ShorePlacement { shelf: 1.0, far: 1.0 };
    let n = CELLS as usize;
    let mut beds = vec![0.0f32; n * n];
    let mut pixels = vec![sf_shore::CLEAR; n * n];
    let mut state = vec![[0.0f32; 4]; n * n];
    for j in 0..CELLS {
        for i in 0..CELLS {
            let (x, z) = cell_centre(i, j);
            let b0 = bed(x, z);
            let k = j as usize * n + i as usize;
            beds[k] = b0;
            let mut b = b0;
            let top = stone(x, z);
            if top > b {
                pixels[k] = [top, top, -1000.0, b0];
                b = top;
            }
            state[k] = [depth(x, z, b), 0.0, 0.0, b];
        }
    }
    let f = sf_shore::solids::f16_bits;
    let solid_pixels: Vec<u16> = pixels.iter().flat_map(|c| c.map(f)).collect();
    let mut setup = ShoreSetup {
        frame,
        placement,
        sea_level: 0.0,
        toward: glam::Vec2::X,
        cells: CELLS,
        dx: DOMAIN / CELLS as f32,
        bed: beds,
        solids: SolidMap { cells: CELLS, pixels: solid_pixels },
        sand_cells: 0,
        sand_scene: Vec::new(),
        sand_under: Vec::new(),
        sand_fixed: Vec::new(),
    };
    setup.fill_sand_from_bed();
    Bench { setup, state }
}

/// Settings of the water lab bench: no swell, no rim relaxation, no bed friction (`lab/water/tests.ts:49-50`).
fn bench_settings() -> ShoreSettings {
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    settings.ramp = 0.0;
    settings.rim = 0.0;
    settings.manning = 0.0;
    settings
}

fn pipeline(device: &wgpu::Device, module: &wgpu::ShaderModule, entry: &str, layout: &wgpu::BindGroupLayout) -> wgpu::ComputePipeline {
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(entry), bind_group_layouts: &[Some(layout)], immediate_size: 0 });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: Some(&pl), module, entry_point: Some(entry), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None })
}

pub(crate) struct Sim {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) solver: SolverGpu,
    prepare: wgpu::ComputePipeline,
    momentum: wgpu::ComputePipeline,
    continuity: wgpu::ComputePipeline,
    surf_damp: wgpu::ComputePipeline,
    surf_compose: wgpu::ComputePipeline,
    surf_spread: wgpu::ComputePipeline,
    surf_faces: wgpu::ComputePipeline,
    surf_foam: wgpu::ComputePipeline,
    surf_raft: wgpu::ComputePipeline,
    surf_reduce: wgpu::ComputePipeline,
    surf_flow_reduce: wgpu::ComputePipeline,
    sense_clear: wgpu::ComputePipeline,
    sense_sense: wgpu::ComputePipeline,
    sense_sum: wgpu::Buffer,
    ledger: wgpu::Buffer,
    pub(crate) planner: ShorePlanner,
    settings: ShoreSettings,
    shape: SeaShape,
    dt: f64,
    // D2: the window's strip fill pipelines, scratch twins and the grid's origin in the anchored local frame.
    strip_layouts: crate::window::StripLayouts,
    strip_reset: wgpu::ComputePipeline,
    strip_drift: wgpu::ComputePipeline,
    strip_clear: wgpu::ComputePipeline,
    scratch: Option<crate::window::ShiftScratch>,
    cells: u32,
    origin: [f32; 2],
    last_params: Option<WaterParams>,
    last_swell: Option<SwellParams>,
}

impl Sim {
    pub(crate) fn new(setup: ShoreSetup, settings: ShoreSettings) -> Option<Self> {
        Self::on(&real_gpu("the shore solver test")?, setup, settings)
    }

    /// As [`Self::new`], on any adapter: for a test short enough for a software one.
    fn on(adapter: &wgpu::Adapter, setup: ShoreSetup, settings: ShoreSettings) -> Option<Self> {
        if !adapter.features().contains(wgpu::Features::FLOAT32_FILTERABLE) {
            eprintln!("adapter {:?} has no FLOAT32_FILTERABLE; skipping the shore solver test", adapter.get_info().name);
            return None;
        }
        eprintln!("shore solver test on {:?}", adapter.get_info().name);
        let desc = wgpu::DeviceDescriptor { required_features: wgpu::Features::FLOAT32_FILTERABLE, ..wgpu::DeviceDescriptor::default() };
        let (device, queue) = match futures_lite::future::block_on(adapter.request_device(&desc)) {
            Ok(pair) => pair,
            Err(e) => {
                eprintln!("adapter {:?} failed request_device: {e}; skipping the shore solver test", adapter.get_info().name);
                return None;
            }
        };
        let solver = SolverGpu::new(&device, &queue, &setup);
        let wgsl = compiled();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_water"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
        let prepare = pipeline(&device, &module, "prepare", &solver.layouts.prepare);
        let momentum = pipeline(&device, &module, "momentum", &solver.layouts.momentum);
        let continuity = pipeline(&device, &module, "continuity", &solver.layouts.continuity);
        let constants = format!("const FRONT_BLOCK = {};\nconst RAFT_BLOCK = {};\n", solver.front_block, solver.raft_block);
        let surf_wgsl = crate::shader_tests::compile_with_constants("sf_shore_bevy::shaders::shore_surf", &[], &constants).expect("shore_surf links");
        let surf_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_surf"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(surf_wgsl)) });
        let surf_damp = pipeline(&device, &surf_module, "damp", &solver.surf_layouts.damp);
        let surf_compose = pipeline(&device, &surf_module, "compose", &solver.surf_layouts.compose);
        let surf_spread = pipeline(&device, &surf_module, "spread", &solver.surf_layouts.spread);
        let surf_faces = pipeline(&device, &surf_module, "faces", &solver.surf_layouts.faces);
        let surf_foam = pipeline(&device, &surf_module, "foam", &solver.surf_layouts.foam);
        let surf_raft = pipeline(&device, &surf_module, "raft", &solver.surf_layouts.raft);
        let surf_reduce = pipeline(&device, &surf_module, "reduce", &solver.surf_layouts.reduce);
        let flow_reduce_wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_surf_flow_reduce", &[]).expect("shore_surf_flow_reduce links");
        let flow_reduce_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_surf_flow_reduce"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(flow_reduce_wgsl)) });
        let surf_flow_reduce = pipeline(&device, &flow_reduce_module, "reduce_flow", &solver.surf_layouts.flow_reduce);
        let sense_wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_sense", &[]).expect("shore_sense links");
        let sense_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_sense"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(sense_wgsl)) });
        let sense_clear = pipeline(&device, &sense_module, "clear", &solver.sense_layout);
        let sense_sense = pipeline(&device, &sense_module, "sense", &solver.sense_layout);
        let sense_sum = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("shore.senseSum"), contents: &[0u8; 128], usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST });
        let ledger = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("shore.ledger"), contents: &[0u8; 32], usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST });
        let swell = swell_for(&settings, &setup.frame, setup.toward);
        let planner = ShorePlanner::new(swell, f64::from(setup.placement.shelf));
        let shape = setup.shape();
        let cells = setup.cells;
        // D2: the strip fill pipelines (`shore_window_water.wesl` `reset_rect`, `shore_window_clear.wesl` `clear`),
        // their layouts and the scratch twins of the single carried textures.
        let strip_layouts = crate::window::StripLayouts::new(&device);
        let win_wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_window_water", &["SHORE_SOLVER"]).expect("shore_window_water links");
        let win_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_window_water"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(win_wgsl)) });
        let strip_reset = pipeline(&device, &win_module, "reset_rect", &strip_layouts.reset);
        let strip_drift = pipeline(&device, &win_module, "reset_drift_rect", &strip_layouts.drift);
        let clear_wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_window_clear", &[]).expect("shore_window_clear links");
        let clear_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_window_clear"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(clear_wgsl)) });
        let strip_clear = pipeline(&device, &clear_module, "clear", &strip_layouts.clear);
        let scratch = crate::window::ShiftScratch::new(&device, &solver, None);
        Some(Self {
            device, queue, solver, prepare, momentum, continuity, surf_damp, surf_compose, surf_spread, surf_faces, surf_foam, surf_raft, surf_reduce, surf_flow_reduce,
            sense_clear, sense_sense, sense_sum, ledger, planner, settings, shape, dt: DT, strip_layouts, strip_reset, strip_drift, strip_clear, scratch: Some(scratch), cells,
            origin: [0.0, 0.0], last_params: None, last_swell: None,
        })
    }

    /// Uploads built rim targets (J3) to the solver (`water-seams.md` "Design 2").
    pub(crate) fn upload_rim(&self, targets: &RimTargets) {
        self.solver.upload_rim(&self.queue, targets);
    }

    pub(crate) fn step(&mut self) -> FramePlan {
        let plan = self.planner.plan(&PlanInput { frame_dt: self.dt, shape: self.shape, sea_level: 0.0, cells: self.cells, dx: self.shape.domain / self.cells as f32, grid_origin: self.origin, settings: &self.settings });
        self.solver.upload(&self.queue, &plan);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let pipelines = SolverPipelines { prepare: &self.prepare, momentum: &self.momentum, continuity: &self.continuity };
        self.solver.encode(&self.device, &mut encoder, &pipelines, &self.ledger, &plan, None, None);
        let surf = SurfPipelines {
            damp: &self.surf_damp,
            compose: &self.surf_compose,
            spread: &self.surf_spread,
            faces: &self.surf_faces,
            foam: &self.surf_foam,
            raft: &self.surf_raft,
            reduce: &self.surf_reduce,
            reduce_flow: &self.surf_flow_reduce,
        };
        self.solver.encode_surf(&self.device, &mut encoder, &surf, None);
        self.queue.submit([encoder.finish()]);
        self.last_params = plan.params.last().copied();
        self.last_swell = plan.swells.last().copied();
        plan
    }

    /// Moves the window's grid by `shift` water cells (`shore-sim.md` D2): copies the carried textures at the offset
    /// and fills the entering strips in one encoder, and moves the anchored-frame origin for the next step's plan.
    pub(crate) fn shift(&mut self, shift: crate::window::Shift) {
        let dx = self.shape.domain / self.cells as f32;
        let new_origin = [self.origin[0] + shift.x as f32 * dx, self.origin[1] + shift.y as f32 * dx];
        let params = self.last_params.expect("step before shift");
        let mut swell = self.last_swell.expect("step before shift");
        swell.origin = new_origin;
        let pipes = crate::window::StripPipelines { reset: &self.strip_reset, reset_drift: &self.strip_drift, clear: &self.strip_clear, sand: None };
        let scratch = self.scratch.as_mut().expect("scratch exists");
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("shore.window.shift") });
        crate::window::encode_shift(
            &self.device, &self.queue, &mut encoder, &mut self.solver, None, None, &self.strip_layouts, &pipes, scratch, &params, &swell, shift, None,
        );
        self.queue.submit([encoder.finish()]);
        self.origin = new_origin;
    }

    /// The state texture the frame read (`rgba32float`: h, u, v, bed), whole grid.
    pub(crate) fn read_state(&self) -> Vec<[f32; 4]> {
        let row = self.cells * 16;
        let out = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("shore.read"), size: u64::from(row * self.cells), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.solver.state[self.solver.state_read_index()], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &out, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(self.cells) } },
            wgpu::Extent3d { width: self.cells, height: self.cells, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        out.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = out.get_mapped_range(..).expect("mapped");
        let data: Vec<f32> = mapped.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        drop(mapped);
        out.unmap();
        data.as_chunks::<4>().0.to_vec()
    }

    /// The ledger as eight u32 words.
    fn read_ledger(&self) -> [u32; 8] {
        let out = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("shore.ledger.read"), size: 32, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_buffer_to_buffer(&self.ledger, 0, &out, 0, 32);
        self.queue.submit([encoder.finish()]);
        out.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = out.get_mapped_range(..).expect("mapped");
        let mut words = [0u32; 8];
        for (k, w) in words.iter_mut().enumerate() {
            *w = u32::from_le_bytes(mapped[k * 4..k * 4 + 4].try_into().expect("4 bytes"));
        }
        drop(mapped);
        out.unmap();
        words
    }

    /// A texture as four floats per cell, row-major: `rgba32float`, `rgba16float`, `rg32float` (zeros in z, w)
    /// or `r32float` (zeros in y, z, w), the formats the water lab reads (`lab/water/tests.ts:52-62`).
    pub(crate) fn read_tex(&self, texture: &wgpu::Texture, format: wgpu::TextureFormat) -> Vec<[f32; 4]> {
        let bpp: u32 = match format {
            wgpu::TextureFormat::Rgba32Float => 16,
            wgpu::TextureFormat::Rgba16Float | wgpu::TextureFormat::Rg32Float => 8,
            wgpu::TextureFormat::R32Float => 4,
            other => panic!("read_tex: unsupported format {other:?}"),
        };
        let row = self.cells * bpp;
        let out = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("shore.read"), size: u64::from(row * self.cells), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &out, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(self.cells) } },
            wgpu::Extent3d { width: self.cells, height: self.cells, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        out.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = out.get_mapped_range(..).expect("mapped");
        let f32_at = |c: &[u8], k: usize| f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().expect("4 bytes"));
        let data: Vec<[f32; 4]> = match format {
            wgpu::TextureFormat::Rgba16Float => mapped
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| std::array::from_fn(|k| decode_f16(u16::from_le_bytes([c[k * 2], c[k * 2 + 1]]))))
                .collect(),
            wgpu::TextureFormat::Rgba32Float => mapped.as_chunks::<16>().0.iter().map(|c| std::array::from_fn(|k| f32_at(c, k))).collect(),
            wgpu::TextureFormat::Rg32Float => mapped.as_chunks::<8>().0.iter().map(|c| [f32_at(c, 0), f32_at(c, 1), 0.0, 0.0]).collect(),
            wgpu::TextureFormat::R32Float => mapped.as_chunks::<4>().0.iter().map(|c| [f32_at(c, 0), 0.0, 0.0, 0.0]).collect(),
            _ => unreachable!("checked above"),
        };
        drop(mapped);
        out.unmap();
        data
    }

    fn read_foam(&self) -> Vec<[f32; 4]> {
        self.read_tex(&self.solver.foam[self.solver.foam_read_index()], wgpu::TextureFormat::Rgba16Float)
    }

    pub(crate) fn read_flow(&self) -> Vec<[f32; 4]> {
        self.read_tex(&self.solver.flow, wgpu::TextureFormat::Rgba16Float)
    }

    fn read_drift(&self) -> Vec<[f32; 4]> {
        self.read_tex(&self.solver.drift[self.solver.drift_read_index()], wgpu::TextureFormat::Rgba32Float)
    }

    /// Runs `SurfSense` (`SurfSense.ts:31-46`) for a listener in the local frame and returns its 32 fixed-point words.
    fn sense(&self, listener: [f32; 2]) -> [u32; 32] {
        self.solver.upload_sense(&self.queue, listener, DOMAIN);
        let out = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("shore.sense.read"), size: 128, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let pipes = crate::gpu::SensePipelines { clear: &self.sense_clear, sense: &self.sense_sense };
        self.solver.encode_sense(&self.device, &mut encoder, &pipes, &self.sense_sum);
        encoder.copy_buffer_to_buffer(&self.sense_sum, 0, &out, 0, 128);
        self.queue.submit([encoder.finish()]);
        out.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = out.get_mapped_range(..).expect("mapped");
        let mut words = [0u32; 32];
        for (k, w) in words.iter_mut().enumerate() {
            *w = u32::from_le_bytes(mapped[k * 4..k * 4 + 4].try_into().expect("4 bytes"));
        }
        drop(mapped);
        out.unmap();
        words
    }

    /// Writes a whole `rgba16float` texture from a per-cell function (tests of the sense pass).
    fn write_f16(&self, texture: &wgpu::Texture, value: impl Fn(u32, u32) -> [f32; 4]) {
        let f = sf_shore::solids::f16_bits;
        let mut bytes = Vec::with_capacity(self.cells as usize * self.cells as usize * 8);
        for j in 0..self.cells {
            for i in 0..self.cells {
                for ch in value(i, j) {
                    bytes.extend_from_slice(&f(ch).to_le_bytes());
                }
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.cells * 8), rows_per_image: Some(self.cells) },
            wgpu::Extent3d { width: self.cells, height: self.cells, depth_or_array_layers: 1 },
        );
    }

    /// Writes the same state `[h, u, v, bed]` into every cell before the next step.
    fn seed_state(&self, value: [f32; 4]) {
        let mut bytes = Vec::with_capacity(self.cells as usize * self.cells as usize * 16);
        for _ in 0..self.cells * self.cells {
            for v in value {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &self.solver.state[self.solver.state_read_index()], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.cells * 16), rows_per_image: Some(self.cells) },
            wgpu::Extent3d { width: self.cells, height: self.cells, depth_or_array_layers: 1 },
        );
    }

    /// Writes a whole state grid `[h, u, v, bed]` into the state texture the next step reads.
    fn write_state(&self, state: &[[f32; 4]]) {
        assert_eq!(state.len(), (self.cells * self.cells) as usize);
        let mut bytes = Vec::with_capacity(state.len() * 16);
        for cell in state {
            for v in cell {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &self.solver.state[self.solver.state_read_index()], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.cells * 16), rows_per_image: Some(self.cells) },
            wgpu::Extent3d { width: self.cells, height: self.cells, depth_or_array_layers: 1 },
        );
    }

    /// Writes a whole `r32float` texture (the pressure head `load`) from one value per cell.
    fn write_r32(&self, texture: &wgpu::Texture, value: impl Fn(u32, u32) -> f32) {
        let mut bytes = Vec::with_capacity((self.cells * self.cells * 4) as usize);
        for j in 0..self.cells {
            for i in 0..self.cells {
                bytes.extend_from_slice(&value(i, j).to_le_bytes());
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.cells * 4), rows_per_image: Some(self.cells) },
            wgpu::Extent3d { width: self.cells, height: self.cells, depth_or_array_layers: 1 },
        );
    }

    /// The pressure head the next step reads (`r32float`).
    fn read_load(&self) -> Vec<[f32; 4]> {
        self.read_tex(&self.solver.load[self.solver.load_read_index()], wgpu::TextureFormat::R32Float)
    }

    /// The drawn surface mip 0 (`rg32float`: level, depth).
    fn read_surface(&self) -> Vec<[f32; 4]> {
        self.read_tex(&self.solver.surface, wgpu::TextureFormat::Rg32Float)
    }

    /// B1: the coarse `surface` and `flow` mip read back in the CPU query's buffer layout (surface map, flow map,
    /// frame trailer), decoded into a [`sf_shore::ShoreSurface`] (the same bytes the render world copies for the
    /// query, `render.rs::copy_level_readback`).
    pub(crate) fn read_query_surface(&self, setup: &ShoreSetup, texels: u32) -> sf_shore::ShoreSurface {
        let cells = setup.cells;
        let mip = sf_shore::readback_mip(cells, texels);
        let side = sf_shore::readback_side(cells, mip);
        let row = sf_shore::readback_row_bytes(side) as usize;
        let single = sf_shore::readback_bytes(side) as usize;
        let total = usize::try_from(sf_shore::readback_total_bytes(side)).expect("fits");
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shore.queryRead"),
            size: total as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for (tex, off) in [(&self.solver.surface, 0u64), (&self.solver.flow, single as u64)] {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: tex, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: wgpu::TexelCopyBufferLayout { offset: off, bytes_per_row: Some(row as u32), rows_per_image: Some(side) },
                },
                wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
            );
        }
        let frame_bytes = sf_shore::encode_readback_frame(&setup.frame);
        self.queue.write_buffer(&buf, (2 * single) as u64, &frame_bytes);
        self.queue.submit([encoder.finish()]);
        buf.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = buf.get_mapped_range(..).expect("mapped");
        let mut data = vec![0u8; total];
        data.copy_from_slice(&mapped);
        drop(mapped);
        buf.unmap();
        sf_shore::ShoreSurface::from_readback(setup.sea_level, mip, cells, &data).expect("decodes")
    }

    /// Writes a Gaussian foam blob of radius 1.5 m at local `(cx, cz)` into the foam the next step reads.
    fn seed_foam(&self, cx: f32, cz: f32) {
        let f = sf_shore::solids::f16_bits;
        let mut bytes = Vec::with_capacity(self.cells as usize * self.cells as usize * 8);
        for j in 0..self.cells {
            for i in 0..self.cells {
                let (x, z) = cell_centre(i, j);
                let v = (-((x - cx).powi(2) + (z - cz).powi(2)) / (1.5 * 1.5)).exp();
                for ch in [v, 0.5 * v, 0.0, 0.0] {
                    bytes.extend_from_slice(&f(ch).to_le_bytes());
                }
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &self.solver.foam[self.solver.foam_read_index()], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.cells * 8), rows_per_image: Some(self.cells) },
            wgpu::Extent3d { width: self.cells, height: self.cells, depth_or_array_layers: 1 },
        );
    }
}

fn decode_f16(h: u16) -> f32 {
    let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exp = i32::from((h >> 10) & 0x1F);
    let frac = f32::from(h & 0x3FF);
    match exp {
        0 => sign * frac * 2f32.powi(-24),
        31 => sign * f32::INFINITY,
        _ => sign * (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    }
}

/// Cell centre local (x, z) (`cell_position`, `water.wgsl:47-49`).
fn cell_centre(i: u32, j: u32) -> (f32, f32) {
    let dx = DOMAIN / CELLS as f32;
    let n = CELLS as f32;
    ((i as f32 + 0.5 - 0.5 * n) * dx, (j as f32 + 0.5 - 0.5 * n) * dx)
}

fn mass(state: &[[f32; 4]]) -> f32 {
    let dx = DOMAIN / CELLS as f32;
    state.iter().map(|c| c[0]).sum::<f32>() * dx * dx
}

fn assert_finite(state: &[[f32; 4]], what: &str) {
    for (k, c) in state.iter().enumerate() {
        assert!(c.iter().all(|v| v.is_finite()), "{what}: cell {k} not finite: {c:?}");
        assert!(c[0] >= 0.0, "{what}: cell {k} has negative depth: {}", c[0]);
    }
}

/// Highest local z (m) of a wet cell (depth over 1 cm) and the water volume on the dry side of the still waterline.
fn run_up(state: &[[f32; 4]]) -> (f32, f32) {
    let dx = DOMAIN / CELLS as f32;
    let mut highest = f32::NEG_INFINITY;
    let mut beach_volume = 0.0;
    for (k, c) in state.iter().enumerate() {
        let j = (k as u32) / CELLS;
        let i = (k as u32) % CELLS;
        let (_, z) = cell_centre(i, j);
        if c[0] > 0.01 {
            highest = highest.max(z);
        }
        if z > 12.0 {
            beach_volume += c[0] * dx * dx;
        }
    }
    (highest, beach_volume)
}

#[test]
fn still_sea_stays_still_and_the_ledger_holds_its_deepest() {
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    let Some(mut sim) = Sim::new(beach_setup(), settings) else { return };
    sim.step();
    let state = sim.read_state();
    assert_finite(&state, "still reset frame");
    let max_h = state.iter().fold(0.0f32, |m, c| m.max(c[0]));
    let m0 = mass(&state);
    // The reset frame fills every cell to sea level over the bed: the deepest is the seaward-most cell centre's
    // depth, half a cell inside the rim (the bed rises 1:20 towards +Z).
    let dx = DOMAIN / CELLS as f32;
    let expected_deepest = SHELF - 0.5 * dx / 20.0;
    assert!((max_h - expected_deepest).abs() < 1e-3, "deepest {max_h}, expected {expected_deepest}");
    let expected_mass: f32 = (0..CELLS * CELLS)
        .map(|k| {
            let j = k / CELLS;
            let z = (j as f32 + 0.5 - 0.5 * CELLS as f32) * dx;
            (-(-SHELF + (z + 0.5 * DOMAIN) / 20.0)).max(0.0)
        })
        .sum::<f32>()
        * dx
        * dx;
    assert!((m0 - expected_mass).abs() < 1e-2, "mass {m0}, expected {expected_mass}");
    let words = sim.read_ledger();
    let deepest = f32::from_bits(words[4]);
    let fastest = f32::from_bits(words[5]);
    assert!((deepest - max_h).abs() < 1e-5, "ledger deepest {deepest} vs max depth {max_h}");
    assert!(fastest < 1e-6, "still sea fastest {fastest}");
    // Half a second more: still water keeps its mass and level.
    for _ in 0..15 {
        sim.step();
    }
    let state = sim.read_state();
    assert_finite(&state, "still sea");
    let m1 = mass(&state);
    assert!((m1 - m0).abs() < 1e-3 * m0.abs().max(1.0), "mass drifted: {m0} -> {m1}");
    for c in &state {
        assert!(c[0] <= max_h + 1e-4 && c[0] + 1e-4 >= 0.0, "level moved: {c:?}");
        if c[3] < 0.0 {
            // Every wet cell holds still water at sea level over its bed and no flow.
            assert!((c[0] + c[3]).abs() < 1e-3, "wet cell level moved: h {} bed {}", c[0], c[3]);
            assert!(c[1].abs() < 1e-3 && c[2].abs() < 1e-3, "still sea has flow: u {} v {}", c[1], c[2]);
        }
    }
    let words = sim.read_ledger();
    assert!((f32::from_bits(words[4]) - max_h).abs() < 1e-4, "deepest held");
}

#[test]
fn a_swell_enters_at_the_rim_runs_up_the_slope_and_drains_back() {
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.ramp = 0.0; // gain 1 from the first submersion: Swash's 6 s ramp is not what this test measures
    let Some(mut sim) = Sim::new(beach_setup(), settings) else { return };
    // The reset frame, then a little swell off the start.
    sim.step();
    let (still_z, _) = run_up(&sim.read_state());
    let dx = DOMAIN / CELLS as f32;
    // 20 s of swell (about 2.6 periods).
    let (mut peak_z, mut peak_volume, mut peak_drawdown) = (still_z, 0.0f32, 0.0f32);
    let mut peak_rim_lift = 0.0f32;
    let mut peak_rim_flow = 0.0f32;
    let mut worst_ledger = (0.0f32, 0.0f32);
    for frame in 0..600 {
        sim.step();
        if frame % 10 == 0 {
            let state = sim.read_state();
            assert_finite(&state, "swell");
            let (z, volume) = run_up(&state);
            peak_z = peak_z.max(z);
            peak_volume = peak_volume.max(volume);
            peak_drawdown = peak_drawdown.max(peak_volume - volume);
            // The swell enters at the seaward rim (local z near -36, rows j=0..2): its level lifts off the still
            // depth and its flow runs shoreward (+v; `sea_at`'s velocity in continuity, water.wgsl:313-321).
            for j in 0..3u32 {
                for i in 0..CELLS {
                    let c = state[(j * CELLS + i) as usize];
                    if c[3] < 0.0 {
                        peak_rim_lift = peak_rim_lift.max((c[0] + c[3]).abs());
                        peak_rim_flow = peak_rim_flow.max(c[2]);
                    }
                }
            }
            let words = sim.read_ledger();
            let deepest = f32::from_bits(words[4]);
            let fastest = f32::from_bits(words[5]);
            assert!(deepest.is_finite() && fastest.is_finite(), "ledger not finite");
            worst_ledger = (worst_ledger.0.max(deepest), worst_ledger.1.max(fastest));
        }
    }
    let state = sim.read_state();
    let (_, volume_at_peak) = run_up(&state);
    peak_volume = peak_volume.max(volume_at_peak);
    assert!(peak_rim_lift > 0.05, "the swell never entered at the rim: lift {peak_rim_lift} m");
    assert!(peak_rim_flow > 0.05, "no shoreward flow at the rim: v {peak_rim_flow} m/s");
    assert!(peak_z > still_z + 2.0 * dx, "no run-up: still waterline {still_z} m, highest wet cell {peak_z} m");
    assert!(peak_volume > 0.05, "no water carried up the beach: {peak_volume} m^3");
    assert!(peak_drawdown > 0.01, "no backwash between waves: peak {peak_volume} m^3, fell only {peak_drawdown} m^3");
    assert!(worst_ledger.0 > 0.5 && worst_ledger.1 > 0.0, "ledger stayed empty: {worst_ledger:?}");
    // Swell off: the gain stops growing and the beach drains back.
    sim.planner.swell_gain = 0.0;
    sim.settings.ramp = 1.0e9;
    let mut final_z = peak_z;
    for frame in 0..600 {
        sim.step();
        if frame % 10 == 9 || frame == 599 {
            let state = sim.read_state();
            assert_finite(&state, "drain");
            let (z, _) = run_up(&state);
            final_z = z;
        }
    }
    let state = sim.read_state();
    let (_, final_volume) = run_up(&state);
    assert!(final_z < peak_z - 2.0 * dx, "run-up did not drain: peak {peak_z} m, final {final_z} m");
    assert!(final_volume < 0.3 * peak_volume, "beach water did not drain: peak {peak_volume} m^3, final {final_volume} m^3");
}

#[test]
fn the_water_params_layout_matches_the_shader_struct() {
    // WaterParams field order is the WGSL struct's (`shore_water.wesl`); a moved field would be a silent GPU bug.
    let p = WaterParams { dt: 1.0, dx: 2.0, time: 3.0, frame_dt: 4.0, sea_level: 5.0, g: 6.0, manning: 7.0, calm: 8.0, rim: 9.0, swell_gain: 10.0, foam_gain: 11.0, foam_life: 12.0, drift_reset: 1, reset: 0, drift_cycle: 13.0, seep: 1.0, river_rim: 14.0, damp_wet: 15.0, damp_film: 16.0, damp_spread: 17.0, damp_film_time: 18.0, damp_dry: 19.0, front_reach: 20.0 };
    let b = p.to_bytes();
    for (k, want) in [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0].iter().enumerate() {
        assert_eq!(f32::from_le_bytes(b[k * 4..k * 4 + 4].try_into().unwrap()), *want);
    }
    assert_eq!(u32::from_le_bytes(b[48..52].try_into().unwrap()), 1);
    assert_eq!(f32::from_le_bytes(b[56..60].try_into().unwrap()), 13.0);
    assert_eq!(f32::from_le_bytes(b[60..64].try_into().unwrap()), 1.0);
    // Ours: riverRim, the stones' wetting (`shore.stone.*`) and frontReach.
    for (k, want) in [14.0f32, 15.0, 16.0, 17.0, 18.0, 19.0, 20.0].iter().enumerate() {
        assert_eq!(f32::from_le_bytes(b[64 + k * 4..68 + k * 4].try_into().unwrap()), *want);
    }
    assert_eq!(b.len(), 96, "Swash's 64 B plus our seven values and padding to the 96 B uniform struct");
}

// ---- S2: surf, foam, drift ----

fn foam_stats(foam: &[[f32; 4]]) -> (f32, f32) {
    let mut max = 0.0f32;
    let mut sum = 0.0f32;
    for c in foam {
        assert!(c.iter().all(|v| v.is_finite()), "foam not finite: {c:?}");
        assert!(c[0] >= -1e-4 && c[1] >= -1e-4, "negative foam: {c:?}");
        max = max.max(c[0]);
        sum += c[0];
    }
    (max, sum)
}

/// B1: a uniform current of 0.5 m/s in the solver's `flow` texture is averaged down its mip chain and read back from
/// a coarse mip in the same buffer layout as the CPU query's readback (surface map, flow map, frame trailer):
/// `sf_shore::surface` decodes it and turns it to world XZ within 2 cm/s.
#[test]
fn a_uniform_current_reads_back_through_the_coarse_flow_mip() {
    let setup = flat_setup();
    let Some(mut sim) = Sim::new(setup.clone(), bench_settings()) else { return };
    sim.step(); // reset: flat bed 1 m under the still sea
    sim.seed_state([1.0, 0.5, 0.0, -1.0]);
    sim.step(); // the solver keeps the uniform current; surf writes `flow` and reduces its mips
    // 128 cells at a 32-texel budget: mip 2, side 32.
    let (mip, side) = (sf_shore::readback_mip(CELLS, 32), sf_shore::readback_side(CELLS, sf_shore::readback_mip(CELLS, 32)));
    assert_eq!((mip, side), (2, 32));
    let row = sf_shore::readback_row_bytes(side) as usize;
    let single = sf_shore::readback_bytes(side) as usize;
    let total = usize::try_from(sf_shore::readback_total_bytes(side)).expect("fits");
    let buf = sim.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shore.levelRead"),
        size: total as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = sim.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for (tex, off) in [(&sim.solver.surface, 0u64), (&sim.solver.flow, single as u64)] {
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: tex, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: off, bytes_per_row: Some(row as u32), rows_per_image: Some(side) },
            },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        );
    }
    let frame_bytes = sf_shore::encode_readback_frame(&setup.frame);
    sim.queue.write_buffer(&buf, (2 * single) as u64, &frame_bytes);
    sim.queue.submit([encoder.finish()]);
    buf.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    sim.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = buf.get_mapped_range(..).expect("mapped");
    let mut data = vec![0u8; total];
    data.copy_from_slice(&mapped);
    drop(mapped);
    let surface = sf_shore::ShoreSurface::from_readback(0.0, mip, CELLS, &data).expect("decodes");
    assert_eq!(surface.frame, setup.frame, "the readback carries its own frame");
    assert_eq!((surface.mip, surface.side), (mip, side));
    // flat_setup is seaward -Z: local +x is world +x.
    assert!((setup.frame.ex - glam::Vec2::X).length() < 1e-6);
    let want = glam::Vec3::new(0.5, 0.0, 0.0);
    for (lx, lz) in [(0.0f32, 0.0f32), (-20.0, 10.0), (25.0, -15.0), (33.0, 33.0)] {
        let w = setup.frame.to_world(glam::Vec2::new(lx, lz));
        let sample = surface.at(glam::DVec2::new(f64::from(w.x), f64::from(w.y))).expect("inside the square");
        assert!((sample.velocity - want).length() < 0.02, "at local ({lx}, {lz}): velocity {:?} vs {want:?}", sample.velocity);
    }
}

#[test]
fn still_water_at_a_post_makes_no_foam() {
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    let mut setup = beach_setup();
    // A resting post two cells wide in the shallows (local z about 6 m, water 0.3 m deep around it).
    add_post(&mut setup, 64, 74);
    let Some(mut sim) = Sim::new(setup, settings) else { return };
    for _ in 0..30 {
        sim.step();
    }
    let foam = sim.read_foam();
    let (max, _) = foam_stats(&foam);
    assert!(max < 1e-4, "still water at a post made foam: {max}");
    let drift = sim.read_drift();
    assert!(drift.iter().all(|d| d.iter().all(|v| v.is_finite())), "drift not finite in still water");
}

#[test]
fn foam_moves_with_the_current_and_drift_stays_finite() {
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    settings.ramp = 0.0;
    let Some(mut sim) = Sim::new(flat_setup(), settings) else { return };
    sim.step(); // reset: still water 1 m deep, flat
    // A uniform current of 1 m/s along +x, and a foam blob at the middle.
    sim.seed_state([1.0, 1.0, 0.0, -1.0]);
    sim.seed_foam(0.0, 0.0);
    let dx = DOMAIN / CELLS as f32;
    let centroid = |foam: &[[f32; 4]]| -> (f32, f32) {
        let (mut mass, mut sx, mut sz) = (0.0f32, 0.0f32, 0.0f32);
        for (k, c) in foam.iter().enumerate() {
            let (x, z) = cell_centre(k as u32 % CELLS, k as u32 / CELLS);
            mass += c[0];
            sx += c[0] * x;
            sz += c[0] * z;
        }
        (sx / mass.max(1e-9), sz / mass.max(1e-9))
    };
    let before = sim.read_foam();
    let (x0, z0) = centroid(&before);
    let mass0 = foam_stats(&before).1;
    // 9 steps of 1/30 s: the flow carries the pattern about 0.3 m along +x.
    for _ in 0..9 {
        sim.step();
    }
    let after = sim.read_foam();
    let (mx, mass1) = foam_stats(&after);
    let (x1, z1) = centroid(&after);
    assert!(mx > 0.1 && mass1 > 0.3 * mass0, "the blob stayed: max {mx}, mass {mass0} -> {mass1}");
    assert!(x1 - x0 > 0.1 && x1 - x0 < 1.0, "the foam did not move with the current: x {x0} -> {x1}");
    assert!((z1 - z0).abs() < 0.15, "the foam moved across the current: z {z0} -> {z1}");
    assert!(x1.is_finite() && (x1 - 0.0).abs() < DOMAIN && dx > 0.0);
    let drift = sim.read_drift();
    assert!(drift.iter().all(|d| d.iter().all(|v| v.is_finite() && v.abs() < 1e4)), "drift not finite");
    let moved = drift.iter().flat_map(|d| d.iter()).fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(moved > 0.05, "the drift never moved under the current: {moved}");
}

#[test]
fn a_breaking_bore_makes_foam_and_the_drift_stays_finite() {
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.ramp = 0.0;
    let Some(mut sim) = Sim::new(beach_setup(), settings) else { return };
    let (mut peak_foam, mut peak_breaking, mut peak_drift) = (0.0f32, 0.0f32, 0.0f32);
    // Foam where the wave is breaking in the same frame (flow.z is `max(breaking, 0.8*slam)`, surf.wgsl:208).
    let mut peak_breaking_foam = 0.0f32;
    let mut breaking_foam_frames = 0u32;
    for frame in 0..600 {
        sim.step();
        if frame % 20 == 19 {
            let foam = sim.read_foam();
            let (max, _) = foam_stats(&foam);
            peak_foam = peak_foam.max(max);
            let flow = sim.read_flow();
            assert!(flow.iter().all(|c| c.iter().all(|v| v.is_finite())), "flow not finite");
            peak_breaking = peak_breaking.max(flow.iter().map(|c| c[2]).fold(0.0f32, f32::max));
            let mut frame_foam = 0.0f32;
            for (f, fl) in foam.iter().zip(&flow) {
                if fl[2] > 0.05 {
                    frame_foam = frame_foam.max(f[0]);
                }
            }
            if frame_foam > 0.02 {
                breaking_foam_frames += 1;
            }
            peak_breaking_foam = peak_breaking_foam.max(frame_foam);
            let drift = sim.read_drift();
            for d in &drift {
                assert!(d.iter().all(|v| v.is_finite() && v.abs() < 1e5), "drift not finite: {d:?}");
                peak_drift = peak_drift.max(d.iter().fold(0.0f32, |m, v| m.max(v.abs())));
            }
        }
    }
    assert!(peak_breaking > 0.05, "no breaking on the beach: {peak_breaking}");
    assert!(peak_foam > 0.05, "no foam born on the breaking bore: {peak_foam}");
    assert!(peak_breaking_foam > 0.05 && breaking_foam_frames >= 2, "breaking cells hold no foam: peak {peak_breaking_foam}, frames {breaking_foam_frames}");
    assert!(peak_drift > 0.05, "the drift never moved: {peak_drift}");
}

/// S9: `SurfSense` sums the simulation into eight fixed-point sector energies around the listener (`SurfSense.ts`,
/// `surfsense.wgsl`): breaking water east of the listener lands in sector 0, west in sector 4, foam fills every sector,
/// the clear pass zeroes the sum and the collect divides by the full-scale constants.
#[test]
fn surf_sense_sums_breaking_water_into_the_sector_it_lies_in() {
    let mut store = Tunables::default();
    let settings = ShoreSettings::read(&mut store).expect("registers");
    // Runs on CI's software adapter too: only the two short sense passes are dispatched.
    let Some(adapter) = adapter() else { return };
    let Some(sim) = Sim::on(&adapter, beach_setup(), settings) else { return };
    // Still water 0.3 m deep everywhere, foam 0.5 everywhere, flow with breaking 2.0 m/s on one side of x = 5 m.
    let mut state_bytes = Vec::with_capacity(CELLS as usize * CELLS as usize * 16);
    for _ in 0..CELLS * CELLS {
        for v in [0.3f32, 0.0, 0.0, -0.5] {
            state_bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    sim.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &sim.solver.state[sim.solver.state_read_index()], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &state_bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(CELLS * 16), rows_per_image: Some(CELLS) },
        wgpu::Extent3d { width: CELLS, height: CELLS, depth_or_array_layers: 1 },
    );
    sim.write_f16(&sim.solver.foam[sim.solver.foam_read_index()], |_, _| [0.5, 0.0, 0.0, 0.0]);
    let east = |i: u32, _j: u32| if cell_centre(i, 1).0 > 5.0 { [0.5, 0.0, 2.0, 0.0] } else { [0.0, 0.0, 0.0, 0.0] };
    sim.write_f16(&sim.solver.flow, east);
    let words = sim.sense([0.0, 0.0]);
    // Breaking in +x: sector 0 (azimuth 0) holds it, sector 4 (azimuth pi, behind it) does not.
    let breaking = |w: &[u32; 32], s: usize| w[s * 4];
    assert!(breaking(&words, 0) > 0, "sector 0 breaking: {words:?}");
    assert!(breaking(&words, 0) > 10 * breaking(&words, 4), "breaking east of the ear: sector 0 {} vs 4 {}", breaking(&words, 0), breaking(&words, 4));
    // Foam everywhere: every sector gets fizz.
    for s in 0..8 {
        assert!(words[s * 4 + 2] > 0, "sector {s} foam: {words:?}");
    }
    // The sum is cleared each pass (two runs the same) and lies within u32 fixed point (no wrap at this energy).
    let again = sim.sense([0.0, 0.0]);
    assert_eq!(words, again, "clear zeroes the sum");
    // West of the ear now.
    let west = |i: u32, j: u32| if cell_centre(i, j).0 < -5.0 { [0.5, 0.0, 2.0, 0.0] } else { [0.0, 0.0, 0.0, 0.0] };
    sim.write_f16(&sim.solver.flow, west);
    let flipped = sim.sense([0.0, 0.0]);
    assert!(breaking(&flipped, 4) > 10 * breaking(&flipped, 0), "breaking west of the ear: sector 4 {} vs 0 {}", breaking(&flipped, 4), breaking(&flipped, 0));
    // The collect (`SurfSense.ts:48-57`): ONE = 1048576, FULL 0.08 / 4 / 2.8, distance x16 / breaking.
    let fix_one = 1_048_576.0;
    let sectors = crate::render::sectors_from_words(&words, &[sf_audio::surf::SurfSector::default(); 8]);
    assert!((sectors[0].breaking - f64::from(words[0]) / fix_one / 0.08).abs() < 1e-9);
    assert!((sectors[0].foam - f64::from(words[2]) / fix_one / 2.8).abs() < 1e-9);
    assert!(sectors[0].distance > 0.0, "distance of the east bore: {}", sectors[0].distance);
}

// ---- Upstream sync 339d120: water under overhangs, free surface (Swash `lab/water/tests.ts`) ----

/// Swash 339d120 `lab/water/tests.ts` `stoneFilm`: a shallow recess in the foot (underside 2 cm above the bed) is
/// still in contact with the bed. The film on top must wet the slab and stay level with the water over the rest of it.
#[test]
fn stone_film_wets_the_slab_and_stays_level() {
    let n = CELLS;
    let top = 0.25f32;
    let film = 0.005f32;
    let mut b = bench(|_x, _z| 0.0, |_x, _z, b| if b > 0.0 { film } else { 0.0 }, |x, z| if x.abs().max(z.abs()) < 2.5 { top } else { -1000.0 });
    let centre = (n * (n / 2) + n / 2) as usize;
    // The underside of the centre cell's slab lies 2 cm above the bed: still within the 3 cm contact gap.
    let f = sf_shore::solids::f16_bits;
    b.setup.solids.pixels[centre * 4 + 3] = f(0.02);
    let Some(mut sim) = Sim::new(b.setup, bench_settings()) else { return };
    sim.dt = 1.0 / 60.0;
    sim.step(); // consumes the reset
    sim.write_state(&b.state);
    sim.step();
    let surface = sim.read_surface();
    let damp = sim.read_tex(&sim.solver.damp[sim.solver.damp_read_index()], wgpu::TextureFormat::R32Float);
    let level_error = (surface[centre][0] - (top + film)).abs();
    let wetness = damp[centre][0];
    assert!(level_error < 1e-4, "slab film level {level_error} m off {}: {}", top + film, surface[centre][0]);
    assert!(wetness > 1.0, "the film on the slab wets it: damp {wetness}");
}

/// Swash 339d120 `lab/water/tests.ts` `stoneLift`: a moving slab displaces 10 cm of a still pool. Raise it 2 cm
/// each frame until it clears the water; the surface follows the pressure head on the footprint and just outside.
#[test]
fn stone_lift_surface_follows_the_pressure_head() {
    let n = CELLS;
    let depth = 0.5f32;
    let draft = 0.1f32;
    let mut b = bench(|_x, _z| -depth, |_x, _z, _b| depth, |_x, _z| -1000.0);
    let mut footprint = Vec::new();
    let mut rim = Vec::new();
    for j in -3i32..3 {
        for i in -3i32..3 {
            let k = (((n as i32 / 2 + j) as u32) * n + (n as i32 / 2 + i) as u32) as usize;
            if ((i as f32 + 0.5).abs().max((j as f32 + 0.5).abs())) > 2.0 {
                rim.push(k);
            } else {
                footprint.push(k);
                b.state[k][0] = depth - draft;
            }
        }
    }
    let Some(mut sim) = Sim::new(b.setup, bench_settings()) else { return };
    sim.dt = 1.0 / 60.0;
    sim.step(); // consumes the reset
    sim.write_state(&b.state);
    let in_foot = |k: usize| footprint.contains(&k);
    sim.write_r32(&sim.solver.load[sim.solver.load_read_index()], |i, j| if in_foot((j * n + i) as usize) { draft } else { 0.0 });
    let (mut footprint_error, mut rim_error) = (0.0f32, 0.0f32);
    for frame in 0..=6 {
        let bottom = frame as f32 * 0.02 - draft;
        let bounds = |i: u32, j: u32| {
            let k = (j * n + i) as usize;
            if in_foot(k) { [bottom + 0.2, -1000.0, -bottom, bottom] } else { sf_shore::CLEAR }
        };
        sim.write_f16(&sim.solver.solids, bounds);
        sim.step();
        let state = sim.read_state();
        let pressure = sim.read_load();
        let surface = sim.read_surface();
        let error = |k: usize| (surface[k][0] - (state[k][0] + state[k][3] + pressure[k][0])).abs();
        footprint_error = footprint_error.max(footprint.iter().map(|&k| error(k)).fold(0.0f32, f32::max));
        rim_error = rim_error.max(rim.iter().map(|&k| error(k)).fold(0.0f32, f32::max));
    }
    assert!(footprint_error < 0.01, "footprint surface off the pressure head by {footprint_error} m");
    assert!(rim_error < 0.01, "rim surface off the pressure head by {rim_error} m");
}

/// Swash 339d120 `lab/water/tests.ts` `stoneWake`: lift a submerged slab out of a still pool. In the middle of
/// its footprint, before waves arrive from the edges, the surface follows the decaying head.
#[test]
fn stone_wake_surface_follows_the_decaying_head() {
    let n = CELLS;
    let depth = 0.4f32;
    let thickness = 0.12f32;
    let mut b = bench(|_x, _z| -depth, |_x, _z, _b| depth, |_x, _z| -1000.0);
    let mut load = vec![0.0f32; (n * n) as usize];
    for j in n / 2 - 4..n / 2 + 4 {
        for i in n / 2 - 4..n / 2 + 4 {
            let k = (j * n + i) as usize;
            load[k] = thickness;
            b.state[k][0] = depth - thickness;
        }
    }
    let Some(mut sim) = Sim::new(b.setup, bench_settings()) else { return };
    sim.dt = 1.0 / 60.0;
    sim.step(); // consumes the reset
    sim.write_state(&b.state);
    sim.write_r32(&sim.solver.load[sim.solver.load_read_index()], |i, j| load[(j * n + i) as usize]);
    sim.step();
    let state = sim.read_state();
    let pressure = sim.read_load();
    let surface = sim.read_surface();
    let k = (n * (n / 2) + n / 2) as usize;
    let remaining = pressure[k][0];
    let level_error = (surface[k][0] - (state[k][0] + state[k][3] + remaining)).abs();
    assert!(remaining > 0.0 && remaining < thickness, "the pressure head left with the slab: {remaining}");
    assert!(level_error < 1e-4, "surface off the decaying head by {level_error} m");
}

/// Swash 339d120 `lab/water/tests.ts` `stoneOverhang`: a boulder rests with its foot on the bed and its sides
/// above the water. The open space under a resting overhang must not close when the body stops moving, and water
/// in a filled pocket under the foot must be able to leave across the surrounding lip.
#[test]
fn stone_overhang_keeps_the_gap_and_drains_a_pocket() {
    // The lab's grid is 256 cells; at our 128 the same geometry is twice as wide in cells: the stone is the
    // lab's 4 x 4 cells at |x|, |z| < 0.5 m on 72 m, here |x|, |z| < 1.0 m, and the ring it checks reaches 2.8 m.
    let n = CELLS;
    let bed = -0.12f32;
    let top = 0.6f32;
    let stone_half = 1.0f32;
    let b = bench(|_x, _z| bed, |_x, _z, b| (-b).max(0.0), |x, z| if x.abs().max(z.abs()) < stone_half { top } else { -1000.0 });
    let dx = DOMAIN / n as f32;
    let is_stone = |i: u32, j: u32| {
        let (x, z) = cell_centre(i, j);
        x.abs().max(z.abs()) < stone_half
    };
    let mut sides = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let k = (j * n + i) as usize;
            let (x, z) = cell_centre(i, j);
            if x.abs().max(z.abs()) > 2.8 || b.state[k][3] > 0.0 {
                continue;
            }
            sides.push(k);
        }
    }
    let Some(mut sim) = Sim::new(b.setup, bench_settings()) else { return };
    sim.dt = 1.0 / 60.0;
    sim.step(); // consumes the reset
    sim.write_state(&b.state);
    let side = |k: usize| sides.contains(&k);
    let place = |sim: &mut Sim, resting: bool| {
        sim.write_f16(&sim.solver.solids, |i, j| {
            let k = (j * n + i) as usize;
            if side(k) {
                [top, if resting { top } else { -1000.0 }, if resting { -1000.0 } else { -0.2 }, 0.2]
            } else if is_stone(i, j) {
                // The stone cells keep the bench's resting solid (top, top, -1000, bed).
                [top, top, -1000.0, bed]
            } else {
                sf_shore::CLEAR
            }
        });
        for _ in 0..2 {
            sim.step();
        }
    };
    place(&mut sim, false);
    place(&mut sim, true);
    let state = sim.read_state();
    let surface = sim.read_surface();
    let (mut max_speed, mut max_level_error) = (0.0f32, 0.0f32);
    for &k in &sides {
        max_speed = max_speed.max(state[k][1].abs()).max(state[k][2].abs());
        max_level_error = max_level_error.max((state[k][3] + state[k][0]).abs()).max(surface[k][0].abs());
    }
    assert!(max_speed < 1e-4, "the resting overhang moved the water beside it: {max_speed} m/s");
    assert!(max_level_error < 1e-4, "the overhang closed the gap under it: level off by {max_level_error} m");

    // Under the middle of the foot is a closed pocket full of water. Another 15 cm above the stone must be able to
    // leave across the surrounding lip.
    let centre = (n * (n / 2) + n / 2) as usize;
    let roof = 0.2f32;
    let gap = roof - bed;
    sim.write_f16(&sim.solver.solids, |i, j| {
        let k = (j * n + i) as usize;
        if k == centre {
            [top, top, -1000.0, roof]
        } else if side(k) {
            [top, top, -1000.0, 0.2]
        } else if is_stone(i, j) {
            [top, top, -1000.0, bed]
        } else {
            sf_shore::CLEAR
        }
    });
    let mut start = state;
    start[centre] = [gap + 0.15, 0.0, 0.0, top - gap];
    sim.write_state(&start);
    let volume = |s: &[[f32; 4]]| s.iter().map(|c| c[0]).sum::<f32>() * dx * dx;
    let initial_volume = volume(&start);
    // The lab drains the pocket in 36 frames at 256 cells; a cell here is twice as wide, so the same drain takes
    // about twice as many frames.
    for _ in 0..72 {
        sim.step();
    }
    let drained = sim.read_state();
    let remaining = drained[centre][0] - gap;
    let volume_error = (volume(&drained) - initial_volume).abs();
    assert!(remaining.abs() < 0.01, "the pocket did not drain: {remaining} m above the gap");
    // A thin film on stone dries (`STONE_DRYING`, water.wesl): twice the frames and four times the cell area of the
    // lab leave ~1e-4 m3, still far below the water moved.
    assert!(volume_error < 5e-4, "water was made or lost draining the pocket: {volume_error} m^3");
}

// ---- D2: the window's copy-shift and strip fills ----

/// The window's move quantum on the 128-cell test grid (water 128, sand 1024: front block 4, raft block 2).
fn test_quantum() -> u32 {
    sf_shore::shift_quantum(CELLS, sf_shore::sand::sand_cells_for(CELLS))
}

/// Anchored local x of the furthest wet cell above `1.15 m` deep (a dam-break bore's front).
fn bore_front(state: &[[f32; 4]], origin: [f32; 2]) -> f32 {
    let mut front = f32::NEG_INFINITY;
    for (k, c) in state.iter().enumerate() {
        let (x, _) = cell_centre(k as u32 % CELLS, k as u32 / CELLS);
        if c[0] > 1.15 {
            front = front.max(x + origin[0]);
        }
    }
    front
}

#[test]
fn still_sea_stays_still_across_ten_moves() {
    let settings = bench_settings();
    let Some(mut sim) = Sim::new(flat_setup(), settings) else { return };
    sim.step(); // reset: still water 1 m deep over the flat bed at -1 m
    let q = test_quantum();
    assert_eq!(q, 4);
    let m0 = mass(&sim.read_state());
    let moves = [(q as i32, 0i32), (0, q as i32), (-(q as i32), 0), (0, -(q as i32)), (q as i32, q as i32), (-(q as i32), q as i32)];
    for step in 0..10u32 {
        let (mx, my) = moves[step as usize % moves.len()];
        let before = sim.read_state();
        assert_finite(&before, "still sea before move");
        sim.shift(crate::window::Shift::new(mx, my));
        let state = sim.read_state();
        assert_finite(&state, "still sea right after move");
        let m = mass(&state);
        assert!((m - m0).abs() < 1e-3 * m0.max(1.0), "move {step}: mass {m0} -> {m}");
        for c in &state {
            assert!((c[0] - 1.0).abs() < 1e-3, "move {step}: depth {} off 1 m", c[0]);
            assert!((c[3] + 1.0).abs() < 1e-3, "move {step}: bed {} off -1 m", c[3]);
            assert!(c[1].abs() < 1e-3 && c[2].abs() < 1e-3, "move {step}: still sea has flow u {} v {}", c[1], c[2]);
        }
        sim.step();
        sim.step();
        let after = sim.read_state();
        assert_finite(&after, "still sea after stepping");
        let m1 = mass(&after);
        assert!((m1 - m0).abs() < 1e-3 * m0.max(1.0), "move {step}: mass drifted after steps {m0} -> {m1}");
        for c in &after {
            assert!((c[0] - 1.0).abs() < 2e-3, "move {step}: water level moved: {}", c[0]);
            assert!(c[1].abs() < 2e-3 && c[2].abs() < 2e-3, "move {step}: flow appeared u {} v {}", c[1], c[2]);
        }
    }
}

#[test]
fn a_bore_crossing_a_move_keeps_mass_and_its_front() {
    let settings = bench_settings();
    let Some(mut sim) = Sim::new(flat_setup(), settings) else { return };
    sim.step(); // reset
    let dx = DOMAIN / CELLS as f32;
    let q = test_quantum() as i32;
    // A dam break: 2 m of water from the left half, 1 m still everywhere else, over the flat bed at -1 m.
    let mut seed = vec![[0.0f32; 4]; (CELLS * CELLS) as usize];
    for j in 0..CELLS {
        for i in 0..CELLS {
            let (x, _) = cell_centre(i, j);
            seed[(j * CELLS + i) as usize] = [if x < 0.0 { 2.0 } else { 1.0 }, 0.0, 0.0, -1.0];
        }
    }
    sim.write_state(&seed);
    for _ in 0..12 {
        sim.step();
    }
    let mut expected_mass = mass(&sim.read_state());
    let front_anchor_start = bore_front(&sim.read_state(), sim.origin);
    // Six moves along +x, the grid following the bore: the bore passes through the shifted state each time.
    for move_index in 0..6 {
        let before = sim.read_state();
        assert_finite(&before, "bore before move");
        let m_before = mass(&before);
        let front_before = bore_front(&before, sim.origin);
        // Moving +x drops the old low-x strip and fills the high-x strip with still water 1 m deep.
        let mut exiting_sum = 0.0f32;
        for j in 0..CELLS {
            for i in 0..CELLS {
                let k = (j * CELLS + i) as usize;
                if i < q as u32 {
                    exiting_sum += before[k][0];
                }
            }
        }
        let exiting_mass = exiting_sum * dx * dx;
        let entering_mass = (q as f32) * CELLS as f32 * 1.0 * dx * dx;
        let expected = m_before - exiting_mass + entering_mass;
        let shift = crate::window::Shift::new(q, 0);
        let entering = crate::window::entering_rects(CELLS, shift);
        sim.shift(shift);
        let after = sim.read_state();
        assert_finite(&after, "bore after move");
        let m_after = mass(&after);
        assert!((m_after - expected).abs() < 0.005 * expected.max(1.0), "move {move_index}: mass {m_after} vs expected {expected} (0.5 %)");
        let front_after = bore_front(&after, sim.origin);
        assert!((front_after - front_before).abs() <= dx * 1.01, "move {move_index}: front jumped {front_before} -> {front_after} (one cell {dx})");
        // The entering strip holds still water.
        for rect in &entering {
            for j in rect[1]..rect[3] {
                for i in rect[0]..rect[2] {
                    let c = after[(j * CELLS + i) as usize];
                    assert!((c[0] - 1.0).abs() < 1e-3 && c[1].abs() < 1e-4 && c[2].abs() < 1e-4, "strip cell ({i},{j}) not still: {c:?}");
                }
            }
        }
        for _ in 0..12 {
            sim.step();
        }
        let stepped = sim.read_state();
        assert_finite(&stepped, "bore after steps");
        let m_step = mass(&stepped);
        assert!((m_step - m_after).abs() < 0.005 * m_after.max(1.0), "move {move_index}: mass drifted after steps {m_after} -> {m_step}");
        expected_mass = m_step;
    }
    assert!(expected_mass > 0.0);
    let end = sim.read_state();
    let front_end = bore_front(&end, sim.origin);
    assert!(front_end > front_anchor_start + 2.0, "the bore never ran: {front_anchor_start} -> {front_end}");
}

#[test]
fn a_strip_equals_a_fresh_reset_of_that_rect() {
    let settings = bench_settings();
    let mut setup = flat_setup();
    add_post(&mut setup, 70, 64); // a resting post carried inside the grid
    let Some(mut sim) = Sim::new(setup, settings) else { return };
    sim.step(); // reset at the anchor
    // An uneven water level away from the strips (the middle block of cells), so carried cells are not accidentally
    // equal to a reset.
    let dx = DOMAIN / CELLS as f32;
    let q = test_quantum() as i32;
    let mut seeded = vec![[0.0f32; 4]; (CELLS * CELLS) as usize];
    for j in 0..CELLS {
        for i in 0..CELLS {
            let h = if (40..88).contains(&i) && (40..88).contains(&j) { 1.35 } else { 1.0 };
            seeded[(j * CELLS + i) as usize] = [h, 0.0, 0.0, -1.0];
        }
    }
    sim.write_state(&seeded);
    let shift = crate::window::Shift::new(q, q);
    let rects = crate::window::entering_rects(CELLS, shift);
    assert_eq!(rects.len(), 2, "both axes moved: two strips");
    sim.shift(shift);
    let moved = sim.read_state();
    // Carried cells hold the seeded state shifted by the move: new[i] = old[i + q].
    for j in 0..CELLS as i32 {
        for i in 0..CELLS as i32 {
            let si = i + q;
            let sj = j + q;
            if si < CELLS as i32 && sj < CELLS as i32 {
                let got = moved[(j as u32 * CELLS + i as u32) as usize];
                let want = seeded[(sj as u32 * CELLS + si as u32) as usize];
                assert!((got[0] - want[0]).abs() < 1e-5 && (got[3] - want[3]).abs() < 1e-5, "carried cell ({i},{j}): {got:?} vs {want:?}");
            }
        }
    }
    // A fresh reset of the moved grid (prepare's reset branch with the origin moved too) puts the same water in
    // the entering strips as the strip reset did.
    sim.planner.needs_reset = true;
    sim.step();
    let fresh = sim.read_state();
    for rect in &rects {
        for j in rect[1]..rect[3] {
            for i in rect[0]..rect[2] {
                let k = (j * CELLS + i) as usize;
                let (a, b) = (moved[k], fresh[k]);
                for ch in 0..4 {
                    assert!(
                        (a[ch] - b[ch]).abs() < 1e-5,
                        "strip cell ({i},{j}) channel {ch}: strip {a:?} vs fresh reset {b:?}"
                    );
                }
            }
        }
    }
    let _ = dx;
}

#[test]
#[ignore = "measurement: ms per move"]
fn a_move_costs_milliseconds() {
    let Some(adapter) = adapter() else { return };
    assert!(adapter.features().contains(wgpu::Features::FLOAT32_FILTERABLE));
    let desc = wgpu::DeviceDescriptor { required_features: wgpu::Features::FLOAT32_FILTERABLE, ..wgpu::DeviceDescriptor::default() };
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&desc)).expect("device");
    let cells = 1536u32; // High preset `shore.cells`
    let n = cells as usize;
    let frame = ShoreFrame::new(glam::Vec2::ZERO, DOMAIN, glam::Vec2::new(0.0, -1.0));
    let clear: Vec<u16> = sf_shore::CLEAR.iter().map(|v| sf_shore::solids::f16_bits(*v)).collect();
    let solids = SolidMap { cells, pixels: clear.iter().copied().cycle().take(n * n * 4).collect() };
    let setup = ShoreSetup {
        frame,
        placement: ShorePlacement { shelf: SHELF, far: FAR },
        sea_level: 0.0,
        toward: glam::Vec2::X,
        cells,
        dx: DOMAIN / cells as f32,
        bed: vec![-1.0; n * n],
        solids,
        sand_cells: 0,
        sand_scene: Vec::new(),
        sand_under: Vec::new(),
        sand_fixed: Vec::new(),
    };
    let mut solver = SolverGpu::new(&device, &queue, &setup);
    let layouts = crate::window::StripLayouts::new(&device);
    let win_wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_window_water", &["SHORE_SOLVER"]).expect("links");
    let win_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_window_water"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(win_wgsl)) });
    let reset = pipeline(&device, &win_module, "reset_rect", &layouts.reset);
    let reset_drift = pipeline(&device, &win_module, "reset_drift_rect", &layouts.drift);
    let clear_wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_window_clear", &[]).expect("links");
    let clear_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_window_clear"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(clear_wgsl)) });
    let clear_pipe = pipeline(&device, &clear_module, "clear", &layouts.clear);
    let mut scratch = crate::window::ShiftScratch::new(&device, &solver, None);
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    let swell = swell_for(&settings, &frame, glam::Vec2::X);
    let mut planner = ShorePlanner::new(swell, f64::from(SHELF));
    let plan = planner.plan(&PlanInput { frame_dt: 1.0 / 30.0, shape: setup.shape(), sea_level: 0.0, cells, dx: DOMAIN / cells as f32, grid_origin: [0.0, 0.0], settings: &settings });
    let params = plan.params.last().copied().expect("a substep");
    let swell_p = plan.swells.last().copied().expect("a substep");
    let pipes = crate::window::StripPipelines { reset: &reset, reset_drift: &reset_drift, clear: &clear_pipe, sand: None };
    let q = sf_shore::shift_quantum(cells, sf_shore::sand::sand_cells_for(cells)) as i32;
    let moves: i32 = 20;
    let mut total = 0.0f64;
    for k in 0..moves {
        let shift = crate::window::Shift::new(if k % 2 == 0 { q } else { -q }, 0);
        let t = std::time::Instant::now();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("shift.bench") });
        crate::window::encode_shift(&device, &queue, &mut encoder, &mut solver, None, None, &layouts, &pipes, &mut scratch, &params, &swell_p, shift, None);
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        if k > 0 {
            total += t.elapsed().as_secs_f64() * 1000.0;
        }
    }
    eprintln!("D2 move at {cells} cells: {:.3} ms per move ({} moves timed)", total / f64::from(moves - 1), moves - 1);
}

// ---- J3: relaxation by kind (water-seams.md "Design 2") ----

/// Whether a local (x, z) lies in the channel of [`tilted_channel`]: 6 m wide, tilted in plan (x = 0.25 z).
fn in_tilted_channel(x: f32, z: f32) -> bool {
    (x - 0.25 * z).abs() < 3.0
}

/// A channel 6 m wide across the square and the inland rim, tilted in plan, bed -1.2 m under land at +1 m. Its held
/// targets (J2) are level +0.3 m and a current of 0.6 m/s down the channel at the inland rim; the sea rim is kind 1.
fn tilted_channel() -> (ShoreSetup, RimTargets) {
    let frame = ShoreFrame::new(glam::Vec2::ZERO, DOMAIN, glam::Vec2::new(0.0, -1.0));
    let n = CELLS as usize;
    let dx = DOMAIN / CELLS as f32;
    let mut bed = vec![1.0f32; n * n];
    for j in 0..CELLS {
        for i in 0..CELLS {
            let (x, z) = cell_centre(i, j);
            if in_tilted_channel(x, z) {
                bed[j as usize * n + i as usize] = -1.2;
            }
        }
    }
    let clear: Vec<u16> = sf_shore::CLEAR.iter().map(|v| sf_shore::solids::f16_bits(*v)).collect();
    let solids = SolidMap { cells: CELLS, pixels: clear.iter().copied().cycle().take(n * n * 4).collect() };
    let mut setup = ShoreSetup {
        frame,
        placement: ShorePlacement { shelf: SHELF, far: FAR },
        sea_level: 0.0,
        toward: glam::Vec2::X,
        cells: CELLS,
        dx,
        bed,
        solids,
        sand_cells: 0,
        sand_scene: Vec::new(),
        sand_under: Vec::new(),
        sand_fixed: Vec::new(),
    };
    setup.fill_sand_from_bed();
    let current = glam::Vec2::new(-0.25, -1.0).normalize() * 0.6;
    let targets = RimTargets::build(&setup, 6.0, 12.0, |p| {
        if in_tilted_channel(p.x, p.y) && p.y > 0.0 {
            Outside::Held { level: 0.3, current }
        } else if p.y < -30.0 {
            Outside::Sea
        } else {
            Outside::Dry
        }
    });
    (setup, targets)
}

#[test]
#[allow(clippy::too_many_lines)] // one 60 s run, every property asked of it
fn the_tilted_channel_relaxes_toward_the_held_level_and_current() {
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    settings.ramp = 0.0;
    let (setup, targets) = tilted_channel();
    let Some(mut sim) = Sim::new(setup, settings) else { return };
    sim.upload_rim(&targets);
    // 60 s at 1/30 s frames.
    for _ in 0..1800 {
        sim.step();
    }
    let state = sim.read_state();
    assert_finite(&state, "channel hold");
    let dx = DOMAIN / CELLS as f32;
    let target_depth = 1.5f32;
    let target_speed = 0.6f32;
    // The channel's flow is along its axis towards -z; the unit direction's z is -1/sqrt(1 + 0.25^2).
    let dir_z = -1.0 / (0.25f32 * 0.25 + 1.0).sqrt();
    let mut checked = 0;
    for j in 0..CELLS {
        for i in 0..CELLS {
            let (x, z) = cell_centre(i, j);
            let c = state[(j * CELLS + i) as usize];
            if !in_tilted_channel(x, z) {
                // The dry land around the channel stays dry on the inland half (kind 0: no forcing; the sea rim's
                // kind 1 gate keeps the beach dry too).
                if z > 0.0 && c[3] > 0.0 {
                    assert!(c[0] < 1e-3, "dry land at ({x:.1}, {z:.1}) wetted: h {}", c[0]);
                }
                continue;
            }
            let e = 0.5 * DOMAIN - x.abs().max(z.abs());
            if z > 0.0 && (e - 10.0).abs() < 1.0 && (x - 0.25 * z).abs() < 2.0 {
                let speed = (c[1] * c[1] + c[2] * c[2]).sqrt();
                assert!((c[0] - target_depth).abs() < 0.03, "depth at ({x:.1}, {z:.1}): {} vs {target_depth}", c[0]);
                assert!((speed - target_speed).abs() < 0.1, "speed at ({x:.1}, {z:.1}): {speed} vs {target_speed}");
                checked += 1;
            }
        }
    }
    assert!(checked >= 10, "cells checked 10 m inside the rim: {checked}");
    // Discharge through the section 8 m inside the rim (the face line at local z ~ 27.6, normal to Z): the solver's
    // face flux `face_depth * velocity` against the target depth times current times the wet faces.
    let j = 112u32; // boundary between rows 112 and 113 at local z (113 - 64) * dx = 27.5625
    let mut section_flux = 0.0f32;
    let mut section_target = 0.0f32;
    for i in 0..CELLS {
        let (x0, z0) = cell_centre(i, j);
        let (x1, z1) = cell_centre(i, j + 1);
        if !(in_tilted_channel(x0, z0) && in_tilted_channel(x1, z1)) {
            continue;
        }
        let c = state[(j * CELLS + i) as usize];
        let south = state[((j + 1) * CELLS + i) as usize];
        // `face_depth(a, b, vel)` of `shore_water.wesl`.
        let bed = c[3].max(south[3]);
        let (za, zb) = (c[0] + c[3], south[0] + south[3]);
        let up = if c[2] < 0.0 { zb } else if c[2] > 0.0 { za } else { za.max(zb) };
        let depth = (up - bed).max(0.0);
        section_flux += depth * c[2] * dx;
        section_target += target_depth * target_speed * dir_z * dx;
    }
    assert!(section_target < -1.0, "a section across the channel: {section_target}");
    assert!((section_flux - section_target).abs() <= 0.05 * section_target.abs(), "discharge {section_flux} vs the target {section_target}");
}

#[test]
#[ignore = "measurement: bore sent up the channel, reflected amplitude at the river rim"]
fn a_bore_up_the_channel_reflects_at_the_river_rim() {
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    settings.ramp = 0.0;
    let (setup, targets) = tilted_channel();
    let Some(mut sim) = Sim::new(setup, settings) else { return };
    sim.upload_rim(&targets);
    sim.step();
    // A hump of +0.4 m near the sea end of the channel, then watch a rim cell near the inland rim.
    let mut state = sim.read_state();
    for j in 0..CELLS {
        for i in 0..CELLS {
            let (x, z) = cell_centre(i, j);
            if in_tilted_channel(x, z) && (-5.0..5.0).contains(&z) {
                state[(j * CELLS + i) as usize][0] += 0.4;
            }
        }
    }
    sim.write_state(&state);
    let dx = DOMAIN / CELLS as f32;
    let mut peak = 0.0f32;
    for frame in 0..600 {
        sim.step();
        if frame % 10 == 0 {
            let state = sim.read_state();
            assert_finite(&state, "bore reflection");
            for j in 0..CELLS {
                for i in 0..CELLS {
                    let (x, z) = cell_centre(i, j);
                    let c = state[(j * CELLS + i) as usize];
                    if in_tilted_channel(x, z) && z > 0.5 * DOMAIN - 4.0 * dx {
                        peak = peak.max((c[0] + c[3] - 0.3).abs());
                    }
                }
            }
        }
    }
    eprintln!("J3 bore reflection at the river rim: {peak:.3} m (60 s, target level 0.3 m)");
}

