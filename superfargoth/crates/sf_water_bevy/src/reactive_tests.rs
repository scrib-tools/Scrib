//! The reacting water's tick (`water_reactive.wesl`, RF-5) as real GPU runs (headless wgpu, as `foam_field_gpu_tests.rs`).

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // measurements on a small grid

use std::borrow::Cow;

use bevy_math::{DVec2, DVec3, Vec2, Vec3};
use bevy_render::render_resource::encase::{StorageBuffer, UniformBuffer};
use sf_water::Window;
use wgpu::util::DeviceExt;

use crate::reactive::{BodyGpu, Pushing, ReactiveTick, WaterBody, WaterReactiveSettings};
use crate::water_map::Laid;

const PX: u32 = 256;
const TEXEL: f64 = 0.125;

struct Pool {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: [wgpu::ComputePipeline; 2],
    /// State, between, bodies laid out.
    textures: [wgpu::Texture; 3],
    cover: wgpu::TextureView,
    map: Laid,
    held: Option<Window>,
    origin: DVec3,
    settings: WaterReactiveSettings,
}

/// Water at world Y 0: `cell` gives (depth, current x, current z).
fn pool(cell: impl Fn(DVec2) -> [f32; 3]) -> Option<Pool> {
    let Some(adapter) = crate::foam_gpu_tests::adapter() else {
        eprintln!("no wgpu adapter; skipping the reacting water");
        return None;
    };
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    let wgsl = crate::shader_tests::compile("sf_water_bevy::shaders::water_reactive", &[]).expect("links");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
    let pipelines = ["carry", "settle"].map(|entry| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some(entry), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None })
    });
    let desc = |size: u32, layers: u32, format, usage| wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    };
    let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC;
    let textures = [0; 3].map(|_| device.create_texture(&desc(PX, 1, wgpu::TextureFormat::Rgba32Float, usage)));
    let window = Window::around(DVec2::ZERO, 0.25, 256);
    let cells = (0..256 * 256).map(|i| cell(window.centre(i % 256, i / 256)));
    let data: Vec<u8> = cells.flat_map(|c| [0.0, c[0], c[1], c[2]]).chain(std::iter::repeat_n(0.0, 256 * 256 * 4)).flat_map(|v| crate::f16_bits(v).to_le_bytes()).collect();
    let cover = device.create_texture_with_data(&queue, &desc(256, 2, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::TEXTURE_BINDING), wgpu::util::TextureDataOrder::LayerMajor, &data);
    let cover = cover.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    Some(Pool { device, queue, pipelines, textures, cover, map: Laid { window, base: 0.0 }, held: None, origin: DVec3::ZERO, settings: WaterReactiveSettings::default() })
}

fn body(at: DVec2, radius: f32, draft: f32, velocity: Vec3) -> Pushing {
    Pushing { body: WaterBody { key: 1, at: DVec3::new(at.x, 0.0, at.y), axis: Vec2::ZERO, half: Vec2::splat(radius), draft, velocity }, level: 0.0 }
}

impl Pool {
    fn tick(&mut self, at: DVec2, pushing: &[Pushing]) {
        let window = Window::around(at, TEXEL, PX);
        let buffer = |contents: &[u8], usage| self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
        let mut tick = UniformBuffer::new(Vec::<u8>::new());
        tick.write(&ReactiveTick::new(window, self.held, self.map, self.origin, pushing.len(), &self.settings)).expect("tick");
        let tick = buffer(&tick.into_inner(), wgpu::BufferUsages::UNIFORM);
        let mut list: Vec<BodyGpu> = pushing.iter().map(|p| p.gpu(self.origin, 0.0, &self.settings)).collect();
        list.resize(list.len().max(1), BodyGpu::default());
        let mut bodies = StorageBuffer::new(Vec::<u8>::new());
        bodies.write(&list).expect("bodies");
        let bodies = buffer(&bodies.into_inner(), wgpu::BufferUsages::STORAGE);
        let linear = self.device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let [state, between, ground] = [0, 1, 2].map(|k| self.textures[k].create_view(&wgpu::TextureViewDescriptor::default()));
        let view = |binding, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
        let uniform = || wgpu::BindGroupEntry { binding: 0, resource: tick.as_entire_binding() };
        let carry = vec![
            uniform(),
            view(1, &self.cover),
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&linear) },
            wgpu::BindGroupEntry { binding: 3, resource: bodies.as_entire_binding() },
            view(4, &state),
            view(6, &between),
            view(7, &ground),
        ];
        let settle = vec![uniform(), view(4, &between), view(5, &ground), view(6, &state)];
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for (pipeline, entries) in self.pipelines.iter().zip([carry, settle]) {
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(PX / 8, PX / 8, 1);
        }
        self.queue.submit([encoder.finish()]);
        self.held = Some(window);
    }

    fn run(&mut self, ticks: u32, pushing: &[Pushing]) {
        for _ in 0..ticks {
            self.tick(DVec2::ZERO, pushing);
        }
    }

    /// Heights, rows along X.
    fn heights(&self) -> Vec<f32> {
        let row = PX * 16;
        let out = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * PX), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(PX) };
        encoder.copy_texture_to_buffer(self.textures[0].as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &out, layout }, wgpu::Extent3d { width: PX, height: PX, depth_or_array_layers: 1 });
        self.queue.submit([encoder.finish()]);
        out.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = out.get_mapped_range(..).expect("mapped");
        let v: Vec<f32> = mapped.as_chunks::<16>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        assert!(v.iter().all(|h| h.is_finite()), "a height is no number");
        v
    }

    /// Height at world `p`.
    fn at(&self, v: &[f32], p: DVec2) -> f32 {
        let t = ((p - self.held.expect("ran").low()) / TEXEL).floor().as_uvec2();
        v[(t.y * PX + t.x) as usize]
    }
}

fn most(v: &[f32]) -> f32 {
    v.iter().fold(0.0, |a, h| a.max(h.abs()))
}

/// A splash of two ticks in the middle, by a thing that drifts with a current of `along` m/s.
fn splash(p: &mut Pool, along: f32) {
    p.run(2, &[body(DVec2::ZERO, 0.5, 0.3, Vec3::new(along, -5.0, 0.0))]);
}

#[test]
fn still_water_stays_still_and_a_push_adds_none() {
    let Some(mut p) = pool(|_| [1.0, 0.0, 0.0]) else { return };
    p.run(60, &[]);
    assert!(most(&p.heights()) <= 0.0, "nothing moves by itself");
    splash(&mut p, 0.0);
    p.run(20, &[body(DVec2::new(1.0, 1.0), 0.4, 1.0, Vec3::new(1.5, 0.0, 0.0))]);
    let v = p.heights();
    let (sum, all) = v.iter().fold((0.0f64, 0.0f64), |(s, a), h| (s + f64::from(*h), a + f64::from(h.abs())));
    eprintln!("after a splash and a wade: highest {:.3} m, total {sum:.2e} of {all:.1}", most(&v));
    assert!(most(&v) > 0.01 && sum.abs() < 1e-4 * all, "a push adds no water: {sum} of {all}");
}

#[test]
fn a_ring_runs_at_the_speed_its_depth_gives_and_lasts_as_asked() {
    for depth in [0.1f32, 3.0] {
        let Some(mut p) = pool(|_| [depth, 0.0, 0.0]) else { return };
        p.settings.lasts_s = 20.0;
        splash(&mut p, 0.0);
        let k = std::f32::consts::TAU / p.settings.wave_m;
        let want = f64::from((9.81 / k * (k * depth).tanh()).sqrt());
        p.run(268, &[]);
        // The highest water along +X, from half to one and a half times as far as the ring should be (inside it the water still rocks).
        let (v, seconds) = (p.heights(), 269.0 / 60.0);
        let far = |x: &f64| (0.5..1.5).contains(&(x / (want * seconds)));
        let ring = (0..120).map(|k| f64::from(k) * TEXEL).filter(far).max_by(|a, b| p.at(&v, DVec2::new(*a, 0.0)).total_cmp(&p.at(&v, DVec2::new(*b, 0.0)))).unwrap();
        let speed = ring / seconds;
        eprintln!("{depth} m deep: {speed:.2} m/s, the law gives {want:.2}");
        assert!((speed - want).abs() < 0.12 * want, "{depth} m: {speed} against {want}");
    }
}

#[test]
fn nothing_crosses_a_dry_strip_even_with_a_current() {
    let Some(mut p) = pool(|q| if (2.0..2.6).contains(&q.x) { [-0.2, 0.0, 0.0] } else { [1.0, 0.8, 0.0] }) else { return };
    splash(&mut p, 0.8);
    p.run(240, &[]);
    let v = p.heights();
    let w = p.held.unwrap();
    let beyond = (0u32..).zip(&v).filter(|(i, _)| w.centre(i % PX, 0).x > 2.7).fold(0.0f32, |a, (_, h)| a.max(h.abs()));
    assert!(beyond <= 0.0 && most(&v) > 1e-4, "{beyond} crossed");
}

#[test]
fn a_ring_drifts_with_the_current_whatever_the_window_and_the_origin_do() {
    let (Some(mut still), Some(mut river)) = (pool(|_| [1.0, 0.0, 0.0]), pool(|_| [1.0, 1.0, 0.0])) else { return };
    splash(&mut still, 0.0);
    splash(&mut river, 1.0);
    let before = river.held.unwrap().low();
    for k in 0..60 {
        if k == 30 {
            river.origin = DVec3::new(2048.0, 0.0, -1024.0);
        }
        still.tick(DVec2::ZERO, &[]);
        river.tick(DVec2::new(0.02 * f64::from(k), -0.01 * f64::from(k)), &[]);
    }
    assert!(river.held.unwrap().low() != before, "the window moved");
    // The same ring, 1 m downstream: compared along X and Z.
    let (a, b) = (still.heights(), river.heights());
    let off = |moved: f64| (-40..=40).map(|k| f64::from(k) * TEXEL).flat_map(|x| [DVec2::new(x, 0.0), DVec2::new(0.0, x)]).map(|q| f64::from((still.at(&a, q) - river.at(&b, q + DVec2::X * moved)).abs())).sum::<f64>();
    let best = (0..24).map(|k| f64::from(k) * TEXEL).min_by(|x, y| off(*x).total_cmp(&off(*y))).unwrap();
    eprintln!("1 s at 1 m/s: moved {best} m; left over {:.3} of {:.3}; highest {:.4} still, {:.4} carried", off(best), off(0.0), most(&a), most(&b));
    assert!((best - 1.0).abs() <= TEXEL + 1e-9 && off(best) < 0.4 * off(0.0), "moved {best} m");
}

#[test]
fn water_parts_round_what_stands_in_a_current_and_then_rests() {
    let Some(mut p) = pool(|_| [0.4, 1.0, 0.0]) else { return };
    let post = [body(DVec2::ZERO, 0.5, 2.0, Vec3::ZERO)];
    p.run(1800, &post);
    let a = p.heights();
    let (front, back, side) = (p.at(&a, DVec2::new(-0.7, 0.0)), p.at(&a, DVec2::new(0.7, 0.0)), p.at(&a, DVec2::new(0.0, 5.0)));
    p.run(60, &post);
    let b = p.heights();
    let change = a.iter().zip(&b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
    eprintln!("a post of 1 m in 1 m/s: {front:.3} m before it, {back:.3} behind, {side:.3} beside; changed by {change:.5} m in the 31st second");
    assert!(front > 0.01 && back < -0.01, "{front} before, {back} behind");
    assert!(change < 0.05 * front, "not steady: {change}");
    // Taken away, the water comes to rest.
    p.run(900, &[]);
    let left = most(&p.heights());
    assert!(left < 0.02 * front, "{left} m left after 15 s");
}

#[test]
fn the_deepest_fastest_water_stays_bounded() {
    let Some(mut p) = pool(|q| [if q.y > 6.0 { 0.02 } else { 500.0 }, 6.0, -3.0]) else { return };
    p.settings.wave_m = 20.0;
    p.settings.lasts_s = 20.0;
    let mut highest = Vec::new();
    for s in 0..60 {
        let t = f64::from(s);
        p.run(60, &[body(DVec2::new((t * 0.7).sin() * 6.0, (t * 0.4).cos() * 6.0), 0.6, 5.0, Vec3::new(9.0, if s % 2 == 0 { -12.0 } else { 3.0 }, -9.0))]);
        highest.push(most(&p.heights()));
    }
    let top = |r: std::ops::Range<usize>| highest[r].iter().fold(0.0f32, |a, h| a.max(*h));
    p.run(1200, &[]);
    let left = most(&p.heights());
    eprintln!("60 s of the worst: highest {:.1} m in the first 20 s, {:.1} in the last; {left:.3} m 20 s after", top(0..20), top(40..60));
    assert!(top(40..60) < 1.2 * top(0..20) && left < 0.05 * top(40..60), "it grows by itself");
}

/// A wader (capsule radius 0.3 m, as the host gives) walking along +X for 6 s in `depth` m of still water at `speed`: the biggest
/// slope component (as `show` makes it: central difference times `strength`, clamped at 1.5) on rings round the body at the outline
/// and at 0.125 (one texel), 0.5, 1 and 2 m beyond it.
#[test]
#[allow(clippy::many_single_char_names)]
#[ignore = "measurement: the wader's slope at the outline and away from it (RF-5 host half)"]
fn the_slope_round_a_wader_by_speed_and_depth() {
    for (speed, depth) in [(1.5f32, 0.6f32), (1.5, 1.2), (4.0, 0.6), (4.0, 1.2)] {
        let Some(mut p) = pool(|_| [depth, 0.0, 0.0]) else { return };
        let mut x = 0.0f64;
        for _ in 0..360 {
            x += f64::from(speed) / 60.0;
            let mut b = body(DVec2::new(x, 0.0), 0.3, depth, Vec3::new(speed, 0.0, 0.0));
            b.body.at = DVec3::new(x, 0.0, 0.0);
            p.tick(DVec2::new(x, 0.0), &[b]);
        }
        let h = p.heights();
        let strength = p.settings.strength;
        let slope = |q: DVec2| {
            let d = |a: DVec2| p.at(&h, q + a);
            let s = DVec2::new(f64::from(d(DVec2::X * TEXEL) - d(-DVec2::X * TEXEL)), f64::from(d(DVec2::Y * TEXEL) - d(-DVec2::Y * TEXEL))) * 0.5 / TEXEL * f64::from(strength);
            s.abs().max_element().min(1.5)
        };
        let ring = |r: f64| (0..72).map(|k| f64::from(k) * std::f64::consts::TAU / 72.0).map(|a| slope(DVec2::new(x, 0.0) + DVec2::new(a.cos(), a.sin()) * r)).fold(0.0f64, f64::max);
        let line: Vec<String> = [0.0, TEXEL, 0.5, 1.0, 2.0].iter().map(|d| format!("{d} m: {:.3}", ring(0.3 + d))).collect();
        let most_m = p.settings.max_height_m;
        eprintln!("{speed} m/s in {depth} m: drawn up to {:.3} m high", most_m * (most(&h) * strength / most_m).tanh());
        eprintln!("{speed} m/s in {depth} m: max slope at the outline and beyond it: {} (clamp 1.5, strength {strength}, smooth {})", line.join(", "), p.settings.smooth);
    }
}

/// A fall's foot at the middle of a 1.5 m deep pool, `seconds` of it, ticked at 60 Hz: the height 2 m away, once a tick. `pulse_s`
/// 0: a steady push at the pulses' top instead.
fn plunge_series(pulse_s: f64, seconds: u32) -> Option<Vec<f32>> {
    use sf_water::network::foot::Foot;
    let mut p = pool(|_| [1.5, 0.0, 0.0])?;
    let foot = Foot { from: DVec3::new(-0.5, 0.0, 0.0), to: DVec3::new(0.5, 0.0, 0.0), width: 1.0, unit: 1.0, drop: 4.0, speed: 8.0, thickness: 0.12, depth: 1.5 };
    let mut out = Vec::new();
    for tick in 0..seconds * 60 {
        let t = f64::from(tick) / 60.0;
        let mut list = Vec::new();
        foot.plunges(0, t, 0.5, if pulse_s > 0.0 { pulse_s } else { 1.0 }, &mut list);
        let pushing: Vec<Pushing> = list
            .iter()
            .map(|q| {
                let v = if pulse_s > 0.0 { q.velocity_y } else { -foot.strength(0.5) as f32 };
                Pushing { body: WaterBody { key: q.key, at: q.at, axis: q.axis, half: q.half, draft: 0.0, velocity: Vec3::new(0.0, v, 0.0) }, level: 0.0 }
            })
            .collect();
        p.tick(DVec2::ZERO, &pushing);
        if tick % 6 == 5 {
            let h = p.heights();
            out.push(p.at(&h, DVec2::new(2.0, 0.0)));
        }
    }
    Some(out)
}

#[test]
fn a_pulsing_plunge_sends_out_rings_and_a_steady_one_makes_a_still_dip() {
    let (Some(pulsing), Some(steady)) = (plunge_series(1.2, 8), plunge_series(0.0, 8)) else { return };
    // Seconds 3 to 8 (ten samples a second): by then the first transient is past.
    let swing = |v: &[f32]| {
        let w = &v[30..];
        let (lo, hi) = w.iter().fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
        let crossings = w.windows(2).filter(|p| (p[0] - w.iter().sum::<f32>() / w.len() as f32) * (p[1] - w.iter().sum::<f32>() / w.len() as f32) < 0.0).count();
        (hi - lo, crossings)
    };
    let ((a, rings), (b, _)) = (swing(&pulsing), swing(&steady));
    eprintln!("2 m from a plunge, seconds 3-8: pulsing swings {a:.4} m ({rings} crossings of its mean), steady {b:.4} m");
    assert!(a > 0.005 && rings >= 4, "the pulses make rings: {a} m, {rings} crossings");
    assert!(a > 3.0 * b, "a steady push is a still dip: {a} against {b}");
}
