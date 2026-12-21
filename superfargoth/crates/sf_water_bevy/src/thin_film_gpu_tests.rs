//! W2 (audit 2026-12-20): the water's thin film on its ground (`water_thin_film.wesl`, Swash `water.wgsl:130,167,171`)
//! run on the GPU against its CPU twin (`sf_water::{film_level, film_cover, film_shows}`) along a transect from dry
//! ground into 2 m of water: the cover is 0 on dry ground and 1 in the water, the drawn level rides 0.8 mm above a film,
//! and dry ground with no foam draws nothing.

#![allow(clippy::cast_precision_loss, clippy::float_cmp)]

use wgpu::util::DeviceExt;

const KERNEL: &str = r"
@group(0) @binding(0) var<storage, read> qs: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;

@compute @workgroup_size(1)
fn eval(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = qs[id.x];
    let cover = film_cover(q.x - q.y);
    out[id.x] = vec4<f32>(film_level(q.x, q.y), cover, select(0.0, 1.0, film_shows(cover, q.z)), 0.0);
}
";

#[test]
fn the_thin_film_covers_water_and_leaves_dry_ground_on_the_gpu_as_on_the_cpu() {
    let Some(adapter) = crate::foam_gpu_tests::adapter() else {
        eprintln!("no wgpu adapter; skipping the thin film test");
        return;
    };
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/shaders/water_thin_film.wesl")).expect("the shader source");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(format!("{source}\n{KERNEL}").into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("eval"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    // A transect up a 1:20 beach, still water at 0.3 m: ground from -2 m to +1 m; level = max(0.3, ground) (dry above
    // the waterline), plus a few films and a dry cell with stranded foam.
    let mut queries: Vec<[f32; 4]> = (0..61).map(|i| -2.0 + 0.05 * i as f32).map(|g| [0.3f32.max(g), g, 0.0, 0.0]).collect();
    for (depth, foam) in [(0.0005, 0.0), (0.001, 0.0), (0.002, 0.0), (0.003, 0.0), (0.0045, 0.0), (0.019, 0.0), (0.021, 0.0), (0.0, 0.2)] {
        queries.push([0.5 + depth, 0.5, foam, 0.0]);
    }
    let n = queries.len() as u64;
    let qbytes: Vec<u8> = queries.iter().flat_map(|q| q.iter().flat_map(|v| v.to_le_bytes())).collect();
    let query_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &qbytes, usage: wgpu::BufferUsages::STORAGE });
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: n * 16, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let staging = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: n * 16, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: query_buf.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: out_buf.as_entire_binding() }],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(u32::try_from(n).expect("fits"), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&out_buf, 0, &staging, 0, n * 16);
    queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = staging.get_mapped_range(..).expect("mapped");
    let out: Vec<[f32; 4]> = mapped.as_chunks::<16>().0.iter().map(|c| std::array::from_fn(|k| f32::from_le_bytes(c[4 * k..4 * k + 4].try_into().expect("4")))).collect();
    let (mut dry, mut wet) = (0, 0);
    for (q, o) in queries.iter().zip(&out) {
        let [level, ground, foam, _] = *q;
        let depth = level - ground;
        let (want_level, want_cover, want_shows) = (sf_water::film_level(level, ground), sf_water::film_cover(depth), sf_water::film_shows(sf_water::film_cover(depth), foam));
        assert!((o[0] - want_level).abs() < 1e-6, "level at {q:?}: GPU {} CPU {want_level}", o[0]);
        assert!((o[1] - want_cover).abs() < 1e-5, "cover at {q:?}: GPU {} CPU {want_cover}", o[1]);
        assert_eq!(o[2] > 0.5, want_shows, "shows at {q:?}");
        if depth <= 0.0 {
            dry += 1;
            assert_eq!(o[1], 0.0, "dry ground is not covered: {q:?}");
            assert!((o[0] - (ground + 0.0008)).abs() < 1e-6, "dry ground: the surface rides 0.8 mm above it: {q:?} -> {o:?}");
            assert_eq!(o[2] > 0.5, foam > 0.004, "dry ground draws only its foam: {q:?}");
        } else if depth >= 0.0045 {
            wet += 1;
            assert_eq!(o[1], 1.0, "water covers its ground: {q:?}");
            assert!(o[2] > 0.5);
        }
        if depth >= 0.02 {
            assert_eq!(o[0], level, "deep water draws at its level: {q:?}");
        } else {
            assert!(o[0] >= ground + 0.0008 - 1e-6, "a film rides above its ground: {q:?} -> {o:?}");
        }
    }
    assert!(dry > 10 && wet > 30, "the transect crosses dry ground and water: {dry} dry, {wet} wet");
}
