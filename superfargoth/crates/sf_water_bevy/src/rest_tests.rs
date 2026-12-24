//! J4 (`water-seams.md` "4. Networks into the map"): the `"rest"` input of the water level map in a headless
//! wgpu run. A solved channel network's map readback equals `Network::sample` within 5 mm on the river (level,
//! ground, flow), a texel one past its shore takes the body's level (dilation) and texels two away keep the
//! sea default; a guide body's polygon and ribbon match the CPU query, dilated texture the same way.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::too_many_lines, clippy::similar_names, clippy::many_single_char_names)]

use bevy_math::{DVec2, DVec3, IVec3, Vec4};
use bevy_render::render_resource::encase::UniformBuffer;
use bevy_render::render_resource::ShaderType;
use sf_water::level_map::{Axis, LevelMapLayout, Strip};
use sf_water::network::{Area, Inflow, Network, NetworkInput, NetworkSettings, Outlet};
use sf_water::query::WorldspaceWater;
use sf_water::records::{RiverPoint, WaterBody, WaterKind, WaterShape, WaveTerms};
use sf_coords::WorldPos;
use sf_water::{NetworkRest, RecordId, ShapeRest, WorldspaceId};
use wgpu::util::DeviceExt as _;

use crate::level_map::{still_strips, strip_dispatch, strip_job, uniform_for};
use crate::rest::{RestBodies, RestBodySource, RestGpu, RestUniform};

const TEXELS: u32 = 32;
const LEVELS: u32 = 3;
const FINEST: f32 = 0.5;

fn bytes<T: ShaderType + bevy_render::render_resource::encase::private::WriteInto>(v: &T) -> Vec<u8> {
    let mut b = UniformBuffer::new(Vec::<u8>::new());
    b.write(v).expect("uniform");
    b.into_inner()
}

fn uniform_buf(device: &wgpu::Device, data: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: data, usage: wgpu::BufferUsages::UNIFORM })
}

fn linear_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("rest_level_map_test"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..wgpu::SamplerDescriptor::default()
    })
}

fn map_texture(device: &wgpu::Device, format: wgpu::TextureFormat) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rest_level_map_test"),
        size: wgpu::Extent3d { width: TEXELS, height: TEXELS, depth_or_array_layers: LEVELS },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    (texture, view)
}

fn read_map(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, texel_bytes: u32) -> Vec<u8> {
    let row = TEXELS * texel_bytes;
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

fn texel_at(map: &[u8], level: u32, i: u32, j: u32, as_f32: bool) -> [f32; 4] {
    let texel_bytes = if as_f32 { 16 } else { 8 };
    let layer = (TEXELS * TEXELS) as usize * texel_bytes;
    let o = layer * level as usize + ((j * TEXELS + i) as usize) * texel_bytes;
    if as_f32 {
        std::array::from_fn(|k| f32::from_le_bytes(map[o + 4 * k..o + 4 * k + 4].try_into().expect("4")))
    } else {
        std::array::from_fn(|k| crate::f16_to_f32(u16::from_le_bytes(map[o + 2 * k..o + 2 * k + 2].try_into().expect("2"))))
    }
}

fn seed_default(queue: &wgpu::Queue, map_a: &wgpu::Texture, map_b: &wgpu::Texture) {
    let layers = (TEXELS * TEXELS) as usize * LEVELS as usize;
    let default_a: Vec<u8> = [0.0_f32, -2.0, 0.0, -1.0].iter().flat_map(|v| v.to_le_bytes()).cycle().take(layers * 16).collect();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: map_a, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &default_a,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TEXELS * 16), rows_per_image: Some(TEXELS) },
        wgpu::Extent3d { width: TEXELS, height: TEXELS, depth_or_array_layers: LEVELS },
    );
    let default_b: Vec<u8> = [0.0_f32, 0.0, 0.0, 1.0].iter().flat_map(|v| crate::f16_bits(*v).to_le_bytes()).cycle().take(layers * 8).collect();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: map_b, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &default_b,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TEXELS * 8), rows_per_image: Some(TEXELS) },
        wgpu::Extent3d { width: TEXELS, height: TEXELS, depth_or_array_layers: LEVELS },
    );
}

fn flat_texture(device: &wgpu::Device, label: &str, format: wgpu::TextureFormat) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn ground_inputs(device: &wgpu::Device, queue: &wgpu::Queue) -> ((wgpu::Texture, wgpu::TextureView), (wgpu::Texture, wgpu::TextureView), wgpu::Sampler) {
    let (shore, shore_view) = flat_texture(device, "rest.shore.test", wgpu::TextureFormat::Rgba16Float);
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &shore, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &[10.0_f32, 1.0, 0.0, 0.0].iter().flat_map(|v| crate::f16_bits(*v).to_le_bytes()).collect::<Vec<u8>>(),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: Some(1) },
        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
    );
    let (bed, bed_view) = flat_texture(device, "rest.bed.test", wgpu::TextureFormat::R16Float);
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &bed, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &crate::f16_bits(0.1).to_le_bytes(),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2), rows_per_image: Some(1) },
        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
    );
    ((shore, shore_view), (bed, bed_view), linear_sampler(device))
}

#[allow(clippy::too_many_arguments)]
fn run_rest(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipeline: &wgpu::ComputePipeline,
    map_uniform: &crate::LevelMapUniform,
    water: &crate::WaterParams,
    shore: (&wgpu::TextureView, &wgpu::Sampler, &wgpu::TextureView),
    gpu: &RestGpu,
    origin: [f32; 3],
    map: (&wgpu::TextureView, &wgpu::TextureView),
    strips: &[Strip],
) {
    let map_buf = uniform_buf(device, &bytes(map_uniform));
    let water_buf = uniform_buf(device, &bytes(water));
    let rest_buf = uniform_buf(device, &bytes(&RestUniform { origin: Vec4::new(origin[0], origin[1], origin[2], 0.0), count: gpu.count, pad0: 0, pad1: 0, pad2: 0 }));
    let groups: Vec<(wgpu::BindGroup, [u32; 3])> = strips.iter().map(|strip| {
    let strip_buf = uniform_buf(device, &bytes(&strip_job(strip)));
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rest_level_map"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: map_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: rest_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: water_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(shore.0) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(shore.1) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(shore.2) },
            wgpu::BindGroupEntry { binding: 6, resource: gpu.bodies.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 7, resource: gpu.cells.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 8, resource: gpu.slots.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 9, resource: gpu.cuts.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 10, resource: gpu.shape.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 11, resource: gpu.rings.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(map.0) },
            wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(map.1) },
            wgpu::BindGroupEntry { binding: 14, resource: strip_buf.as_entire_binding() },
        ],
    });
    (group, strip_dispatch(strip, TEXELS))
    }).collect();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        for (group, d) in &groups {
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(d[0], d[1], d[2]);
        }
    }
    queue.submit([encoder.finish()]);
}

fn water_params() -> crate::WaterParams {
    let mut water = crate::WaterParams::default();
    water.waves.w = 1.0;
    water.shore2.x = 256.0;
    water.swash2.z = 0.05;
    water.shore = Vec4::new(-30.0, -30.0, 1.0 / 44.0, 1.0 / 80.0);
    water
}

const OFFSETS: [(f32, f32); 8] = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)];

fn channel() -> Network {
    let ground = |p: DVec2| (p.x > 0.0 && p.x < 30.0).then(|| -0.005 * p.x + (p.y.abs() - 3.0).max(0.0) * 4.0);
    let band = |x: f64| Area::Band { from: DVec2::new(x, -3.0), to: DVec2::new(x, 3.0), half_width: 1.0 };
    let input = NetworkInput {
        ground: &ground,
        inflows: &[Inflow { area: band(1.0), discharge: 2.0 }],
        outlets: &[Outlet { area: band(29.0), level: Some(0.0) }],
        pools: &[],
    };
    Network::solve(&input, &NetworkSettings::default()).expect("a channel")
}

/// The map readback of a solved channel network equals `Network::sample` within 5 mm on the river; a texel one
/// map texel past the wet cells takes the body's level (dilation) and texels further out stay the sea default.
#[test]
fn the_rest_input_reads_the_network_like_the_cpu_and_dilates_one_texel() {
    let Some(adapter) = crate::foam_gpu_tests::adapter() else {
        eprintln!("no wgpu adapter; skipping the rest rest-level-map test");
        return;
    };
    let desc = wgpu::DeviceDescriptor { required_features: wgpu::Features::FLOAT32_FILTERABLE, ..wgpu::DeviceDescriptor::default() };
    let (device, queue) = match futures_lite::future::block_on(adapter.request_device(&desc)) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("adapter {:?} failed request_device: {e}; skipping the rest rest-level-map test", adapter.get_info().name);
            return;
        }
    };
    let wgsl = crate::shader_tests::compile(crate::rest::REST_SHADER, &[]).expect("rest_level_map links");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rest_level_map"), source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Owned(wgsl)) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("rest_level_map"),
        layout: None,
        module: &module,
        entry_point: Some("compose_rest"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });

    let network = channel();
    let rest = NetworkRest::of(&network);
    let mut bodies = RestBodies::default();
    bodies.set("river", 0, RestBodySource::Network(rest));
    // Drawn by its own mesh (J5 amended): its own texels carry mesh share 1, the dilated ones 0.
    bodies.set_drawn("river", true);
    let gpu = crate::rest::build_gpu(&device, bodies.bodies(), bodies.revision()).expect("drawable bodies");

    let layout = LevelMapLayout { levels: LEVELS, texels: TEXELS, finest: f64::from(FINEST) };
    let eye = DVec2::new(15.0, 0.0);
    let map_uniform = uniform_for(layout, eye, IVec3::ZERO, 0.0);
    let water = water_params();
    let (shore, bed, sampler) = ground_inputs(&device, &queue);
    let (map_a, map_a_view) = map_texture(&device, wgpu::TextureFormat::Rgba32Float);
    let (map_b, map_b_view) = map_texture(&device, wgpu::TextureFormat::Rgba16Float);
    seed_default(&queue, &map_a, &map_b);
    run_rest(&device, &queue, &pipeline, &map_uniform, &water, (&shore.1, &sampler, &bed.1), &gpu, [0.0; 3], (&map_a_view, &map_b_view), &still_strips(&layout, true, eye, eye, Vec::new()));
    let a = map_uniform.local_order(&read_map(&device, &queue, &map_a, 16), 16);
    let b = map_uniform.local_order(&read_map(&device, &queue, &map_b, 8), 8);

    let (mut covered, mut dilated, mut default) = (0, 0, 0);
    for level in 0..LEVELS {
        let o = map_uniform.origins[level as usize];
        let t = f64::from(o.z);
        for j in 0..TEXELS {
            for i in 0..TEXELS {
                let xz = DVec2::new(f64::from(o.x) + (f64::from(i) + 0.5) * t, f64::from(o.y) + (f64::from(j) + 0.5) * t);
                let own = network.sample(xz);
                let dil = if own.is_none() {
                    OFFSETS.iter().find_map(|&(dx, dz)| network.sample(xz + DVec2::new(f64::from(dx), f64::from(dz)) * t))
                } else {
                    None
                };
                let got_a = texel_at(&a, level, i, j, true);
                let got_b = texel_at(&b, level, i, j, false);
                match (own, dil) {
                    (Some(s), _) | (None, Some(s)) => {
                        if own.is_some() {
                            covered += 1;
                        } else {
                            dilated += 1;
                        }
                        let want_level = s.level as f32;
                        let want_ground = (s.level - s.depth) as f32;
                        assert!((got_a[0] - want_level).abs() < 5e-3, "level {level} ({i},{j}) {xz:?}: map {} vs network {want_level}", got_a[0]);
                        assert!((got_a[1] - want_ground).abs() < 5e-3, "ground {level} ({i},{j}): map {} vs {want_ground}", got_a[1]);
                        assert!((got_a[2] - 1.0).abs() < 1e-4, "weight at covered texel {got_a:?}");
                        let share = if own.is_some() { 1.0 } else { 0.0 };
                        assert!((got_a[3] - share).abs() < 1e-4, "mesh share {share} at {level} ({i},{j}): {got_a:?}");
                        let (fx, fz) = (s.current.x as f32, s.current.y as f32);
                        assert!((got_b[0] - fx).abs() < 5e-3 && (got_b[1] - fz).abs() < 5e-3, "flow {level} ({i},{j}): map {got_b:?} vs {}", s.current);
                        assert!(got_b[2].abs() < 1e-4 && got_b[3].abs() < 1e-4, "foam/sea share at held water: {got_b:?}");
                    }
                    (None, None) => {
                        default += 1;
                        let want_a = [0.0, -2.0, 0.0, -1.0];
                        for (g, w) in got_a.iter().zip(want_a.iter()) {
                            assert!((g - w).abs() < 1e-4, "default texel {level} ({i},{j}) changed: {got_a:?}");
                        }
                        assert!((got_b[3] - 1.0).abs() < 1e-3 && got_b[0].abs() < 1e-3, "default B {level} ({i},{j}): {got_b:?}");
                    }
                }
            }
        }
    }
    println!("rest network map: {covered} covered, {dilated} dilated, {default} default texels");
    assert!(covered > 100, "the river covers the map: {covered}");
    assert!(dilated > 10, "the input dilates one texel past the shore: {dilated}");
    assert!(default > 100, "the rest of the map stays the sea default: {default}");
}

/// A guide body's polygon and ribbon raster to their rest level and flow (the query's values), with the same
/// one-texel dilation; the default stays outside.
#[test]
fn the_rest_input_reads_guide_bodies_like_the_query() {
    let Some(adapter) = crate::foam_gpu_tests::adapter() else {
        eprintln!("no wgpu adapter; skipping the rest rest-level-map test");
        return;
    };
    let desc = wgpu::DeviceDescriptor { required_features: wgpu::Features::FLOAT32_FILTERABLE, ..wgpu::DeviceDescriptor::default() };
    let (device, queue) = match futures_lite::future::block_on(adapter.request_device(&desc)) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("adapter {:?} failed request_device: {e}; skipping the rest rest-level-map test", adapter.get_info().name);
            return;
        }
    };
    let wgsl = crate::shader_tests::compile(crate::rest::REST_SHADER, &[]).expect("rest_level_map links");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rest_level_map"), source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Owned(wgsl)) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("rest_level_map"),
        layout: None,
        module: &module,
        entry_point: Some("compose_rest"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });

    let ws = WorldspaceId::new("test");
    let lake = WaterBody {
        id: RecordId::new("guide:lake:1"),
        worldspace: ws.clone(),
        kind: WaterKind::Lake,
        shape: WaterShape::Polygon {
            outline: vec![DVec2::new(2.0, 2.0), DVec2::new(12.0, 2.0), DVec2::new(12.0, 10.0), DVec2::new(2.0, 10.0)],
            holes: vec![],
        },
        level: 3.0,
        priority: 0,
        optics: None,
        flow: None,
        waves: WaveTerms::for_kind(WaterKind::Lake),
    };
    let river = WaterBody {
        id: RecordId::new("guide:river:1:0"),
        worldspace: ws.clone(),
        kind: WaterKind::River,
        shape: WaterShape::Ribbon {
            spline: vec![
                RiverPoint { center: DVec2::new(4.0, 28.0), width: 5.0, height: 4.0, flow_speed: 1.5, river_ness: 1.0 },
                RiverPoint { center: DVec2::new(26.0, 30.0), width: 4.0, height: 2.0, flow_speed: 0.5, river_ness: 1.0 },
            ],
        },
        level: 4.0,
        priority: 0,
        optics: None,
        flow: None,
        waves: WaveTerms::for_kind(WaterKind::River),
    };
    let query = WorldspaceWater::new(vec![lake.clone(), river.clone()]);
    let lake_rest = ShapeRest::of(&lake).expect("a polygon");
    let river_rest = ShapeRest::of(&river).expect("a ribbon");
    let mut bodies = RestBodies::default();
    bodies.set("guide:lake:1", 0, RestBodySource::Shape(lake_rest.clone()));
    bodies.set("guide:river:1:0", 0, RestBodySource::Shape(river_rest.clone()));
    let gpu = crate::rest::build_gpu(&device, bodies.bodies(), bodies.revision()).expect("drawable bodies");

    let layout = LevelMapLayout { levels: LEVELS, texels: TEXELS, finest: f64::from(FINEST) };
    let eye = DVec2::new(15.0, 15.0);
    let map_uniform = uniform_for(layout, eye, IVec3::ZERO, 0.0);
    let water = water_params();
    let (shore, bed, sampler) = ground_inputs(&device, &queue);
    let (map_a, map_a_view) = map_texture(&device, wgpu::TextureFormat::Rgba32Float);
    let (map_b, map_b_view) = map_texture(&device, wgpu::TextureFormat::Rgba16Float);
    seed_default(&queue, &map_a, &map_b);
    // In strips that make up each level, columns on the even ones and rows on the odd: the same map as in one piece.
    let pieces: Vec<Strip> = (0..LEVELS)
        .flat_map(|level| [(0, 5), (5, 11), (16, TEXELS - 16)].map(|(start, count)| Strip { level, axis: if level % 2 == 0 { Axis::X } else { Axis::Z }, start, count }))
        .collect();
    run_rest(&device, &queue, &pipeline, &map_uniform, &water, (&shore.1, &sampler, &bed.1), &gpu, [0.0; 3], (&map_a_view, &map_b_view), &pieces);
    let a = map_uniform.local_order(&read_map(&device, &queue, &map_a, 16), 16);
    let b = map_uniform.local_order(&read_map(&device, &queue, &map_b, 8), 8);

    // Render order: the lake and the river (same priority, id order); the body index is their place in it.
    let index_of = |id: &str| bodies.bodies().iter().position(|x| x.id == id).expect("in the list") as f32;
    let (mut covered, mut dilated, mut default) = (0, 0, 0);
    for level in 0..LEVELS {
        let o = map_uniform.origins[level as usize];
        let t = f64::from(o.z);
        for j in 0..TEXELS {
            for i in 0..TEXELS {
                let xz = DVec2::new(f64::from(o.x) + (f64::from(i) + 0.5) * t, f64::from(o.y) + (f64::from(j) + 0.5) * t);
                let want_own = query.sample(WorldPos::from_f64(DVec3::new(xz.x, 0.0, xz.y)));
                let dil = if want_own.is_none() {
                    OFFSETS.iter().find_map(|&(dx, dz)| {
                        let q = xz + DVec2::new(f64::from(dx), f64::from(dz)) * t;
                        let who = query.sample(WorldPos::from_f64(DVec3::new(q.x, 0.0, q.y)))?;
                        let rest = if who.body == lake.id { &lake_rest } else { &river_rest };
                        rest.sample(q).map(|(h, f)| (who.body.clone(), h, f))
                    })
                } else {
                    None
                };
                let got_a = texel_at(&a, level, i, j, true);
                let got_b = texel_at(&b, level, i, j, false);
                let covered_sample = want_own.map(|s| (s.body, s.height, DVec2::new(f64::from(s.velocity.x), f64::from(s.velocity.z))));
                match (covered_sample, dil) {
                    (Some((body, h, f)), _) => {
                        covered += 1;
                        check_shape_texel(level, i, j, xz, &body, h, f, &index_of, got_a, got_b);
                    }
                    (None, Some((body, h, f))) => {
                        dilated += 1;
                        check_shape_texel(level, i, j, xz, &body, h, f, &index_of, got_a, got_b);
                    }
                    (None, None) => {
                        default += 1;
                        assert!((got_a[2]).abs() < 1e-4 && (got_a[0]).abs() < 1e-4 && (got_a[3] + 1.0).abs() < 1e-3, "default A {level} ({i},{j}): {got_a:?}");
                        assert!((got_b[3] - 1.0).abs() < 1e-3, "default B {level} ({i},{j}): {got_b:?}");
                    }
                }
            }
        }
    }
    println!("rest guide map: {covered} covered, {dilated} dilated, {default} default texels");
    assert!(covered > 100, "the lake and the ribbon cover the map: {covered}");
    assert!(dilated > 10, "guide bodies dilate one texel: {dilated}");
    assert!(default > 100, "the rest of the map stays the sea default: {default}");
}

#[allow(clippy::too_many_arguments)]
fn check_shape_texel(level: u32, i: u32, j: u32, xz: DVec2, body: &RecordId, height: f64, flow: DVec2, index_of: &dyn Fn(&str) -> f32, got_a: [f32; 4], got_b: [f32; 4]) {
    assert!((f64::from(got_a[0]) - height).abs() < 5e-3, "shape level {level} ({i},{j}) {xz:?}: map {} vs {height}", got_a[0]);
    assert!(got_a[1].is_finite() && (got_a[2] - 1.0).abs() < 1e-4, "shape ground/weight {level} ({i},{j}): {got_a:?}");
    // Guide shapes here are drawn by the clipmap: mesh share 0 (the index stays in the body record, `info.z`).
    let _ = index_of;
    assert!(got_a[3].abs() < 1e-4, "shape mesh share {level} ({i},{j}): {got_a:?} for {body:?}");
    assert!((f64::from(got_b[0]) - flow.x).abs() < 5e-3 && (f64::from(got_b[1]) - flow.y).abs() < 5e-3, "shape flow {level} ({i},{j}): map {got_b:?} vs {flow:?}");
    assert!(got_b[2].abs() < 1e-4 && got_b[3].abs() < 1e-4, "shape foam/sea share {level} ({i},{j}): {got_b:?}");
}
