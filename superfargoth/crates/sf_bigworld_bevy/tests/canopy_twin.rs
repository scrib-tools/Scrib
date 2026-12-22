//! Runs `canopy_math.wesl` on the GPU (headless wgpu compute) and checks its CPU twin `sf_bigworld::canopy_math`
//! against it, function by function. Uses the default adapter, or the software fallback if there is none; skips with a
//! loud message when neither exists.

use std::borrow::Cow;

use sf_bigworld::canopy_math as cpu;
use wgpu::util::DeviceExt;

const MATH: &str = include_str!("../src/shaders/canopy_math.wesl");

/// Numbers a point feeds in (three `vec4`) and gets out (three `vec4`: nine functions, the rest 0).
const LANES: usize = 12;
/// The output that must agree to the bit: both sides must keep the same trees.
const RANK: usize = 8;

const HARNESS: &str = r"
struct Point { a: vec4<f32>, b: vec4<f32>, c: vec4<f32> }
@group(0) @binding(0) var<storage, read> points: array<Point>;
@group(0) @binding(1) var<storage, read_write> out: array<Point>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) {
        return;
    }
    let p = points[id.x];
    let cover = p.a.x;
    let slant = p.a.y;
    let keep = p.a.z;
    let rho = p.a.w * 4.0;
    let tau = canopy_tau(cover);
    out[id.x].a = vec4<f32>(
        canopy_keep(p.b.x * 4000.0, 1000.0, 1000.0 + p.a.w * 2000.0),
        canopy_footprint_weight(u32(p.b.y * 5.0), 5u, exp2(p.b.z * 14.0 - 3.0), 32.0),
        canopy_edge_weight(p.b.x * 4000.0, 1888.0, p.b.y * 512.0),
        tau,
    );
    out[id.x].b = vec4<f32>(
        canopy_view_cover(tau, rho, slant * 2.0 - 1.0, keep),
        canopy_mask(p.b.w, cover, p.b.z * 8.0),
        canopy_light(tau, p.b.y * 1.2 - 0.2, slant * 2.0 - 1.0, p.a.w, 0.35, p.b.x * 0.5),
        canopy_raise(p.b.w * 40.0 - 2.0, keep, 1.0 + p.a.w),
    );
    // A seed in the low half; what is above it must not matter.
    out[id.x].c = vec4<f32>(canopy_rank(u32(p.c.x) + (u32(p.c.y) << 16u)), 0.0, 0.0, 0.0);
}
";

/// The harness's `main` on the CPU, line for line.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0..=5 and a whole u16")]
#[allow(clippy::many_single_char_names, reason = "the harness's lanes")]
fn twin(p: &[f32; LANES]) -> [f32; LANES] {
    let [cover, slant, keep, w, x, y, z, h, seed, ..] = *p;
    let tau = cpu::tau(cover);
    [
        cpu::keep(x * 4000.0, 1000.0, 1000.0 + w * 2000.0),
        cpu::footprint_weight((y * 5.0) as u32, 5, (z * 14.0 - 3.0).exp2(), 32.0),
        cpu::edge_weight(x * 4000.0, 1888.0, y * 512.0),
        tau,
        cpu::view_cover(tau, w * 4.0, slant * 2.0 - 1.0, keep),
        cpu::mask(h, cover, z * 8.0),
        cpu::light(tau, y * 1.2 - 0.2, slant * 2.0 - 1.0, w, 0.35, x * 0.5),
        cpu::raise(h * 40.0 - 2.0, keep, 1.0 + w),
        cpu::rank(seed as u16),
        0.0,
        0.0,
        0.0,
    ]
}

/// A scatter over the unit cube of the first eight inputs, and its corners; then a seed (every one comes up) and what
/// stands above it in its word.
fn points() -> Vec<[f32; LANES]> {
    let steps = [0.618_034_f32, 0.754_878, 0.569_840, 0.412_454, 0.324_718, 0.819_173, 0.671_044, 0.549_700];
    let scatter = (0..=u16::MAX).map(|i| steps.map(|s| (f32::from(i % 4096) * s).fract()));
    let corners = (0..256_u16).map(|i| std::array::from_fn(|b| f32::from((i >> b) & 1)));
    let seeds = (0..=u16::MAX).cycle();
    let point = |(p, seed): ([f32; 8], u16)| {
        std::array::from_fn(|i| p.get(i).copied().unwrap_or(match i {
            RANK => f32::from(seed),
            9 => f32::from(seed % 977),
            _ => 0.0,
        }))
    };
    scatter.chain(corners).zip(seeds).map(point).collect()
}

fn adapter(instance: &wgpu::Instance) -> Option<wgpu::Adapter> {
    [false, true].into_iter().find_map(|fallback| {
        let options = wgpu::RequestAdapterOptions { force_fallback_adapter: fallback, ..wgpu::RequestAdapterOptions::default() };
        futures_lite::future::block_on(instance.request_adapter(&options)).ok()
    })
}

/// `main` over `points` on the device; `None` without an adapter.
fn run_gpu(points: &[[f32; LANES]]) -> Option<Vec<[f32; LANES]>> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = adapter(&instance)?;
    eprintln!("canopy twin on {:?}", adapter.get_info().name);
    let (device, queue) =
        futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("canopy twin"),
        source: wgpu::ShaderSource::Wgsl(Cow::Owned(format!("{MATH}\n{HARNESS}"))),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("canopy twin"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let bytes: Vec<u8> = points.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    let size = bytes.len() as u64;
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("points"),
        contents: &bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let buffer = |label, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
    let out = buffer("out", wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let read = buffer("read", wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: input.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(u32::try_from(points.len().div_ceil(64)).expect("few"), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    queue.submit([encoder.finish()]);
    read.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let bytes = read.get_mapped_range(..).expect("mapped");
    let floats: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
    Some(floats.as_chunks::<LANES>().0.to_vec())
}

#[test]
fn the_cpu_twin_agrees_with_the_shader() {
    let points = points();
    let Some(gpu) = run_gpu(&points) else {
        eprintln!("SKIPPED: no GPU adapter, not even a software one: canopy_math.wesl was NOT checked against its CPU twin");
        return;
    };
    assert_eq!(gpu.len(), points.len());
    let names = ["keep", "footprint_weight", "edge_weight", "tau", "view_cover", "mask", "light", "raise", "rank", "-", "-", "-"];
    let mut worst = [0.0_f32; LANES];
    for (p, gpu) in points.iter().zip(&gpu) {
        let cpu = twin(p);
        for lane in 0..LANES {
            let off = (cpu[lane] - gpu[lane]).abs() / cpu[lane].abs().max(1.0);
            assert!(off < if lane == RANK { f32::MIN_POSITIVE } else { 2e-3 }, "{}: cpu {} gpu {} at {p:?}", names[lane], cpu[lane], gpu[lane]);
            worst[lane] = worst[lane].max(off);
        }
    }
    eprintln!("worst differences: {:?}", names.iter().zip(worst).collect::<Vec<_>>());
}
