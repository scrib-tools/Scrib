//! F1: one real GPU run of Swash's foam look-up bakes (`water_foam_bake.wesl`) on a small grid (128², 2 relax
//! steps, all 15 entry points) and of the look itself (`water_foam_swash.wesl` `foam_surface` + `foam_shade`) on the
//! baked maps: the maps are finite, ranked, non-degenerate and the look shows foam with finite, lit radiance.
//! Uses the crate's shared adapter or skips with a message.

#![allow(
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::similar_names,
    clippy::items_after_statements
)]

use std::borrow::Cow;

use wesl::syntax::{ModulePath, PathOrigin};

use crate::foam_swash::{BakeLayer, bake_params, dome_layer, lace_layer, raft_layer};
use crate::shader_tests::Files;

const SIZE: u32 = 128;

const LOOK_HARNESS: &str = "
import package::shaders::water_foam_swash::{FoamInput, FoamLight, foam_surface, foam_shade};

@group(0) @binding(0) var laceTex: texture_2d<f32>;
@group(0) @binding(1) var raftTex: texture_2d<f32>;
@group(0) @binding(2) var domeTex: texture_2d<f32>;
@group(0) @binding(3) var responseTex: texture_2d<f32>;
@group(0) @binding(4) var smp: sampler;
@group(0) @binding(5) var<storage, read_write> out: array<vec4<f32>>;

@compute @workgroup_size(1)
fn look() {
    var i: FoamInput;
    i.xz = vec2<f32>(0.3, 0.7);
    i.posA = i.xz;
    i.posB = i.xz + vec2<f32>(0.05, 0.0);
    i.jacA = mat2x2<f32>(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0));
    i.jacB = mat2x2<f32>(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0));
    i.weightB = 0.25;
    i.density = 1.3;
    i.densitySlope = vec2<f32>(0.0);
    i.roller = vec3<f32>(0.0);
    i.depth = 0.25;
    i.dx = vec2<f32>(0.0015, 0.0);
    i.dy = vec2<f32>(0.0, 0.0015);
    i.sun = normalize(vec3<f32>(0.35, 0.8, 0.45));
    i.view = normalize(vec3<f32>(0.0, 0.85, 0.5));
    i.time = 0.5;
    let froth = foam_surface(laceTex, raftTex, domeTex, responseTex, smp, i);
    let lit = foam_shade(froth, vec3<f32>(0.0, 1.0, 0.0), i.view, FoamLight(i.sun, vec3<f32>(1.0, 0.95, 0.9), vec3<f32>(0.2, 0.25, 0.3)));
    out[0] = vec4<f32>(lit.rgb, lit.a);
    out[1] = vec4<f32>(froth.coverage, froth.height, froth.thickness, f32(froth.white));
}
";

/// The shipped resolver plus the look harness as one more module of the crate.
struct Twin;

impl wesl::Resolver for Twin {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        if matches!(&path.origin, PathOrigin::Package(p) if p == "sf_water_bevy") && path.components == ["shaders", "foam_look_twin"] {
            return Ok(Cow::Borrowed(LOOK_HARNESS));
        }
        Files.resolve_source(path)
    }
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        Files.canonical_path(path)
    }
}

fn decode_f16(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = (h >> 10) & 0x1f;
    let mant = f32::from(h & 0x3ff);
    if exp == 0 {
        sign * (mant / 1024.0) * 2f32.powi(-14)
    } else if exp == 31 {
        if mant == 0.0 { sign * f32::INFINITY } else { f32::NAN }
    } else {
        sign * (1.0 + mant / 1024.0) * 2f32.powi(i32::from(exp) - 15)
    }
}

fn read_f32(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer, bytes: usize) -> Vec<u8> {
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("foam_bake_read"),
        size: bytes as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("foam_bake_read") });
    enc.copy_buffer_to_buffer(buffer, 0, &staging, 0, bytes as u64);
    queue.submit([enc.finish()]);
    let slice = staging.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let out = slice.get_mapped_range().expect("range").to_vec();
    staging.unmap();
    out
}

/// Bakes Swash's foam look-up maps on the GPU (small grid) and runs the look on them.
#[test]
fn the_swash_foam_maps_bake_and_the_look_shades_on_the_gpu() {
    let Some(adapter) = crate::foam_gpu_tests::adapter() else {
        eprintln!("no wgpu adapter; skipping the foam bake test");
        return;
    };
    let Ok((device, queue)) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())) else { return };
    let wgsl = {
        let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: false, ..Default::default() };
        let path = ModulePath { origin: PathOrigin::Package("sf_water_bevy".into()), components: vec!["shaders".into(), "water_foam_bake".into()] };
        wesl::compile(&path, &options, &Files).unwrap_or_else(|e| panic!("{}", e.diagnostic().render_plain())).to_string()
    };
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("foam_bake"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
    use wgpu::BindingType as BT;
    let buf_ty = |ty| BT::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
    let st = |format| BT::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format, view_dimension: wgpu::TextureViewDimension::D2 };
    let raw_tex = BT::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
    let vis = wgpu::ShaderStages::COMPUTE;
    let entries = [
        (0, buf_ty(wgpu::BufferBindingType::Uniform)),
        (1, buf_ty(wgpu::BufferBindingType::Storage { read_only: true })),
        (2, buf_ty(wgpu::BufferBindingType::Storage { read_only: false })),
        (3, raw_tex),
        (4, st(wgpu::TextureFormat::Rgba32Float)),
        (5, buf_ty(wgpu::BufferBindingType::Storage { read_only: false })),
        (6, buf_ty(wgpu::BufferBindingType::Storage { read_only: false })),
        (7, buf_ty(wgpu::BufferBindingType::Storage { read_only: true })),
        (8, st(wgpu::TextureFormat::Rgba16Float)),
        (9, st(wgpu::TextureFormat::Rgba8Unorm)),
        (10, buf_ty(wgpu::BufferBindingType::Storage { read_only: false })),
        (11, buf_ty(wgpu::BufferBindingType::Storage { read_only: true })),
    ];
    let le: Vec<wgpu::BindGroupLayoutEntry> = entries.iter().map(|&(binding, ty)| wgpu::BindGroupLayoutEntry { binding, visibility: vis, ty, count: None }).collect();
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("foam_bake"), entries: &le });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("foam_bake"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
    let names = [
        "seed", "relax", "separate", "raster_raft", "finish_raft", "raster_dome", "raster_lace", "histogram", "cumulate", "rank_lace",
        "finish_lace", "mip8", "mip16", "respond", "respond_table",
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
    let tex = |size: u32, height: u32, format, mips: u32| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("foam_map"),
            size: wgpu::Extent3d { width: size, height, depth_or_array_layers: 1 },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let full = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let mip = |t: &wgpu::Texture, m: u32| t.create_view(&wgpu::TextureViewDescriptor { base_mip_level: m, mip_level_count: Some(1), ..Default::default() });
    let raft = tex(SIZE, SIZE, wgpu::TextureFormat::Rgba8Unorm, 2);
    let lace = tex(SIZE, SIZE, wgpu::TextureFormat::Rgba16Float, 2);
    let dome = tex(SIZE, SIZE, wgpu::TextureFormat::Rgba16Float, 2);
    let response = tex(64, 16, wgpu::TextureFormat::Rgba16Float, 1);
    let raw_raft = full(&tex(SIZE, SIZE, wgpu::TextureFormat::Rgba32Float, 1));
    let raw_lace = full(&tex(SIZE, SIZE, wgpu::TextureFormat::Rgba32Float, 1));
    let raw_ranked = full(&tex(SIZE, SIZE, wgpu::TextureFormat::Rgba32Float, 1));
    let d_raw = full(&tex(1, 1, wgpu::TextureFormat::Rgba32Float, 1));
    let d_rawout = full(&tex(1, 1, wgpu::TextureFormat::Rgba32Float, 1));
    let d16 = full(&tex(1, 1, wgpu::TextureFormat::Rgba16Float, 1));
    let d8 = full(&tex(1, 1, wgpu::TextureFormat::Rgba8Unorm, 1));
    let layer = |mut l: BakeLayer, grid: u32| {
        l.grid = grid;
        l.size = SIZE;
        l
    };
    let layers = [layer(raft_layer(), 16), layer(dome_layer(), 12), layer(lace_layer(), 12)];
    let params: Vec<wgpu::Buffer> = layers
        .iter()
        .map(|l| {
            let b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("foam_bake_params"), size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            queue.write_buffer(&b, 0, &bake_params(l));
            b
        })
        .collect();
    let storage = |bytes: u64| device.create_buffer(&wgpu::BufferDescriptor { label: Some("foam_bake_buf"), size: bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let discs = |grid: u32| [storage(u64::from(grid) * u64::from(grid) * 16), storage(u64::from(grid) * u64::from(grid) * 16)];
    let [raft_da, raft_db] = discs(16);
    let [dome_da, dome_db] = discs(12);
    let [lace_da, lace_db] = discs(12);
    let [bins_raft, bins_lace] = [storage(4096 * 4), storage(4096 * 4)];
    let [cdf_raft, cdf_lace] = [storage(4097 * 4), storage(4097 * 4)];
    let curve = storage(64 * 64 * 16);
    let dummy = storage(16);
    let dummy_bufs: Vec<wgpu::Buffer> = (0..5).map(|_| storage(16)).collect();
    fn pick<'a>(b: &'a wgpu::Buffer, dummy: &'a wgpu::Buffer, bufs: &'a [wgpu::Buffer], slot: usize) -> &'a wgpu::Buffer {
        if std::ptr::eq(b, dummy) { &bufs[slot] } else { b }
    }
    let zero = vec![0u8; 4096 * 4];
    for b in [&bins_raft, &bins_lace] {
        queue.write_buffer(b, 0, &zero);
    }
    fn tv(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::TextureView(v)
    }
    let group = |p: &wgpu::Buffer, din: &wgpu::Buffer, dout: &wgpu::Buffer, raw: &wgpu::TextureView, raw_out: &wgpu::TextureView, bins: &wgpu::Buffer, cdf_out: &wgpu::Buffer, cdf: &wgpu::Buffer, dst16: &wgpu::TextureView, dst8: &wgpu::TextureView, co: &wgpu::Buffer, ci: &wgpu::Buffer| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foam_bake"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: p.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: pick(din, &dummy, &dummy_bufs, 0).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: pick(dout, &dummy, &dummy_bufs, 1).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: tv(raw) },
                wgpu::BindGroupEntry { binding: 4, resource: tv(raw_out) },
                wgpu::BindGroupEntry { binding: 5, resource: pick(bins, &dummy, &dummy_bufs, 2).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: pick(cdf_out, &dummy, &dummy_bufs, 3).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 7, resource: pick(cdf, &dummy, &dummy_bufs, 0).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 8, resource: tv(dst16) },
                wgpu::BindGroupEntry { binding: 9, resource: tv(dst8) },
                wgpu::BindGroupEntry { binding: 10, resource: pick(co, &dummy, &dummy_bufs, 4).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 11, resource: pick(ci, &dummy, &dummy_bufs, 0).as_entire_binding() },
            ],
        })
    };
    let s = |n: u32| n.div_ceil(8);
    let (r16, d12, rl12) = (s(16), s(12), s(12));
    let sg = s(SIZE);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("foam_bake") });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("foam_bake"), timestamp_writes: None });
        let mut run = |k: usize, g: &wgpu::BindGroup, x: u32, y: u32| {
            pass.set_pipeline(&pipes[k]);
            pass.set_bind_group(0, g, &[]);
            pass.dispatch_workgroups(x, y, 1);
        };
        // raft
        run(0, &group(&params[0], &dummy, &raft_da, &d_raw, &d_rawout, &dummy, &dummy, &dummy, &d16, &d8, &dummy, &dummy), r16, r16);
        let (mut a, mut b): (&wgpu::Buffer, &wgpu::Buffer) = (&raft_da, &raft_db);
        for _ in 0..2 {
            run(1, &group(&params[0], a, b, &d_raw, &d_rawout, &dummy, &dummy, &dummy, &d16, &d8, &dummy, &dummy), r16, r16);
            std::mem::swap(&mut a, &mut b);
        }
        run(3, &group(&params[0], a, b, &d_raw, &raw_raft, &dummy, &dummy, &dummy, &d16, &d8, &dummy, &dummy), sg, sg);
        run(7, &group(&params[0], &dummy, &dummy, &raw_raft, &d_rawout, &bins_raft, &cdf_raft, &dummy, &d16, &d8, &dummy, &dummy), sg, sg);
        run(8, &group(&params[0], &dummy, &dummy, &d_raw, &d_rawout, &bins_raft, &cdf_raft, &dummy, &d16, &d8, &dummy, &dummy), 1, 1);
        run(4, &group(&params[0], &dummy, &dummy, &raw_raft, &d_rawout, &dummy, &dummy, &cdf_raft, &d16, &mip(&raft, 0), &dummy, &dummy), sg, sg);
        run(11, &group(&params[0], &dummy, &dummy, &mip(&raft, 0), &d_rawout, &dummy, &dummy, &dummy, &d16, &mip(&raft, 1), &dummy, &dummy), sg, sg);
        // dome
        run(0, &group(&params[1], &dummy, &dome_da, &d_raw, &d_rawout, &dummy, &dummy, &dummy, &d16, &d8, &dummy, &dummy), d12, d12);
        let (mut a, mut b): (&wgpu::Buffer, &wgpu::Buffer) = (&dome_da, &dome_db);
        for _ in 0..2 {
            run(1, &group(&params[1], a, b, &d_raw, &d_rawout, &dummy, &dummy, &dummy, &d16, &d8, &dummy, &dummy), d12, d12);
            std::mem::swap(&mut a, &mut b);
        }
        run(2, &group(&params[1], a, b, &d_raw, &d_rawout, &dummy, &dummy, &dummy, &d16, &d8, &dummy, &dummy), d12, d12);
        run(5, &group(&params[1], b, a, &d_raw, &d_rawout, &dummy, &dummy, &dummy, &mip(&dome, 0), &d8, &dummy, &dummy), sg, sg);
        run(12, &group(&params[1], &dummy, &dummy, &mip(&dome, 0), &d_rawout, &dummy, &dummy, &dummy, &mip(&dome, 1), &d8, &dummy, &dummy), sg, sg);
        // lace
        run(0, &group(&params[2], &dummy, &lace_da, &d_raw, &d_rawout, &dummy, &dummy, &dummy, &d16, &d8, &dummy, &dummy), rl12, rl12);
        let (mut a, mut b): (&wgpu::Buffer, &wgpu::Buffer) = (&lace_da, &lace_db);
        for _ in 0..2 {
            run(1, &group(&params[2], a, b, &d_raw, &d_rawout, &dummy, &dummy, &dummy, &d16, &d8, &dummy, &dummy), rl12, rl12);
            std::mem::swap(&mut a, &mut b);
        }
        run(6, &group(&params[2], a, b, &d_raw, &raw_lace, &dummy, &dummy, &dummy, &d16, &d8, &dummy, &dummy), sg, sg);
        run(7, &group(&params[2], &dummy, &dummy, &raw_lace, &d_rawout, &bins_lace, &cdf_lace, &dummy, &d16, &d8, &dummy, &dummy), sg, sg);
        run(8, &group(&params[2], &dummy, &dummy, &d_raw, &d_rawout, &bins_lace, &cdf_lace, &dummy, &d16, &d8, &dummy, &dummy), 1, 1);
        run(9, &group(&params[2], &dummy, &dummy, &raw_lace, &raw_ranked, &dummy, &dummy, &cdf_lace, &d16, &d8, &dummy, &dummy), sg, sg);
        run(10, &group(&params[2], &dummy, &dummy, &raw_ranked, &d_rawout, &dummy, &dummy, &dummy, &mip(&lace, 0), &d8, &dummy, &dummy), sg, sg);
        run(12, &group(&params[2], &dummy, &dummy, &mip(&lace, 0), &d_rawout, &dummy, &dummy, &dummy, &mip(&lace, 1), &d8, &dummy, &dummy), sg, sg);
        // response
        run(13, &group(&params[0], &dummy, &dummy, &mip(&raft, 0), &d_rawout, &dummy, &dummy, &dummy, &d16, &d8, &curve, &dummy), 8, 8);
        run(14, &group(&params[0], &dummy, &dummy, &d_raw, &d_rawout, &dummy, &dummy, &dummy, &full(&response), &d8, &dummy, &curve), 16, 4);
    }
    queue.submit([enc.finish()]);

    let read_tex = |t: &wgpu::Texture, side: u32, height: u32, texel: u32| -> Vec<u8> {
        let row = side * texel;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("foam_read"), size: u64::from(row * height), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("foam_read") });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) } },
            wgpu::Extent3d { width: side, height, depth_or_array_layers: 1 },
        );
        queue.submit([enc.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let out = slice.get_mapped_range().expect("range").to_vec();
        buffer.unmap();
        out
    };
    // raft: height > 0 somewhere, pop order ranked over 0..1, disc coordinates centred near 0.5.
    let raft_bytes = read_tex(&raft, SIZE, SIZE, 4);
    let mut height_pos = 0usize;
    let mut pop_sum = 0.0f32;
    for p in raft_bytes.as_chunks::<4>().0 {
        if p[0] > 0 {
            height_pos += 1;
        }
        pop_sum += f32::from(p[3]) / 255.0;
    }
    let pop_mean = pop_sum / (SIZE * SIZE) as f32;
    assert!(height_pos > (SIZE * SIZE / 20) as usize, "raft has bubbles: {height_pos}");
    assert!((0.3..0.7).contains(&pop_mean), "raft pop order ranked around 0.5: {pop_mean}");
    // lace: Gaussian rank G (x) mean near 0, with spread; finite.
    let lace_bytes = read_tex(&lace, SIZE, SIZE, 8);
    let mut g_sum = 0.0f32;
    let mut g_sq = 0.0f32;
    for p in lace_bytes.as_chunks::<8>().0 {
        let g = decode_f16(u16::from_le_bytes([p[0], p[1]]));
        assert!(g.is_finite(), "lace finite");
        g_sum += g;
        g_sq += g * g;
    }
    let n = (SIZE * SIZE) as f32;
    let mean = g_sum / n;
    let var = (g_sq / n - mean * mean).max(0.0);
    assert!(mean.abs() < 0.35, "lace rank mean near 0: {mean}");
    assert!(var > 0.15, "lace rank spread: var {var}");
    // dome: edge distance (z) and offset (xy) finite, some bubble present.
    let dome_bytes = read_tex(&dome, SIZE, SIZE, 8);
    let mut dome_edge_max = f32::MIN;
    for p in dome_bytes.as_chunks::<8>().0 {
        for k in 0..4 {
            assert!(decode_f16(u16::from_le_bytes([p[k * 2], p[k * 2 + 1]])).is_finite(), "dome finite");
        }
        let z = decode_f16(u16::from_le_bytes([p[4], p[5]]));
        dome_edge_max = dome_edge_max.max(z);
    }
    assert!(dome_edge_max > 0.0, "dome has bubbles: {dome_edge_max}");
    // response: shares in 0..1, finite; some coverage.
    let resp_bytes = read_tex(&response, 64, 16, 8);
    let mut resp_max = 0.0f32;
    for p in resp_bytes.as_chunks::<8>().0 {
        let mut sum = 0.0;
        for k in 0..4 {
            let v = decode_f16(u16::from_le_bytes([p[k * 2], p[k * 2 + 1]]));
            assert!(v.is_finite() && (-1e-3..=1.001).contains(&v), "response share in 0..1: {v}");
            sum += v;
        }
        assert!(sum <= 1.01, "response shares sum <= 1: {sum}");
        resp_max = resp_max.max(sum);
    }
    assert!(resp_max > 0.05, "response has white foam: {resp_max}");

    // The look on the baked maps.
    let look_wgsl = {
        let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: false, ..Default::default() };
        let path = ModulePath { origin: PathOrigin::Package("sf_water_bevy".into()), components: vec!["shaders".into(), "foam_look_twin".into()] };
        wesl::compile(&path, &options, &Twin).unwrap_or_else(|e| panic!("{}", e.diagnostic().render_plain())).to_string()
    };
    let look_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("foam_look"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(look_wgsl)) });
    let filterable = BT::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
    let le: Vec<wgpu::BindGroupLayoutEntry> = [
        (0, filterable),
        (1, filterable),
        (2, filterable),
        (3, filterable),
        (4, BT::Sampler(wgpu::SamplerBindingType::Filtering)),
        (5, buf_ty(wgpu::BufferBindingType::Storage { read_only: false })),
    ]
    .iter()
    .map(|&(binding, ty)| wgpu::BindGroupLayoutEntry { binding, visibility: vis, ty, count: None })
    .collect();
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("foam_look"), entries: &le });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("foam_look"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
    let pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("foam_look"),
        layout: Some(&pl),
        module: &look_mod,
        entry_point: Some("look"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..wgpu::SamplerDescriptor::default()
    });
    let out = storage(32);
    let grp = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("foam_look"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: tv(&mip(&lace, 0)) },
            wgpu::BindGroupEntry { binding: 1, resource: tv(&mip(&raft, 0)) },
            wgpu::BindGroupEntry { binding: 2, resource: tv(&mip(&dome, 0)) },
            wgpu::BindGroupEntry { binding: 3, resource: tv(&full(&response)) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&sampler) },
            wgpu::BindGroupEntry { binding: 5, resource: out.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("foam_look") });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("foam_look"), timestamp_writes: None });
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &grp, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    queue.submit([enc.finish()]);
    let bytes = read_f32(&device, &queue, &out, 32);
    let f: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
    let (radiance, coverage) = (f[0..3].to_vec(), f[3]);
    let froth = f[4..8].to_vec();
    eprintln!("swash foam look: coverage {coverage}, froth {froth:?}, radiance {radiance:?}");
    assert!(coverage.is_finite() && coverage > 0.05, "foam covers the pixel at density 1.3: {coverage}");
    assert!(froth.iter().all(|v| v.is_finite()), "froth finite: {froth:?}");
    assert!(radiance.iter().all(|v| v.is_finite() && *v >= 0.0), "radiance finite and non-negative: {radiance:?}");
    assert!(radiance.iter().sum::<f32>() > 0.01, "foam lit: {radiance:?}");
}
