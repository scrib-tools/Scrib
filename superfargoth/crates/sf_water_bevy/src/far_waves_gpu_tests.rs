//! Waves far out, on the GPU (headless wgpu: `water_fft.wesl`, `water_mips.wesl`, then `water_common.wesl` `fft_offset` as the clipmap's
//! vertices call it): how high the drawn sea stands at a distance, and whether the vertices there can carry it.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // small grids

use std::borrow::Cow;

use bevy_math::Vec4;
use bevy_render::render_resource::encase::{private::WriteInto, ShaderType, UniformBuffer};
use sf_water::{Cascades, SpectrumParams, WindInput, H0, REPEAT_PERIOD};
use wesl::syntax::{ModulePath, PathOrigin};
use wgpu::util::DeviceExt;

use crate::far_waves::{slot, FarWaveSettings};
use crate::render::FftUniform;
use crate::shader_tests::Files;
use crate::{WaterParams, RESOLUTION};

const N: u32 = RESOLUTION as u32;
const T: f64 = 37.0;
/// The clipmap's metres of distance to one of vertex spacing (`LOCAL_SWELL_SPACING_D`).
const SPACING_D: f32 = 48.0;

const HARNESS: &str = "
import package::shaders::water_common::{WaterParams, fft_offset};
@group(0) @binding(0) var<uniform> water: WaterParams;
@group(0) @binding(1) var displacement: texture_2d_array<f32>;
@group(0) @binding(2) var wave_sampler: sampler;
@group(0) @binding(3) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) { return; }
    // (the point, the eye's distance to it).
    let p = points[id.x];
    out[id.x] = vec4(fft_offset(water, displacement, wave_sampler, p.xy, p.xy - vec2(p.z, 0.0), vec2(1.0), vec4(1.0)), 0.0);
}
";

struct Harness;

impl wesl::Resolver for Harness {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        if path.components == ["shaders", "far_waves_test"] {
            return Ok(Cow::Borrowed(HARNESS));
        }
        Files.resolve_source(path)
    }
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        Files.canonical_path(path)
    }
}

fn bytes<U: ShaderType + WriteInto>(u: &U) -> Vec<u8> {
    let mut b = UniformBuffer::new(Vec::<u8>::new());
    b.write(u).expect("writes");
    b.into_inner()
}

fn sea() -> (SpectrumParams, Cascades) {
    (SpectrumParams { wind: WindInput { speed: 20.0, ..SpectrumParams::default().wind }, fetch: 50_000.0, ..SpectrumParams::default() }, Cascades::default())
}

fn water(cascades: &Cascades, levels: u32) -> WaterParams {
    let (mut sizes, mut lambda_min) = (Vec4::ZERO, Vec4::ZERO);
    for c in 0..cascades.len() {
        sizes[c] = cascades.size(c) as f32;
        let hi = cascades.band(c).1;
        // As `params` fills it.
        lambda_min[c] = (if hi.is_finite() { std::f64::consts::TAU / hi } else { 0.0 } as f32).max(sizes[c] / (N / 2) as f32);
    }
    let clip = crate::ClipmapSettings::default();
    WaterParams { sizes, lambda_min, misc: Vec4::new(cascades.len() as f32, clip.skirt, clip.displacement_range, 1.0), waves: Vec4::new(1.0, 1.0, 0.0, 0.0), far_waves: slot(levels), ..WaterParams::default() }
}

/// The drawn offsets at (x, z, distance) for each of `levels` (the displacement's levels made and read).
fn drawn((sea, cascades): &(SpectrumParams, Cascades), points: &[[f32; 4]], levels: &[u32]) -> Option<Vec<Vec<[f32; 4]>>> {
    use wgpu::{BindingResource as R, BufferUsages as B, TextureFormat as F, TextureUsages as U};
    let adapter = crate::foam_gpu_tests::adapter()?;
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    let count = cascades.len() as u32;
    let mips = crate::wave_mips(N as usize);
    let texture = |layers, mip_level_count, format, usage| {
        let size = wgpu::Extent3d { width: N, height: N, depth_or_array_layers: layers };
        device.create_texture(&wgpu::TextureDescriptor { label: None, size, mip_level_count, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] })
    };
    let view = |t: &wgpu::Texture, mip: Option<u32>| {
        t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), base_mip_level: mip.unwrap_or(0), mip_level_count: mip.map(|_| 1), ..Default::default() })
    };
    let h0 = texture(8, 1, F::Rgba32Float, U::TEXTURE_BINDING | U::COPY_DST);
    for c in 0..cascades.len() {
        let data: Vec<u8> = H0::generate(sea, cascades, c, N as usize, 7).gpu_texels(sea).iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let to = wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x: 0, y: 0, z: c as u32 }, ..h0.as_image_copy() };
        queue.write_texture(to, &data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(N * 16), rows_per_image: Some(N) }, wgpu::Extent3d { width: N, height: N, depth_or_array_layers: 1 });
    }
    let wave = U::STORAGE_BINDING | U::TEXTURE_BINDING;
    let (disp, slopes) = (texture(4, mips, F::Rgba16Float, wave), texture(4, 1, F::Rgba16Float, wave));
    let buffer = |contents: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
    let storage = |size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let spec = storage(u64::from(N * N) * 4 * 32, B::STORAGE);
    let sizes = water(cascades, 1).sizes;
    let fft = FftUniform { sizes, n: N, log_n: N.trailing_zeros(), skip: u32::MAX, count, cycles_t: (T / REPEAT_PERIOD) as f32, choppiness: sea.choppiness, blend: 1.0 };
    let fft = buffer(&bytes(&fft), B::UNIFORM);
    let pipeline = |path: &str, entry| {
        let path = ModulePath { origin: PathOrigin::Package("sf_water_bevy".into()), components: vec!["shaders".into(), path.into()] };
        let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
        let wgsl = wesl::compile(&path, &options, &Harness).unwrap_or_else(|e| panic!("{}", e.diagnostic().render_plain())).to_string();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some(entry), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None })
    };
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut run = |pipeline: &wgpu::ComputePipeline, bindings: Vec<(u32, R)>, size: [u32; 3]| {
        let entries: Vec<_> = bindings.into_iter().map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size[0], size[1], size[2]);
    };
    let (h0, disp0, slopes) = (view(&h0, None), view(&disp, Some(0)), view(&slopes, None));
    run(&pipeline("water_fft", "fft_rows"), vec![(0, fft.as_entire_binding()), (1, R::TextureView(&h0)), (2, spec.as_entire_binding())], [N, count, 1]);
    run(&pipeline("water_fft", "fft_cols"), vec![(0, fft.as_entire_binding()), (2, spec.as_entire_binding()), (3, R::TextureView(&disp0)), (4, R::TextureView(&slopes))], [N, count, 1]);
    let down = pipeline("water_mips", "downsample");
    for mip in 1..mips {
        let (src, dst, groups) = (view(&disp, Some(mip - 1)), view(&disp, Some(mip)), (N >> mip).div_ceil(8));
        run(&down, vec![(0, R::TextureView(&src)), (1, R::TextureView(&dst))], [groups, groups, count]);
    }
    let linear = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        ..Default::default()
    });
    let input = buffer(&points.iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>(), B::STORAGE);
    let size = points.len() as u64 * 16;
    let (all, sample) = (view(&disp, None), pipeline("far_waves_test", "main"));
    let mut outs = Vec::new();
    for l in levels {
        let (uniform, out) = (buffer(&bytes(&water(cascades, *l)), B::UNIFORM), storage(size, B::STORAGE | B::COPY_SRC));
        run(&sample, vec![(0, uniform.as_entire_binding()), (1, R::TextureView(&all)), (2, R::Sampler(&linear)), (3, input.as_entire_binding()), (4, out.as_entire_binding())], [(points.len() as u32).div_ceil(64), 1, 1]);
        outs.push(out);
    }
    let backs: Vec<_> = outs.iter().map(|_| storage(size, B::COPY_DST | B::MAP_READ)).collect();
    for (out, back) in outs.iter().zip(&backs) {
        encoder.copy_buffer_to_buffer(out, 0, back, 0, size);
    }
    queue.submit([encoder.finish()]);
    for back in &backs {
        back.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("maps"));
    }
    device.poll(wgpu::PollType::wait_indefinitely()).expect("polls");
    let read = |b: &wgpu::Buffer| {
        let data = b.slice(..).get_mapped_range().expect("mapped").to_vec();
        data.as_chunks::<16>().0.iter().map(|t| std::array::from_fn(|i| f32::from_le_bytes([t[4 * i], t[4 * i + 1], t[4 * i + 2], t[4 * i + 3]]))).collect()
    };
    Some(backs.iter().map(read).collect())
}

fn rms(v: impl Iterator<Item = f32>) -> f32 {
    let (sum, n) = v.fold((0.0, 0u32), |(s, n), x| (s + x * x, n + 1));
    (sum / n as f32).sqrt()
}

/// With `water.sea_far_waves` a 20 m/s sea stands as high at every distance as the waves its vertices can carry, and what is drawn is
/// carried: between two vertices the surface runs near the straight line the mesh draws. Off, it is flat at 500 m.
#[test]
fn the_far_sea_stands_as_high_as_its_vertices_carry() {
    const DISTANCES: [f32; 7] = [1.0, 60.0, 120.0, 250.0, 400.0, 500.0, 650.0];
    const SIDE: u32 = 48;
    // At each place of a grid over the longest tile: the height there and one half spacing to both sides (two vertices, their middle).
    let mut points = Vec::new();
    for d in DISTANCES {
        let half = d / SPACING_D * 0.5;
        for i in 0..SIDE * SIDE {
            let (x, z) = ((i % SIDE) as f32 / SIDE as f32 * 256.0 + 0.3, (i / SIDE) as f32 / SIDE as f32 * 256.0 + 0.7);
            points.extend([[x, z, d, 0.0], [x - half, z, d, 0.0], [x + half, z, d, 0.0]]);
        }
    }
    let on = FarWaveSettings { on: true }.levels(N as usize);
    let Some(maps) = drawn(&sea(), &points, &[on, FarWaveSettings { on: false }.levels(N as usize)]) else {
        eprintln!("no wgpu adapter; skipping the far waves test");
        return;
    };
    let (sea, _) = sea();
    let per = (SIDE * SIDE * 3) as usize;
    let height = |map: &[[f32; 4]], k: usize| 4.0 * rms(map[k * per..(k + 1) * per].iter().step_by(3).map(|p| p[1]));
    let near = height(&maps[0], 0);
    for (k, d) in DISTANCES.into_iter().enumerate() {
        let spacing = d / SPACING_D;
        // Waves of four spacings and more, as a share of all the tile holds.
        let var = |shortest: f32| sea.band_variance(std::f64::consts::TAU / 256.0, std::f64::consts::TAU / f64::from(shortest));
        let carried = (var((4.0 * spacing).max(0.1)) / var(0.1)).sqrt() as f32 * near;
        let (hs, off) = (height(&maps[0], k), height(&maps[1], k));
        let missed = |map: &[[f32; 4]]| 4.0 * rms(map[k * per..(k + 1) * per].as_chunks::<3>().0.iter().map(|[at, a, b]| at[1] - f32::midpoint(a[1], b[1])));
        let (bent, bent_off) = (missed(&maps[0]), missed(&maps[1]));
        println!("{d:4} m, vertices {spacing:5.2} m apart: Hs {hs:.2} m, carried {carried:.2} m, off {off:.2} m, missed between two vertices {bent:.2} m (off {bent_off:.2})");
        assert!((hs - carried).abs() < 0.1 * near, "{d} m: {hs} m drawn, {carried} m carried");
        // A wave of four spacings, the shortest counted as carried, itself strays this much from the line between two vertices.
        let most = 1.0 - std::f32::consts::FRAC_PI_4.cos();
        assert!(bent < most * hs, "{d} m: {bent} m of {hs} m lie between the vertices");
        if d >= 500.0 {
            assert!(off < 0.1 * hs, "{d} m: off is not the flat sea it was: {off} m");
        }
    }
}

/// Storm sea slice 4: the 512 m tile on the GPU. A 26 m/s sea over 300 km is drawn as high as its spectrum says (9 m), near and at 500 m.
#[test]
fn a_storm_stands_at_its_spectrums_height() {
    const SIDE: u32 = 64;
    let sea = SpectrumParams { wind: WindInput { speed: 26.0, ..SpectrumParams::default().wind }, fetch: 300_000.0, developed: true, ..SpectrumParams::default() };
    let tiles = Cascades::long();
    let grid = |d: f32| (0..SIDE * SIDE).map(move |i| [(i % SIDE) as f32 / SIDE as f32 * 512.0 + 0.3, (i / SIDE) as f32 / SIDE as f32 * 512.0 + 0.7, d, 0.0]);
    let points: Vec<[f32; 4]> = grid(1.0).chain(grid(500.0)).collect();
    let Some(maps) = drawn(&(sea, tiles.clone()), &points, &[FarWaveSettings { on: true }.levels(N as usize)]) else {
        eprintln!("no wgpu adapter; skipping the storm test");
        return;
    };
    // This seed's own height over the whole tile and time: its few long waves make it stray from the expected one.
    let seed = 4.0 * (0..4).map(|c| H0::generate(&sea, &tiles, c, N as usize, 7).realized_variance()).sum::<f64>().sqrt() as f32;
    let expected = sea.expected_height(&tiles);
    let [near, far] = [0, 1].map(|k| 4.0 * rms(maps[0][k * (SIDE * SIDE) as usize..(k + 1) * (SIDE * SIDE) as usize].iter().map(|p| p[1])));
    println!("26 m/s over 300 km: expected Hs {expected:.2} m, this seed {seed:.2} m, drawn near {near:.2} m, at 500 m {far:.2} m");
    assert!(expected > 8.5, "{expected}");
    assert!((near / seed - 1.0).abs() < 0.1, "{near} m drawn, {seed} m in the spectrum");
    assert!(far > 0.9 * near, "{far} m at 500 m, {near} m near");
}

/// Off makes and reads level 0 alone, as before; on, the levels the images have.
#[test]
fn off_reads_the_full_detail_alone() {
    let (on, off) = (FarWaveSettings { on: true }, FarWaveSettings { on: false });
    assert_eq!((off.levels(256), slot(off.levels(256))), (1, Vec4::ZERO));
    for n in [128, 256] {
        assert_eq!(on.levels(n), crate::wave_mips(n));
        assert_eq!(slot(on.levels(n)), Vec4::new((crate::wave_mips(n) - 1) as f32, 0.0, 0.0, 0.0));
    }
}
