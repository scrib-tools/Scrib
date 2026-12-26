//! Runs `sf_cloth.wesl` on the GPU (headless wgpu compute) and checks the CPU twin against it (cloth.md "The bend").
//!
//! Uses the default adapter, or the software fallback if there is none; skips with a message when neither exists. Like
//! `sf_wind/tests/wgsl_twin.rs`.

use std::borrow::Cow;

use glam::{Vec3, Vec4};
use sf_cloth::{BendSettings, ClothAir, ClothFrame, ClothKind, ClothParams, Edge, Held, WESL, surface};
use wgpu::util::DeviceExt;

/// A question: cloth coordinates (3) and seed, wind and strength, time and the frame's yaw and lean.
type Ask = [Vec4; 3];

const HARNESS: &str = r"
@group(0) @binding(0) var<uniform> params: ClothParams;
@group(0) @binding(1) var<storage, read> asks: array<array<vec4<f32>, 6>>;
@group(0) @binding(2) var<storage, read_write> out: array<ClothPoint>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&asks) {
        return;
    }
    let ask = asks[id.x];
    let frame = ClothFrame(ask[3].xyz, ask[4].xyz, ask[5].xyz);
    out[id.x] = cloth_surface(params, ask[0].xyz, frame, ClothAir(ask[1].xyz, ask[1].w, ask[2].x, ask[0].w));
}
";

fn adapter(instance: &wgpu::Instance) -> Option<wgpu::Adapter> {
    [false, true].into_iter().find_map(|fallback| {
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: fallback,
            compatible_surface: None,
            ..wgpu::RequestAdapterOptions::default()
        };
        futures_lite::future::block_on(instance.request_adapter(&options)).ok()
    })
}

fn bytes(values: impl IntoIterator<Item = Vec4>) -> Vec<u8> {
    values.into_iter().flat_map(|v| v.to_array()).flat_map(f32::to_le_bytes).collect()
}

fn frame(ask: &Ask) -> ClothFrame {
    let mut f = ClothFrame::upright(ask[2].y);
    let lean = glam::Quat::from_axis_angle(Vec3::new(0.6, 0.0, 0.8), ask[2].z);
    f.across = lean * f.across;
    f.down = lean * f.down;
    f.normal = lean * f.normal;
    f
}

/// The GPU's (position, normal) for each question.
fn run_gpu(device: &wgpu::Device, queue: &wgpu::Queue, params: &ClothParams, asks: &[Ask]) -> Vec<(Vec3, Vec3)> {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sf_cloth twin"),
        source: wgpu::ShaderSource::Wgsl(Cow::Owned(format!("{WESL}\n{HARNESS}"))),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("sf_cloth twin"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let init = |contents: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
    let params = init(&bytes(params.to_array().map(Vec4::from_array)), wgpu::BufferUsages::UNIFORM);
    let asked = init(
        &bytes(asks.iter().flat_map(|a| {
            let f = frame(a);
            [a[0], a[1], a[2], f.across.extend(0.0), f.down.extend(0.0), f.normal.extend(0.0)]
        })),
        wgpu::BufferUsages::STORAGE,
    );
    let size = (asks.len() * 32) as u64;
    let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let out = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: asked.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: out.as_entire_binding() },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(u32::try_from(asks.len()).unwrap().div_ceil(64), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    queue.submit([encoder.finish()]);
    read.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let bytes = read.get_mapped_range(..).expect("mapped");
    let floats: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
    floats.as_chunks::<8>().0.iter().map(|c| (Vec3::new(c[0], c[1], c[2]), Vec3::new(c[4], c[5], c[6]))).collect()
}

fn kind(edges: &[Edge], points: &[(f32, f32)], billow: f32) -> (ClothKind, (f32, f32)) {
    let held = Held { edges: edges.to_vec(), points: points.to_vec() };
    let kind = ClothKind {
        size_m: None,
        held,
        weight_kg_m2: 0.2,
        stiffness: 0.1,
        air_grip: 0.6,
        flutter_deg: 35.0,
        billow,
        light_through: 0.0,
        gaps: 0.0,
        glow: 0.0,
        glow_deg: 30.0,
        sheen: 0.0,
        sheen_roughness: 0.5,
        sheen_tint: 0.0,
        touch: false,
        wind_height_m: 5.0,
    };
    kind.check().unwrap();
    (kind, (1.8, 1.3))
}

/// A scatter over the cloth, winds from every side up to 30 m/s (some calm, some steep), the whole hour, frames turned and leaning.
fn scatter() -> Vec<Ask> {
    let mut asks = Vec::new();
    for i in 0..4096u16 {
        let of = |ratio: f32| (f32::from(i) * ratio).fract();
        let speed = if i % 16 == 0 { 0.0 } else { of(0.618_034).powi(2) * 30.0 };
        let (sin, cos) = (of(0.754_878) * 6.3).sin_cos();
        let steep = if i % 4 == 0 { of(0.33) - 0.5 } else { 0.0 };
        let strength = if i % 32 == 1 { 0.0 } else { 1.0 };
        asks.push([
            Vec4::new(of(0.569_84), of(0.430_16), of(0.71) * 0.06 - 0.03, of(0.324_72)),
            Vec4::new(speed * cos, speed * steep, speed * sin, strength),
            Vec4::new(of(0.819_17) * 3600.0, of(0.245_12) * 6.3, if i % 3 == 0 { of(0.51) - 0.5 } else { 0.0 }, 0.0),
        ]);
    }
    asks
}

#[test]
fn cpu_and_wgsl_twins_agree() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Some(adapter) = adapter(&instance) else {
        eprintln!("no wgpu adapter (not even a software fallback): cloth twin test skipped");
        return;
    };
    eprintln!("cloth twin on {:?}", adapter.get_info().name);
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let kinds = [
        kind(&[Edge::Left], &[], 0.0),
        kind(&[Edge::Right], &[], 0.0),
        kind(&[Edge::Top], &[], 0.0),
        kind(&[Edge::Left, Edge::Right, Edge::Bottom], &[], 0.08),
        kind(&[Edge::Top], &[(0.0, 1.0), (0.7, 0.9), (1.0, 1.0)], 0.1),
    ];
    let asks = scatter();
    for (kind, size) in &kinds {
        let params = ClothParams::new(kind, *size, &BendSettings::default());
        let gpu = run_gpu(&device, &queue, &params, &asks);
        let (mut place, mut turn, mut moved) = (0.0f32, 0.0f32, 0.0f32);
        for (ask, (position, normal)) in asks.iter().zip(&gpu) {
            let air = ClothAir { wind: ask[1].truncate(), strength: ask[1].w, time_s: ask[2].x, seed: ask[0].w };
            let f = frame(ask);
            let cpu = surface(&params, ask[0].truncate(), &f, &air);
            place = place.max((cpu.0 - position).length());
            turn = turn.max((cpu.1 - normal).length());
            moved = moved.max((position - (f.across * (ask[0].x * size.0) + f.down * (ask[0].y * size.1))).length());
        }
        eprintln!("{:?}: {} points, worst {place:e} m, normal {turn:e}, moved up to {moved} m", kind.held, asks.len());
        assert!(moved > 0.05, "the wind should move it");
        assert!(place < 2e-3, "CPU and WGSL twins differ by {place} m");
        assert!(turn < 2e-2, "their normals by {turn}");
    }
}
