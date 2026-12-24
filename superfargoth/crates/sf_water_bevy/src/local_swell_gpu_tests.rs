//! S3b: the GPU `sea_at` (`water_local_swell.wesl`, Swash `ocean/seaSample.ts`) against its CPU twin
//! (`sf_water::local_swell::sea_at`), as a real headless wgpu compute run: inside and outside the square, with
//! footprints, and the previous frame's swell (`local_swell_earlier`, for motion vectors).

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::float_cmp)]

use bevy_render::render_resource::encase::UniformBuffer;
use bevy_render::render_resource::ShaderType;
use wgpu::util::DeviceExt;

const QUERIES: u32 = 24;

const KERNEL: &str = r"
@group(0) @binding(0) var<uniform> ls: LocalSwell;
@group(0) @binding(1) var<storage, read> qs: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> out: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> outv: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read_write> outb: array<vec4<f32>>;

@compute @workgroup_size(1)
fn eval(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let q = qs[i];
    let a = sea_at(ls, q.xy, q.z);
    let b = sea_at(local_swell_earlier(ls, q.w), q.xy, q.z);
    out[i] = vec4<f32>(a.height, a.slope, a.lost);
    outv[i] = vec4<f32>(a.velocity, b.height, b.lost);
    outb[i] = vec4<f32>(sea_breaking(ls, q.xy), 0.0, 0.0);
}
";

fn bytes<T: ShaderType + bevy_render::render_resource::encase::private::WriteInto>(v: &T) -> Vec<u8> {
    let mut b = UniformBuffer::new(Vec::<u8>::new());
    b.write(v).expect("uniform");
    b.into_inner()
}

#[test]
#[allow(clippy::too_many_lines)]
fn the_gpu_sea_at_agrees_with_the_cpu_twin() {
    let Some(adapter) = crate::foam_gpu_tests::adapter() else {
        eprintln!("no wgpu adapter; skipping the local swell test");
        return;
    };
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/shaders/water_local_swell.wesl")).expect("the shader source");
    let wgsl = format!("{source}\n{KERNEL}");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(wgsl.into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("eval"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    // A swell like the level's: the groundswell first, a few younger components behind it.
    let mut wave = [[0.0f32; 4]; 12];
    let mut amp = [[0.0f32; 4]; 12];
    for (i, (w, a)) in wave.iter_mut().zip(amp.iter_mut()).enumerate() {
        let f = f32::from(i as u8);
        *w = [0.02 + 0.011 * f, -0.03 + 0.05 * (0.6 + 0.07 * f), 0.55 + 0.03 * f, -1.2 + 0.37 * f];
        *a = [0.42 / (1.0 + f), 0.35 + 0.01 * f, (0.5 + 0.09 * f).cos(), (0.5 + 0.09 * f).sin()];
    }
    let swell = crate::LocalSwell {
        at: bevy_math::Vec2::new(10.0, -4.0),
        ex: bevy_math::Vec2::new(1.0, 0.0),
        ez: bevy_math::Vec2::new(0.0, 1.0),
        domain: 72.0,
        shelf: 2.4,
        far: 9.9,
        // A capped rim (reach past the rim depth): beyond the rim the depth-limited envelope grows the swell.
        reach: 5.0,
        wave,
        amp,
        heading: [0.62, 0.78],
        even: true,
    };
    // Queries: (local x, local z, footprint m, dt s) — inside, on the rim, on the shelf, far out, behind the beach.
    let queries: Vec<[f32; 4]> = [
        (0.0, 0.0, 0.0, 1.0 / 60.0),
        (12.0, -20.5, 0.0, 0.02),
        (-30.0, 30.0, 1.5, 0.0),
        (36.0, 0.0, 0.0, 0.03),
        (36.0, -12.0, 2.0, 0.016),
        (-36.0, 20.0, 0.5, 0.016),
        (36.0 + 5.0, 0.0, 0.0, 0.02),
        (36.0 + 40.0, 0.0, 3.0, 0.02),
        (36.0 + 75.0, 36.0 + 10.0, 0.0, 0.016),
        (36.0 + 150.0, 0.0, 0.0, 0.02),
        (0.0, 36.0 + 20.0, 0.0, 0.016),
        (0.0, 36.0 + 120.0, 8.0, 0.016),
        (-36.0 - 10.0, -36.0 - 10.0, 0.0, 0.016),
        (-36.0 - 100.0, 0.0, 4.0, 0.016),
        (20.0, 10.0, 0.25, 0.016),
        (-20.0, -10.0, 0.1, 0.016),
        (36.0, 36.0, 6.0, 0.016),
        (-36.0, -36.0, 2.5, 0.016),
        (5.0, -35.0, 0.0, 0.016),
        (-10.0, 35.0, 0.0, 0.016),
        (36.0 + 0.5, -36.0 - 0.5, 1.0, 0.016),
        (36.0 + 149.0, 0.0, 0.0, 0.016),
        (-40.0, -10.0, 0.0, 0.016),
        (10.0, -60.0, 0.0, 0.016),
    ]
    .into_iter()
    .map(|(x, z, f, dt)| [x, z, f, dt])
    .collect();
    assert_eq!(queries.len(), QUERIES as usize);
    let qbytes: Vec<u8> = queries.iter().flat_map(|q| q.iter().flat_map(|v| v.to_le_bytes())).collect();
    let uniform = crate::local_swell_uniform(&swell, 0.0, 0.0, bevy_math::IVec3::ZERO);
    let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &bytes(&uniform), usage: wgpu::BufferUsages::UNIFORM });
    let query_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &qbytes, usage: wgpu::BufferUsages::STORAGE });
    let out_bytes = u64::from(QUERIES) * 16;
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let vel_buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let break_buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: query_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: out_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: vel_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: break_buf.as_entire_binding() },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(QUERIES, 1, 1);
    }
    queue.submit([encoder.finish()]);
    let read = |buf: &wgpu::Buffer| -> Vec<[f32; 4]> {
        let staging = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_bytes, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut e = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        e.copy_buffer_to_buffer(buf, 0, &staging, 0, out_bytes);
        queue.submit([e.finish()]);
        staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = staging.get_mapped_range(..).expect("mapped");
        mapped.as_chunks::<16>().0.iter().map(|c| [f32::from_le_bytes(c[0..4].try_into().expect("4")), f32::from_le_bytes(c[4..8].try_into().expect("4")), f32::from_le_bytes(c[8..12].try_into().expect("4")), f32::from_le_bytes(c[12..16].try_into().expect("4"))]).collect()
    };
    let out = read(&out_buf);
    let outv = read(&vel_buf);
    let breaks = read(&break_buf);
    let mut broke = 0;
    let mut worst = 0.0f32;
    for (i, q) in queries.iter().enumerate() {
        let dt = q[3];
        let cpu = sf_water::local_swell::sea_at(swell.domain, swell.shelf, swell.far, swell.reach, swell.heading, &swell.wave, &swell.amp, [q[0], q[1]], q[2]);
        let g = out[i];
        let gv = outv[i];
        for (a, b) in [(g[0], cpu.height), (g[1], cpu.slope[0]), (g[2], cpu.slope[1]), (g[3], cpu.lost), (gv[0], cpu.velocity[0]), (gv[1], cpu.velocity[1])] {
            let d = (a - b).abs();
            worst = worst.max(d);
            assert!(a.is_finite() && d <= 2e-4 + 2e-3 * b.abs(), "query {i} {q:?}: gpu {a} vs cpu {b}");
        }
        let [ratio, phase] = sf_water::local_swell::sea_breaking(swell.domain, swell.shelf, swell.far, swell.reach, &swell.wave, &swell.amp, [q[0], q[1]]);
        let turn = (breaks[i][1] - phase).rem_euclid(std::f32::consts::TAU);
        assert!((breaks[i][0] - ratio).abs() <= 2e-3 && turn.min(std::f32::consts::TAU - turn) <= 1e-2, "query {i} breaking: gpu {:?} vs cpu {ratio} {phase}", breaks[i]);
        broke += u32::from(ratio > 0.5);
        // The swell a step earlier: the phases shifted by omega * dt.
        let mut p = swell.clone();
        for k in 0..12 {
            p.wave[k][3] += p.wave[k][2] * dt;
        }
        let cpu_prev = sf_water::local_swell::sea_at(p.domain, p.shelf, p.far, p.reach, p.heading, &p.wave, &p.amp, [q[0], q[1]], q[2]);
        assert!((gv[2] - cpu_prev.height).abs() <= 2e-4 + 2e-3 * cpu_prev.height.abs(), "query {i} prev: gpu {} vs cpu {}", gv[2], cpu_prev.height);
        assert!((gv[3] - cpu_prev.lost).abs() <= 2e-4 + 2e-3 * cpu_prev.lost.abs(), "query {i} prev lost: gpu {} vs cpu {}", gv[3], cpu_prev.lost);
    }
    assert!(broke > 0, "no wave of the test breaks");
    eprintln!("local swell GPU vs CPU: worst error {worst:.3e}");
}

/// S3b: the uniform puts the square's centre into render space under the floating origin, keeps the axes and turns it on.
#[test]
fn the_local_swell_uniform_puts_the_square_in_render_space() {
    let swell = crate::LocalSwell {
        at: bevy_math::Vec2::new(600.0, -300.0),
        ex: bevy_math::Vec2::new(0.0, 1.0),
        ez: bevy_math::Vec2::new(-1.0, 0.0),
        domain: 72.0,
        shelf: 2.4,
        far: 9.9,
        reach: 3.5,
        wave: [[0.0; 4]; 12],
        amp: [[0.0; 4]; 12],
        heading: [0.8, 0.6],
        even: true,
    };
    let u = crate::local_swell_uniform(&swell, 0.016, 0.5, bevy_math::IVec3::new(2, 1, -1));
    // 2 cells of 256 m east, 1 cell south: world (600, -300) -> render (88, -44).
    assert_eq!(u.frame, bevy_math::Vec4::new(88.0, -44.0, 72.0, 1.0));
    assert_eq!(u.axes, bevy_math::Vec4::new(0.0, 1.0, -1.0, 0.0));
    assert_eq!(u.heading, bevy_math::Vec4::new(0.8, 0.6, 2.4, 9.9));
    assert_eq!(u.step, bevy_math::Vec4::new(0.016, 3.5, 1.0, 0.5));
    assert_eq!(crate::local_swell_uniform(&swell, 0.0, 0.0, bevy_math::IVec3::ZERO).frame, bevy_math::Vec4::new(600.0, -300.0, 72.0, 1.0));
}
