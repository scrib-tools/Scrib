//! M2: the water level map's GPU compose (`water_level_map.wesl`) in a real headless wgpu run: the
//! sea default (weight 0, ground from the shore field, sea share 1), an input writing a disc at
//! level 0.3 (weight 1 inside, weight 0 outside), and the strips a move of the eye rewrites.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::float_cmp, clippy::too_many_lines)]

use std::borrow::Cow;

use bevy_math::{DVec2, IVec3, UVec4, Vec4};
use bevy_render::render_resource::encase::UniformBuffer;
use bevy_render::render_resource::ShaderType;
use sf_water::level_map::{Axis, LevelMapLayout, Strip};
use wesl::syntax::{ModulePath, PathOrigin};
use wgpu::util::DeviceExt;

use crate::level_map::{LevelMapStrip, LevelMapUniform, uniform_for};
use crate::shader_tests::Files;

const TEXELS: u32 = 32;
const LEVELS: u32 = 3;
const FINEST: f32 = 0.25;

const HARNESS: &str = "
import package::shaders::water_common::{MapSample, map_texel, reacts_level, reacts_lift};
import package::shaders::water_level_map::{LevelMapUniform, map_address, texel_centre};

struct Disc {
    centre_radius: vec4<f32>,
    level_ground: vec4<f32>,
    weight_body: vec4<f32>,
    flow_foam: vec4<f32>,
}

@group(0) @binding(0) var<uniform> map: LevelMapUniform;
@group(0) @binding(1) var<uniform> disc: Disc;
@group(0) @binding(2) var out_a: texture_storage_2d_array<rgba32float, write>;
@group(0) @binding(3) var out_b: texture_storage_2d_array<rgba16float, write>;

@compute @workgroup_size(8, 8, 1)
fn write_disc(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = u32(map.shape.y);
    let levels = u32(map.shape.x);
    if (id.x >= n || id.y >= n || id.z >= levels) { return; }
    let level = id.z;
    let xz = texel_centre(map, level, vec2<u32>(id.x, id.y));
    if (distance(xz, disc.centre_radius.xy) <= disc.centre_radius.z) {
        let cell = map_address(vec2<i32>(id.xy), map.origins[level], i32(n));
        textureStore(out_a, cell, i32(level), vec4<f32>(disc.level_ground.x, disc.level_ground.y, disc.weight_body.x, disc.weight_body.y));
        textureStore(out_b, cell, i32(level), disc.flow_foam);
    }
}

@group(0) @binding(4) var<uniform> read_map: LevelMapUniform;
@group(0) @binding(5) var stored: texture_2d_array<f32>;
@group(0) @binding(6) var seen: texture_storage_2d_array<rgba32float, write>;

// What the draw reads at each local texel's centre, in the order of the local texels.
@compute @workgroup_size(8, 8, 1)
fn read_centres(@builtin(global_invocation_id) id: vec3<u32>) {
    let xz = texel_centre(read_map, id.z, id.xy);
    textureStore(seen, vec2<i32>(id.xy), i32(id.z), map_texel(stored, id.z, xz, read_map.origins[id.z]));
}

// Per water (level, weight, sea share, how far ripples raise held water): (the level its ripples are matched against, how far they raise it).
@group(0) @binding(7) var<storage, read> waters: array<vec4<f32>>;
@group(0) @binding(8) var<storage, read_write> reacts: array<vec4<f32>>;

@compute @workgroup_size(1)
fn react(@builtin(global_invocation_id) id: vec3<u32>) {
    let w = waters[id.x];
    let m = MapSample(w.x, w.x - 1.0, w.y, vec2<f32>(0.0), 0.0, w.z);
    reacts[id.x] = vec4<f32>(reacts_level(m, 0.0), reacts_lift(m, w.w), 0.0, 0.0);
}
";

/// The shipped resolver plus the harness as one more module of the crate.
struct Twin;

impl wesl::Resolver for Twin {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        if matches!(&path.origin, PathOrigin::Package(p) if p == "sf_water_bevy") && path.components == ["shaders", "level_map_test"] {
            return Ok(Cow::Borrowed(HARNESS));
        }
        Files.resolve_source(path)
    }
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        Files.canonical_path(path)
    }
}

fn compile_module(device: &wgpu::Device, components: &[&str]) -> wgpu::ShaderModule {
    let path = ModulePath { origin: PathOrigin::Package("sf_water_bevy".into()), components: components.iter().map(|s| (*s).to_string()).collect() };
    let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
    let wgsl = wesl::compile(&path, &options, &Twin).unwrap_or_else(|e| panic!("{}", e.diagnostic().render_plain())).to_string();
    device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("level map"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) })
}

fn compute_pipeline(device: &wgpu::Device, module: &wgpu::ShaderModule, entry: &str) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("level map"),
        layout: None,
        module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn bytes<T: ShaderType + bevy_render::render_resource::encase::private::WriteInto>(v: &T) -> Vec<u8> {
    let mut b = UniformBuffer::new(Vec::<u8>::new());
    b.write(v).expect("uniform");
    b.into_inner()
}

fn uniform_buf(device: &wgpu::Device, data: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: data, usage: wgpu::BufferUsages::UNIFORM })
}

/// Keeps this frame's buffers and bind groups alive until after the submit.
#[derive(Default)]
struct Keep {
    buffers: Vec<wgpu::Buffer>,
    groups: Vec<wgpu::BindGroup>,
}

#[derive(Clone, Copy, ShaderType)]
struct Disc {
    centre_radius: Vec4,
    level_ground: Vec4,
    weight_body: Vec4,
    flow_foam: Vec4,
}

fn map_texture(device: &wgpu::Device, format: wgpu::TextureFormat) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("map"),
        size: wgpu::Extent3d { width: TEXELS, height: TEXELS, depth_or_array_layers: LEVELS },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    (texture, view)
}

fn flat_texture(device: &wgpu::Device, format: wgpu::TextureFormat, width: u32, height: u32, usage: wgpu::TextureUsages) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("flat"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

#[allow(clippy::too_many_arguments)]
fn compose(
    device: &wgpu::Device,
    pipeline: &wgpu::ComputePipeline,
    encoder: &mut wgpu::CommandEncoder,
    keep: &mut Keep,
    uniform: &LevelMapUniform,
    water: &crate::WaterParams,
    shore: (&wgpu::TextureView, &wgpu::Sampler),
    bed: &wgpu::TextureView,
    dst: (&wgpu::TextureView, &wgpu::TextureView),
    strip: Strip,
) {
    let map_buf = uniform_buf(device, &bytes(uniform));
    let water_buf = uniform_buf(device, &bytes(water));
    let axis = match strip.axis {
        Axis::X => 0,
        Axis::Z => 1,
    };
    let job_buf = uniform_buf(device, &bytes(&LevelMapStrip { job: UVec4::new(strip.level, axis, strip.start, strip.count) }));
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("level_map_default"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: map_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: water_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(shore.0) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(shore.1) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(bed) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(dst.0) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(dst.1) },
            wgpu::BindGroupEntry { binding: 7, resource: job_buf.as_entire_binding() },
        ],
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(strip.count.div_ceil(8), TEXELS.div_ceil(8), 1);
    }
    keep.buffers.extend([map_buf, water_buf, job_buf]);
    keep.groups.push(group);
}

fn write_disc(device: &wgpu::Device, pipeline: &wgpu::ComputePipeline, encoder: &mut wgpu::CommandEncoder, keep: &mut Keep, uniform: &LevelMapUniform, disc: &Disc, dst: (&wgpu::TextureView, &wgpu::TextureView)) {
    let map_buf = uniform_buf(device, &bytes(uniform));
    let disc_buf = uniform_buf(device, &bytes(disc));
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("level_map_test_disc"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: map_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: disc_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(dst.0) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(dst.1) },
        ],
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(TEXELS.div_ceil(8), TEXELS.div_ceil(8), LEVELS);
    }
    keep.buffers.extend([map_buf, disc_buf]);
    keep.groups.push(group);
}

fn read_map(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, texel_bytes: u32) -> Vec<u8> {
    let row = TEXELS * texel_bytes;
    assert_eq!(row % 256, 0, "copy rows are 256-byte aligned");
    let size = u64::from(row * TEXELS * LEVELS);
    let staging = device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut e = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    e.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &staging, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(TEXELS) } },
        wgpu::Extent3d { width: TEXELS, height: TEXELS, depth_or_array_layers: LEVELS },
    );
    queue.submit([e.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = staging.get_mapped_range(..).expect("mapped");
    mapped.to_vec()
}

fn texel_offset(layout: &LevelMapLayout, eye: DVec2, level: u32, p: DVec2) -> usize {
    let cell = layout.address(level, eye, layout.texel_at(level, eye, p));
    layout.texel_index(cell) + (level as usize) * (TEXELS * TEXELS) as usize
}

fn read_a(a: &[u8], layout: &LevelMapLayout, eye: DVec2, level: u32, p: DVec2) -> [f32; 4] {
    let i = texel_offset(layout, eye, level, p) * 16;
    std::array::from_fn(|k| f32::from_le_bytes(a[i + 4 * k..i + 4 * k + 4].try_into().expect("4")))
}

fn read_b(b: &[u8], layout: &LevelMapLayout, eye: DVec2, level: u32, p: DVec2) -> [f32; 4] {
    let i = texel_offset(layout, eye, level, p) * 8;
    std::array::from_fn(|k| crate::f16_to_f32(u16::from_le_bytes(b[i + 2 * k..i + 2 * k + 2].try_into().expect("2"))))
}

fn near(got: [f32; 4], want: [f32; 4], tol: f32, what: &str) {
    for (g, w) in got.iter().zip(want.iter()) {
        assert!(g.is_finite() && (g - w).abs() <= tol, "{what}: got {got:?}, want {want:?}");
    }
}

/// The default texel is the sea's: level 0 rel. sea, ground from the shore field (-slope x distance),
/// weight 0, no body, sea share 1; an input's disc at level 0.3 overwrites inside only; a move
/// keeps the stored texels where they are and composes the entering strips; a point still reads the
/// same after the move.
#[test]
#[allow(clippy::similar_names)]
fn a_disc_written_at_level_0_3_reads_back_and_survives_a_move() {
    let Some(adapter) = crate::foam_gpu_tests::adapter() else {
        eprintln!("no wgpu adapter; skipping the water level map test");
        return;
    };
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
    let main = compile_module(&device, &["shaders", "water_level_map"]);
    let harness = compile_module(&device, &["shaders", "level_map_test"]);
    let default_pipe = compute_pipeline(&device, &main, "compose_default");
    let disc_pipe = compute_pipeline(&device, &harness, "write_disc");

    let layout = LevelMapLayout { levels: LEVELS, texels: TEXELS, finest: f64::from(FINEST) };
    let (tex_a, view_a) = map_texture(&device, wgpu::TextureFormat::Rgba32Float);
    let (tex_b, view_b) = map_texture(&device, wgpu::TextureFormat::Rgba16Float);

    // A shore field over render-space x in [-30, 14], z in [-30, 50]: distance 10 m, bed slope 0.1,
    // so ground = -1 m inside the field and -12.8 m beyond it (range 256 m at the fallback 0.05 slope).
    let sample_usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
    let (shore_tex, shore_view) = flat_texture(&device, wgpu::TextureFormat::Rgba16Float, 1, 1, sample_usage);
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &shore_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &[10.0f32, 1.0, 0.0, 0.0].iter().flat_map(|v| crate::f16_bits(*v).to_le_bytes()).collect::<Vec<u8>>(),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: Some(1) },
        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
    );
    let (bed_tex, bed_view) = flat_texture(&device, wgpu::TextureFormat::R16Float, 1, 1, sample_usage);
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &bed_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &crate::f16_bits(0.1).to_le_bytes(),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2), rows_per_image: Some(1) },
        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
    );
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor { address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge, mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });

    let mut water = crate::WaterParams::default();
    water.waves.w = 1.0;
    water.shore2.x = 256.0;
    water.swash2.z = 0.05;
    water.shore = Vec4::new(-30.0, -30.0, 1.0 / 44.0, 1.0 / 80.0);

    let eye = DVec2::new(10.0, -4.0);
    let centre = DVec2::new(10.5, -3.5);
    let disc = Disc { centre_radius: Vec4::new(centre.x as f32, centre.y as f32, 2.0, 0.0), level_ground: Vec4::new(0.3, -2.5, 0.0, 0.0), weight_body: Vec4::new(1.0, 7.0, 0.0, 0.0), flow_foam: Vec4::new(0.2, -0.4, 0.6, 0.25) };

    // 1. The fresh default over every level.
    let u1 = uniform_for(layout, eye, IVec3::ZERO, 0.0);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut keep = Keep::default();
    for level in 0..LEVELS {
        compose(&device, &default_pipe, &mut encoder, &mut keep, &u1, &water, (&shore_view, &sampler), &bed_view, (&view_a, &view_b), Strip { level, axis: Axis::X, start: 0, count: TEXELS });
    }
    queue.submit([encoder.finish()]);
    let (a, b) = (read_map(&device, &queue, &tex_a, 16), read_map(&device, &queue, &tex_b, 8));
    let inside = |level: u32| {
        let cell = layout.texel_at(level, eye, centre);
        let p = layout.texel_centre(level, eye, cell);
        assert!(p.distance(centre) <= 2.0, "inside point level {level}");
        p
    };
    let outside = |level: u32| {
        let p = layout.texel_centre(level, eye, layout.texel_at(level, eye, DVec2::new(7.0, -7.0)));
        assert!(p.distance(centre) > 2.0 && p.x < 14.0, "outside point level {level}: {p:?}");
        p
    };
    for level in 0..LEVELS {
        near(read_a(&a, &layout, eye, level, outside(level)), [0.0, -0.99976, 0.0, 0.0], 1e-3, "default A");
        near(read_b(&b, &layout, eye, level, outside(level)), [0.0, 0.0, 0.0, 1.0], 1e-3, "default B");
    }

    // 2. An input writes a disc at level 0.3: inside reads the disc on every level, outside stays the sea default.
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut keep = Keep::default();
    write_disc(&device, &disc_pipe, &mut encoder, &mut keep, &u1, &disc, (&view_a, &view_b));
    queue.submit([encoder.finish()]);
    let (a, b) = (read_map(&device, &queue, &tex_a, 16), read_map(&device, &queue, &tex_b, 8));
    for level in 0..LEVELS {
        near(read_a(&a, &layout, eye, level, inside(level)), [0.3, -2.5, 1.0, 7.0], 1e-6, "disc A");
        near(read_b(&b, &layout, eye, level, inside(level)), [0.2, -0.4, 0.6, 0.25], 2e-3, "disc B");
        near(read_a(&a, &layout, eye, level, outside(level)), [0.0, -0.99976, 0.0, 0.0], 1e-3, "outside A");
        near(read_b(&b, &layout, eye, level, outside(level)), [0.0, 0.0, 0.0, 1.0], 1e-3, "outside B");
    }

    // 3. Move the eye: compose the entering strips alone, no input: the texels that stay keep their address.
    let eye2 = DVec2::new(10.8, -3.6);
    let strips = layout.dirty_strips(eye, eye2);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut keep = Keep::default();
    let u2 = uniform_for(layout, eye2, IVec3::ZERO, 0.0);
    for strip in &strips {
        compose(&device, &default_pipe, &mut encoder, &mut keep, &u2, &water, (&shore_view, &sampler), &bed_view, (&view_a, &view_b), *strip);
    }
    queue.submit([encoder.finish()]);
    let (a, b) = (read_map(&device, &queue, &tex_a, 16), read_map(&device, &queue, &tex_b, 8));
    let inside2 = |level: u32| {
        let cell = layout.texel_at(level, eye2, centre);
        let p = layout.texel_centre(level, eye2, cell);
        assert!(p.distance(centre) <= 2.0, "inside point after move, level {level}");
        p
    };
    let outside2 = |level: u32| {
        let p = layout.texel_centre(level, eye2, layout.texel_at(level, eye2, DVec2::new(7.0, -7.0)));
        assert!(p.distance(centre) > 2.0 && p.x < 14.0, "outside point after move, level {level}: {p:?}");
        p
    };
    for level in 0..LEVELS {
        near(read_a(&a, &layout, eye2, level, inside2(level)), [0.3, -2.5, 1.0, 7.0], 1e-6, "carried disc A");
        near(read_b(&b, &layout, eye2, level, inside2(level)), [0.2, -0.4, 0.6, 0.25], 2e-3, "carried disc B");
        near(read_a(&a, &layout, eye2, level, outside2(level)), [0.0, -0.99976, 0.0, 0.0], 1e-3, "carried default A");
        near(read_b(&b, &layout, eye2, level, outside2(level)), [0.0, 0.0, 0.0, 1.0], 1e-3, "carried default B");
    }
    // A texel the move put into the entering strip (level 0 local x 30, beyond the shore field) is the
    // fresh default: weight 0, ground from the range at the fallback beach slope (-0.05 x 256).
    let entering = {
        let low = layout.low_corner(0, eye2);
        let p = DVec2::new(low.x + 30.5 * f64::from(FINEST), low.y + 5.5 * f64::from(FINEST));
        assert!(p.x > 14.0, "beyond the shore field: {p:?}");
        p
    };
    near(read_a(&a, &layout, eye2, 0, entering), [0.0, -12.8, 0.0, 0.0], 1e-3, "entering strip A");
    near(read_b(&b, &layout, eye2, 0, entering), [0.0, 0.0, 0.0, 1.0], 1e-3, "entering strip B");

    // The draw's own read (`map_texel`) finds every texel of the window where the passes put it.
    let read_pipe = compute_pipeline(&device, &harness, "read_centres");
    let (seen_tex, seen_view) = map_texture(&device, wgpu::TextureFormat::Rgba32Float);
    let map_buf = uniform_buf(&device, &bytes(&u2));
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("level_map_test_read"),
        layout: &read_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 4, resource: map_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&view_a) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&seen_view) },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&read_pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(TEXELS.div_ceil(8), TEXELS.div_ceil(8), LEVELS);
    }
    queue.submit([encoder.finish()]);
    let (seen, local) = (read_map(&device, &queue, &seen_tex, 16), u2.local_order(&a, 16));
    assert_ne!(local, a, "the eye stands off the address origin");
    let texel = |map: &[u8], at: usize| -> [f32; 4] { std::array::from_fn(|k| f32::from_le_bytes(map[at + 4 * k..at + 4 * k + 4].try_into().expect("4"))) };
    for (level, z, x) in (0..LEVELS).flat_map(|l| (1..TEXELS - 2).flat_map(move |z| (1..TEXELS - 2).map(move |x| (l, z, x)))) {
        let at = ((level * TEXELS + z) * TEXELS + x) as usize * 16;
        near(texel(&seen, at), texel(&local, at), 2e-2, &format!("read at level {level} ({x}, {z})"));
    }

    // 4. The input writes again at the new eye: the disc recomputes at its world place, outside stays default.
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut keep = Keep::default();
    write_disc(&device, &disc_pipe, &mut encoder, &mut keep, &u2, &disc, (&view_a, &view_b));
    queue.submit([encoder.finish()]);
    let (a, b) = (read_map(&device, &queue, &tex_a, 16), read_map(&device, &queue, &tex_b, 8));
    for level in 0..LEVELS {
        near(read_a(&a, &layout, eye2, level, inside2(level)), [0.3, -2.5, 1.0, 7.0], 1e-6, "rewritten disc A");
        near(read_b(&b, &layout, eye2, level, inside2(level)), [0.2, -0.4, 0.6, 0.25], 2e-3, "rewritten disc B");
        near(read_a(&a, &layout, eye2, level, outside2(level)), [0.0, -0.99976, 0.0, 0.0], 1e-3, "rewritten outside A");
    }
}

/// BG-349: where the clipmap draws a river (the shore square), a wader's ripples show as on the river's own mesh: matched against the
/// river's level and by light only. The sea is raised by them as before, inside the square and outside the map.
#[test]
fn ripples_raise_the_sea_and_not_a_river_the_clipmap_draws() {
    let Some(adapter) = crate::foam_gpu_tests::adapter() else {
        eprintln!("SKIPPED: no wgpu adapter");
        return;
    };
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
    let module = compile_module(&device, &["shaders", "level_map_test"]);
    let pipeline = compute_pipeline(&device, &module, "react");
    // Outside the map, the sea in the square, a river 3 m up, halfway through its mouth, the river with the switch at 1.
    let waters: [[f32; 4]; 5] = [[9.0, 0.0, 1.0, 0.0], [0.4, 1.0, 1.0, 0.0], [3.0, 1.0, 0.0, 0.0], [1.0, 1.0, 0.5, 0.0], [3.0, 1.0, 0.0, 1.0]];
    let want: [[f32; 2]; 5] = [[0.0, 1.0], [0.0, 1.0], [3.0, 0.0], [0.5, 0.5], [3.0, 1.0]];
    let data: Vec<u8> = waters.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &data, usage: wgpu::BufferUsages::STORAGE });
    let size = data.len() as u64;
    let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let output = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let back = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 7, resource: input.as_entire_binding() }, wgpu::BindGroupEntry { binding: 8, resource: output.as_entire_binding() }],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(waters.len() as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &back, 0, size);
    queue.submit([encoder.finish()]);
    back.map_async(wgpu::MapMode::Read, .., |r| r.expect("mapped"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let got: Vec<f32> = back.get_mapped_range(..).expect("mapped").as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    for (k, w) in want.iter().enumerate() {
        assert!((got[4 * k] - w[0]).abs() < 1e-5 && (got[4 * k + 1] - w[1]).abs() < 1e-5, "water {k}: {:?}, wanted {w:?}", &got[4 * k..4 * k + 2]);
    }
    // Both halves of the draw go by them.
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/shaders/water_material.wesl")).expect("source");
    assert!(src.contains("reacts_at(x0, reacts_level(m, water.clip.w)).x * reacts_lift(m, water.reactive2.y - 1.0)"), "the clipmap's vertices");
    assert!(src.contains("var own_level = reacts_level(ms, water.clip.w);"), "the clipmap's light");
}
