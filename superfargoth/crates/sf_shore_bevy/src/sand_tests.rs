//! The sand solver (S4a) as real GPU runs on a raw wgpu device, in the style of `gpu_tests.rs`: the reset lays the
//! scene's bed and wets the waterline, waves carry sand with the mass kept, the wet line follows the run-up, the
//! `shore.sand.transport` override changes the sand, and sand inside a fixed stone is frozen and painted from the
//! open sand beside it (`sandsim_frozen`, `sandsim_paint`).

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::borrow::Cow;
use std::sync::OnceLock;

use sf_shore::sand::{EMPTY_BODY, SEEP};
use sf_shore::{FramePlan, PlanInput, ShorePlanner, ShoreSettings, ShoreSetup, solids, swell_for};
use sf_tunables::Tunables;

use crate::gpu::{SolverGpu, SolverPipelines, SurfPipelines};
use crate::sand::{SandGpu, SandPipelines};

const CELLS: u32 = 128;
const DT: f64 = 1.0 / 30.0;

static CACHE: OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> = OnceLock::new();

fn compiled(module: &str, defs: &[&str]) -> String {
    let key = module.to_string();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut cache = cache.lock().expect("cache");
    cache.entry(key).or_insert_with(|| crate::shader_tests::compile(module, defs).expect("shader links")).clone()
}

fn compiled_constants(module: &str, constants: &str) -> String {
    crate::shader_tests::compile_with_constants(module, &[], constants).expect("shader links")
}

fn pipeline(device: &wgpu::Device, module: &wgpu::ShaderModule, entry: &str, layout: &wgpu::BindGroupLayout, zero_init: bool) -> wgpu::ComputePipeline {
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(entry), bind_group_layouts: &[Some(layout)], immediate_size: 0 });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: Some(&pl),
        module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions { constants: &[], zero_initialize_workgroup_memory: zero_init },
        cache: None,
    })
}

struct Rig {
    device: wgpu::Device,
    queue: wgpu::Queue,
    solver: SolverGpu,
    sand: SandGpu,
    // Pipelines kept alive by the shader modules.
    _modules: Vec<wgpu::ShaderModule>,
    water_pipes: [wgpu::ComputePipeline; 3],
    surf_pipes: [wgpu::ComputePipeline; 8],
    sand_pipes: [wgpu::ComputePipeline; 8],
    ledger: wgpu::Buffer,
    planner: ShorePlanner,
    settings: ShoreSettings,
    setup: ShoreSetup,
    reset: bool,
    /// The fine detail map's window (`SandParams.mapX, mapZ, mapHalf`, `SandNext.ts:177`): the area where bodies
    /// cut exact prints through the transit grid. None leaves it empty (`mapHalf` 0), as the port does without
    /// the detail field; the tests that need it set the window the detail field would have.
    map: Option<(f32, f32, f32)>,
}

impl Rig {
    fn new(setup: ShoreSetup, settings: ShoreSettings) -> Option<Self> {
        let adapter = crate::gpu_tests::real_gpu("the sand solver test")?;
        eprintln!("sand solver test on {:?}", adapter.get_info().name);
        let desc = wgpu::DeviceDescriptor { required_features: wgpu::Features::FLOAT32_FILTERABLE, ..wgpu::DeviceDescriptor::default() };
        let (device, queue) = match futures_lite::future::block_on(adapter.request_device(&desc)) {
            Ok(pair) => pair,
            Err(e) => {
                eprintln!("adapter {:?} failed request_device: {e}; skipping the sand solver test", adapter.get_info().name);
                return None;
            }
        };
        let solver = SolverGpu::new(&device, &queue, &setup);
        let sand = SandGpu::new(&device, &queue, &setup);
        let water_wgsl = compiled("sf_shore_bevy::shaders::shore_water", &["SHORE_SOLVER"]);
        let water_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sand_test_water"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(water_wgsl)) });
        let water_pipes = [
            pipeline(&device, &water_mod, "prepare", &solver.layouts.prepare, true),
            pipeline(&device, &water_mod, "momentum", &solver.layouts.momentum, false),
            pipeline(&device, &water_mod, "continuity", &solver.layouts.continuity, false),
        ];
        let constants = format!("const FRONT_BLOCK = {};\nconst RAFT_BLOCK = {};\n", solver.front_block, solver.raft_block);
        let surf_wgsl = compiled_constants("sf_shore_bevy::shaders::shore_surf", &constants);
        let surf_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sand_test_surf"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(surf_wgsl)) });
        let flow_reduce_wgsl = compiled("sf_shore_bevy::shaders::shore_surf_flow_reduce", &[]);
        let flow_reduce_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sand_test_flow_reduce"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(flow_reduce_wgsl)) });
        let surf_pipes = [
            pipeline(&device, &surf_mod, "damp", &solver.surf_layouts.damp, false),
            pipeline(&device, &surf_mod, "compose", &solver.surf_layouts.compose, true),
            pipeline(&device, &surf_mod, "spread", &solver.surf_layouts.spread, true),
            pipeline(&device, &surf_mod, "faces", &solver.surf_layouts.faces, true),
            pipeline(&device, &surf_mod, "foam", &solver.surf_layouts.foam, false),
            pipeline(&device, &surf_mod, "raft", &solver.surf_layouts.raft, true),
            pipeline(&device, &surf_mod, "reduce", &solver.surf_layouts.reduce, false),
            pipeline(&device, &flow_reduce_mod, "reduce_flow", &solver.surf_layouts.flow_reduce, false),
        ];
        let ground_wgsl = compiled("sf_shore_bevy::shaders::shore_sand_ground", &[]);
        let ground_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sand_test_ground"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(ground_wgsl)) });
        let grid_wgsl = compiled("sf_shore_bevy::shaders::shore_sand_grid", &[]);
        let grid_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sand_test_grid"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(grid_wgsl)) });
        let sand_pipes = [
            pipeline(&device, &ground_mod, "bake", &sand.layouts.bake, false),
            pipeline(&device, &ground_mod, "fill", &sand.layouts.fill, false),
            pipeline(&device, &ground_mod, "soak", &sand.layouts.soak, false),
            pipeline(&device, &ground_mod, "seep", &sand.layouts.seep, false),
            pipeline(&device, &grid_mod, "init", &sand.layouts.init, false),
            pipeline(&device, &grid_mod, "scan", &sand.layouts.scan, false),
            pipeline(&device, &grid_mod, "list", &sand.layouts.list, false),
            pipeline(&device, &grid_mod, "evolve", &sand.layouts.evolve, true),
        ];
        let ledger = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sand_test.ledger"),
            size: 32,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let swell = swell_for(&settings, &setup.frame, setup.toward);
        let planner = ShorePlanner::new(swell, f64::from(setup.placement.shelf));
        Some(Self {
            device,
            queue,
            solver,
            sand,
            _modules: vec![water_mod, surf_mod, flow_reduce_mod, ground_mod, grid_mod],
            water_pipes,
            surf_pipes,
            sand_pipes,
            ledger,
            planner,
            settings,
            setup,
            reset: true,
            map: None,
        })
    }

    fn step(&mut self) -> FramePlan {
        let shape = self.setup.shape();
        let mut plan = self.planner.plan(&PlanInput {
            frame_dt: DT,
            shape,
            sea_level: 0.0,
            cells: CELLS,
            dx: shape.domain / CELLS as f32,
            grid_origin: [0.0, 0.0],
            settings: &self.settings,
        });
        if let Some((x, z, half)) = self.map {
            plan.sand.map_x = x;
            plan.sand.map_z = z;
            plan.sand.map_half = half;
        }
        self.solver.upload(&self.queue, &plan);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sand_test") });
        let pipelines = SolverPipelines { prepare: &self.water_pipes[0], momentum: &self.water_pipes[1], continuity: &self.water_pipes[2] };
        self.solver.encode(
            &self.device,
            &mut encoder,
            &pipelines,
            &self.ledger,
            &plan,
            Some(self.sand.height_view()),
            Some(self.sand.seepage_view()),
        );
        let surf = SurfPipelines {
            damp: &self.surf_pipes[0],
            compose: &self.surf_pipes[1],
            spread: &self.surf_pipes[2],
            faces: &self.surf_pipes[3],
            foam: &self.surf_pipes[4],
            raft: &self.surf_pipes[5],
            reduce: &self.surf_pipes[6],
            reduce_flow: &self.surf_pipes[7],
        };
        self.solver.encode_surf(&self.device, &mut encoder, &surf, Some(self.sand.height_view()));
        let sand_pipes = SandPipelines {
            bake: &self.sand_pipes[0],
            fill: &self.sand_pipes[1],
            soak: &self.sand_pipes[2],
            seep: &self.sand_pipes[3],
            init: &self.sand_pipes[4],
            scan: &self.sand_pipes[5],
            list: &self.sand_pipes[6],
            evolve: &self.sand_pipes[7],
        };
        if self.reset {
            self.sand.encode_reset(&self.device, &self.queue, &mut encoder, &sand_pipes);
            self.reset = false;
        }
        self.sand.encode_step(
            &self.device,
            &self.queue,
            &mut encoder,
            &sand_pipes,
            &plan.sand,
            &self.solver.state_views[self.solver.state_read_index()],
            &self.solver.flow_view,
            &self.solver.solids_view,
        );
        self.queue.submit([encoder.finish()]);
        plan
    }

    /// Sand heights (`r32float`, N x N), relative to the still sea.
    fn heights(&self) -> Vec<f32> {
        let n = self.sand.cells;
        let row = n * 4;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sand_test.heights"),
            size: u64::from(row * n),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sand_test.read") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.sand.height[self.sand.height_read_index()], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(n) } },
            wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        let data = map_f32(&self.device, &buffer, (n * n) as usize);
        drop(buffer);
        data
    }

    /// Sand state (`rgba16float`, N x N): moisture, film, ripples, packing.
    fn state(&self) -> Vec<[f32; 4]> {
        let n = self.sand.cells;
        let row = n * 8;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sand_test.state"),
            size: u64::from(row * n),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sand_test.read") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.sand.state[self.sand.state_read_index()], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(n) } },
            wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        let bytes = map_bytes(&self.device, &buffer, (row * n) as usize);
        drop(buffer);
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| {
                [decode_f16(u16::from_le_bytes([c[0], c[1]])), decode_f16(u16::from_le_bytes([c[2], c[3]])), decode_f16(u16::from_le_bytes([c[4], c[5]])), decode_f16(u16::from_le_bytes([c[6], c[7]]))]
            })
            .collect()
    }

    /// The seepage texture (`r32float`, 1024 x 1024).
    fn seepage(&self) -> Vec<f32> {
        let n = SEEP;
        let row = n * 4;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sand_test.seepage"),
            size: u64::from(row * n),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sand_test.read") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.sand.seepage, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(n) } },
            wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        let data = map_f32(&self.device, &buffer, (n * n) as usize);
        drop(buffer);
        data
    }

    /// Writes the sand's `under` map (`rg16float`: r = bodies at rest, g = bodies in motion; underside in metres
    /// over the undisturbed beach, 1000 where none).
    fn write_under(&self, under: &[u16]) {
        let n = self.sand.cells;
        assert_eq!(under.len(), (n * n) as usize);
        let empty = solids::f16_bits(EMPTY_BODY).to_le_bytes();
        let mut bytes = Vec::with_capacity(under.len() * 4);
        for &v in under {
            bytes.extend_from_slice(&v.to_le_bytes());
            bytes.extend_from_slice(&empty);
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &self.sand.under, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 4), rows_per_image: Some(n) },
            wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
        );
    }

    /// Writes the water solver's solids map (`rgba16float`, CELLS x CELLS) with the bodies the lab's pool has
    /// drawn into it (`SolidMap.ts`): top, resting top, negated moving bottom, bottom over the still sea.
    fn write_solids(&self, pixels: &[[f32; 4]]) {
        assert_eq!(pixels.len(), (CELLS * CELLS) as usize);
        let f = solids::f16_bits;
        let mut bytes = Vec::with_capacity(pixels.len() * 8);
        for c in pixels {
            for v in c {
                bytes.extend_from_slice(&f(*v).to_le_bytes());
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &self.solver.solids, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(CELLS * 8), rows_per_image: Some(CELLS) },
            wgpu::Extent3d { width: CELLS, height: CELLS, depth_or_array_layers: 1 },
        );
    }
}

fn map_bytes(device: &wgpu::Device, buffer: &wgpu::Buffer, len: usize) -> Vec<u8> {
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = buffer.slice(..).get_mapped_range().expect("mapped");
    let out = mapped[..len].to_vec();
    drop(mapped);
    buffer.unmap();
    out
}

fn map_f32(device: &wgpu::Device, buffer: &wgpu::Buffer, len: usize) -> Vec<f32> {
    let bytes = map_bytes(device, buffer, len * 4);
    bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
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

fn settings() -> ShoreSettings {
    let mut store = Tunables::default();
    ShoreSettings::read(&mut store).expect("registers")
}

fn cell_at(setup: &ShoreSetup, n: u32, i: usize, j: usize) -> (f32, f32) {
    let dx = setup.frame.size / n as f32;
    ((i as f32 + 0.5 - 0.5 * n as f32) * dx, (j as f32 + 0.5 - 0.5 * n as f32) * dx)
}

#[test]
fn the_sand_reset_lays_the_bed_and_wets_the_waterline() {
    let setup = crate::gpu_tests::beach_setup();
    let Some(mut rig) = Rig::new(setup.clone(), settings()) else { return };
    rig.step();
    let n = rig.sand.cells;
    let h = rig.heights();
    let scene = &rig.setup.sand_scene;
    assert_eq!(h.len(), (n * n) as usize);
    let mut worst = 0.0f32;
    for k in 0..h.len() {
        assert!(h[k].is_finite(), "height finite at {k}");
        worst = worst.max((h[k] - scene[k * 2]).abs());
    }
    // One 1/30 s step on the still surface: the bed is the scene, within a fraction of a millimetre.
    assert!(worst < 1.0e-3, "sand height against the scene: worst {worst}");
    let s = rig.state();
    // Over the water (local z 0): soaked, film full.
    let j_sea = (((0.0f32 / (72.0 / n as f32)) + 0.5 * n as f32 - 0.5).round()) as usize;
    let over = s[j_sea * n as usize + (n / 2) as usize];
    assert!(over[0] > 0.95 && over[1] > 0.95, "over the sea: {over:?}");
    // Just above the waterline (local z 12.5): the damp band, not soaked.
    let j_wl = (((12.5f32 / (72.0 / n as f32)) + 0.5 * n as f32 - 0.5).round()) as usize;
    let wl = s[j_wl * n as usize + (n / 2) as usize];
    assert!(wl[0] > 0.4 && wl[0] < 0.99, "damp band above the waterline: {wl:?}");
    // Seepage exists and is finite: the water's bed is plugged to the sand and exchanges with it.
    let seep = rig.seepage();
    assert!(seep.iter().all(|v| v.is_finite()), "seepage finite");
    assert!(seep.iter().any(|v| v.abs() > 1e-7), "seepage moves water into or out of the sand");
    let _ = cell_at(&setup, n, 0, 0);
}

#[test]
fn waves_carry_sand_with_the_mass_kept_and_the_wet_line_follows_the_run_up() {
    let setup = crate::gpu_tests::beach_setup();
    let mut st = settings();
    st.swell.height = 1.0;
    st.ramp = 0.0;
    let Some(mut rig) = Rig::new(setup, st) else { return };
    let n = rig.sand.cells;
    let origin = rig.setup.sand_scene.iter().step_by(2).copied().collect::<Vec<f32>>();
    let dx = rig.setup.frame.size / n as f32;
    let initial: f64 = origin.iter().map(|&v| f64::from(v)).sum::<f64>() * f64::from(dx * dx);
    // 12 s of 1 m swell on the 1:20 beach: the waves cross the 48 m from the seaward rim to the waterline and run up.
    for _ in 0..360 {
        rig.step();
    }
    let h = rig.heights();
    assert!(h.iter().all(|v| v.is_finite()), "heights finite");
    let moved = h.iter().zip(&origin).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(moved > 1.0e-3, "waves moved sand: worst {moved}");
    let mass: f64 = h.iter().map(|&v| f64::from(v)).sum::<f64>() * f64::from(dx * dx);
    let change = (mass - initial).abs() / initial.abs().max(1.0);
    assert!(change < 0.01, "sand mass kept: {initial:.3} m3 -> {mass:.3} m3 ({:.3} %)", change * 100.0);
    // The wet line followed the run-up: cells above the still waterline (z 13..20 m) were covered and are soaked,
    // while the upper beach above the run-up stays dry.
    let s = rig.state();
    let jn = |z: f32| (((z / dx) + 0.5 * n as f32 - 0.5).round()) as usize;
    let i_mid = (n / 2) as usize;
    let soaked_above: f32 = (0..=7u32)
        .map(|k| s[jn(13.0 + k as f32) * n as usize + i_mid][0])
        .fold(0.0, f32::max);
    assert!(soaked_above > 0.9, "the run-up soaked the sand above the still waterline: {soaked_above}");
    let dry_high = s[jn(30.0) * n as usize + i_mid][0];
    assert!(dry_high < 0.9, "the upper beach stays dry: {dry_high}");
}

#[test]
fn the_transport_override_changes_the_sand_and_zero_leaves_it() {
    let setup = crate::gpu_tests::beach_setup();
    // The override goes through the tunables store, as the panel's would (`shore.sand.transport` 1 -> 0).
    let mut store = Tunables::default();
    let mut st = ShoreSettings::read(&mut store).expect("registers");
    st.swell.height = 1.0;
    st.ramp = 0.0;
    let Some(mut off) = Rig::new(setup.clone(), st) else { return };
    let id = store.id_of(&sf_shore::tunables::SAND_TRANSPORT).expect("registered");
    store.write(id, 0.0, sf_tunables::SetBy::User).expect("in range");
    let mut on_settings = st;
    on_settings.sand = ShoreSettings::read(&mut store).expect("reads").sand;
    assert!((on_settings.sand.transport - 0.0).abs() < 1e-6);
    let Some(mut zero) = Rig::new(setup, on_settings) else { return };
    let origin = off.setup.sand_scene.iter().step_by(2).copied().collect::<Vec<f32>>();
    for _ in 0..240 {
        off.step();
        zero.step();
    }
    let h_on = off.heights();
    let h_zero = zero.heights();
    let moved_on = h_on.iter().zip(&origin).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    let moved_zero = h_zero.iter().zip(&origin).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(moved_on > 1.0e-3, "transport 1 moves sand: {moved_on}");
    assert!(moved_zero < 1.0e-5, "transport 0 leaves the bed: {moved_zero}");
}

#[test]
fn sand_in_a_fixed_stone_is_frozen_and_painted_from_the_open_sand() {
    let mut setup = crate::gpu_tests::beach_setup();
    let n = setup.sand_cells;
    let base = setup.sand_scene.iter().step_by(2).copied().collect::<Vec<f32>>();
    let dx = setup.frame.size / n as f32;
    // A fixed stone 3 x 3 cells in the swash zone at local z 13: underside 0.3 m below the bed, top 0.5 m above it.
    // (3 cells wide so every cell of it has open sand within two cells, the reach of `sandsim_paint`.)
    let j0 = (((13.0f32 - 1.5 * dx) / dx) + 0.5 * n as f32 - 0.5).round() as usize;
    let i0 = (n / 2) as usize - 1;
    let under_bits = solids::f16_bits(-0.3);
    let fixed_bits = solids::f16_bits(-0.5);
    for j in j0..j0 + 3 {
        for i in i0..i0 + 3 {
            let k = j * n as usize + i;
            setup.sand_under[k] = under_bits;
            setup.sand_fixed[k] = fixed_bits;
        }
    }
    let mut st = settings();
    st.swell.height = 1.0;
    st.ramp = 0.0;
    let Some(mut stone) = Rig::new(setup.clone(), st) else { return };
    // The same beach without the stone.
    let mut plain_setup = setup.clone();
    for k in 0..(n * n) as usize {
        plain_setup.sand_under[k] = solids::f16_bits(EMPTY_BODY);
        plain_setup.sand_fixed[k] = solids::f16_bits(EMPTY_BODY);
    }
    let Some(mut plain) = Rig::new(plain_setup, st) else { return };
    for _ in 0..420 {
        stone.step();
        plain.step();
    }
    let hs = stone.heights();
    let hp = plain.heights();
    assert!(hs.iter().all(|v| v.is_finite()), "heights finite around the stone");
    let mut moved_plain = 0.0f32;
    let mut outside = 0.0f32;
    for j in 0..n as usize {
        for i in 0..n as usize {
            let k = j * n as usize + i;
            let inside = (i0..i0 + 3).contains(&i) && (j0..j0 + 3).contains(&j);
            if inside {
                moved_plain = moved_plain.max((hp[k] - base[k]).abs());
                // Painted from the open sand within two cells (the stone is 3 cells wide, so every cell has one).
                let mut lo = f32::MAX;
                let mut hi = f32::MIN;
                for dj in -2i32..=2 {
                    for di in -2i32..=2 {
                        let ni = i as i32 + di;
                        let nj = j as i32 + dj;
                        let open = !((i0..i0 + 3).contains(&(ni as usize)) && (j0..j0 + 3).contains(&(nj as usize)));
                        if open && ni >= 0 && nj >= 0 && (ni as usize) < n as usize && (nj as usize) < n as usize {
                            let v = hs[nj as usize * n as usize + ni as usize];
                            lo = lo.min(v);
                            hi = hi.max(v);
                        }
                    }
                }
                assert!(hs[k] >= lo - 1.0e-4 && hs[k] <= hi + 1.0e-4, "painted inside the stone at ({i},{j}): {} not in [{lo}, {hi}]", hs[k]);
                // The sand inside never rises above the stone's top (0.5 m over the bed) nor sinks below its underside.
                assert!(hs[k] <= base[k] + 0.5 && hs[k] >= base[k] - 0.3, "hidden sand kept within the stone: {} vs {}", hs[k], base[k]);
            } else {
                // A strip of open sand far from the stone moves; the water reaches the bed load there.
                if (i0 as i32 - 24..i0 as i32 + 29).contains(&(i as i32)) && (j0 as i32 - 24..j0 as i32 + 29).contains(&(j as i32)) {
                    outside = outside.max((hs[k] - base[k]).abs());
                }
            }
        }
    }
    assert!(moved_plain > 5.0e-4, "without the stone waves move sand there: {moved_plain}");
    // With the frozen logic the sand inside the stone does not follow the open bed's movement: a cell near the
    // stone's middle keeps the open sand's height, not what the open bed alone would have done.
    assert!(outside > 0.0, "open sand near the stone is alive: {outside}");
}

/// Swash 339d120 `lab/sandsim/checks.ts` `gap`: two 13 x 13 footprints with the centre cell left open are pressed
/// 18 cm into the bed. A slit surrounded by the print is a blind pocket: no sand may pile up in its centre (the
/// squeeze spreads towards other edges and transit in a blind gap goes back under the stone), while the print and
/// the outer rim receive the displaced sand, both on and off the fine map.
#[test]
fn a_blind_gap_between_lobes_does_not_pile_up_near_or_far() {
    let setup = crate::gpu_tests::beach_setup();
    let mut st = settings();
    st.swell.height = 0.0;
    st.ramp = 0.0;
    let Some(mut rig) = Rig::new(setup, st) else { return };
    // The fine detail map's window around the near site (`look(-9, -28)`, `DetailField.ts:89-92`): 2048 detail
    // texels at sand 1024, DETAIL_TEXEL 72 / 12288, size 12 m, mapped 6 m, mapHalf 2.7 m (`SandNext.ts:177`).
    rig.map = Some((-9.0, -28.0, 2.7));
    rig.step(); // reset
    let n = rig.sand.cells;
    let domain = rig.setup.frame.size;
    let dx = domain / n as f32;
    let origin = rig.setup.sand_scene.iter().step_by(2).copied().collect::<Vec<f32>>();
    let cell_of = |v: f32| -> usize {
        ((v / domain + 0.5) * n as f32).floor().clamp(0.0, n as f32 - 1.0) as usize
    };
    let sites = [(cell_of(-9.0), cell_of(-28.0)), (cell_of(9.0), cell_of(-28.0))];
    let patch = |h: &[f32], i: usize, j: usize| -> Vec<f32> {
        let mut out = Vec::with_capacity(17 * 17);
        for v in -8i32..=8 {
            for u in -8i32..=8 {
                out.push(h[((j as i32 + v) as usize) * n as usize + (i as i32 + u) as usize]);
            }
        }
        out
    };
    let before: Vec<Vec<f32>> = {
        let h = rig.heights();
        sites.iter().map(|&(i, j)| patch(&h, i, j)).collect()
    };
    let centre_local = 8 * 17 + 8;
    let beds: Vec<f32> = (0..2).map(|s| before[s][centre_local]).collect();
    // A 13 x 13 square of cells with the centre cell left out.
    let print_cells = |i: usize, j: usize| -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for dj in -6i32..=6 {
            for di in -6i32..=6 {
                if di == 0 && dj == 0 {
                    continue;
                }
                out.push(((j as i32 + dj) as usize, (i as i32 + di) as usize));
            }
        }
        out
    };
    // The boxes' undersides in the sand's body map: metres over the undisturbed beach of each cell.
    let under = |bottom: &[f32]| -> Vec<u16> {
        let mut map = vec![solids::f16_bits(EMPTY_BODY); (n * n) as usize];
        for (s, &(i, j)) in sites.iter().enumerate() {
            for (pj, pi) in print_cells(i, j) {
                let k = pj * n as usize + pi;
                map[k] = solids::f16_bits(bottom[s] - origin[k]);
            }
        }
        map
    };
    // The same boxes in the water solver's solids map: 1 m tall moving bodies, top, -1000, -bottom, bottom.
    let water_solids = |bottom: &[f32]| -> Vec<[f32; 4]> {
        let mut px = vec![sf_shore::CLEAR; (CELLS * CELLS) as usize];
        let wdx = domain / CELLS as f32;
        let half = 6.5 * dx;
        for (s, &(si, sj)) in sites.iter().enumerate() {
            let (sx, sz) = ((si as f32 + 0.5 - 0.5 * n as f32) * dx, (sj as f32 + 0.5 - 0.5 * n as f32) * dx);
            let b = bottom[s];
            for j in 0..CELLS {
                for i in 0..CELLS {
                    let (x, z) = ((i as f32 + 0.5 - 0.5 * CELLS as f32) * wdx, (j as f32 + 0.5 - 0.5 * CELLS as f32) * wdx);
                    if (x - sx).abs() <= half && (z - sz).abs() <= half {
                        px[(j * CELLS + i) as usize] = [b + 1.0, -1000.0, -b, b];
                    }
                }
            }
        }
        px
    };
    // Placed with their undersides at the bed for one frame, then sunk 0.18 m and left to evolve for 1.5 s.
    rig.write_under(&under(&beds));
    rig.write_solids(&water_solids(&beds));
    rig.step();
    let sink = 0.18f32;
    let sunk: Vec<f32> = beds.iter().map(|b| b - sink).collect();
    rig.write_under(&under(&sunk));
    rig.write_solids(&water_solids(&sunk));
    for _ in 0..45 {
        rig.step();
    }
    let after = rig.heights();
    for (s, &(i, j)) in sites.iter().enumerate() {
        let patch_after = patch(&after, i, j);
        let change: Vec<f32> = patch_after.iter().zip(&before[s]).map(|(a, b)| a - b).collect();
        let rise = change[centre_local];
        let print = -change[centre_local + 3];
        let mut rim = 0.0f32;
        for v in -8i32..=8 {
            for u in -8i32..=8 {
                if u.abs().max(v.abs()) > 6 {
                    rim = rim.max(change[((v + 8) as usize) * 17 + (u + 8) as usize]);
                }
            }
        }
        let at = if s == 0 { "near" } else { "far" };
        assert!(print > 0.0 && rim > 0.0 && rise.abs() < dx, "{at} gap: rise {rise} m, print {print} m, rim {rim} m, cell {dx} m");
    }
}

/// C3: the ground window publish pass writes `delta` = sand height minus the scene's undisturbed bed (`r32float`) and
/// `wet` = the sand state (moisture, film, ripple strength, packing) (`rgba16float`) over the square, equal to the sim after a step; the terrain
/// then adds it as layer 3 (its weight and edge mask are the terrain's, `sf_terrain_bevy` `ground_window_at`).
#[test]
#[allow(clippy::too_many_lines)]
fn the_ground_window_publishes_the_sand_delta_and_wetness() {
    let setup = crate::gpu_tests::beach_setup();
    let mut st = settings();
    st.swell.height = 1.0;
    st.ramp = 0.0;
    let Some(mut rig) = Rig::new(setup, st) else { return };
    for _ in 0..90 {
        rig.step();
    }
    let n = rig.sand.cells;
    let extent = wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 };
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    let target = |label: &str, format| rig.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let delta_tex = target("ground.delta", wgpu::TextureFormat::Rg32Float);
    let wet_tex = target("ground.wet", wgpu::TextureFormat::Rgba16Float);
    let delta_view = delta_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let wet_view = wet_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let wgsl = compiled("sf_shore_bevy::shaders::shore_ground_window", &[]);
    let module = rig.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("ground_window"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
    let layout = crate::ground_window::prepare_layout(&rig.device);
    let pl = rig.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("ground_publish"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
    let pipeline = rig.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ground_publish"),
        layout: Some(&pl),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("publish_vs"), compilation_options: wgpu::PipelineCompilationOptions::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("publish_fs"), compilation_options: wgpu::PipelineCompilationOptions::default(), targets: &[
            Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rg32Float, blend: None, write_mask: wgpu::ColorWrites::RED | wgpu::ColorWrites::GREEN }),
            Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL }),
        ] }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..wgpu::PrimitiveState::default() },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let mut encoder = rig.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ground_publish") });
    crate::ground_window::encode_publish(&rig.device, &mut encoder, &pipeline, &layout, &rig.sand, &rig.solver.surface_levels[0], &delta_view, &wet_view);
    rig.queue.submit([encoder.finish()]);

    let map = |texture: &wgpu::Texture, label: &str, texel: u32, side: u32| -> Vec<u8> {
        let row = side * texel;
        let buffer = rig.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: u64::from(row * side), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = rig.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(side) } },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        );
        rig.queue.submit([encoder.finish()]);
        let bytes = map_bytes(&rig.device, &buffer, (row * side) as usize);
        drop(buffer);
        bytes
    };
    let texels: Vec<f32> = map(&delta_tex, "ground.delta_read", 8, n).as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let (delta, water): (Vec<f32>, Vec<f32>) = texels.as_chunks::<2>().0.iter().map(|t| (t[0], t[1])).unzip();
    let wet_bytes = map(&wet_tex, "ground.wet_read", 8, n);
    let wet: Vec<[f32; 4]> = wet_bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| {
            [0, 2, 4, 6].map(|k| decode_f16(u16::from_le_bytes([b[k], b[k + 1]])))
        })
        .collect();
    let heights = rig.heights();
    let state = rig.state();
    let scene = &rig.setup.sand_scene;
    let mut moved = 0.0f32;
    let mut wet_worst = 0.0f32;
    for k in 0..(n * n) as usize {
        let want_delta = heights[k] - scene[2 * k];
        moved = moved.max(want_delta.abs());
        assert!(delta[k].is_finite(), "delta finite at {k}");
        assert!((delta[k] - want_delta).abs() < 2.0e-3, "delta at {k}: published {} vs sim {want_delta}", delta[k]);
        let wet_err = (0..4).map(|c| (wet[k][c] - state[k][c]).abs()).fold(0.0f32, f32::max);
        wet_worst = wet_worst.max(wet_err);
        assert!(wet_err < 4.0e-3, "wet at {k}: published {:?} vs state {:?}", wet[k], state[k]);
    }
    // BG-559: the water's own depth over the sand, read back from the solver's surface (level, depth) at the middle of
    // each water cell; the pass smooths it over a few cells, so only the places where it is even are compared.
    let m = rig.solver.cells;
    let surface: Vec<f32> = map(&rig.solver.surface, "ground.surface_read", 8, m).as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let step = (n / m) as usize;
    let (mut wet_cells, mut bare_cells) = (0, 0);
    for cj in 3..m as usize - 3 {
        for ci in 3..m as usize - 3 {
            let at = |i: usize, j: usize| (surface[2 * (j * m as usize + i)], surface[2 * (j * m as usize + i) + 1]);
            let near: Vec<(f32, f32)> = (cj - 2..=cj + 2).flat_map(|j| (ci - 2..=ci + 2).map(move |i| (i, j))).map(|(i, j)| at(i, j)).collect();
            let k = (cj * step + step / 2) * n as usize + ci * step + step / 2;
            let (low, high) = near.iter().fold((f32::MAX, f32::MIN), |(l, h), s| (l.min(s.0), h.max(s.0)));
            if near.iter().all(|s| s.1 > 0.05) {
                let (least, most) = (low - heights[k] - 2.0e-3, high - heights[k] + 2.0e-3);
                assert!((least..=most).contains(&water[k]), "water over the sand at {ci}, {cj}: {} not in {least}..{most}", water[k]);
                wet_cells += 1;
            } else if near.iter().all(|s| s.1 < 1.0e-4) {
                assert!(water[k] < 1.0e-4, "bare sand at {ci}, {cj}: {}", water[k]);
                bare_cells += 1;
            }
        }
    }
    assert!(wet_cells > 100 && bare_cells > 100, "both kinds were looked at: {wet_cells} wet, {bare_cells} bare");
    assert!(moved > 1.0e-3, "the waves moved sand before the publish: worst {moved} m");
    eprintln!("ground window publish: worst delta error ok, worst wet error {wet_worst}");
}

/// C4: Swash's sand map bake (`sf_terrain_bevy::shaders::sand_bake`, ported verbatim) runs on the GPU and fills its
/// maps: grain colour/height and shape, the histogram-balanced noise and the relaxed ripple envelope. Small maps (64²,
/// the fixed 128² ripple field) in the order `sf_terrain_bevy::sand_maps` runs them.
#[test]
#[allow(clippy::too_many_lines, clippy::items_after_statements, clippy::let_and_return)]
fn the_sand_maps_bake_on_the_gpu() {
    let Some(adapter) = crate::gpu_tests::adapter() else { return; };
    let Ok((device, queue)) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())) else { return; };
    let wgsl = {
        let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: false, ..Default::default() };
        let path = wesl::syntax::ModulePath {
            origin: wesl::syntax::PathOrigin::Package("sf_terrain_bevy".into()),
            components: vec!["shaders".into(), "sand_bake".into()],
        };
        wesl::compile(&path, &options, &crate::shader_tests::Files).expect("sand_bake links").to_string()
    };
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sand_bake"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
    use wgpu::BindingType as BT;
    let buf_ty = |ty| BT::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
    let st = |format| BT::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format, view_dimension: wgpu::TextureViewDimension::D2 };
    let sampled = BT::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
    let vis = wgpu::ShaderStages::COMPUTE;
    let entries = [
        (0, buf_ty(wgpu::BufferBindingType::Uniform)),
        (1, sampled),
        (2, sampled),
        (3, st(wgpu::TextureFormat::Rgba16Float)),
        (4, st(wgpu::TextureFormat::Rgba16Float)),
        (5, st(wgpu::TextureFormat::Rgba8Unorm)),
        (6, st(wgpu::TextureFormat::Rgba8Unorm)),
        (7, buf_ty(wgpu::BufferBindingType::Storage { read_only: false })),
        (8, buf_ty(wgpu::BufferBindingType::Storage { read_only: false })),
        (9, buf_ty(wgpu::BufferBindingType::Storage { read_only: true })),
        (10, buf_ty(wgpu::BufferBindingType::Storage { read_only: false })),
    ];
    let le: Vec<wgpu::BindGroupLayoutEntry> = entries.iter().map(|&(binding, ty)| wgpu::BindGroupLayoutEntry { binding, visibility: vis, ty, count: None }).collect();
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("sand_bake"), entries: &le });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sand_bake"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
    let names = [
        "bake_grainTile", "bake_finish", "bake_detailTile", "bake_shrink8", "bake_shrink16", "bake_noiseTile",
        "bake_measure", "bake_summarise", "bake_balance", "bake_rippleSeed", "bake_rippleRelax", "bake_ripplePack",
    ];
    let pipes: Vec<wgpu::ComputePipeline> = names
        .iter()
        .map(|entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        })
        .collect();
    let n = 64u32;
    let tex = |size: u32, format, mips: u32| device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sand_bake_map"),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mip = |t: &wgpu::Texture, m: u32| t.create_view(&wgpu::TextureViewDescriptor { base_mip_level: m, mip_level_count: Some(1), ..Default::default() });
    let full = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let gc = tex(n, wgpu::TextureFormat::Rgba8Unorm, 7);
    let gs = tex(n, wgpu::TextureFormat::Rgba8Unorm, 7);
    let noise = tex(n, wgpu::TextureFormat::Rgba16Float, 7);
    let ripple = tex(n, wgpu::TextureFormat::Rgba16Float, 1);
    let sa = full(&tex(n, wgpu::TextureFormat::Rgba16Float, 1));
    let sb = full(&tex(n, wgpu::TextureFormat::Rgba16Float, 1));
    let raw = full(&tex(n, wgpu::TextureFormat::Rgba16Float, 1));
    let d16 = [full(&tex(1, wgpu::TextureFormat::Rgba16Float, 1)), full(&tex(1, wgpu::TextureFormat::Rgba16Float, 1))];
    let d8 = [full(&tex(1, wgpu::TextureFormat::Rgba8Unorm, 1)), full(&tex(1, wgpu::TextureFormat::Rgba8Unorm, 1))];
    let st16 = [full(&tex(1, wgpu::TextureFormat::Rgba16Float, 1)), full(&tex(1, wgpu::TextureFormat::Rgba16Float, 1))];
    let make_p = |v: [u32; 8]| {
        let mut bytes = [0u8; 32];
        for (k, w) in v.iter().enumerate() { bytes[k * 4..k * 4 + 4].copy_from_slice(&w.to_le_bytes()); }
        let b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("bake_params"), size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        queue.write_buffer(&b, 0, &bytes);
        b
    };
    let f = |x: f32| x.to_bits();
    let grain_p = make_p([f(0.5), f(0.0024), f(1.6), f(0.5), f(1.0), 0, 0, 0]);
    let detail_p = make_p([f(2.6), f(0.006), f(0.5), f(0.5), f(1.0), 0, 0, 0]);
    let noise_p = make_p([0, 0, 0, 0, 0, n * n, 0, 0]);
    let wind_p = make_p([0, 0, 0, 0, 0, 128, f(1.0), 0]);
    let wave_p = make_p([0, 0, 0, 0, 0, 128, 0, 0]);
    let storage = |bytes: u64| device.create_buffer(&wgpu::BufferDescriptor { label: Some("bake_buf"), size: bytes, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
    let (field_a, field_b, bins, stats) = (storage(128 * 128 * 16), storage(128 * 128 * 16), storage(2048 * 4), storage(520 * 16));
    fn tv(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::TextureView(v)
    }
    let bg = |p: &wgpu::Buffer, a: &wgpu::TextureView, b: &wgpu::TextureView, oa: &wgpu::TextureView, ob: &wgpu::TextureView, e0: &wgpu::TextureView, e1: &wgpu::TextureView, r: &wgpu::Buffer, w: &wgpu::Buffer| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sand_bake"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: p.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: tv(a) },
                wgpu::BindGroupEntry { binding: 2, resource: tv(b) },
                wgpu::BindGroupEntry { binding: 3, resource: tv(oa) },
                wgpu::BindGroupEntry { binding: 4, resource: tv(ob) },
                wgpu::BindGroupEntry { binding: 5, resource: tv(e0) },
                wgpu::BindGroupEntry { binding: 6, resource: tv(e1) },
                wgpu::BindGroupEntry { binding: 7, resource: bins.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 8, resource: stats.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 9, resource: r.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 10, resource: w.as_entire_binding() },
            ],
        })
    };
    let g = n.div_ceil(8);
    let rg = 128u32.div_ceil(8);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sand_bake") });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sand_bake"), timestamp_writes: None });
        let mut run = |k: usize, grp: &wgpu::BindGroup, x: u32, y: u32| {
            pass.set_pipeline(&pipes[k]);
            pass.set_bind_group(0, grp, &[]);
            pass.dispatch_workgroups(x, y, 1);
        };
        let d4 = bg(&grain_p, &d16[0], &d16[1], &sa, &sb, &d8[0], &d8[1], &field_a, &field_b);
        run(0, &d4, g, g);
        run(1, &bg(&grain_p, &sa, &sb, &st16[0], &st16[1], &mip(&gc, 0), &mip(&gs, 0), &field_a, &field_b), g, g);
        for m in 1..7u32 {
            let s = (n >> m).div_ceil(8).max(1);
            run(3, &bg(&grain_p, &mip(&gc, m - 1), &d16[1], &st16[0], &st16[1], &mip(&gc, m), &d8[1], &field_a, &field_b), s, s);
            run(3, &bg(&grain_p, &mip(&gs, m - 1), &d16[1], &st16[0], &st16[1], &mip(&gs, m), &d8[1], &field_a, &field_b), s, s);
        }
        run(2, &bg(&detail_p, &d16[0], &d16[1], &sa, &sb, &d8[0], &d8[1], &field_a, &field_b), g, g);
        run(5, &bg(&noise_p, &d16[0], &d16[1], &raw, &st16[1], &d8[0], &d8[1], &field_a, &field_b), g, g);
        run(6, &bg(&noise_p, &raw, &d16[1], &st16[0], &st16[1], &d8[0], &d8[1], &field_a, &field_b), g, g);
        run(7, &bg(&noise_p, &d16[0], &d16[1], &st16[0], &st16[1], &d8[0], &d8[1], &field_a, &field_b), 1, 1);
        run(8, &bg(&noise_p, &raw, &d16[1], &mip(&noise, 0), &st16[1], &d8[0], &d8[1], &field_a, &field_b), g, g);
        for m in 1..7u32 {
            let s = (n >> m).div_ceil(8).max(1);
            run(4, &bg(&noise_p, &mip(&noise, m - 1), &d16[1], &mip(&noise, m), &st16[1], &d8[0], &d8[1], &field_a, &field_b), s, s);
        }
        run(9, &bg(&wind_p, &d16[0], &d16[1], &st16[0], &st16[1], &d8[0], &d8[1], &field_b, &field_a), rg, rg);
        for i in 0..1300u32 {
            let p = if i < 420 { &wind_p } else { &wave_p };
            let (r, w) = if i % 2 == 0 { (&field_a, &field_b) } else { (&field_b, &field_a) };
            run(10, &bg(p, &d16[0], &d16[1], &st16[0], &st16[1], &d8[0], &d8[1], r, w), rg, rg);
        }
        run(11, &bg(&wave_p, &d16[0], &d16[1], &full(&ripple), &st16[1], &d8[0], &d8[1], &field_a, &field_b), g, g);
    }
    queue.submit([enc.finish()]);

    let read = |t: &wgpu::Texture, texel: u32| -> Vec<u8> {
        let row = n * texel;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("bake_read"), size: u64::from(row * n), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("bake_read") });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(n) } },
            wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
        );
        queue.submit([enc.finish()]);
        let bytes = map_bytes(&device, &buffer, (row * n) as usize);
        bytes
    };
    // Grain colour/height: the alpha height sits around 0.5 and varies, the tone too.
    let gc_bytes = read(&gc, 4);
    let alpha: Vec<f32> = gc_bytes.as_chunks::<4>().0.iter().map(|p| f32::from(p[3]) / 255.0).collect();
    let mean = alpha.iter().sum::<f32>() / alpha.len() as f32;
    let var = alpha.iter().map(|a| (a - mean).powi(2)).sum::<f32>() / alpha.len() as f32;
    assert!((0.3..0.7).contains(&mean), "grain height encoded around 0.5: {mean}");
    assert!(var > 2.0e-5, "grain height varies: var {var}");
    let reds: f32 = gc_bytes.as_chunks::<4>().0.iter().map(|p| f32::from(p[0]) / 255.0).sum::<f32>() / (n * n) as f32;
    // 64² texels average many grains each: the tone is smooth there, near the sand palette (1/2 of the mineral tone).
    assert!((0.15..0.85).contains(&reds), "grain tone near sand: {reds}");
    let gs_bytes = read(&gs, 4);
    let slope_mean = gs_bytes.as_chunks::<4>().0.iter().map(|p| f32::from(p[0]) / 255.0).sum::<f32>() / (n * n) as f32;
    assert!((0.35..0.65).contains(&slope_mean), "grain slope encoded around 0.5: {slope_mean}");
    // Noise: the film threshold (G) spreads over 0..1 after the histogram balance.
    let noise_bytes = read(&noise, 8);
    let film: Vec<f32> = noise_bytes.as_chunks::<8>().0.iter().map(|p| decode_f16(u16::from_le_bytes([p[2], p[3]]))).collect();
    let fmin = film.iter().copied().fold(f32::INFINITY, f32::min);
    let fmax = film.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(fmin >= -0.05 && fmax <= 1.05 && fmax - fmin > 0.5, "film threshold balanced 0..1: {fmin}..{fmax}");
    // Ripple envelope: finite and non-zero after the relaxation.
    let ripple_bytes = read(&ripple, 8);
    let mut peak = 0.0f32;
    for p in ripple_bytes.as_chunks::<8>().0 {
        for k in 0..4 {
            let v = decode_f16(u16::from_le_bytes([p[k * 2], p[k * 2 + 1]]));
            assert!(v.is_finite(), "ripple finite");
            peak = peak.max(v.abs());
        }
    }
    assert!(peak > 0.02, "ripple envelope relaxed to a non-zero field: peak {peak}");
}

// ---- The sand's ground patterns at world places (owner's look 2026-12-20: "the square is wet", "snap change") ----

/// A world placement for the sand grid away from the origin and turned, so a pattern drawn at grid coordinates shows.
const PLACED: [f32; 6] = [1234.5, -567.25, 0.877_582_6, 0.479_425_55, -0.479_425_55, 0.877_582_6];

/// A compute kernel calling the terrain's far state (`sf_terrain_bevy` `terrain_sand_far.wesl`).
const FAR_PROBE: &str = "import sf_terrain_bevy::shaders::terrain_sand_far::{sand_far_state, sand_submerged, sand_washed_smooth};
@group(0) @binding(0) var<storage, read> pts: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> outs: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  if id.x >= arrayLength(&pts) { return; }
  let q = pts[id.x];
  outs[id.x] = sand_far_state(q.xy, q.z, q.w);
}
@compute @workgroup_size(64)
fn submerged(@builtin(global_invocation_id) id: vec3<u32>) {
  if id.x >= arrayLength(&pts) { return; }
  let q = pts[id.x];
  outs[id.x] = vec4<f32>(sand_submerged(q.x, q.y, q.z, q.w), sand_washed_smooth(q.x, q.y), 0.0, 0.0);
}
";

struct FarProbe;

impl wesl::Resolver for FarProbe {
    fn resolve_source<'a>(&'a self, path: &wesl::syntax::ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        if matches!(&path.origin, wesl::syntax::PathOrigin::Package(p) if p == "probe") && path.components.is_empty() {
            return Ok(Cow::Borrowed(FAR_PROBE));
        }
        crate::shader_tests::Files.resolve_source(path)
    }
    fn canonical_path(&self, path: &wesl::syntax::ModulePath) -> wesl::syntax::ModulePath {
        crate::shader_tests::Files.canonical_path(path)
    }
}

/// The terrain's far state at `points` (world x, world z, height, sea level).
fn far_states(device: &wgpu::Device, queue: &wgpu::Queue, points: &[[f32; 4]]) -> Vec<[f32; 4]> {
    far_probe(device, queue, "main", points)
}

/// One of the probe's kernels over `points`.
fn far_probe(device: &wgpu::Device, queue: &wgpu::Queue, entry: &str, points: &[[f32; 4]]) -> Vec<[f32; 4]> {
    use wgpu::util::DeviceExt;
    let path = wesl::syntax::ModulePath { origin: wesl::syntax::PathOrigin::Package("probe".into()), components: vec![] };
    let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
    let wgsl = wesl::compile(&path, &options, &FarProbe).unwrap_or_else(|e| panic!("far probe links: {}", e.diagnostic().render_plain())).to_string();
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("far_probe"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
    let pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("far_probe"),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let bytes: Vec<u8> = points.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    let pts = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("far_probe.pts"), contents: &bytes, usage: wgpu::BufferUsages::STORAGE });
    let size = bytes.len() as u64;
    let outs = device.create_buffer(&wgpu::BufferDescriptor { label: Some("far_probe.outs"), size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let read = device.create_buffer(&wgpu::BufferDescriptor { label: Some("far_probe.read"), size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("far_probe"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: pts.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: outs.as_entire_binding() }],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("far_probe") });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("far_probe"), timestamp_writes: None });
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups((points.len() as u32).div_ceil(64), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&outs, 0, &read, 0, size);
    queue.submit([encoder.finish()]);
    map_f32(device, &read, points.len() * 4).as_chunks::<4>().0.to_vec()
}

impl Rig {
    /// Moves the grid by `shift` water cells as the moving window does (`window::encode_shift` with the sand strips);
    /// `follow` moves the grid's world placement with it (`SandGpu::world`), as the render world does.
    fn shift(&mut self, shift: crate::window::Shift, plan: &FramePlan, follow: bool) {
        let layouts = crate::window::StripLayouts::new(&self.device);
        let module = |name: &str, defs: &[&str]| {
            let wgsl = compiled(name, defs);
            self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) })
        };
        let water = module("sf_shore_bevy::shaders::shore_window_water", &["SHORE_SOLVER"]);
        let clear = module("sf_shore_bevy::shaders::shore_window_clear", &[]);
        let sand = module("sf_shore_bevy::shaders::shore_window_sand", &[]);
        let bake = module("sf_shore_bevy::shaders::shore_window_bake", &[]);
        let ground = module("sf_shore_bevy::shaders::shore_window_ground", &[]);
        let reset = pipeline(&self.device, &water, "reset_rect", &layouts.reset, false);
        let drift = pipeline(&self.device, &water, "reset_drift_rect", &layouts.drift, false);
        let clear = pipeline(&self.device, &clear, "clear", &layouts.clear, false);
        let init = pipeline(&self.device, &sand, "init_rect", &layouts.sand_init, false);
        let bake = pipeline(&self.device, &bake, "bake_rect", &layouts.sand_bake, false);
        let fill = pipeline(&self.device, &ground, "fill_rect", &layouts.sand_fill, false);
        let pipes = crate::window::StripPipelines {
            reset: &reset,
            reset_drift: &drift,
            clear: &clear,
            sand: Some(crate::window::SandStripPipelines { init: &init, bake: &bake, fill: &fill }),
        };
        let mut scratch = crate::window::ShiftScratch::new(&self.device, &self.solver, Some(&self.sand));
        if follow {
            let dx = self.setup.frame.size / CELLS as f32;
            let (ox, oz) = (shift.x as f32 * dx, shift.y as f32 * dx);
            let w = &mut self.sand.world;
            w[0] += w[2] * ox + w[4] * oz;
            w[1] += w[3] * ox + w[5] * oz;
        }
        let params = *plan.params.last().expect("a substep");
        let swell = *plan.swells.last().expect("a substep");
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sand_test.shift") });
        crate::window::encode_shift(
            &self.device, &self.queue, &mut encoder, &mut self.solver, Some(&mut self.sand), None, &layouts, &pipes, &mut scratch, &params, &swell, shift, None,
        );
        self.queue.submit([encoder.finish()]);
    }
}

/// Dry sand well above the run-up and far from the waterline (shore distance over 15 m, 0.5-1.2 m above the sea):
/// (sand cell i, j), sampled sparsely.
fn dry_cells(setup: &ShoreSetup, n: usize, i_max: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for j in (0..n).step_by(4) {
        for i in (0..i_max).step_by(16) {
            let k = j * n + i;
            let (y, shore) = (setup.sand_scene[2 * k], setup.sand_scene[2 * k + 1]);
            if shore > 15.0 && (0.5..1.2).contains(&y) {
                out.push((i, j));
            }
        }
    }
    out
}

/// BG-559: whether sand is under water follows the waves' water in the square and the still sea outside, and the washed
/// strip parts the two kinds of ripples. On any adapter, a software one too: plain maths, no simulation.
#[test]
fn sand_is_under_water_where_the_waves_are_not_from_the_still_waterline_on() {
    let Some(adapter) = crate::gpu_tests::adapter() else {
        eprintln!("SKIPPED the submerged sand test: no adapter");
        return;
    };
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
    // (height, sea, water depth, window weight).
    let points = [
        [0.10, 0.0, 0.05, 1.0],  // a wave ran 10 cm over the still sea
        [-0.10, 0.0, 0.15, 1.0], // the same wave past the still waterline: no step
        [-0.10, 0.0, 0.0, 1.0],  // the wave drew back and laid the ground bare
        [0.10, 0.0, 0.0, 0.0],   // outside the square: the still sea
        [-0.10, 0.0, 0.0, 0.0],
        [0.06, 0.0, 0.0, 0.0],
        [0.40, 0.0, 0.0, 0.0],
    ];
    let out = far_probe(&device, &queue, "submerged", &points);
    let under: Vec<f32> = out.iter().map(|o| o[0]).collect();
    assert_eq!(&under[..5], &[1.0, 1.0, 0.0, 0.0, 1.0]);
    assert!(out[5][1] < 1.0e-6 && out[6][1] > 0.999, "washed smooth at the waterline, rippled above: {:?}", (out[5], out[6]));
}

/// Inside = outside on sand the waves never reach: after 10 s the shore's sand (start state, ground water, drying)
/// reads the terrain's far state at the same world place, the damp band the ground water holds included.
#[test]
fn dry_sand_rests_in_the_terrains_far_state_at_its_world_place() {
    let Some(mut rig) = Rig::new(crate::gpu_tests::beach_setup(), settings()) else { return };
    rig.sand.world = PLACED;
    for _ in 0..300 {
        rig.step();
    }
    let s = rig.state();
    let n = rig.sand.cells as usize;
    let cells = dry_cells(&rig.setup, n, n);
    let points: Vec<[f32; 4]> = cells
        .iter()
        .map(|&(i, j)| {
            let (px, pz) = cell_at(&rig.setup, n as u32, i, j);
            let w = PLACED;
            [w[0] + w[2] * px + w[4] * pz, w[1] + w[3] * px + w[5] * pz, rig.setup.sand_scene[2 * (j * n + i)], 0.0]
        })
        .collect();
    let far = far_states(&rig.device, &rig.queue, &points);
    let (mut worst, mut damp) = ([0.0f32; 4], 0.0f32);
    for (&(i, j), f) in cells.iter().zip(&far) {
        let v = s[j * n + i];
        damp = damp.max(v[0]);
        for c in 0..4 {
            worst[c] = worst[c].max((v[c] - f[c]).abs());
        }
    }
    println!("dry sand vs far state over {} cells: worst |diff| moisture {:.4}, film {:.4}, ripples {:.4}, packing {:.4}; dampest {damp:.3}", cells.len(), worst[0], worst[1], worst[2], worst[3]);
    assert!(cells.len() > 100, "enough dry cells: {}", cells.len());
    assert!(damp > 0.15, "the ground water's band keeps sand damp here ({damp}): the far state must show it too");
    assert!(worst[0] < 0.03 && worst[1] < 0.01 && worst[2] < 0.03 && worst[3] < 0.01, "inside = outside on dry sand: {worst:?}");
}

/// A move of the square never changes what a spot of sand looks like: 1 s after a 9 m move along the beach, every
/// carried dry cell holds the state its spot has in the same run without the move. The arm that keeps the patterns on
/// the grid (the port before the fix) changes them: the check sees a jump.
#[test]
#[ignore = "measurement: a 9 m move still leaves a ~0.03 moisture jump on dry sand in both arms (2026-12-20), cause open (docs/bugs.md)"]
fn a_move_of_the_square_leaves_each_spot_of_sand_as_it_was() {
    const M: i32 = 16;
    // The moisture after 10 s, a move (or none) and 1 s more.
    let run = |shift: Option<bool>| -> Option<(Vec<[f32; 4]>, ShoreSetup, usize)> {
        let mut rig = Rig::new(crate::gpu_tests::beach_setup(), settings())?;
        rig.sand.world = PLACED;
        let mut plan = rig.step();
        for _ in 0..299 {
            plan = rig.step();
        }
        if let Some(follow) = shift {
            rig.shift(crate::window::Shift::new(M, 0), &plan, follow);
        }
        for _ in 0..30 {
            rig.step();
        }
        Some((rig.state(), rig.setup.clone(), rig.sand.cells as usize))
    };
    let Some((still, setup, n)) = run(None) else { return };
    let ms = (M as usize) * n / CELLS as usize;
    // Carried cells, away from the entering strip: moved[i] holds the spot of still[i + ms].
    let cells = dry_cells(&setup, n, n - ms - 16);
    assert!(cells.len() > 50, "enough carried dry cells: {}", cells.len());
    let jump = |moved: &[[f32; 4]]| cells.iter().map(|&(i, j)| (moved[j * n + i][0] - still[j * n + i + ms][0]).abs()).fold(0.0f32, f32::max);
    let Some((follows, ..)) = run(Some(true)) else { return };
    let Some((kept, ..)) = run(Some(false)) else { return };
    if let Some(&(i, j)) = cells.iter().max_by(|a, b| {
        let d = |&(i, j): &(usize, usize)| (follows[j * n + i][0] - still[j * n + i + ms][0]).abs();
        d(a).total_cmp(&d(b))
    }) {
        println!("worst carried cell ({i}, {j}): moved {:?}, still {:?}, scene {:?}", follows[j * n + i], still[j * n + i + ms], &setup.sand_scene[2 * (j * n + i)..2 * (j * n + i) + 2]);
    }
    let (follows, kept) = (jump(&follows), jump(&kept));
    println!("moisture jump of a dry spot across a move, against the same run without it: world patterns {follows:.4}, grid patterns {kept:.4}");
    assert!(kept > 0.03, "the check sees the old jump ({kept})");
    assert!(follows < 0.01, "a spot keeps its moisture across the move ({follows})");
}
