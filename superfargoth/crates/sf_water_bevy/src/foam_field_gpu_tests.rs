//! The foam field's tick (`water_foam_field.wesl`, FO-2) as real GPU runs (headless wgpu compute, as `foam_gpu_tests.rs`): carried
//! by the current, only falling without sources, kept in place by a moving window and a moving origin, none on dry ground.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // measurements on small grids

use std::borrow::Cow;
use std::sync::Arc;

use bevy_math::{DVec2, DVec3};
use bevy_render::render_resource::encase::{private::WriteInto, StorageBuffer, UniformBuffer};
use bevy_render::render_resource::ShaderType;
use sf_water::{CoverMap, Window};
use wgpu::util::DeviceExt;

use crate::foam_field::{FoamRates, FoamSource, FoamTick, TickPlace};
use crate::water_map::Laid;
use crate::{WaterParams, WaterShoreInput};

const SIZE: u32 = 64;
const DISP: u32 = 64;
const SHORE_PX: u32 = 256;
const DT: f32 = 1.0 / 30.0;
const RATES: FoamRates = FoamRates { settled_s: 4.0, fresh_s: 0.8, crests: 0.5, shore: 1.5, agitation: 2.0, agitation_start: 0.7, agitation_full: 1.8, wash_m: 0.15, contact: 0.7, contact_rate: 4.0, contact_still: 0.35, contact_full_mps: 1.5, contact_cover: 0.45 };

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
    /// The water's uniform, the sea drawn or not, the cascades' displacement (one `DISP`² layer of RGBA each), the shore field's
    /// texels (`ShoreField::encode_rgba16f`, `SHORE_PX` wide) and the bed's slope.
    water: WaterParams,
    sea: bool,
    displacement: Option<Vec<Vec<f32>>>,
    shore: Option<Vec<u8>>,
    slope: f32,
    baked: Option<Arc<sf_water::ShoreField>>,
    rates: FoamRates,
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
        let adapter = crate::foam_gpu_tests::adapter()?;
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
        Some(Self { device, queue, pipeline, held, next, windows: [None; 2], origin: DVec3::ZERO, map, sources: Vec::new(), water: WaterParams::default(), sea: false, displacement: None, shore: None, slope: 0.0, baked: None, rates: RATES })
    }

    fn float_texture(&self, size: u32, layers: &[Vec<f32>]) -> wgpu::TextureView {
        let data: Vec<u8> = layers.iter().flatten().flat_map(|v| crate::f16_bits(*v).to_le_bytes()).collect();
        let extent = wgpu::Extent3d { width: size, height: size, depth_or_array_layers: u32::try_from(layers.len()).unwrap() };
        let desc = wgpu::TextureDescriptor { label: None, size: extent, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba16Float, usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] };
        let t = self.device.create_texture_with_data(&self.queue, &desc, wgpu::util::TextureDataOrder::LayerMajor, &data);
        t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(if layers.len() > 1 { wgpu::TextureViewDimension::D2Array } else { wgpu::TextureViewDimension::D2 }), ..Default::default() })
    }

    /// A `size` x `size` `Rgba16Float` texture of `bytes` (half floats).
    fn raw_texture(&self, size: u32, bytes: &[u8]) -> wgpu::TextureView {
        let extent = wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 };
        let desc = wgpu::TextureDescriptor { label: None, size: extent, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba16Float, usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] };
        self.device.create_texture_with_data(&self.queue, &desc, wgpu::util::TextureDataOrder::LayerMajor, bytes).create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// One tick of the near tier with `window`.
    fn tick(&mut self, window: Window) {
        let buffer = |contents: &[u8], usage| self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
        let place = TickPlace { origin: self.origin, tier: 0, window, held: self.windows, map: Laid { window: self.map.window, base: self.map.base }, sea: self.sea, sources: u32::try_from(self.sources.len()).unwrap() };
        let tick = buffer(&bytes(&FoamTick::new(&place, DT, &self.rates)), wgpu::BufferUsages::UNIFORM);
        let params = buffer(&bytes(&self.water), wgpu::BufferUsages::UNIFORM);
        let mut list: Vec<_> = self.sources.iter().map(|s| s.gpu(self.origin)).collect();
        list.resize(list.len().max(1), crate::foam_field::FoamSourceGpu::default());
        let mut data = StorageBuffer::new(Vec::<u8>::new());
        data.write(&list).expect("sources");
        let sources = buffer(&data.into_inner(), wgpu::BufferUsages::STORAGE);
        let cover = self.float_texture(self.map.window.size, &self.map.layers);
        let none = self.displacement.as_ref().map_or_else(|| self.float_texture(1, &[vec![0.0; 4], vec![0.0; 4]]), |layers| self.float_texture(DISP, layers));
        let flat = self.float_texture(1, &[vec![0.0; 4]]);
        let bed = self.float_texture(1, &[vec![self.slope, 0.0, 0.0, 0.0]]);
        let shore = self.shore.as_ref().map_or_else(|| flat.clone(), |bytes| self.raw_texture(SHORE_PX, bytes));
        let linear = self.device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let wave = self.device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::Repeat, ..Default::default() });
        let (held, next) = (self.held.create_view(&wgpu::TextureViewDescriptor::default()), self.next.create_view(&wgpu::TextureViewDescriptor::default()));
        let views = [(2, &held), (3, &next), (4, &cover), (6, &none), (8, &shore), (9, &bed)];
        let mut entries: Vec<wgpu::BindGroupEntry> = views.map(|(binding, v)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }).into();
        entries.extend([(5, &linear), (7, &wave)].map(|(binding, s)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::Sampler(s) }));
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

// ---- The foam born from the sea (FO-2): crests, breakers, the wash, the border of the tiers, the contact foam. ----

/// The sea `size` m across with `cell` = (level, depth, current x, z, agitation), all of it the sea (the tick's births from the
/// waves count where the map says so).
fn sea_map(size: u32, cell: impl Fn(DVec2) -> [f32; 5]) -> CoverMap {
    let mut m = map(size, cell);
    for c in m.layers[1].as_chunks_mut::<4>().0 {
        c[1] = 1.0;
    }
    m
}

/// The water's uniform as the game fills it (`crate::params`): the default sea state, the surf settings, `shore` (a field) and the
/// shore waves of it, at `time` seconds. `waves` false = the shore waves off (`--off shorewaves`).
fn sea_params(time: f64, shore: Option<&Arc<sf_water::ShoreField>>, waves: bool) -> WaterParams {
    let spectrum = crate::OceanSpectrum::default();
    let input = WaterShoreInput { field: shore.cloned() };
    let shore_waves = shore.filter(|_| waves).map(|f| sf_water::ShoreWaves::new(&spectrum.params, &spectrum.cascades, &f.settings));
    let frame = crate::WaterFrame { enabled: true, time, ..crate::WaterFrame::default() };
    let surf = sf_water::SurfFoam::default();
    let shared = crate::Shared {
        whitecaps: true,
        outer_surf: 0.0,
        far_waves: bevy_math::Vec4::ZERO,
        crest_light: bevy_math::Vec4::ZERO,
        frame: &frame,
        spectrum: &spectrum,
        clip: &crate::ClipmapSettings::default(),
        shore: &input,
        regions: &crate::WaterRegionsInput::default(),
        surf: &surf,
        cascades: spectrum.cascades.len().min(crate::MAX_CASCADES),
        reflection: None,
        slip: 0.0,
        second_bounce: false,
        show: crate::WaterShow::default(),
        shore_waves,
        prev_time: time - f64::from(DT),
        rain: [bevy_math::Vec4::ZERO; 2],
        flow: [bevy_math::Vec4::ZERO; 6],
        fall: [bevy_math::Vec4::ZERO; 2],
        foam: [bevy_math::Vec4::ZERO; 6],
        foam_field: [bevy_math::Vec4::ZERO; 4], reactive: [bevy_math::Vec4::ZERO; 2],
        below: bevy_math::Vec4::ZERO,
        caustics: crate::WaterCausticsSlots::default(),
        local_swell: None,
        local_dt: 0.0,
        foam_look: None,
        level_map: None,
        drawn_levels: Vec::new(),
        any_drawn: false,
        held_look: None,
    };
    crate::params(&shared, &crate::WaterLook::default(), None, false, false)
}

/// A straight beach: water for x < 0 (distance to the shore = -x), open sea, the shore to the east (+X).
fn beach_field() -> Arc<sf_water::ShoreField> {
    let n = SHORE_PX as usize;
    let range = sf_water::ShoreSettings::default().range;
    let distance: Vec<f32> = (0..n * n).map(|i| (-((i % n) as f32 - 127.5)).clamp(-range, range)).collect();
    Arc::new(sf_water::ShoreField {
        width: n,
        height: n,
        texel: 1.0,
        origin: DVec2::splat(-127.5),
        distance,
        openness: vec![1.0; n * n],
        direction: vec![[1.0, 0.0]; n * n],
        bed_slope: None,
        settings: sf_water::ShoreSettings::default(),
        stats: sf_water::ShoreStats::default(),
    })
}

const BEACH: f32 = 0.05;

/// The beach as a field of the foam: 128 m of sea, water 0.05 m deeper for each metre out from x = 0.
fn beach(waves: bool) -> Option<Field> {
    let mut f = Field::new(sea_map(128, |p| [2.0, -BEACH * p.x as f32, 0.0, 0.0, 0.0]))?;
    let shore = beach_field();
    f.shore = Some(shore.encode_rgba16f());
    f.slope = BEACH;
    f.sea = true;
    f.water = sea_params(0.0, Some(&shore), waves);
    f.baked = Some(shore);
    Some(f)
}

/// The window of the beach tests: 64 m of 1 m texels, x from -42 to 22.
fn beach_window() -> Window {
    Window::around(DVec2::new(-10.0, 0.0), 1.0, SIZE)
}

impl Field {
    /// The beach, `seconds` on, the foam's mean along the shore for each column x of the window every `every` ticks: (time, columns).
    fn run_beach(&mut self, seconds: f64, every: u32) -> Vec<(f64, Vec<f32>)> {
        let window = beach_window();
        let mut series = Vec::new();
        for k in 0..(seconds / f64::from(DT)) as u32 {
            let time = f64::from(k) * f64::from(DT);
            self.water = sea_params(time, self.baked.as_ref(), self.water.swash2.x > 0.0 || self.water.swash2.y > 0.0);
            self.tick(window);
            if k % every == 0 {
                let v = self.read();
                series.push((time, (0..SIZE).map(|x| (0..SIZE).map(|z| v[(z * SIZE + x) as usize][0]).sum::<f32>() / SIZE as f32).collect()));
            }
        }
        series
    }
}

/// The mean over the series of the columns whose x lies in `from..to`.
fn zone(series: &[(f64, Vec<f32>)], from: f64, to: f64) -> f32 {
    let w = beach_window();
    let cols: Vec<usize> = (0..SIZE).filter(|x| (from..to).contains(&w.centre(*x, 0).x)).map(|x| x as usize).collect();
    series.iter().map(|(_, c)| cols.iter().map(|i| c[*i]).sum::<f32>() / cols.len() as f32).sum::<f32>() / series.len() as f32
}

#[test]
fn the_sea_makes_foam_where_its_crests_fold_and_none_where_they_do_not() {
    // One stripe of the whitecaps' map has foam (channel x) 1: world x from -12 to -4.
    let Some(mut f) = Field::new(sea_map(128, |_| [2.0, 5.0, 0.0, 0.0, 0.0])) else { return };
    f.sea = true;
    f.water = sea_params(0.0, None, false);
    let (size, phase) = (f.water.sizes.x, f.water.phase01.x);
    let layers = |stripe: bool| -> Vec<Vec<f32>> {
        let layer = |on: bool| (0..DISP * DISP).flat_map(|i| {
            let x = ((((i % DISP) as f32 + 0.5) / DISP as f32 * size - phase).rem_euclid(size) + 0.5 * size).rem_euclid(size) - 0.5 * size;
            [f32::from(u8::from(on && (-12.0..=-4.0).contains(&x))), 0.0, 0.0, 0.0]
        }).collect();
        vec![layer(stripe), layer(false)]
    };
    let window = Window::around(DVec2::new(-10.0, 0.0), 1.0, SIZE);
    f.displacement = Some(layers(true));
    for _ in 0..60 {
        f.tick(window);
    }
    let v = f.read();
    let at = |x: f64| v[(SIZE / 2 * SIZE + (x - window.low().x) as u32) as usize][0];
    let (inside, near, far) = (at(-8.0), at(2.0), at(-30.0));
    eprintln!("crests: foam in the stripe {inside:.3}, 6 m east of it {near:.5}, 22 m west {far:.5}");
    assert!(inside > 0.3, "no foam where the crests fold: {inside}");
    assert!(near < 1e-3 && far < 1e-3, "foam away from the stripe: {near} {far}");
    // Another sea whose displacement folds nowhere.
    let mut f = Field::new(sea_map(128, |_| [2.0, 5.0, 0.0, 0.0, 0.0])).expect("ran before");
    (f.sea, f.water, f.displacement) = (true, sea_params(0.0, None, false), Some(layers(false)));
    for _ in 0..60 {
        f.tick(window);
    }
    let calm = f.read().iter().fold(0.0f32, |a, t| a.max(t[0]));
    eprintln!("a calm sea: most foam {calm:e}");
    assert!(calm < 1e-3, "foam on a calm sea: {calm}");
}

#[test]
fn the_shore_waves_make_foam_where_they_break_and_none_offshore_or_inland() {
    let Some(mut f) = beach(true) else { return };
    let series = f.run_beach(45.0, 6);
    let series = &series[series.len() / 3..];
    let w = beach_window();
    let mean_at = |x: u32| series.iter().map(|(_, c)| c[x as usize]).sum::<f32>() / series.len() as f32;
    let profile: Vec<String> = (0..SIZE).step_by(4).map(|x| format!("{:.0}:{:.2}", w.centre(x, 0).x, mean_at(x))).collect();
    eprintln!("mean foam by x: {}", profile.join(" "));
    let first = (0..SIZE).find(|x| mean_at(*x) > 0.05).map(|x| w.centre(x, 0).x).expect("foam somewhere");
    let (offshore, surf, inland) = (zone(series, -42.0, -26.0), zone(series, first, 0.0), zone(series, 8.0, 22.0));
    eprintln!("waves on: foam starts at x = {first}; mean foam offshore {offshore:.5}, in the surf zone {surf:.3}, inland {inland:.5}");
    assert!((-30.0..-5.0).contains(&first), "the break line: {first}");
    assert!(surf > 0.15, "no foam between the break line and the waterline: {surf}");
    assert!(offshore < 1e-3, "foam far offshore: {offshore}");
    assert!(inland < 1e-3, "foam on dry land beyond the wash: {inland}");
    // The shore waves off: the same beach, the same sea, nothing breaks.
    let mut off = beach(false).expect("ran before");
    let calm = off.run_beach(20.0, 6);
    let most = calm.iter().flat_map(|(_, c)| c.iter().copied()).fold(0.0f32, f32::max);
    eprintln!("waves off: most foam in any column {most:e}");
    assert!(most < 1e-4, "foam without breakers: {most}");
}

#[test]
fn the_wash_at_the_waterline_comes_and_goes_and_never_builds_up() {
    let Some(mut f) = beach(true) else { return };
    let series = f.run_beach(90.0, 3);
    let w = beach_window();
    let cols: Vec<usize> = (0..SIZE).filter(|x| (0.0..4.0).contains(&w.centre(*x, 0).x)).map(|x| x as usize).collect();
    let wash: Vec<f32> = series.iter().map(|(_, c)| cols.iter().map(|i| c[*i]).sum::<f32>() / cols.len() as f32).collect();
    let third = wash.len() / 3;
    let mean = |s: &[f32]| s.iter().sum::<f32>() / s.len() as f32;
    let (lo, hi) = wash[third..].iter().fold((1.0f32, 0.0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
    let thirds = [mean(&wash[..third]), mean(&wash[third..2 * third]), mean(&wash[2 * third..])];
    eprintln!("wash 0..4 m over 90 s: mean by thirds {:.3} {:.3} {:.3}; later min {lo:.3} max {hi:.3}", thirds[0], thirds[1], thirds[2]);
    assert!(hi > 0.15, "no wash: {hi}");
    assert!(lo < 0.02, "the wash never falls again: {lo}");
    assert!(hi < 0.7, "the wash piles up: {hi}");
    assert!(thirds[2] < 1.25 * thirds[1] + 0.01, "the mean grows without end: {thirds:?}");
}

const CARRY: &str = "
import package::shaders::water_foam::{carry_mix, tier_weight};
@group(0) @binding(0) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) { return; }
    // (edge of the near tier, edge of the far tier, foam in the near, foam in the far); the far tier first, as `carried_at`.
    let p = points[id.x];
    let far = tier_weight(p.y, 0.0, 0.1, 1.0);
    let near = tier_weight(p.x, 0.0, 0.1, 1.0);
    var acc = carry_mix(vec3(0.0), vec2(p.w, 0.0), far);
    acc = carry_mix(acc, vec2(p.z, 0.0), near);
    out[id.x] = vec4(acc.x, acc.z, near, far);
}
";

/// The shipped shaders with one harness as `carry_twin`.
struct CarryFiles(&'static str);

impl wesl::Resolver for CarryFiles {
    fn resolve_source<'a>(&'a self, path: &wesl::syntax::ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        if path.components == ["shaders", "carry_twin"] {
            return Ok(Cow::Borrowed(self.0));
        }
        crate::shader_tests::Files.resolve_source(path)
    }
    fn canonical_path(&self, path: &wesl::syntax::ModulePath) -> wesl::syntax::ModulePath {
        crate::shader_tests::Files.canonical_path(path)
    }
}

const PAST_WINDOW: &str = "
import package::shaders::water_foam::foam_past_window;
@group(0) @binding(0) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) { return; }
    // (amount, the shore window's weight).
    let p = points[id.x];
    out[id.x] = vec4(foam_past_window(p.x, p.y), 0.0, 0.0, 0.0);
}
";

/// `carried_at`'s weight and mix (`water_foam.wesl` `tier_weight`, `carry_mix`) on the GPU for each (near edge, far edge, near foam,
/// far foam): (the foam all, its share, the near weight, the far weight).
fn carry(points: &[[f32; 4]]) -> Option<Vec<[f32; 4]>> {
    run_points(CARRY, points)
}

/// `harness`'s `main` on the GPU, one answer a point.
fn run_points(harness: &'static str, points: &[[f32; 4]]) -> Option<Vec<[f32; 4]>> {
    let adapter = crate::foam_gpu_tests::adapter()?;
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    let path = wesl::syntax::ModulePath { origin: wesl::syntax::PathOrigin::Package("sf_water_bevy".into()), components: vec!["shaders".into(), "carry_twin".into()] };
    let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
    let wgsl = wesl::compile(&path, &options, &CarryFiles(harness)).unwrap_or_else(|e| panic!("{}", e.diagnostic().render_plain())).to_string();
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("main"), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None });
    let bytes: Vec<u8> = points.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &bytes, usage: wgpu::BufferUsages::STORAGE });
    let out = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes.len() as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes.len() as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: input.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() }] });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(u32::try_from(points.len().div_ceil(64)).unwrap(), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&out, 0, &read, 0, bytes.len() as u64);
    queue.submit([encoder.finish()]);
    read.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = read.get_mapped_range(..).expect("mapped");
    let floats: Vec<f32> = mapped.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
    Some(floats.as_chunks::<4>().0.to_vec())
}

#[test]
fn the_tiers_hand_over_without_a_jump_and_equal_foam_stays_equal() {
    // A line from the middle of the near tier out past the far one (the tiers' real sizes), 2 cm apart.
    let side = |texel: f32| (crate::foam_field::FIELD_PX as f32) * texel;
    let (near, far) = (side(crate::foam_field::WATER_FOAM_TEXEL_M.default_value()), side(crate::foam_field::WATER_FOAM_FAR_TEXEL_M.default_value()));
    let step = 0.02f32;
    let xs: Vec<f32> = (0..((0.5 * far + 20.0) / step) as u32).map(|k| k as f32 * step).collect();
    let edge = |x: f32, side: f32| (0.5 - x / side).min(0.5);
    let points: Vec<[f32; 4]> = xs.iter().map(|x| [edge(*x, near), edge(*x, far), 0.6, 0.6]).collect();
    let Some(out) = carry(&points) else {
        eprintln!("no wgpu adapter; skipping the tiers");
        return;
    };
    let jump = |w: &dyn Fn(&[f32; 4]) -> f32, side: f32| out.windows(2).map(|p| (w(&p[1]) - w(&p[0])).abs()).fold(0.0f32, f32::max) / (1.5 * step / (0.06 * side));
    let (near_jump, far_jump) = (jump(&|o| o[2], near), jump(&|o| o[3], far));
    let share_jump = out.windows(2).map(|p| (p[1][1] - p[0][1]).abs()).fold(0.0f32, f32::max) / (1.5 * step / (0.06 * far));
    eprintln!("tiers {near} m and {far} m; the largest step as a share of what the border's width allows: near {near_jump:.2}, far {far_jump:.2}, together {share_jump:.2}");
    assert!(near_jump <= 1.02 && far_jump <= 1.02 && share_jump <= 1.02, "a jump at a border");
    let at = |x: f32| out[(x / step).round() as usize];
    assert!((at(0.0)[1] - 1.0).abs() < 1e-6 && at(0.5 * far + 10.0)[1] < 1e-6, "the share goes from 1 to 0");
    assert!(at(0.5 * near + 1.0)[2] < 1e-6 && at(0.5 * far + 1.0)[3] < 1e-6, "a tier reaches past its side");
    assert!(out.windows(2).all(|p| p[1][1] <= p[0][1] + 1e-6), "the share rises somewhere on the way out");
    // Equal foam in both tiers: the amount is the same all over the near border, and over the far one it is what the share lets of it.
    let (lo, hi) = (0.5 * near - 0.06 * near - 0.2, 0.5 * near + 0.5);
    for (x, o) in xs.iter().zip(&out).filter(|(x, _)| (lo..hi).contains(*x)) {
        assert!((o[0] - 0.6).abs() < 1e-5 && (o[1] - 1.0).abs() < 1e-6, "x {x}: amount {} share {} over the near border", o[0], o[1]);
    }
    let over = out.iter().zip(&xs).filter(|(_, x)| (lo..hi).contains(*x)).count();
    let worst = out.iter().map(|o| (o[0] - 0.6 * o[1]).abs()).fold(0.0f32, f32::max);
    eprintln!("{over} samples over the near border, amount 0.6 throughout; amount - 0.6 x share at worst {worst:e} over the whole line");
    assert!(worst < 1e-5, "the amount is not the foam times the share somewhere: {worst}");
}

/// Storm sea slice 2 (BG-325): under the style `swash` the open sea keeps its foam past the shore window, as under `cut`; inside it
/// Swash's look has it all, and the two looks' shares make one amount at the border.
#[test]
fn foam_past_the_shore_window_is_the_cuts() {
    let points: Vec<[f32; 4]> = (0..=10u8).flat_map(|w| [0.0, 0.3, 1.0].map(|a| [a, f32::from(w) / 10.0, 0.0, 0.0])).collect();
    let Some(out) = run_points(PAST_WINDOW, &points) else {
        eprintln!("no wgpu adapter; skipping the foam past the window");
        return;
    };
    for ([amount, window, ..], [drawn, ..]) in points.iter().zip(&out) {
        assert!((drawn + amount * window - amount).abs() < 1e-6, "amount {amount}, window {window}: {drawn}");
    }
    // The material: Swash's look first, then what is left goes through the cut's own arm, which no longer stands behind `swash`.
    let material = include_str!("shaders/water_material.wesl").replace("\r\n", "\n");
    let place = |s: &str| material.find(s).unwrap_or_else(|| panic!("gone: {s}"));
    let (swash, rest, cut) = (place("            swash_foam = swash_foam_look("), place("            amount = foam_past_window(amount, window_weight(in.lagrangian));"), place("        } else if amount > 1e-3 {\n            let f = foam_look("));
    assert!(swash < rest && rest < cut);
    assert!(!material.contains("else if swash_style"), "the swash style hides the cut's foam again");
}

/// The contact foam of the new arm (FO-1 look on, `textured`): the screen-space term is still computed beside the carried foam, as
/// a placed amount the carried foam takes over only where it knows the water (`1 - share`), and the contact against what stands in
/// the water is added from the carried bed. Read on the source as `shader_tests::surf_foam_switch_keeps_the_old_path` does.
#[test]
fn the_contact_foam_is_still_there_in_the_carried_arm() {
    let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shaders/water_material.wesl")).expect("source").replace("\r\n", "\n");
    let contact = [
        // Screen-space contact: depth of the water seen behind the surface, against the look's reach, in the textured arm too.
        "let vertical = select(1e6, path * abs(V.y), valid && path < 1e5);",
        "let t = surf_foam(water, SurfInput(gw.breaking, theta, gw.swash, vertical, look.contact, 0.0, 0.5, saturate(look.shore_foam * sea_look) * select(0.0, 1.0, trains), 0.0));",
        "foam = 1.0 - (1.0 - foam) * (1.0 - t.bore) * (1.0 - edge);",
        // What it makes in place stays by what the carried foam does not know, and the contact against objects joins it.
        "foam = foam * (1.0 - c.share) + c.foam.x;",
        "if valid && c.share > 0.0 && look.contact > 1e-3 {",
        "let line = 1.0 - smoothstep(0.0, look.contact, abs(in.world_position.y - seen));",
        "foam = max(foam, against);",
        // Never more than the cover, so the texture stays torn (`foam_gpu_tests.rs` measures how much it then covers).
        "let against = min(water.foam_field3.z * moves, water.foam_field4.y) * standing * line * c.share;",
    ];
    for line in contact {
        assert!(src.contains(line), "the contact foam changed: {line}");
    }
    // In order: made in place, then handed over to the carried foam, then the amount cuts the texture.
    let at = |s: &str| src.find(s).unwrap_or_else(|| panic!("{s}"));
    assert!(at(contact[1]) < at(contact[3]) && at(contact[3]) < at(contact[6]) && at(contact[6]) < at("var amount = saturate(foam * water.foam_look4.z);"));
    // The surf uniform's contact switch of the twin is there too (`surf5`'s reach, `look.contact`).
    assert!(src.contains("let reach = look.contact * (1.0 + water.surf5.z);"));
}

/// A fall's foot as the feed makes it: a line 2 m long at x = -3 on the water at Y 12 (2 over the map's base).
fn fall_foot_foam() -> FoamSource {
    let foot = sf_water::network::foot::Foot { from: DVec3::new(-3.0, 12.0, -1.0), to: DVec3::new(-3.0, 12.0, 1.0), width: 2.0, unit: 1.0, drop: 4.0, speed: 8.0, thickness: 0.12, depth: 1.0 };
    crate::fall_foot::foam_of(&foot, 1.0, 1.0).expect("a fall makes foam")
}

#[test]
fn a_falls_foot_makes_foam_that_drifts_off_with_the_current_and_none_on_dry_ground() {
    let Some(mut f) = Field::new(map(64, |_| [2.0, 1.0, 1.0, 0.0, 0.0])) else {
        eprintln!("no wgpu adapter; skipping the foam field");
        return;
    };
    let window = Window::around(DVec2::ZERO, 0.25, SIZE);
    f.sources = vec![fall_foot_foam()];
    for _ in 0..30 {
        f.tick(window);
    }
    let (at_foot, middle) = f.patch();
    // Born at the foot, in a band along its line.
    assert!(at_foot > 20.0 && (middle - DVec2::new(-3.0, 0.0)).length() < 0.8, "{at_foot} at {middle}");
    // The source stops: a second on, the current has carried the foam a metre (it dies down too).
    f.sources.clear();
    for _ in 0..30 {
        f.tick(window);
    }
    let (later, away) = f.patch();
    eprintln!("a fall's foot, 1 m/s: foam {at_foot:.1} at {middle}; one second without the fall {later:.1} at {away}");
    assert!(away.x - middle.x > 0.7 && later > 0.0 && later < at_foot, "{middle} -> {away}");
    // The same foot over dry ground keeps nothing.
    let Some(mut dry) = Field::new(map(64, |_| [2.0, -1.0, 0.0, 0.0, 0.0])) else { return };
    dry.sources = vec![fall_foot_foam()];
    for _ in 0..10 {
        dry.tick(window);
    }
    assert!(dry.patch().0 < 1e-9, "foam on dry ground");
}

/// Foam against a thing in the water (`sf_water::Cover::map`, the solid edge of a texel): a post in still water keeps a little, in a
/// current more, with a trail behind it and nothing before it; on the sea the swell counts. Each of its settings changes it.
#[test]
fn a_post_makes_foam_in_still_water_and_a_trail_in_a_current() {
    let window = Window::around(DVec2::ZERO, 0.25, SIZE);
    let post = |speed: f32, sea: bool| {
        // One texel of 1 m with a post 0.3 m wide, upstream of the middle.
        let mut m = map(64, |_| [2.0, 1.0, speed, 0.0, 0.0]);
        for (i, c) in (0u32..).zip(m.layers[1].as_chunks_mut::<4>().0) {
            let p = m.window.centre(i % 64, i / 64);
            c[1] = f32::from(u8::from(sea));
            c[2] = if p.distance(DVec2::new(-3.5, 0.5)) < 0.5 { 0.3 } else { 0.0 };
        }
        m
    };
    let Some(mut f) = Field::new(post(0.0, false)) else { return };
    let run = |f: &mut Field, m: CoverMap, rates: FoamRates| {
        (f.map, f.rates, f.windows) = (m, rates, [None; 2]);
        for _ in 0..600 {
            f.tick(window);
        }
        let v = f.read();
        let sum = |low: f64, high: f64| (0u32..).zip(&v).filter(|(i, _)| (low..high).contains(&window.centre(i % SIZE, 0).x)).map(|(_, t)| f64::from(t[0])).sum::<f64>();
        let most = v.iter().map(|t| t[0]).fold(0.0, f32::max);
        // All of it, before the post, at 1 to 3 m behind it; the most in one place.
        (sum(-99.0, 99.0), sum(-99.0, -5.0), sum(-2.5, -0.5), most)
    };
    let still = run(&mut f, post(0.0, false), RATES);
    let moving = run(&mut f, post(1.0, false), RATES);
    println!("a post: still {still:.2?}, at 1 m/s {moving:.2?} (all, before it, 1 to 3 m behind it, the most)");
    assert!(still.3 > 0.1 && still.1 < 1e-6 && still.2 < 1e-6, "{still:?}");
    let hard = run(&mut f, post(1.0, false), FoamRates { contact: 1.0, contact_rate: 30.0, ..RATES });
    assert!(hard.3 <= RATES.contact_cover + 1e-3 && hard.3 > 0.3, "however fast it is made, never a solid line: {hard:?}");
    assert!(moving.0 > 2.0 * still.0 && moving.2 > 1.0 && moving.1 < 1e-3, "{moving:?}");
    for (what, rates) in [
        ("contact", FoamRates { contact: 0.0, ..RATES }),
        ("rate", FoamRates { contact_rate: 0.0, ..RATES }),
        ("still", FoamRates { contact_still: 0.0, ..RATES }),
    ] {
        assert!(run(&mut f, post(0.0, false), rates).0 < 1e-6, "{what} at 0: no foam in still water");
    }
    // The sea: calm it has the still water's, with its swell more; none far from the post.
    f.sea = true;
    f.displacement = Some(vec![vec![0.0; (DISP * DISP * 4) as usize]; 2]);
    let mut seas = Vec::new();
    for swell in [0.0, 1.0] {
        f.water = sea_params(0.0, None, false);
        f.water.waves.x = swell;
        seas.push(run(&mut f, post(0.0, true), RATES));
    }
    println!("a post in the sea: calm {:.2?}, swell {:.2?}", seas[0], seas[1]);
    assert!((seas[0].0 - still.0).abs() < 0.02 * still.0 && seas[1].0 > 1.2 * seas[0].0 && seas[1].2 < 1e-6, "{seas:?}");
}
