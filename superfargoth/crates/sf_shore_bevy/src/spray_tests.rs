//! The spray (`spray.rs`: `sim.wgsl`, `landing.wgsl`, `veil.wgsl`; `shore-sim.md` S5) as real GPU runs on a raw wgpu
//! device, in the style of `gpu_tests.rs`: uniform layouts match the WGSL structs, the phase table is finite, a
//! breaking bore emits spray through the surf's own `spray_surf`, a CPU splash emits its order's particles and sheets,
//! and every particle, count and args word stays finite and in bounds.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::borrow::Cow;

use sf_shore::splash::{BurstKind, Splashes, SprayBurst};
use sf_shore::ShoreSettings;
use sf_tunables::Tunables;

use crate::spray::{
    CAPACITY, GRID, LANDING_SIZE, PHASE_SIZE, RINGS, SPECKS, SPRAY_FRAME_SIZE, SPRAY_LANDING_FRAME_SIZE, SPRAY_VIEW_SIZE,
    SprayCamera, SprayComputePipelines, SprayDrawPipelines, SprayFrame, SprayGpu, SprayInputs, SprayLandingFrame, SprayLandingPipelines, SprayLight,
    SprayTargets, SprayVeilPipelines,
    SprayView, phase_table, copy_layout, drop_layout, landing_layout, shade_layout, shadow_layout, sheet_layout, sim_args_layout, sim_layout,
    veil_make_layout, veil_shrink_layout,
};

const DOMAIN: f32 = 72.0;

#[test]
fn spray_uniforms_and_phase_table_match_swash() {
    let frame = SprayFrame {
        eye: [1.0, 2.0, 3.0],
        dt: 4.0,
        window: [5.0, 6.0, 7.0],
        time: 8.0,
        wind: [9.0, 10.0],
        domain: 11.0,
        gain: 12.0,
        capacity: 13,
        ring_capacity: 14,
        speck_capacity: 15,
        seed: 16,
        order_count: 17,
        order_total: 18,
        grid: 19,
    };
    let b = frame.to_bytes();
    assert_eq!(b.len(), 80);
    let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().expect("4"));
    let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().expect("4"));
    // Swash `UniformStruct` (`gpu/struct.ts`): vec3 aligns to 16, its size is 12.
    assert_eq!((f(0), f(4), f(8)), (1.0, 2.0, 3.0));
    assert_eq!(f(12), 4.0);
    assert_eq!((f(16), f(20), f(24)), (5.0, 6.0, 7.0));
    assert_eq!(f(28), 8.0);
    assert_eq!((f(32), f(36)), (9.0, 10.0));
    assert_eq!((f(40), f(44)), (11.0, 12.0));
    assert_eq!((u(48), u(52), u(56), u(60)), (13, 14, 15, 16));
    assert_eq!((u(64), u(68), u(72)), (17, 18, 19));
    assert_eq!(SPRAY_FRAME_SIZE, 80);

    let view = SprayView {
        view_proj: bevy_math::Mat4::from_translation(bevy_math::Vec3::new(1.0, 2.0, 3.0)),
        inv_view_proj: bevy_math::Mat4::IDENTITY,
        shadow0: bevy_math::Mat4::IDENTITY,
        shadow1: bevy_math::Mat4::IDENTITY,
        eye: [1.0, 2.0, 3.0],
        focal: 4.0,
        sun: [5.0, 6.0, 7.0],
        shutter: 8.0,
        illuminance: [9.0, 10.0, 11.0],
        reactive: 12.0,
        ambient: [13.0, 14.0, 15.0],
        time: 16.0,
        ground: [17.0, 18.0, 19.0],
        right: [20.0, 21.0, 22.0],
        up: [23.0, 24.0, 25.0],
        eye_velocity: [26.0, 27.0, 28.0],
        lens: [29.0, 30.0],
        size: [31.0, 32.0],
        shadow_extents: [33.0, 34.0],
        scene_offset: [35.0, 36.0],
        domain: 37.0,
        min_px: 38.0,
    };
    let b = view.to_bytes();
    assert_eq!(b.len(), 432);
    let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().expect("4"));
    assert_eq!(f(268), 4.0);
    assert_eq!(f(272), 5.0);
    assert_eq!(f(284), 8.0);
    assert_eq!(f(300), 12.0);
    assert_eq!(f(316), 16.0);
    assert_eq!(f(384), 29.0);
    assert_eq!(f(392), 31.0);
    assert_eq!(f(400), 33.0);
    assert_eq!(f(408), 35.0);
    assert_eq!(f(416), 37.0);
    assert_eq!(f(420), 38.0, "min_px sits in the old padding");
    assert!(b[424..].iter().all(|v| *v == 0), "tail padding zero");
    assert_eq!(SPRAY_VIEW_SIZE, 432);

    let land = SprayLandingFrame { window: [1.0, 2.0, 9.0], time: 3.0, ring_capacity: RINGS };
    let b = land.to_bytes();
    assert_eq!(b.len(), 32);
    assert_eq!(f32::from_le_bytes(b[12..16].try_into().expect("4")), 3.0);
    assert_eq!(u32::from_le_bytes(b[16..20].try_into().expect("4")), RINGS);
    assert_eq!(SPRAY_LANDING_FRAME_SIZE, 32);

    let table = phase_table(sf_shore::tunables::SPRAY_PHASE_RAYS.default_value() as usize);
    assert_eq!(table.len(), PHASE_SIZE * 4);
    let mut max = 0.0f32;
    for px in table.as_chunks::<4>().0 {
        assert!(px.iter().all(|v| v.is_finite() && *v >= 0.0), "phase table finite and non-negative: {px:?}");
        assert_eq!(px[3], 1.0);
        max = max.max(px[0]).max(px[1]).max(px[2]);
    }
    assert!(max > 0.5, "the phase table has a bright rainbow peak: {max}");
    assert_eq!((LANDING_SIZE, CAPACITY, GRID, RINGS, SPECKS), (2048, 49152, 256, 3072, 5120));
    assert_eq!(Splashes::new(10.0).order_count, 0);
}

fn compiled(label: &str, module: &str) -> String {
    crate::shader_tests::compile(module, &[]).unwrap_or_else(|e| panic!("{label} links: {e}"))
}

fn module(device: &wgpu::Device, label: &str, module: &str) -> wgpu::ShaderModule {
    let wgsl = compiled(label, module);
    device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) })
}

fn raw_layout(device: &wgpu::Device, desc: &bevy_render::render_resource::BindGroupLayoutDescriptor) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &desc.entries })
}

fn compute(device: &wgpu::Device, module: &wgpu::ShaderModule, entry: &str, layout: &wgpu::BindGroupLayout) -> wgpu::ComputePipeline {
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(entry), bind_group_layouts: &[Some(layout)], immediate_size: 0 });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: Some(&pl), module, entry_point: Some(entry), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None })
}

#[allow(clippy::too_many_arguments)]
fn render(device: &wgpu::Device, module: &wgpu::ShaderModule, label: &str, vs: &str, fs: &str, layout: &wgpu::BindGroupLayout, topology: wgpu::PrimitiveTopology, target: wgpu::ColorTargetState) -> wgpu::RenderPipeline {
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &[Some(layout)], immediate_size: 0 });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pl),
        vertex: wgpu::VertexState { module, entry_point: Some(vs), compilation_options: wgpu::PipelineCompilationOptions::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module, entry_point: Some(fs), compilation_options: wgpu::PipelineCompilationOptions::default(), targets: &[Some(target)] }),
        primitive: wgpu::PrimitiveState { topology, ..wgpu::PrimitiveState::default() },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

struct Rig {
    sim: crate::gpu_tests::Sim,
    spray: SprayGpu,
    begin: wgpu::ComputePipeline,
    move_: wgpu::ComputePipeline,
    emit: wgpu::ComputePipeline,
    surf: wgpu::ComputePipeline,
    finish: wgpu::ComputePipeline,
    ring: wgpu::RenderPipeline,
    speck: wgpu::RenderPipeline,
}

impl Rig {
    fn new(settings: ShoreSettings) -> Option<Self> {
        let mut sim = crate::gpu_tests::Sim::new(crate::gpu_tests::beach_setup(), settings)?;
        let (device, queue) = (sim.device.clone(), sim.queue.clone());
        let mut spray = SprayGpu::new(&device, &queue, sf_shore::tunables::SPRAY_PHASE_RAYS.default_value() as usize);
        let veil_module = module(&device, "spray.veil", "sf_shore_bevy::shaders::shore_spray_veil");
        let veil_make = compute(&device, &veil_module, "veil_make", &raw_layout(&device, &veil_make_layout()));
        let veil_shrink = compute(&device, &veil_module, "veil_shrink", &raw_layout(&device, &veil_shrink_layout()));
        let sim_module = module(&device, "spray.sim", "sf_shore_bevy::shaders::shore_spray_sim");
        let sim_l = raw_layout(&device, &sim_layout());
        let sim_args_l = raw_layout(&device, &sim_args_layout());
        let begin = compute(&device, &sim_module, "spray_begin", &sim_args_l);
        let move_ = compute(&device, &sim_module, "spray_move", &sim_l);
        let emit = compute(&device, &sim_module, "spray_emit", &sim_l);
        let surf = compute(&device, &sim_module, "spray_surf", &sim_l);
        let finish = compute(&device, &sim_module, "spray_finish", &sim_args_l);
        let landing_module = module(&device, "spray.landing", "sf_shore_bevy::shaders::shore_spray_landing");
        let landing_l = raw_layout(&device, &landing_layout());
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Max },
        };
        let mark_target = wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL };
        let ring = render(&device, &landing_module, "spray.ring", "spray_ring_vs", "spray_ring_fs", &landing_l, wgpu::PrimitiveTopology::TriangleStrip, mark_target.clone());
        let speck = render(&device, &landing_module, "spray.speck", "spray_speck_vs", "spray_speck_fs", &landing_l, wgpu::PrimitiveTopology::TriangleStrip, mark_target);
        // The draw layouts must build their raw layouts too (the render world compiles them through PipelineCache).
        let _ = raw_layout(&device, &copy_layout());
        let _ = raw_layout(&device, &drop_layout());
        let _ = raw_layout(&device, &sheet_layout());
        let _ = raw_layout(&device, &shade_layout());
        let _ = raw_layout(&device, &shadow_layout());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("spray.setup") });
        spray.encode_veil(&device, &mut encoder, &SprayVeilPipelines { make: &veil_make, shrink: &veil_shrink });
        queue.submit([encoder.finish()]);
        // The first solver step is the reset frame; surf's textures come from step().
        let _ = &mut sim;
        Some(Self { sim, spray, begin, move_, emit, surf, finish, ring, speck })
    }

    /// One frame: solver + surf (as `Sim::step`), then the spray's sim and landing pass in a second encoder.
    #[allow(clippy::too_many_arguments)]
    fn frame(&mut self, dt: f32, time: f32, eye: [f32; 3], forward: [f32; 3], wind: [f32; 2], readback: &wgpu::Buffer) -> [u32; 4] {
        let Self { sim, spray, begin, move_, emit, surf, finish, ring, speck } = self;
        sim.step();
        let device = &sim.device;
        let queue = &sim.queue;
        let solver = &sim.solver;
        let rr = solver.roller_read_index();
        let inputs = SprayInputs {
            dt,
            time,
            eye,
            forward,
            wind,
            domain: DOMAIN,
            surface: &solver.surface_levels[0],
            flow: &solver.flow_view,
            slope: &solver.slope_view,
            rollers: &solver.roller_views[rr],
            solids: &solver.solids_view,
            sand_height: &solver.sand_view,
            sand_state: None,
        };
        let compute_pipes = SprayComputePipelines { begin, move_, emit, surf, finish };
        let landing_pipes = SprayLandingPipelines { ring, speck };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("spray.frame") });
        spray.encode_sim(device, queue, &mut encoder, &compute_pipes, &landing_pipes, &inputs, Some(readback));
        queue.submit([encoder.finish()]);
        read_u32s(device, queue, readback, 4).try_into().expect("4 words")
    }

    /// The particles of the buffer the last step wrote, `n` of them, as their twelve u32 words
    /// (`SprayParticle`: pos, radius, vel, age, axis, stretch, life, tag; `common.wgsl:20-37`).
    fn read_particles(&self, n: u32) -> Vec<[u32; 12]> {
        let raw = read_u32s(&self.sim.device, &self.sim.queue, &self.spray.pool[self.spray.flip], (n.min(CAPACITY) * 12) as usize);
        raw.as_chunks::<12>().0.to_vec()
    }
}

/// The float fields of a particle word row: position (0..3), radius (3), velocity (4..7), age (7), life (10).
fn particle_floats(p: &[u32; 12]) -> [f32; 8] {
    [f32::from_bits(p[0]), f32::from_bits(p[1]), f32::from_bits(p[2]), f32::from_bits(p[3]), f32::from_bits(p[4]), f32::from_bits(p[5]), f32::from_bits(p[6]), f32::from_bits(p[10])]
}

fn read_u32s(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer, words: usize) -> Vec<u32> {
    let bytes = (words * 4) as u64;
    let out = device.create_buffer(&wgpu::BufferDescriptor { label: Some("spray.read"), size: bytes, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &out, 0, bytes);
    queue.submit([encoder.finish()]);
    out.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = out.get_mapped_range(..).expect("mapped");
    let mut v = Vec::with_capacity(words);
    for k in 0..words {
        v.push(u32::from_le_bytes(mapped[k * 4..k * 4 + 4].try_into().expect("4")));
    }
    drop(mapped);
    out.unmap();
    v
}

fn settings_with(swell: f32, ramp: f32) -> ShoreSettings {
    let mut store = Tunables::default();
    let mut settings = ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = f64::from(swell);
    settings.ramp = ramp;
    settings
}

/// Eye over the seaward half of the beach looking out to sea; its emission grid covers the waterline and the sea.
const EYE: [f32; 3] = [0.0, 2.5, 25.0];
/// Eye four metres from the splash of the picture test.
const NEAR: [f32; 3] = [0.0, 1.5, 8.0];
const FORWARD: [f32; 3] = [0.0, -0.2, -1.0];
const WIND: [f32; 2] = [1.6, 2.77];

fn readback_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some("spray.counts.read"), size: 16, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false })
}

#[test]
fn a_breaking_bore_makes_spray_and_particles_stay_finite() {
    // A full swell on the 128-cell test grid: its bore is steep enough for the front map at that spacing.
    let Some(mut rig) = Rig::new(settings_with(1.0, 0.0)) else { return };
    let readback = readback_buffer(&rig.sim.device);
    let dt = 1.0 / 30.0;
    let mut time = 0.0f32;
    let (mut emitted_frames, mut peak_next, mut peak_alive) = (0u32, 0u32, 0u32);
    let mut kinds = [false; 8];
    let mut checked_particles = 0usize;
    let mut peak_next_frame_particles: Vec<[u32; 12]> = Vec::new();
    for frame in 0..600 {
        time += dt;
        let counts = rig.frame(dt, time, EYE, FORWARD, WIND, &readback);
        let (next, rings, specks, current) = (counts[0], counts[1], counts[2], counts[3]);
        rig.spray.note_counts(next, rings, specks, current, time);
        peak_next = peak_next.max(next);
        peak_alive = peak_alive.max(current);
        if next > 0 {
            emitted_frames += 1;
            if next >= peak_next {
                peak_next_frame_particles = rig.read_particles(next);
            }
            let args = read_u32s(&rig.sim.device, &rig.sim.queue, &rig.spray.args, 16);
            assert_eq!(args[4], 4, "drop draw vertex count");
            assert!(args[5] <= CAPACITY, "drop draw instances within capacity: {}", args[5]);
            assert!(args[9] <= RINGS && args[13] <= SPECKS, "landing indirect counts within their rings");
            assert_eq!(args[5], next.min(CAPACITY), "draw args follow the counters");
        }
        if frame % 60 == 59 {
            assert!(rig.spray.counts_bounded(), "counters within capacity");
        }
    }
    assert!(peak_next > 0 && emitted_frames >= 2, "the breaking bore emits spray from the simulation: peak {peak_next}, frames {emitted_frames}");
    assert!(peak_alive > 0, "particles survive between frames");
    checked_particles = checked_particles.max(peak_next_frame_particles.len());
    assert!(checked_particles > 0, "read particles on the peak frame");
    for (k, p) in peak_next_frame_particles.iter().enumerate() {
        let f = particle_floats(p);
        assert!(f.iter().all(|v| v.is_finite()), "particle {k} not finite: {p:?}");
        let (radius, life) = (f[3], f[7]);
        assert!(radius > 0.0 && radius < 2.0, "particle {k} radius {radius}");
        assert!(life > 0.0 && life < 6.0, "particle {k} life {life}");
        assert!(f[1].abs() < 200.0 && f[0].abs() < 1000.0 && f[2].abs() < 1000.0, "particle {k} position in the square: {p:?}");
        let kind = (p[11] & 7) as usize;
        assert!(kind <= 6, "known particle kind {kind}");
        kinds[kind] = true;
    }
}

#[test]
fn a_cpu_splash_emits_particles_sheets_and_lands_in_the_map() {
    // Still sea: only the ordered splash makes particles.
    let Some(mut rig) = Rig::new(settings_with(0.0, 0.0)) else { return };
    let readback = readback_buffer(&rig.sim.device);
    let dt = 1.0 / 60.0;
    // One reset frame so the surface texture holds the still water.
    let mut time = 0.0f32;
    time += dt;
    let counts = rig.frame(dt, time, [0.0, 2.5, 8.0], [0.0, -0.35, -1.0], WIND, &readback);
    assert_eq!(counts[0], 0, "still water makes no spray on its own");
    // A stone splash in the landing window, on wet sand a few metres ahead of the eye.
    let splash = SprayBurst::new(BurstKind::Splash, [0.0, 1.0, 4.0], [0.0, 0.7, -0.7], 3.0, 0.5, 800.0, 0.0021, 0.075);
    rig.spray.splashes.add(splash);
    let (mut total_ordered, mut sheets_seen, mut rings_seen, mut kinds_seen) = (0u32, 0usize, 0u32, [false; 8]);
    let mut peak_checked = Vec::new();
    for _ in 0..120 {
        time += dt;
        let counts = rig.frame(dt, time, [0.0, 2.5, 8.0], [0.0, -0.35, -1.0], WIND, &readback);
        rig.spray.note_counts(counts[0], counts[1], counts[2], counts[3], time);
        total_ordered += rig.spray.splashes.total;
        sheets_seen = sheets_seen.max(rig.spray.splashes.sheet_count);
        rings_seen = rings_seen.max(counts[1]);
        if counts[0] > 0 && peak_checked.is_empty() {
            peak_checked = rig.read_particles(counts[0]);
        }
    }
    assert!(total_ordered > 0, "the splash ordered particles");
    assert!(sheets_seen > 0, "the crown sheet was drawn");
    assert!(!peak_checked.is_empty(), "the splash emitted particles");
    for (k, p) in peak_checked.iter().enumerate() {
        let f = particle_floats(p);
        assert!(f.iter().all(|v| v.is_finite()), "particle {k} not finite: {p:?}");
        let kind = (p[11] & 7) as usize;
        assert!(kind <= 6, "known kind {kind}");
        kinds_seen[kind] = true;
    }
    assert!(kinds_seen[0], "drops emitted");
    assert!(rings_seen > 0, "drops landing on the water left rings in the landing map: {rings_seen}");
}

/// The spray draws into the view's own part of the target: under an upscaler (DLSS) the main pass fills only a corner of
/// it. Before, the drops were laid over the whole target, a half larger and beside the waves that threw them (BG-560).
#[test]
fn the_spray_stays_in_an_upscalers_smaller_picture() {
    // Still sea: one splash a few metres in front of the eye.
    let Some(mut rig) = Rig::new(settings_with(0.0, 0.0)) else { return };
    let readback = readback_buffer(&rig.sim.device);
    let dt = 1.0 / 60.0;
    let frame = |rig: &mut Rig, k: u16| {
        let time = f32::from(k) * dt;
        let c = rig.frame(dt, time, NEAR, FORWARD, WIND, &readback);
        rig.spray.note_counts(c[0], c[1], c[2], c[3], time);
    };
    frame(&mut rig, 1);
    rig.spray.splashes.add(SprayBurst::new(BurstKind::Splash, [0.0, 1.0, 4.0], [0.0, 0.7, -0.7], 3.0, 0.5, 800.0, 0.0021, 0.075));
    for k in 2..60 {
        frame(&mut rig, k);
        if rig.spray.alive > 200 {
            break;
        }
    }
    assert!(rig.spray.alive > 200, "the splash is in the air: {}, {} ordered", rig.spray.alive, rig.spray.splashes.total);
    let (view, target) = ([320u32, 180u32], [480u32, 270u32]);
    let whole = rig.picture(view, view);
    let corner = rig.picture(view, target);
    let lit = |p: &[f32; 4]| p[0] + p[1] + p[2] > 1e-3;
    let drawn = whole.iter().filter(|p| lit(p)).count();
    assert!(drawn > 50, "the spray is in the picture: {drawn} pixels");
    for (k, p) in corner.iter().enumerate() {
        let (x, y) = (k as u32 % target[0], k as u32 / target[0]);
        if x < view[0] && y < view[1] {
            let q = whole[(y * view[0] + x) as usize];
            assert!((0..3).all(|c| (p[c] - q[c]).abs() < 0.02 * (1.0 + q[c].abs())), "({x}, {y}): {p:?}, alone {q:?}");
        } else {
            assert!(!lit(p), "({x}, {y}) lies outside the view's picture: {p:?}");
        }
    }
}

/// The light the spray is handed: the strongest light above the horizon as it arrives, the sky as an illuminance.
#[test]
fn the_spray_takes_the_light_that_arrives() {
    use bevy_math::Vec3;
    let (noon, below) = (Vec3::new(0.0, 0.8, 0.6), Vec3::new(0.6, -0.8, 0.0));
    let l = crate::render::spray_light(&[(Vec3::splat(20_000.0), noon), (Vec3::splat(90_000.0), below)], Vec3::splat(100.0), 0.25);
    assert_eq!((l.sun, l.illuminance), (noon, [2.0; 3]), "a sun below the horizon lights nothing");
    let sky = (100.0 * std::f32::consts::PI + 0.25 * 0.8 * 20_000.0) / 10_000.0;
    assert!((l.ambient[0] - sky).abs() < 1e-5, "{} against {sky}", l.ambient[0]);
    let dark = crate::render::spray_light(&[], Vec3::ZERO, 0.25);
    assert_eq!((dark.illuminance, dark.ambient), ([0.0; 3], [0.0; 3]), "no light, no glow");
}

impl Rig {
    /// The spray of the last frame over black, seen from [`NEAR`]: a view of `view` pixels in the corner of a `target`.
    fn picture(&mut self, view: [u32; 2], target: [u32; 2]) -> Vec<[f32; 4]> {
        let (device, queue) = (self.sim.device.clone(), self.sim.queue.clone());
        let over = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        let on = |format, blend| wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL };
        let half = wgpu::TextureFormat::Rgba16Float;
        let (strip, list) = (wgpu::PrimitiveTopology::TriangleStrip, wgpu::PrimitiveTopology::TriangleList);
        let copies = module(&device, "spray.copy", "sf_shore_bevy::shaders::shore_spray_copy");
        let drops = module(&device, "spray.drops", "sf_shore_bevy::shaders::shore_spray_drops");
        let copy = render(&device, &copies, "spray.copy", "spray_copy_vs", "spray_copy_fs", &raw_layout(&device, &copy_layout()), list, on(half, None));
        let drop = render(&device, &drops, "spray.drop", "spray_drop_vs", "spray_drop_fs", &raw_layout(&device, &drop_layout()), strip, on(half, Some(over)));
        let sheet = render(&device, &drops, "spray.sheet", "spray_sheet_vs", "spray_sheet_fs", &raw_layout(&device, &sheet_layout()), list, on(half, Some(over)));
        let shade = render(&device, &drops, "spray.shade", "spray_shade_vs", "spray_shade_fs", &raw_layout(&device, &shade_layout()), strip, on(wgpu::TextureFormat::R8Unorm, None));
        let shadow = render(&device, &drops, "spray.shadow", "spray_shadow_vs", "spray_shadow_fs", &raw_layout(&device, &shadow_layout()), list, on(half, None));
        let make = |label, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: target[0], height: target[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        // Both start as zeros: black, and nothing in front (reversed depth).
        let color = make("picture", half, wgpu::TextureUsages::COPY_SRC);
        let depth = make("depth", wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::empty());
        let (color_view, depth_view) = (color.create_view(&wgpu::TextureViewDescriptor::default()), depth.create_view(&wgpu::TextureViewDescriptor::default()));
        let eye = bevy_math::Vec3::from(NEAR);
        let clip_from_view = glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, view[0] as f32 / view[1] as f32, 0.1);
        let camera = SprayCamera {
            view_proj: clip_from_view * glam::camera::rh::view::look_to_mat4(eye, bevy_math::Vec3::from(FORWARD).normalize(), bevy_math::Vec3::Y),
            position: eye,
            world_from_local: bevy_math::Mat4::IDENTITY,
        };
        let light = SprayLight { sun: bevy_math::Vec3::new(0.0, 0.8, 0.6), illuminance: [5.0; 3], ambient: [1.0; 3], ground: None };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("spray.picture") });
        let targets = SprayTargets {
            color_view: &color_view,
            color_format: half,
            width: view[0],
            height: view[1],
            depth_scene_view: &depth_view,
            depth_water_view: &depth_view,
            scene_offset: [0, 0],
            surface_view: &self.sim.solver.surface_levels[0],
            sand_view: &self.sim.solver.sand_view,
        };
        let pipes = SprayDrawPipelines { copy: &copy, drop: &drop, sheet: &sheet, shade: &shade, shadow: &shadow };
        self.spray.encode_draw(&device, &queue, &mut encoder, &targets, &camera, &light, &pipes);
        let row = (target[0] * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let out = device.create_buffer(&wgpu::BufferDescriptor { label: Some("picture.read"), size: u64::from(row * target[1]), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        encoder.copy_texture_to_buffer(
            color.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &out, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
            color.size(),
        );
        queue.submit([encoder.finish()]);
        let words = read_u32s(&device, &queue, &out, (row * target[1] / 4) as usize);
        let f16 = |h: u32| {
            let (e, m) = ((h >> 10) & 31, (h & 1023) as f32);
            let v = if e == 0 { m * (-24f32).exp2() } else { (1.0 + m / 1024.0) * (e as f32 - 15.0).exp2() };
            if h & 0x8000 == 0 { v } else { -v }
        };
        let at = |x: u32, y: u32| (y * row / 4 + x * 2) as usize;
        (0..target[1])
            .flat_map(|y| (0..target[0]).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (a, b) = (words[at(x, y)], words[at(x, y) + 1]);
                [f16(a & 0xffff), f16(a >> 16), f16(b & 0xffff), f16(b >> 16)]
            })
            .collect()
    }
}

impl SprayGpu {
    /// No counter exceeds the pool or the landing rings, checked after a step.
    fn counts_bounded(&self) -> bool {
        self.alive <= self.capacity && self.splashes.total <= self.splashes_limit()
    }
    fn splashes_limit(&self) -> u32 {
        (self.capacity >> 1).min(12_000)
    }
}
