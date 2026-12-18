//! One real GPU run of `water_foam.wesl` `foam_look` (headless wgpu compute) against its CPU twin `sf_water::foam_pattern`
//! (FO-1): the covered share for amounts 0, 0.1, 0.5 and 1, no NaN, and no seam across the 1024 m noise period or the texture's
//! tiles. Uses the default adapter, or the software fallback; skips with a message when neither exists (as `sf_weather`'s
//! `tests/map_gpu_twin.rs`).

use std::borrow::Cow;
use std::sync::OnceLock;

use bevy_render::render_resource::encase::UniformBuffer;
use sf_water::foam_pattern::{cut, foam_pattern, generated, thickness};
use wesl::syntax::{ModulePath, PathOrigin};
use wgpu::util::DeviceExt;

use crate::shader_tests::Files;

const HARNESS: &str = "
import package::shaders::water_common::WaterParams;
import package::shaders::water_foam::foam_look;
@group(0) @binding(0) var<uniform> water: WaterParams;
@group(0) @binding(1) var foam_texture: texture_2d<f32>;
@group(0) @binding(2) var foam_sampler: sampler;
@group(0) @binding(3) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) { return; }
    let p = points[id.x];
    let d = vec2(0.002, 0.0);
    let f = foam_look(water, foam_texture, foam_sampler, p.xy, d, d.yx, array<vec2<f32>, 2>(vec2(0.0), vec2(0.0)), vec2(1.0, 0.0), 1u, p.z, p.w, vec3(0.0, 1.0, 0.0));
    out[id.x] = vec4(f.cover, f.bubbles, f.slope.x, f.slope.y);
}
";

/// The shipped resolver plus the harness as one more module of the crate.
struct Twin;

impl wesl::Resolver for Twin {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        if matches!(&path.origin, PathOrigin::Package(p) if p == "sf_water_bevy") && path.components == ["shaders", "foam_twin"] {
            return Ok(Cow::Borrowed(HARNESS));
        }
        Files.resolve_source(path)
    }
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        Files.canonical_path(path)
    }
}

/// The GPU every test of this crate shares. One instance for the whole run, never closed: some twenty tests each opening and closing
/// their own at the same time is what crashed the run on CI now and then (access violation, 2026-12-17).
pub(crate) fn adapter() -> Option<wgpu::Adapter> {
    static SHARED: OnceLock<(wgpu::Instance, Option<wgpu::Adapter>)> = OnceLock::new();
    let (_, adapter) = SHARED.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = [false, true].into_iter().find_map(|fallback| {
            let options = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::LowPower, force_fallback_adapter: fallback, compatible_surface: None, ..wgpu::RequestAdapterOptions::default() };
            futures_lite::future::block_on(instance.request_adapter(&options)).ok()
        });
        (instance, adapter)
    });
    adapter.clone()
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    uniform: Vec<u8>,
    texture: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

impl Gpu {
    fn new(grey: &[u8], px: u32, grain: f32) -> Option<Self> {
        let adapter = adapter()?;
        eprintln!("foam twin on {:?}", adapter.get_info().name);
        let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        let path = ModulePath { origin: PathOrigin::Package("sf_water_bevy".into()), components: vec!["shaders".into(), "foam_twin".into()] };
        let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
        let wgsl = wesl::compile(&path, &options, &Twin).unwrap_or_else(|e| panic!("{}", e.diagnostic().render_plain())).to_string();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("foam twin"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("foam twin"), layout: None, module: &module, entry_point: Some("main"), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None });
        let pattern = foam_pattern(grey, px).expect("square");
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("foam"),
            size: wgpu::Extent3d { width: px, height: px, depth_or_array_layers: 1 },
            mip_level_count: pattern.mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let (mut size, mut at) = (px, 0usize);
        for mip in 0..pattern.mips {
            let bytes = (size * size * 4) as usize;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &pattern.data[at..at + bytes],
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size * 4), rows_per_image: Some(size) },
                wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
            );
            at += bytes;
            size = (size / 2).max(1);
        }
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let mut params = crate::WaterParams::default();
        let look = crate::foam::slots(&crate::foam::WaterFoamSettings { grain, ..Default::default() });
        (params.foam_look, params.foam_look2, params.foam_look3, params.foam_look4, params.foam_look5, params.foam_look6) = look.into();
        let mut buffer = UniformBuffer::new(Vec::<u8>::new());
        buffer.write(&params).expect("uniform");
        Some(Self { device, queue, pipeline, uniform: buffer.into_inner(), texture: texture.create_view(&wgpu::TextureViewDescriptor::default()), sampler })
    }

    /// `foam_look` at each point (x m, z m, amount, fresh): (cover, bubbles, slope x, slope z).
    fn run(&self, points: &[[f32; 4]]) -> Vec<[f32; 4]> {
        let init = |label, contents: &[u8], usage| self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let bytes: Vec<u8> = points.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let uniform = init("params", &self.uniform, wgpu::BufferUsages::UNIFORM);
        let input = init("points", &bytes, wgpu::BufferUsages::STORAGE);
        let out = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("out"), size: bytes.len() as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let read = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("read"), size: bytes.len() as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.texture) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: input.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: out.as_entire_binding() },
            ],
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(u32::try_from(points.len().div_ceil(64)).unwrap(), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&out, 0, &read, 0, bytes.len() as u64);
        self.queue.submit([encoder.finish()]);
        read.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = read.get_mapped_range(..).expect("mapped");
        let floats: Vec<f32> = mapped.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
        floats.as_chunks::<4>().0.to_vec()
    }
}

/// The foam shows its picture (owner 2026-12-18: "it just looks like white paint"): where it covers, its white follows the picture's
/// greys instead of being one flat value, old foam too, and the twin gives the same spread. Without the grain nearly all of it is
/// solid.
#[test]
#[allow(clippy::cast_precision_loss)]
fn the_pictures_greys_show_in_the_foam() {
    let (grey, px) = (generated(256), 256);
    let grain = crate::foam::WaterFoamSettings::default().grain;
    let (Some(flat), Some(foam)) = (Gpu::new(&grey, px, 0.0), Gpu::new(&grey, px, grain)) else {
        eprintln!("no wgpu adapter; skipping the foam's greys");
        return;
    };
    let pattern = foam_pattern(&grey, px).expect("square");
    let spread = |v: &[f32]| {
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
    };
    for (amount, fresh) in [(1.0f32, 1.0f32), (1.0, 0.0), (0.45, 1.0), (0.45, 0.0)] {
        let n = 128;
        let points: Vec<[f32; 4]> = (0..n * n).map(|i| [10.0 + (i % n) as f32 * 0.125, 10.0 + (i / n) as f32 * 0.125, amount, fresh]).collect();
        // Only where the flat foam is solid: the edges of the holes say nothing about its inside.
        let (before, after): (Vec<f32>, Vec<f32>) = flat.run(&points).iter().zip(foam.run(&points)).filter(|(b, _)| b[0] > 0.95).map(|(b, a)| (b[0], a[0])).unzip();
        let twin: Vec<f32> = pattern.data[..(px * px * 4) as usize].as_chunks::<4>().0.iter().map(|t| f32::from(t[0]) / 255.0).filter(|t| *t > 1.0 - 0.9 * amount).map(|t| 1.0 - grain + grain * thickness(t, amount)).collect();
        eprintln!("amount {amount}, fresh {fresh}: {} solid points, spread of the white {:.3} -> {:.3} (twin {:.3})", before.len(), spread(&before), spread(&after), spread(&twin));
        assert!(before.len() > 1000 && spread(&before) < 0.03, "the flat foam was solid");
        assert!(spread(&after) > 0.1, "amount {amount}, fresh {fresh}: still paint");
    }
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn gpu_foam_matches_its_cpu_twin() {
    let (grey, px) = (generated(256), 256);
    let Some(gpu) = Gpu::new(&grey, px, 0.0) else {
        eprintln!("no wgpu adapter; skipping the foam twin");
        return;
    };
    let pattern = foam_pattern(&grey, px).expect("square");
    let texels = &pattern.data[..(px * px * 4) as usize];
    let soft = crate::foam::WaterFoamSettings::default().soft_fresh;
    // The share an amount covers, over 16 m x 16 m of the surface (about 28 tiles of 3 m) seen from above.
    let n = 128;
    // (0.45: the most a thing or a body in the water makes, `water.foam.contact_cover`: torn, not a solid line.)
    let contact = crate::foam_field::FoamRates::default();
    let line = contact.contact.min(contact.contact_cover);
    assert!(line < 0.6);
    for amount in [0.0f32, 0.1, line, 0.5, 1.0] {
        let points: Vec<[f32; 4]> = (0..n * n).map(|i| [10.0 + (i % n) as f32 * 0.125, 10.0 + (i / n) as f32 * 0.125, amount, 1.0]).collect();
        let out = gpu.run(&points);
        assert!(out.iter().flatten().all(|v| v.is_finite()), "NaN at amount {amount}");
        let share = out.iter().map(|o| o[0]).sum::<f32>() / out.len() as f32;
        let twin = texels.as_chunks::<4>().0.iter().map(|t| cut(f32::from(t[0]) / 255.0, amount, soft)).sum::<f32>() / (px * px) as f32;
        eprintln!("amount {amount}: gpu share {share:.3}, cpu twin {twin:.3}");
        assert!((share - twin).abs() < 0.1, "amount {amount}: gpu {share} twin {twin}");
        assert!((share - amount).abs() < 0.12, "amount {amount}: covers {share}");
        assert!(out.iter().all(|o| (0.0..=1.0).contains(&o[0]) && (0.0..=1.0).contains(&o[1])));
    }
    // No seam across the noise period (x = 1024 m): on 16 lines the largest step over a metre across it is no larger than over a
    // metre elsewhere (the same 3 m tiles and lattice patches pass by there).
    let step = 0.003;
    let largest = |x0: f32| {
        let points: Vec<[f32; 4]> = (0..16 * 334).map(|i| [x0 + (i % 334) as f32 * step, 3.0 + (i / 334) as f32 * 1.7, 0.5, 1.0]).collect();
        let out = gpu.run(&points);
        assert!(out.iter().flatten().all(|v| v.is_finite()));
        let jumps = out.chunks(334).flat_map(|l| l.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).collect::<Vec<_>>());
        (jumps.fold(0.0, f32::max), out.iter().map(|o| o[0]).sum::<f32>() / out.len() as f32)
    };
    let (seam, seam_share) = largest(1023.5);
    let (elsewhere, share) = largest(500.0);
    eprintln!("largest step per {step} m: across the noise period {seam:.3} (share {seam_share:.2}), elsewhere {elsewhere:.3} (share {share:.2})");
    assert!(share > 0.2 && seam_share > 0.2, "the pattern is alive");
    assert!(seam <= elsewhere * 1.5 + 0.02, "a seam at the noise period: {seam} vs {elsewhere}");
    assert!(elsewhere < 0.5, "a seam in the tiles: {elsewhere}");
}
