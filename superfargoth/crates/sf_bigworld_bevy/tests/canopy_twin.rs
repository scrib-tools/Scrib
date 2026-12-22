//! Runs the pure shader files on the GPU (headless wgpu compute) and checks their CPU twins against them, function by
//! function: `canopy_math.wesl` (`sf_bigworld::canopy_math`), `packed_instance.wesl` (`sf_bigworld::PackedTile`) and
//! `sf_lod_bevy`'s `octa.wesl` (`sf_lod::octa`). Uses the default adapter, or the software fallback if there is none; skips with a
//! loud message when neither exists.

use std::borrow::Cow;

use bevy::math::{Mat3, Quat, Vec3};
use sf_bigworld::{Instance, PackedInstance, PackedTile, TileKey, canopy_math as cpu};
use sf_lod::octa::{self, OctaMode};
use wgpu::util::DeviceExt;

const MATH: &str = include_str!("../src/shaders/canopy_math.wesl");
const PACKED: &str = include_str!("../src/shaders/packed_instance.wesl");
const OCTA: &str = include_str!("../../sf_lod_bevy/src/shaders/octa.wesl");

/// Numbers a point feeds in (three `vec4`) and gets out (three `vec4`: ten functions, the rest 0).
const LANES: usize = 12;
/// The output that must agree to the bit: both sides must keep the same trees.
const RANK: usize = 8;
/// A whole number of sixteenths, rounded: an input within f32 noise of a half may round to the next one on another device.
const LEVEL: usize = 9;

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
    out[id.x].c = vec4<f32>(canopy_rank(u32(p.c.x) + (u32(p.c.y) << 16u)), f32(canopy_fade_in_level(p.b.x * 400.0, p.a.w * 300.0, p.b.y * 0.5, p.b.z * 16.0)), 0.0, 0.0);
}
";

/// The harness's `main` on the CPU, line for line.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0..=5, a whole u16 and -16..=0")]
#[allow(clippy::cast_precision_loss, reason = "-16..=0")]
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
        cpu::fade_in_level(x * 400.0, w * 300.0, y * 0.5, z * 16.0) as f32,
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

/// `main` of `source` over the elements of `points` (binding 0), 64 an invocation group, on the device; what it left in
/// `out` (binding 1, `out_bytes` long). `None` without an adapter.
fn run_gpu(source: &str, points: &[u8], count: usize, out_bytes: usize) -> Option<Vec<u32>> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = adapter(&instance)?;
    eprintln!("twin on {:?}", adapter.get_info().name);
    let (device, queue) =
        futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("twin"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(source)),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("twin"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("points"),
        contents: points,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let size = out_bytes as u64;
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
        pass.dispatch_workgroups(u32::try_from(count.div_ceil(64)).expect("few"), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    queue.submit([encoder.finish()]);
    read.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let bytes = read.get_mapped_range(..).expect("mapped");
    Some(bytes.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect())
}

/// [`run_gpu`] with `N` numbers out per point.
fn run_floats<const N: usize>(source: &str, points: &[u8], count: usize) -> Option<Vec<[f32; N]>> {
    let words = run_gpu(source, points, count, count * N * 4);
    if words.is_none() {
        eprintln!("SKIPPED: no GPU adapter, not even a software one: a shader was NOT checked against its CPU twin");
    }
    Some(words?.as_chunks::<N>().0.iter().map(|w| w.map(f32::from_bits)).collect())
}

fn le_bytes(floats: &[f32]) -> Vec<u8> {
    floats.iter().flat_map(|v| v.to_le_bytes()).collect()
}

#[test]
fn the_cpu_twin_agrees_with_the_shader() {
    let points = points();
    let Some(gpu) = run_floats::<LANES>(&format!("{MATH}\n{HARNESS}"), &le_bytes(points.as_flattened()), points.len()) else { return };
    assert_eq!(gpu.len(), points.len());
    let names = ["keep", "footprint_weight", "edge_weight", "tau", "view_cover", "mask", "light", "raise", "rank", "fade_in_level", "-", "-"];
    let mut worst = [0.0_f32; LANES];
    for (p, gpu) in points.iter().zip(&gpu) {
        let cpu = twin(p);
        for lane in 0..LANES {
            let off = (cpu[lane] - gpu[lane]).abs() / cpu[lane].abs().max(1.0);
            let most = match lane {
                RANK => 0.0,
                LEVEL => 1.0 / cpu[lane].abs().max(1.0),
                _ => 2e-3,
            };
            assert!(off <= most, "{}: cpu {} gpu {} at {p:?}", names[lane], cpu[lane], gpu[lane]);
            worst[lane] = worst[lane].max(off);
        }
    }
    eprintln!("worst differences: {:?}", names.iter().zip(worst).collect::<Vec<_>>());
}

const PACKED_HARNESS: &str = r"
struct Out { a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, d: vec4<f32> }
@group(0) @binding(0) var<storage, read> points: array<vec4<u32>>;
@group(0) @binding(1) var<storage, read_write> out: array<Out>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) {
        return;
    }
    let i = unpack_instance(points[id.x], 256.0, -140.0, 90.0);
    let turn = tree_turn(i.up, i.yaw);
    let v = turned(turn, vec3<f32>(1.0, 2.0, 3.0));
    out[id.x].a = vec4<f32>(i.pos, i.yaw);
    out[id.x].b = vec4<f32>(i.up, i.scale);
    out[id.x].c = vec4<f32>(v, distance(turned_back(turn, v), vec3<f32>(1.0, 2.0, 3.0)));
    out[id.x].d = vec4<f32>(f32(i.species), f32(i.seed), f32(i.flags), 0.0);
}
";

/// A tree comes out of its 16 bytes on the GPU as on the CPU, and stands turned as a near tree's mesh does.
#[test]
#[allow(clippy::float_cmp, reason = "whole numbers")]
fn an_instance_unpacks_and_turns_as_on_the_cpu() {
    // Scattered words, then every up axis at every yaw step of 16.
    let mut words: Vec<[u32; 4]> = (0..20_000_u32).map(|i| [1, 2, 3, 4].map(|k: u32| (i * 4 + k).wrapping_mul(0x9e37_79b1).rotate_left(13).wrapping_mul(0x85eb_ca6b))).collect();
    for up in 0..=u16::MAX {
        words.push([0, u32::from(up % 16) << 20, 0, u32::from(up) << 16]);
    }
    words.push([u32::MAX, u32::MAX, u32::MAX, 0x7f7f_ffff]);
    words.push([0, 0, 0, 0x7f7f_0000]);
    // The two ends of the heights make the header the harness has.
    let ends = [-140.0_f32, 90.0].map(|y| Instance { pos: [0.0, y, 0.0], yaw: 0.0, scale: 1.0, up: [0.0, 1.0, 0.0], species: 0, seed: 0, flags: 0 });
    let mut tile = PackedTile::pack(TileKey::new(0, 0), 256.0, &ends);
    tile.instances = words.into_iter().map(PackedInstance).collect();
    let mut bytes = Vec::new();
    tile.write_le_bytes(&mut bytes);
    let Some(gpu) = run_floats::<16>(&format!("{PACKED}\n{PACKED_HARNESS}"), &bytes, tile.instances.len()) else { return };

    let mut worst = [0.0_f32; 6];
    for (i, g) in gpu.iter().enumerate() {
        let c = tile.unpack(i, 256.0);
        assert_eq!([g[12], g[13], g[14]], [c.species, c.seed, c.flags].map(f32::from), "tree {i}");
        let up = Vec3::from(c.up);
        // The one axis with no shortest way there, and what rounds to it: upside down.
        let turn = if up.y < -0.999 { None } else { Some(Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(c.yaw)) };
        let at = |k: usize| Vec3::new(g[k], g[k + 1], g[k + 2]);
        let off = [
            at(0).distance(Vec3::from(c.pos)),
            (g[3] - c.yaw).abs(),
            at(4).distance(up),
            (g[7] / c.scale - 1.0).abs(),
            turn.map_or(0.0, |t| at(8).distance(t * Vec3::new(1.0, 2.0, 3.0))),
            turn.map_or(0.0, |_| g[11]),
        ];
        for (w, o) in worst.iter_mut().zip(off) {
            *w = w.max(o);
        }
    }
    println!("worst: place, yaw, up, scale, a turned point, and back: {worst:?}");
    // The steps the format itself takes: 3.9 mm, 1.4 degrees, 1/127, 1.1 %. A hundredth of a step is nothing; f32 at 256 m
    // resolves 0.03 mm, a point 3.7 m out turned by sines a device may take to 2^-11 (WGSL) moves by 4 mm.
    let most = [1e-4, 2.4e-4, 8e-5, 1.1e-4, 4e-3, 4e-3];
    assert!(worst.iter().zip(most).all(|(w, m)| *w <= m), "{worst:?} against {most:?}");
}

const OCTA_HARNESS: &str = r"
struct Out { dir: vec4<f32>, right: vec4<f32>, up: vec4<f32>, weights: vec4<f32>, ij: vec4<f32>, c: vec4<f32> }
@group(0) @binding(0) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<Out>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) {
        return;
    }
    let p = points[id.x];
    let mode = u32(p.w);
    let blend = blend_frames(mode, 16u, p.xyz);
    let dir = frame_dir(mode, 16u, blend.a);
    let basis = frame_basis(dir);
    out[id.x].dir = vec4<f32>(dir, 0.0);
    out[id.x].right = vec4<f32>(basis[0], 0.0);
    out[id.x].up = vec4<f32>(basis[1], 0.0);
    out[id.x].weights = vec4<f32>(blend.weights, 0.0);
    out[id.x].ij = vec4<f32>(vec2<f32>(blend.a), vec2<f32>(blend.b));
    // The middle of the picture taken from exactly this side is the model's middle.
    out[id.x].c = vec4<f32>(vec2<f32>(blend.c), frame_uv(mode, 16u, blend.a, vec3<f32>(0.0), dir));
}
";

/// The GPU blends the pictures the capture took, by the capture's own directions.
#[test]
#[allow(clippy::cast_precision_loss, reason = "a few thousand points, frame numbers below 16")]
#[allow(clippy::float_cmp, reason = "whole numbers")]
fn an_atlas_is_read_the_way_it_was_captured() {
    let mut points = Vec::new();
    for mode in [0.0, 1.0] {
        for i in 0..4000 {
            // A spiral over the sphere (the hemisphere's mapping takes a view from below to the horizon).
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / 4000.0;
            let (s, c) = (i as f32 * 2.399_963).sin_cos();
            let out = (1.0 - y * y).sqrt();
            points.push([c * out, y, s * out, mode]);
        }
    }
    let Some(gpu) = run_floats::<24>(&format!("{OCTA}\n{OCTA_HARNESS}"), &le_bytes(points.as_flattened()), points.len()) else { return };
    let (mut worst, mut other) = ([0.0_f32; 3], 0);
    for (p, g) in points.iter().zip(&gpu) {
        let mode = if p[3] > 0.5 { OctaMode::Full } else { OctaMode::Hemi };
        let cpu = octa::blend_frames(mode, 16, Vec3::new(p[0], p[1], p[2]));
        // Weight per frame: on a cell's border the two sides may name another corner, with weight 0.
        let ij = [[g[16], g[17]], [g[18], g[19]], [g[20], g[21]]];
        let weight = |f: [u32; 2]| ij.iter().zip(&g[12..15]).filter(|(at, _)| **at == f.map(|v| v as f32)).map(|(_, w)| *w).sum::<f32>();
        for (frame, w) in cpu {
            worst[0] = worst[0].max((weight(frame) - w).abs());
        }
        worst[2] = worst[2].max((g[22] - 0.5).abs().max((g[23] - 0.5).abs()));
        if ij[0] != cpu[0].0.map(|v| v as f32) {
            other += 1;
            continue;
        }
        let dir = octa::frame_dir(mode, 16, cpu[0].0[0], cpu[0].0[1]);
        let (right, up, _) = octa::frame_basis(dir);
        let gpu = Mat3::from_cols(Vec3::new(g[4], g[5], g[6]), Vec3::new(g[8], g[9], g[10]), Vec3::new(g[0], g[1], g[2]));
        for (a, b) in [(gpu.x_axis, right), (gpu.y_axis, up), (gpu.z_axis, dir)] {
            worst[1] = worst[1].max(a.distance(b));
        }
    }
    println!("worst: weight, frame axes, middle: {worst:?}; {other} of {} on another cell of a border", points.len());
    // f32 noise of a grid coordinate up to 15 is 1e-6 a step, over some ten steps; a texel of a 64 px frame is 0.016.
    assert!(worst.iter().all(|w| *w < 1e-4), "{worst:?}");
    assert!(other < points.len() / 100, "{other}");
}
