//! The foam field's tick (`water_foam_field.wesl`, FO-2) as real GPU runs (headless wgpu compute, as `foam_gpu_tests.rs`): carried
//! by the current, only falling without sources, kept in place by a moving window and a moving origin, none on dry ground.

use std::borrow::Cow;

use bevy_math::{DVec2, DVec3};
use bevy_render::render_resource::encase::{private::WriteInto, StorageBuffer, UniformBuffer};
use bevy_render::render_resource::ShaderType;
use sf_water::{CoverMap, Window};
use wgpu::util::DeviceExt;

use crate::foam_field::{FoamRates, FoamSource, FoamTick, TickPlace};
use crate::water_map::Laid;
use crate::WaterParams;

const SIZE: u32 = 64;
const DT: f32 = 1.0 / 30.0;
const RATES: FoamRates = FoamRates { settled_s: 4.0, fresh_s: 0.8, crests: 0.5, shore: 1.5, agitation: 2.0, agitation_start: 0.7, agitation_full: 1.8, wash_m: 0.15 };

struct Field {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    held: wgpu::Texture,
    next: wgpu::Texture,
    windows: [Option<Laid>; 2],
    origin: DVec3,
    map: CoverMap,
    sources: Vec<FoamSource>,
}

fn bytes<T: ShaderType + WriteInto>(v: &T) -> Vec<u8> {
    let mut b = UniformBuffer::new(Vec::<u8>::new());
    b.write(v).expect("uniform");
    b.into_inner()
}

/// `size`² map of 1 m texels round the world's middle: `cell` gives (level, depth, current x, z, agitation).
fn map(size: u32, cell: impl Fn(DVec2) -> [f32; 5]) -> CoverMap {
    let window = Window::around(DVec2::ZERO, 1.0, size);
    let cells: Vec<[f32; 5]> = (0..size * size).map(|i| cell(window.centre(i % size, i / size))).collect();
    CoverMap { window, base: 10.0, layers: [cells.iter().flat_map(|c| [c[0], c[1], c[2], c[3]]).collect(), cells.iter().flat_map(|c| [c[4], 0.0, 0.0, 0.0]).collect()] }
}

impl Field {
    fn new(map: CoverMap) -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = crate::foam_gpu_tests::adapter(&instance)?;
        let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        let wgsl = crate::shader_tests::compile("sf_water_bevy::shaders::water_foam_field", &[]).expect("links");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("foam_tick"), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None });
        let texture = |usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 2 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage,
                view_formats: &[],
            })
        };
        let held = texture(wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC);
        let next = texture(wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC);
        Some(Self { device, queue, pipeline, held, next, windows: [None; 2], origin: DVec3::ZERO, map, sources: Vec::new() })
    }

    fn float_texture(&self, size: u32, layers: &[Vec<f32>]) -> wgpu::TextureView {
        let data: Vec<u8> = layers.iter().flatten().flat_map(|v| crate::f16_bits(*v).to_le_bytes()).collect();
        let extent = wgpu::Extent3d { width: size, height: size, depth_or_array_layers: u32::try_from(layers.len()).unwrap() };
        let desc = wgpu::TextureDescriptor { label: None, size: extent, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba16Float, usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] };
        let t = self.device.create_texture_with_data(&self.queue, &desc, wgpu::util::TextureDataOrder::LayerMajor, &data);
        t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(if layers.len() > 1 { wgpu::TextureViewDimension::D2Array } else { wgpu::TextureViewDimension::D2 }), ..Default::default() })
    }

    /// One tick of the near tier with `window`.
    fn tick(&mut self, window: Window) {
        let buffer = |contents: &[u8], usage| self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
        let place = TickPlace { origin: self.origin, tier: 0, window, held: self.windows, map: Laid { window: self.map.window, base: self.map.base }, sea: false, sources: u32::try_from(self.sources.len()).unwrap() };
        let tick = buffer(&bytes(&FoamTick::new(&place, DT, &RATES)), wgpu::BufferUsages::UNIFORM);
        let params = buffer(&bytes(&WaterParams::default()), wgpu::BufferUsages::UNIFORM);
        let mut list: Vec<_> = self.sources.iter().map(|s| s.gpu(self.origin)).collect();
        list.resize(list.len().max(1), crate::foam_field::FoamSourceGpu::default());
        let mut data = StorageBuffer::new(Vec::<u8>::new());
        data.write(&list).expect("sources");
        let sources = buffer(&data.into_inner(), wgpu::BufferUsages::STORAGE);
        let cover = self.float_texture(self.map.window.size, &self.map.layers);
        let none = self.float_texture(1, &[vec![0.0; 4], vec![0.0; 4]]);
        let flat = self.float_texture(1, &[vec![0.0; 4]]);
        let linear = self.device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let (held, next) = (self.held.create_view(&wgpu::TextureViewDescriptor::default()), self.next.create_view(&wgpu::TextureViewDescriptor::default()));
        let views = [(2, &held), (3, &next), (4, &cover), (6, &none), (8, &flat), (9, &flat)];
        let mut entries: Vec<wgpu::BindGroupEntry> = views.map(|(binding, v)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }).into();
        entries.extend([(5, &linear), (7, &linear)].map(|(binding, s)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::Sampler(s) }));
        entries.extend([(0, &tick), (1, &params), (10, &sources)].map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }));
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.pipeline.get_bind_group_layout(0), entries: &entries });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(SIZE / 8, SIZE / 8, 1);
        }
        encoder.copy_texture_to_texture(self.next.as_image_copy(), self.held.as_image_copy(), wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 });
        self.queue.submit([encoder.finish()]);
        self.windows[0] = Some(Laid { window, base: self.map.base });
    }

    /// The near tier: (all foam, fresh, level, depth) per texel.
    fn read(&self) -> Vec<[f32; 4]> {
        let row = SIZE * 8;
        let out = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * SIZE), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(SIZE) };
        encoder.copy_texture_to_buffer(self.held.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &out, layout }, wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 });
        self.queue.submit([encoder.finish()]);
        out.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = out.get_mapped_range(..).expect("mapped");
        let v: Vec<f32> = mapped.as_chunks::<2>().0.iter().map(|b| crate::f16_to_f32(u16::from_le_bytes(*b))).collect();
        let v = v.as_chunks::<4>().0.to_vec();
        assert!(v.iter().all(|t| t.iter().all(|x| x.is_finite()) && (0.0..=1.0).contains(&t[0]) && t[1] >= 0.0 && t[1] <= t[0] + 1e-3), "foam out of 0..1");
        v
    }

    /// (Foam in total, world XZ of its middle).
    fn patch(&self) -> (f64, DVec2) {
        let w = self.windows[0].expect("ran").window;
        let (mut sum, mut at) = (0.0, DVec2::ZERO);
        for (i, t) in (0u32..).zip(self.read()) {
            sum += f64::from(t[0]);
            at += f64::from(t[0]) * w.centre(i % SIZE, i / SIZE);
        }
        (sum, at / sum.max(1e-9))
    }
}

fn disc(at: DVec2, level: f64) -> FoamSource {
    let p = DVec3::new(at.x, level, at.y);
    FoamSource { from: p, to: p, radius_m: 1.5, rate: 20.0, reach_m: 1.0, freshness: 1.0 }
}

#[test]
fn foam_rides_the_current_stays_in_the_world_and_dies() {
    // Water 1 m deep at world Y 12 (2 over the map's base), 1 m/s along X.
    let Some(mut f) = Field::new(map(64, |_| [2.0, 1.0, 1.0, 0.0, 0.0])) else {
        eprintln!("no wgpu adapter; skipping the foam field");
        return;
    };
    let window = Window::around(DVec2::ZERO, 0.25, SIZE);
    f.tick(window);
    assert!(f.read().iter().all(|t| t[0] < 1e-9 && (t[2] - 2.0).abs() < 1e-2 && (t[3] - 1.0).abs() < 1e-2), "no source, no foam; the water's level and depth are there");
    // A source on another water, 5 m higher at the same place, gives nothing here; one on this water does.
    f.sources = vec![disc(DVec2::new(-3.0, 1.0), 17.0)];
    f.tick(window);
    assert!(f.patch().0 < 1e-9);
    f.sources = vec![disc(DVec2::new(-3.0, 1.0), 12.0)];
    for _ in 0..3 {
        f.tick(window);
    }
    f.sources.clear();
    let (mut total, start) = f.patch();
    assert!((start - DVec2::new(-3.0, 1.0)).length() < 0.2 && total > 50.0, "{total} at {start}");
    // One second, the camera moving (whole texels, then a jump of 2 m) and the floating origin moving half way.
    for k in 0..30 {
        if k == 15 {
            f.origin = DVec3::new(2048.0, 0.0, -1024.0);
        }
        f.tick(Window::around(DVec2::new(0.03 * f64::from(k) + if k > 20 { 2.0 } else { 0.0 }, 0.0), 0.25, SIZE));
        let (now, _) = f.patch();
        assert!(now <= total * 1.0005, "tick {k}: foam grew from {total} to {now} without a source");
        total = now;
    }
    let (_, end) = f.patch();
    eprintln!("1 m/s for 1 s: from {start} to {end}");
    assert!((end - start - DVec2::X).length() < 0.05, "{start} -> {end}");
    let age = f.read().iter().map(|t| [t[0], t[1]]).fold([0.0f32; 2], |a, b| [a[0] + b[0], a[1] + b[1]]);
    assert!(age[1] < 0.6 * age[0], "a second later it is no longer fresh: {age:?}");
    // A jump past the window keeps nothing.
    f.tick(Window::around(DVec2::new(20.0, 0.0), 0.25, SIZE));
    assert!(f.patch().0 < 1e-9);
}

#[test]
fn turbulence_makes_foam_and_dry_ground_keeps_none() {
    // Dry from x = 4 on; turbulent everywhere, the water still.
    let Some(mut f) = Field::new(map(64, |p| [0.0, if p.x < 4.0 { 0.5 } else { -0.5 }, 0.0, 0.0, 3.0])) else { return };
    let window = Window::around(DVec2::ZERO, 0.25, SIZE);
    let share = |v: &[[f32; 4]], wet: bool| {
        let cells: Vec<f32> = (0u32..).zip(v).filter(|(i, _)| { let x = window.centre(i % SIZE, 0).x; if wet { x < 3.0 } else { x > 4.6 } }).map(|(_, t)| t[0]).collect();
        (cells.iter().copied().fold(1.0, f32::min), cells.iter().copied().fold(0.0, f32::max))
    };
    // A window with nothing held starts at what its births come to against its losses: 2 / (2 + 1/4).
    f.tick(window);
    let (low, high) = share(&f.read(), true);
    assert!(low > 0.87 && high < 0.91, "{low} {high}");
    for _ in 0..90 {
        f.tick(window);
    }
    let v = f.read();
    let (low, high) = share(&v, true);
    assert!(low > 0.87 && high < 0.91, "and stays there: {low} {high}");
    assert!(share(&v, false).1 < 1e-9, "foam on dry ground");
}

#[test]
fn a_new_map_neither_drops_foam_nor_starts_a_new_water_bare() {
    // Still, churning water over x < 0, nothing known beyond; then a map of another base with another water over x >= 0.
    let Some(mut f) = Field::new(map(64, |p| if p.x < 0.0 { [0.0, 1.0, 0.0, 0.0, 3.0] } else { [0.0, -100.0, 0.0, 0.0, 0.0] })) else { return };
    let window = Window::around(DVec2::ZERO, 0.25, SIZE);
    for _ in 0..30 {
        f.tick(window);
    }
    let mean = |v: &[[f32; 4]], right: bool| {
        let cells: Vec<f32> = (0u32..).zip(v).filter(|(i, _)| { let x = window.centre(i % SIZE, 0).x; if right { x > 1.5 } else { x < -1.5 } }).map(|(_, t)| t[0]).collect();
        cells.iter().sum::<f32>() / f32::from(u16::try_from(cells.len()).unwrap())
    };
    let before = f.read();
    assert!(mean(&before, false) > 0.85 && mean(&before, true) < 1e-6);
    f.map = map(64, |p| if p.x < 0.0 { [-5.0, 1.0, 0.0, 0.0, 3.0] } else { [-2.0, 1.0, 0.0, 0.0, 3.0] });
    f.map.base = 15.0;
    f.tick(window);
    let after = f.read();
    assert!((mean(&after, false) - mean(&before, false)).abs() < 0.01, "the same water in a new map keeps its foam");
    assert!(mean(&after, true) > 0.85, "a water that arrives starts as it will be, not bare: {}", mean(&after, true));
}

#[test]
fn an_old_source_gives_old_foam() {
    let Some(mut f) = Field::new(map(64, |_| [2.0, 1.0, 0.0, 0.0, 0.0])) else { return };
    let window = Window::around(DVec2::ZERO, 0.25, SIZE);
    f.tick(window);
    f.sources = vec![FoamSource { freshness: 0.0, ..disc(DVec2::ZERO, 12.0) }];
    for _ in 0..10 {
        f.tick(window);
    }
    let sum = f.read().iter().fold([0.0f32; 2], |a, t| [a[0] + t[0], a[1] + t[1]]);
    assert!(sum[0] > 50.0 && sum[1] < 1e-3, "{sum:?}");
}
