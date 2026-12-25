//! The light through a crest on the GPU (headless wgpu, `water_crest_light.wesl` as the material calls it), and what its settings
//! do to the uniform.

use std::borrow::Cow;

use bevy_math::{Vec3, Vec4};
use wesl::syntax::{ModulePath, PathOrigin};
use wgpu::util::DeviceExt;

use crate::crest_light::CrestLightSettings;
use crate::shader_tests::Files;

const HARNESS: &str = "
import package::shaders::water_crest_light::{crest_share, crest_toward};
struct Case { slots: vec4<f32>, to_eye: vec4<f32>, to_light: vec4<f32> }
@group(0) @binding(0) var<storage, read> cases: array<Case>;
@group(0) @binding(1) var<storage, read_write> out: array<f32>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    // (to_eye.w: the fold; to_light.w: the height).
    let c = cases[id.x];
    out[id.x] = crest_share(c.slots, c.to_eye.w, c.to_light.w) * crest_toward(c.slots, c.to_eye.xyz, c.to_light.xyz);
}
";

struct Harness;

impl wesl::Resolver for Harness {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        if path.components == ["shaders", "crest_light_test"] {
            return Ok(Cow::Borrowed(HARNESS));
        }
        Files.resolve_source(path)
    }
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        Files.canonical_path(path)
    }
}

/// The glow of each (slots, toward the eye, toward the light, fold, height).
fn glow(cases: &[(Vec4, Vec3, Vec3, f32, f32)]) -> Option<Vec<f32>> {
    let adapter = crate::foam_gpu_tests::adapter()?;
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    let path = ModulePath { origin: PathOrigin::Package("sf_water_bevy".into()), components: vec!["shaders".into(), "crest_light_test".into()] };
    let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
    let wgsl = wesl::compile(&path, &options, &Harness).unwrap_or_else(|e| panic!("{}", e.diagnostic().render_plain())).to_string();
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("main"), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None });
    let input: Vec<u8> = cases.iter().flat_map(|(s, e, l, fold, height)| [*s, e.extend(*fold), l.extend(*height)]).flat_map(|v| v.to_array()).flat_map(f32::to_le_bytes).collect();
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &input, usage: wgpu::BufferUsages::STORAGE });
    let size = cases.len() as u64 * 4;
    let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let (out, back) = (buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC), buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ));
    let entries = [(0, &input), (1, &out)].map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(u32::try_from(cases.len()).expect("few"), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&out, 0, &back, 0, size);
    queue.submit([encoder.finish()]);
    back.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("maps"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("polls");
    let data = back.slice(..).get_mapped_range().expect("mapped").to_vec();
    Some(data.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
}

/// The same crest glows against a low sun and not with it, more the more it is pinched and the higher it stands for its sea; flat
/// water, a trough and a strength of 0 give nothing; from straight above there is none.
#[test]
fn a_crest_glows_toward_the_sun_only() {
    let on = CrestLightSettings::default();
    let slots = on.slots(4.0, 0.71);
    let sun = Vec3::new(-0.95, 0.2, 0.0).normalize();
    // (Toward the eye: the eye east of the crest looks west, into the sun.)
    let (against, with) = (Vec3::new(1.0, 0.1, 0.0).normalize(), Vec3::new(-1.0, 0.1, 0.0).normalize());
    let none = CrestLightSettings { strength: 0.0, ..on }.slots(4.0, 0.71);
    let Some(got) = glow(&[
        (slots, against, sun, 0.71, 2.0),
        (slots, with, sun, 0.71, 2.0),
        (slots, against, sun, 0.9, 2.0),
        (slots, against, sun, 0.71, 0.5),
        (slots, against, sun, 1.0, 2.0),
        (slots, against, sun, 0.71, -1.0),
        (none, against, sun, 0.71, 2.0),
        (slots, Vec3::Y, Vec3::new(0.0, -1.0, 0.0), 0.71, 2.0),
        // The same shape in a sea twice as high.
        (on.slots(8.0, 0.71), against, sun, 0.71, 4.0),
    ]) else {
        return;
    };
    println!("against the sun {:.3}, with it {:.3}, less pinched {:.3}, lower {:.3}", got[0], got[1], got[2], got[3]);
    assert!(got[0] > 0.3 && got.iter().all(|g| g.is_finite()), "{got:?}");
    assert!(got[1].abs() < 1e-6, "with the sun behind the eye: {got:?}");
    assert!(got[2] > 0.0 && got[2] < got[0] && got[3] > 0.0 && got[3] < got[0], "{got:?}");
    assert!(got[4..8].iter().all(|g| g.abs() < 1e-6), "flat, trough, strength 0, from above: {got:?}");
    assert!((got[8] - got[0]).abs() < 1e-4, "by the sea's own height, not metres: {got:?}");
}

/// Off is all 0, which the material reads as the older look; a flat sea divides by nothing.
#[test]
fn the_switch_reaches_the_uniform() {
    let on = CrestLightSettings::default();
    assert_eq!(CrestLightSettings { on: false, ..on }.slots(4.0, 0.71), Vec4::ZERO);
    let calm = on.slots(0.0, 1.0);
    assert!(calm.is_finite() && calm.y.abs() < f32::EPSILON && calm.w > 0.0, "{calm}");
    assert!((CrestLightSettings { strength: 3.0, ..on }.slots(4.0, 0.71).x - 3.0).abs() < f32::EPSILON);
}
