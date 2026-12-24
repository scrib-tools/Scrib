//! M3: the shore window as an input of the water level map (`shore_level_map.wesl`, `level_map.rs`). The uniform
//! places the window and its per-level texel rectangles under the floating origin; a headless wgpu run of the
//! shipped shader checks the map write against crafted surface mips (mip chosen by the map level's texel size,
//! weight = Swash's domain mask, weight 0 outside); a second run feeds the solver's own `surface`, `flow` and
//! `foam` with a pinned still sea at +0.3 m.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::too_many_lines, clippy::similar_names)]

use std::borrow::Cow;

use bevy_math::{DVec2, IVec3, UVec4, Vec2, Vec4};
use bevy_render::render_resource::ShaderType;
use bevy_render::render_resource::encase::UniformBuffer;
use sf_water_bevy::{LevelMapFrame, LevelMapSettings, uniform_for};
use wgpu::util::DeviceExt as _;

use crate::level_map::{ShoreLevelUniform, ShoreMapWindow, shore_level_uniform};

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

const CELLS: u32 = 256;
const DOMAIN: f32 = 64.0;
const TEXELS: u32 = 32;

fn bytes<T: ShaderType + bevy_render::render_resource::encase::private::WriteInto>(v: &T) -> Vec<u8> {
    let mut b = UniformBuffer::new(Vec::<u8>::new());
    b.write(v).expect("uniform");
    b.into_inner()
}

fn uniform_buf(device: &wgpu::Device, data: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: data, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST })
}

fn compute_pipeline(device: &wgpu::Device, wgsl: &str, entry: &str) -> wgpu::ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shore_level_map"), source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl.to_string())) });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("shore_level_map"),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn linear_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shore_level_map_test"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..wgpu::SamplerDescriptor::default()
    })
}

/// A `texels`² `levels`-layer map texture (`Rgba32Float` or `Rgba16Float`), storage + copy source.
fn map_texture(device: &wgpu::Device, format: wgpu::TextureFormat, texels: u32, levels: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shore_level_map_test"),
        size: wgpu::Extent3d { width: texels, height: texels, depth_or_array_layers: levels },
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

/// Reads every layer of a `texels`² map texture into bytes (rows padded to 256; texels*16 and texels*8 are already
/// multiples of 256 for texels = 32).
fn read_map(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, texels: u32, levels: u32, texel_bytes: u32) -> Vec<u8> {
    let row = texels * texel_bytes;
    assert_eq!(row % 256, 0, "copy rows are 256-byte aligned");
    let size = u64::from(row * texels * levels);
    let staging = device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut e = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    e.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &staging, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(texels) } },
        wgpu::Extent3d { width: texels, height: texels, depth_or_array_layers: levels },
    );
    queue.submit([e.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = staging.get_mapped_range(..).expect("mapped");
    mapped.to_vec()
}

fn texel_at(a_or_b: &[u8], texels: u32, _levels: u32, texel_bytes: u32, level: u32, cell: [u32; 2], as_f32: bool) -> [f32; 4] {
    let layer = (texels * texels) as usize * (texel_bytes as usize);
    let i = layer * level as usize + ((cell[1] * texels + cell[0]) as usize) * texel_bytes as usize;
    if as_f32 {
        std::array::from_fn(|k| f32::from_le_bytes(a_or_b[i + 4 * k..i + 4 * k + 4].try_into().expect("4")))
    } else {
        std::array::from_fn(|k| decode_f16(u16::from_le_bytes(a_or_b[i + 2 * k..i + 2 * k + 2].try_into().expect("2"))))
    }
}

/// The shore uniform places the window centre in render space under the floating origin, keeps the axes, carries
/// the sea-level offset, and gives each map level its texel rectangle inside the window's bounding box; a window
/// far from the eye touches no level.
#[test]
fn the_window_uniform_places_the_window_and_its_rects_under_the_floating_origin() {
    let layout = LevelMapSettings { levels: 8, texels: 32, finest_m: 0.125 }.layout();
    let eye = DVec2::new(13.0, -7.5);
    let origin_cell = IVec3::new(1, 2, -1);
    let frame = LevelMapFrame { layout, eye, origin_cell, sea_level: -0.2 };
    let ex = Vec2::new(0.8, 0.6);
    let ez = Vec2::new(-0.6, 0.8);
    let window = ShoreMapWindow { at: Vec2::new(13.0, -7.5), ex, ez, domain: 64.0, sea_level: 0.3, fade: 1.0 };
    let u = shore_level_uniform(&window, &frame);
    // Render-space centre: world minus origin_cell * GRID_CELL (256 m); sea offset: 0.3 world - 2*256 origin - (-0.2)
    // map sea level.
    let cell = f64::from(sf_coords::GRID_CELL);
    let want_at = DVec2::new(13.0 - f64::from(origin_cell.x) * cell, -7.5 - f64::from(origin_cell.z) * cell);
    assert!((f64::from(u.window.x) - want_at.x).abs() < 1e-3, "at.x {} vs {}", u.window.x, want_at.x);
    assert!((f64::from(u.window.y) - want_at.y).abs() < 1e-3, "at.y {} vs {}", u.window.y, want_at.y);
    assert_eq!(u.window.z, 64.0);
    assert!((u.window.w - (0.3 - 2.0 * 256.0 + 0.2)).abs() < 1e-3, "sea offset {}", u.window.w);
    assert_eq!(u.axes, Vec4::new(0.8, 0.6, -0.6, 0.8));
    assert_eq!(u.params, Vec4::new(1.0, 0.0, 0.0, 0.0));
    // The eye is the window centre: every level of the map has texels in the window's bounding box, clamped.
    for level in 0..layout.levels {
        let r = u.rects[level as usize];
        assert!(r.x < r.z && r.y < r.w && r.z <= layout.texels && r.w <= layout.texels, "level {level} rect {r:?}");
    }
    // Level 0 (4 m side) and level 2 (16 m side) lie wholly inside the 64 m window's bounding box.
    assert_eq!(u.rects[0], UVec4::new(0, 0, 32, 32));
    assert_eq!(u.rects[2], UVec4::new(0, 0, 32, 32));
    // A window 2000 m from the eye overlaps no level (the coarsest is 512 m wide).
    let far = ShoreMapWindow { at: Vec2::new(eye.x as f32 + 2000.0, eye.y as f32), ..window };
    let out = shore_level_uniform(&far, &frame);
    assert!(out.rects.iter().all(|r| r.z == 0 && r.w == 0), "a far window touched a level: {:?}", out.rects);
    // The fade rides in params.x.
    let faded = shore_level_uniform(&ShoreMapWindow { fade: 0.25, ..window }, &frame);
    assert_eq!(faded.params.x, 0.25);
}

/// The shader's uniforms match their Rust mirrors (`ShoreLevelUniform` is 48 B + 14 x 16 B = 272 B; the map
/// uniform is `sf_water_bevy::LevelMapUniform`).
#[test]
fn the_level_map_input_uniform_layouts_match_the_shader() {
    let wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_level_map", &[]).expect("shore_level_map links");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let span_with = |member: &str| {
        module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some(member)) => Some(u64::from(*span)),
            _ => None,
        })
    };
    assert_eq!(span_with("rects"), Some(ShoreLevelUniform::min_size().get()), "ShoreLevelUniform layout");
    assert_eq!(span_with("origins"), Some(sf_water_bevy::LevelMapUniform::min_size().get()), "LevelMapUniform layout");
    assert_eq!(ShoreLevelUniform::min_size().get(), 272, "window 16 + axes 16 + params 16 + 14 rects 224");
}

/// A synthetic still sea: the surface's six mips hold distinct levels/depths (0.3 + 0.1 m, 1.0 + 0.1 m), the flow
/// and foam textures constants. At map level L the texel nearest the window centre reads the surface mip chosen by
/// the level's texel size (Swash's `water_level_at`: fine mip 0 up to lod 0.5, then mip round(lod), clamped to the
/// last mip), level + the 0.3 m sea offset as A.x, ground = level - depth as A.y, weight = Swash's domain mask
/// (1 at the centre, 0.229 at 1 m from the rim, 0 outside left at the sea default), and flow/foam/sea share in B.
#[test]
fn the_shore_input_picks_the_mip_by_texel_size_and_leaves_outside_alone() {
    const LEVELS: u32 = 8;
    let Some(adapter) = crate::gpu_tests::adapter() else {
        eprintln!("no wgpu adapter; skipping the shore level map test");
        return;
    };
    let desc = wgpu::DeviceDescriptor { required_features: wgpu::Features::FLOAT32_FILTERABLE, ..wgpu::DeviceDescriptor::default() };
    let (device, queue) = match futures_lite::future::block_on(adapter.request_device(&desc)) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("adapter {:?} failed request_device: {e}; skipping the shore level map test", adapter.get_info().name);
            return;
        }
    };
    let wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_level_map", &[]).expect("shore_level_map links");
    let pipeline = compute_pipeline(&device, &wgsl, "compose_shore");

    let layout = LevelMapSettings { levels: LEVELS, texels: TEXELS, finest_m: 0.125 }.layout();
    let frame = LevelMapFrame { layout, eye: DVec2::ZERO, origin_cell: IVec3::ZERO, sea_level: 0.0 };
    let window = ShoreMapWindow { at: Vec2::ZERO, ex: Vec2::X, ez: Vec2::Y, domain: DOMAIN, sea_level: 0.3, fade: 1.0 };
    let map_uniform = uniform_for(layout, frame.eye, frame.origin_cell, frame.sea_level);
    let window_uniform = shore_level_uniform(&window, &frame);
    assert_eq!(window_uniform.window.w, 0.3);

    // Surface: 256² Rg32Float with six mips, each a constant (0.3 + 0.1 m, 1.0 + 0.1 m); 256 / 64 = 4 cells per metre,
    // so surface spacing ratio for map texel size t is t * 4, lod = log2(t * 4): levels 0, 1 -> mip 0; level 2 -> mip
    // 1 ... level 6 -> mip 5, level 7 -> clamped mip 5.
    let surface = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shore.surface.test"),
        size: wgpu::Extent3d { width: CELLS, height: CELLS, depth_or_array_layers: 1 },
        mip_level_count: 6,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for mip in 0..6u32 {
        let side = CELLS >> mip;
        let level = 0.3 + 0.1 * mip as f32;
        let depth = 1.0 + 0.1 * mip as f32;
        let row = (side * 8).div_ceil(256) * 256;
        let mut data = vec![0u8; (row * side) as usize];
        for j in 0..side {
            for i in 0..side {
                let o = (j * row + i * 8) as usize;
                data[o..o + 4].copy_from_slice(&level.to_le_bytes());
                data[o + 4..o + 8].copy_from_slice(&depth.to_le_bytes());
            }
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &surface, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(side) },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        );
    }
    let surface_view = surface.create_view(&wgpu::TextureViewDescriptor::default());
    let (flow, flow_view) = crate::gpu::make_texture(&device, "shore.flow.test", CELLS, CELLS, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
    let (foam, foam_view) = crate::gpu::make_texture(&device, "shore.foam.test", CELLS, CELLS, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
    let f16 = sf_shore::solids::f16_bits;
    let fill = |vals: [f32; 4]| -> Vec<u8> {
        let mut out = Vec::with_capacity(CELLS as usize * CELLS as usize * 8);
        for _ in 0..(CELLS * CELLS) {
            for v in vals {
                out.extend_from_slice(&f16(v).to_le_bytes());
            }
        }
        out
    };
    for (tex, vals) in [(&flow, [0.25f32, -0.5, 0.0, 0.0]), (&foam, [0.6f32, 0.0, 0.0, 0.0])] {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &fill(vals),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(CELLS * 8), rows_per_image: Some(CELLS) },
            wgpu::Extent3d { width: CELLS, height: CELLS, depth_or_array_layers: 1 },
        );
    }

    let (map_a, map_a_view) = map_texture(&device, wgpu::TextureFormat::Rgba32Float, TEXELS, LEVELS);
    let (map_b, map_b_view) = map_texture(&device, wgpu::TextureFormat::Rgba16Float, TEXELS, LEVELS);
    // Seed the map with the sea default: weight 0, level 0, ground -2, no body, sea share 1.
    let layers = (TEXELS * TEXELS) as usize;
    let default_a: Vec<u8> = [0.0f32, -2.0, 0.0, -1.0].iter().flat_map(|v| v.to_le_bytes()).cycle().take(layers * LEVELS as usize * 16).collect();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &map_a, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &default_a,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TEXELS * 16), rows_per_image: Some(TEXELS) },
        wgpu::Extent3d { width: TEXELS, height: TEXELS, depth_or_array_layers: LEVELS },
    );
    let default_b: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0].iter().flat_map(|v| f16(*v).to_le_bytes()).cycle().take(layers * LEVELS as usize * 8).collect();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &map_b, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &default_b,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TEXELS * 8), rows_per_image: Some(TEXELS) },
        wgpu::Extent3d { width: TEXELS, height: TEXELS, depth_or_array_layers: LEVELS },
    );

    let map_buf = uniform_buf(&device, &bytes(&map_uniform));
    let window_buf = uniform_buf(&device, &bytes(&window_uniform));
    let sampler = linear_sampler(&device);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shore_level_map"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: map_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: window_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&surface_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&flow_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&foam_view) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&sampler) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&map_a_view) },
            wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&map_b_view) },
            wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&foam_view) },
            wgpu::BindGroupEntry { binding: 9, resource: crate::join_tests::uniform_buf(&device, &[0u8; 16]).as_entire_binding() },
            wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&crate::join_tests::no_rim(&device)) },
            wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&crate::join_tests::no_river(&device)) },
        ],
    });
    {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(TEXELS.div_ceil(8), TEXELS.div_ceil(8), LEVELS);
        drop(pass);
        queue.submit([encoder.finish()]);
    }
    let a = map_uniform.local_order(&read_map(&device, &queue, &map_a, TEXELS, LEVELS, 16), 16);
    let b = map_uniform.local_order(&read_map(&device, &queue, &map_b, TEXELS, LEVELS, 8), 8);

    // Nearest texel to the window centre (render space) at each level.
    let nearest = |level: u32| -> ([u32; 2], [f32; 2]) {
        let o = map_uniform.origins[level as usize];
        let t = o.z;
        let mut best = ([0u32; 2], f32::MAX, [0.0f32; 2]);
        for j in 0..TEXELS {
            for i in 0..TEXELS {
                let p = [o.x + (i as f32 + 0.5) * t, o.y + (j as f32 + 0.5) * t];
                let d = (p[0] - window_uniform.window.x).powi(2) + (p[1] - window_uniform.window.y).powi(2);
                if d < best.1 {
                    best = ([i, j], d, p);
                }
            }
        }
        (best.0, best.2)
    };
    let mips = [0u32, 0, 1, 2, 3, 4, 5, 5];
    for level in 0..LEVELS {
        let (cell, p) = nearest(level);
        let mask = {
            let e = 0.5 * DOMAIN - p[0].abs().max(p[1].abs());
            let t = ((e - 0.1) / 2.9).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        assert_eq!(mask, 1.0, "level {level} nearest texel {cell:?} at {p:?} is on the rim");
        let mip = mips[level as usize];
        let level_rel = 0.3 + 0.1 * mip as f32 + 0.3;
        let depth = 1.0 + 0.1 * mip as f32;
        let got_a = texel_at(&a, TEXELS, LEVELS, 16, level, cell, true);
        let got_b = texel_at(&b, TEXELS, LEVELS, 8, level, cell, false);
        // A.w is the mesh share since 61086bb4: 0 on every texel the window writes (the clipmap draws it).
        let want_a = [level_rel, level_rel - depth, 1.0, 0.0];
        for (g, w) in got_a.iter().zip(want_a.iter()) {
            assert!((g - w).abs() < 2e-4, "level {level} (mip {mip}) A: got {got_a:?}, want {want_a:?}");
        }
        let want_b = [0.25f32, -0.5, 0.6, 1.0];
        for (g, w) in got_b.iter().zip(want_b.iter()) {
            assert!((g - w).abs() < 2e-3, "level {level} B: got {got_b:?}, want {want_b:?}");
        }
    }
    // Rim weight at level 4 (side 64 m = the window): local x of texel (0, 0) is -31 -> e = 1 m from the rim.
    {
        let o = map_uniform.origins[4];
        let local = o.x + 0.5 * o.z;
        let e = 0.5 * DOMAIN - local.abs();
        let t = ((e - 0.1) / 2.9).clamp(0.0, 1.0);
        let want_w = t * t * (3.0 - 2.0 * t);
        assert!(want_w > 0.1 && want_w < 0.5, "test texel is on the rim blend: e {e}, w {want_w}");
        let got = texel_at(&a, TEXELS, LEVELS, 16, 4, [0, 0], true);
        assert!((got[2] - want_w).abs() < 1e-3, "rim weight: got {got:?}, want {want_w}");
        // The level is still written whole at the rim (the weight blends it with the sea in M4).
        assert!((got[0] - 0.9).abs() < 2e-4, "rim level {got:?}");
    }
    // Outside the window: level 6 (256 m side) and level 7 (512 m) corner texels keep the sea default.
    for level in [6u32, 7] {
        let got_a = texel_at(&a, TEXELS, LEVELS, 16, level, [0, 0], true);
        let got_b = texel_at(&b, TEXELS, LEVELS, 8, level, [0, 0], false);
        assert!((got_a[2] - 0.0).abs() < 1e-6 && (got_a[0] - 0.0).abs() < 1e-6, "level {level} outside A: {got_a:?}");
        assert!((got_b[3] - 1.0).abs() < 1e-3 && got_b[0].abs() < 1e-3, "level {level} outside B: {got_b:?}");
    }
}

/// A pinned still sea at +0.3 m (`ShoreSetup::sea_level`) run through the real solver: after a step, the map input
/// reading the solver's own `surface`, `flow` and `foam` textures writes level 0.3 at the centre of every
/// overlapping map level (mips by texel size; all still mips are 0), the matching ground, weight 1, sea share 1,
/// and leaves texels outside the window at the sea default.
#[test]
fn a_pinned_still_window_at_plus_0_3_reads_back_in_every_overlapping_level() {
    const LEVELS: u32 = 6;
    let mut store = sf_tunables::Tunables::default();
    let mut settings = sf_shore::ShoreSettings::read(&mut store).expect("registers");
    settings.swell.height = 0.0;
    let mut setup = crate::gpu_tests::beach_setup();
    setup.sea_level = 0.3;
    let Some(mut sim) = crate::gpu_tests::Sim::new(setup, settings) else { return };
    sim.step();
    sim.step();

    let wgsl = crate::shader_tests::compile("sf_shore_bevy::shaders::shore_level_map", &[]).expect("shore_level_map links");
    let pipeline = compute_pipeline(&sim.device, &wgsl, "compose_shore");
    let layout = LevelMapSettings { levels: LEVELS, texels: TEXELS, finest_m: 0.25 }.layout();
    let frame = LevelMapFrame { layout, eye: DVec2::ZERO, origin_cell: IVec3::ZERO, sea_level: 0.0 };
    let window = ShoreMapWindow { at: Vec2::ZERO, ex: Vec2::X, ez: Vec2::Y, domain: 72.0, sea_level: 0.3, fade: 1.0 };
    let map_uniform = uniform_for(layout, frame.eye, frame.origin_cell, frame.sea_level);
    let window_uniform = shore_level_uniform(&window, &frame);

    let surface_view = sim.solver.surface.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = linear_sampler(&sim.device);
    let (map_a, map_a_view) = map_texture(&sim.device, wgpu::TextureFormat::Rgba32Float, TEXELS, LEVELS);
    let (map_b, map_b_view) = map_texture(&sim.device, wgpu::TextureFormat::Rgba16Float, TEXELS, LEVELS);
    let f16 = sf_shore::solids::f16_bits;
    let layers = (TEXELS * TEXELS) as usize * LEVELS as usize;
    let default_a: Vec<u8> = [0.0f32, -2.0, 0.0, -1.0].iter().flat_map(|v| v.to_le_bytes()).cycle().take(layers * 16).collect();
    sim.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &map_a, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &default_a,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TEXELS * 16), rows_per_image: Some(TEXELS) },
        wgpu::Extent3d { width: TEXELS, height: TEXELS, depth_or_array_layers: LEVELS },
    );
    let default_b: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0].iter().flat_map(|v| f16(*v).to_le_bytes()).cycle().take(layers * 8).collect();
    sim.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &map_b, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &default_b,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TEXELS * 8), rows_per_image: Some(TEXELS) },
        wgpu::Extent3d { width: TEXELS, height: TEXELS, depth_or_array_layers: LEVELS },
    );
    let map_buf = uniform_buf(&sim.device, &bytes(&map_uniform));
    let window_buf = uniform_buf(&sim.device, &bytes(&window_uniform));
    let foam = &sim.solver.foam_views[sim.solver.foam_read_index()];
    let group = sim.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shore_level_map"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: map_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: window_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&surface_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&sim.solver.flow_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(foam) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&sampler) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&map_a_view) },
            wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&map_b_view) },
            wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(foam) },
            wgpu::BindGroupEntry { binding: 9, resource: crate::join_tests::uniform_buf(&sim.device, &[0u8; 16]).as_entire_binding() },
            wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&sim.solver.rim_view) },
            wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&sim.solver.river_share_view) },
        ],
    });
    {
        let mut encoder = sim.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(TEXELS.div_ceil(8), TEXELS.div_ceil(8), LEVELS);
        drop(pass);
        sim.queue.submit([encoder.finish()]);
    }
    let a = map_uniform.local_order(&read_map(&sim.device, &sim.queue, &map_a, TEXELS, LEVELS, 16), 16);
    let b = map_uniform.local_order(&read_map(&sim.device, &sim.queue, &map_b, TEXELS, LEVELS, 8), 8);
    for level in 0..LEVELS {
        let o = map_uniform.origins[level as usize];
        let t = o.z;
        // The texel nearest the window centre (world origin: the frame is at zero, origin cell zero).
        let (mut best, mut best_d) = ([0u32; 2], f32::MAX);
        for j in 0..TEXELS {
            for i in 0..TEXELS {
                let p = [o.x + (i as f32 + 0.5) * t, o.y + (j as f32 + 0.5) * t];
                let d = p[0] * p[0] + p[1] * p[1];
                if d < best_d {
                    best_d = d;
                    best = [i, j];
                }
            }
        }
        assert!(best_d.sqrt() < 0.5 * 72.0 - 5.0, "level {level} nearest texel is near the centre");
        let got_a = texel_at(&a, TEXELS, LEVELS, 16, level, best, true);
        let got_b = texel_at(&b, TEXELS, LEVELS, 8, level, best, false);
        assert!((got_a[0] - 0.3).abs() < 5e-3, "level {level} centre level: got {got_a:?}, want 0.3");
        assert!((got_a[2] - 1.0).abs() < 1e-4, "level {level} centre weight: got {got_a:?}");
        // A.w is the mesh share since 61086bb4: 0 (the clipmap draws the window).
        assert!(got_a[3].abs() < 1e-4, "level {level} mesh share: got {got_a:?}");
        // Still water: ground = 0.3 - depth, and depth = -bed_rel > 0 at the centre.
        assert!(got_a[1] < 0.3 && got_a[1] > -2.0, "level {level} ground: {got_a:?}");
        assert!((got_b[3] - 1.0).abs() < 1e-3, "level {level} sea share: got {got_b:?}");
        assert!(got_b[0].abs() < 0.05 && got_b[1].abs() < 0.05, "level {level} still flow: got {got_b:?}");
    }
    // Level 4 (texel 4 m, side 128 m) is wider than the 72 m window: its corner texel keeps the sea default.
    let corner_a = texel_at(&a, TEXELS, LEVELS, 16, 4, [0, 0], true);
    assert!((corner_a[0] - 0.0).abs() < 1e-6 && (corner_a[2] - 0.0).abs() < 1e-6, "level 4 corner outside: {corner_a:?}");
}
