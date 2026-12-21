//! The whitecap pass on the GPU (headless wgpu: `water_fft.wesl`, then `water_whitecaps.wesl`) against its CPU twin
//! (`sf_water::whitecaps::FoldTwin`), and what an override of its settings does to the uniform.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // small grids

use std::borrow::Cow;

use bevy_math::Vec4;
use bevy_render::render_resource::encase::{private::WriteInto, ShaderType, UniformBuffer};
use sf_water::whitecaps::{foam_step, FoldTwin, FOLD_CASCADES};
use sf_water::{Cascades, SpectrumParams, WindInput, H0, REPEAT_PERIOD};
use wgpu::util::DeviceExt;

use crate::render::FftUniform;
use crate::whitecaps::{FoldUniform, WhitecapSettings, WHITECAP_PX};

const N: u32 = 128;
const T: f64 = 37.0;

fn bytes<U: ShaderType + WriteInto>(u: &U) -> Vec<u8> {
    let mut b = UniformBuffer::new(Vec::<u8>::new());
    b.write(u).expect("writes");
    b.into_inner()
}

/// (foam, fold) of every texel after one step from no foam.
fn gpu_map(params: &SpectrumParams, cascades: &Cascades, fold: &FoldUniform) -> Option<Vec<[f32; 2]>> {
    use wgpu::{BindingResource as R, TextureFormat as F, TextureUsages as U};
    let adapter = crate::foam_gpu_tests::adapter()?;
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    let texture = |px: u32, layers: u32, format, usage| {
        let size = wgpu::Extent3d { width: px, height: px, depth_or_array_layers: layers };
        device.create_texture(&wgpu::TextureDescriptor { label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] })
    };
    let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    let h0 = texture(N, 8, F::Rgba32Float, U::TEXTURE_BINDING | U::COPY_DST);
    for c in 0..FOLD_CASCADES {
        let data: Vec<u8> = H0::generate(params, cascades, c, N as usize, 7).gpu_texels(params).iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let to = wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x: 0, y: 0, z: c as u32 }, ..h0.as_image_copy() };
        queue.write_texture(to, &data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(N * 16), rows_per_image: Some(N) }, wgpu::Extent3d { width: N, height: N, depth_or_array_layers: 1 });
    }
    let wave = U::STORAGE_BINDING | U::TEXTURE_BINDING;
    let (h0, disp, slopes) = (view(&h0), view(&texture(N, 4, F::Rgba16Float, wave)), view(&texture(N, 4, F::Rgba16Float, wave)));
    let out = texture(WHITECAP_PX, 1, F::Rgba16Float, U::STORAGE_BINDING | U::COPY_SRC);
    let out_view = view(&out);
    let uniform = |contents: &[u8]| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage: wgpu::BufferUsages::UNIFORM });
    let storage = |size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let px = u64::from(WHITECAP_PX);
    let (spec, held) = (storage(u64::from(N * N) * 4 * 32, wgpu::BufferUsages::STORAGE), storage(px * px * 4, wgpu::BufferUsages::STORAGE));
    let back = storage(px * px * 8, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
    let fft = FftUniform { sizes: fold.sizes, n: N, log_n: N.trailing_zeros(), skip: u32::MAX, count: FOLD_CASCADES as u32, cycles_t: (T / REPEAT_PERIOD) as f32, choppiness: params.choppiness, blend: 1.0 };
    let (fft, fold) = (uniform(&bytes(&fft)), uniform(&bytes(fold)));
    let linear = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::Repeat, ..Default::default() });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let v = R::TextureView;
    let waves = [(0, fft.as_entire_binding()), (1, v(&h0)), (2, spec.as_entire_binding()), (3, v(&disp)), (4, v(&slopes))];
    let cols = waves.clone();
    let rows = waves[..3].to_vec();
    let caps = vec![(0, fold.as_entire_binding()), (1, v(&disp)), (2, v(&slopes)), (3, R::Sampler(&linear)), (4, held.as_entire_binding()), (5, v(&out_view))];
    let cols: Vec<_> = cols.into_iter().filter(|(b, _)| *b != 1).collect();
    let groups = WHITECAP_PX / 8;
    for (shader, entry, bindings, size) in [("water_fft", "fft_rows", rows, [N, FOLD_CASCADES as u32]), ("water_fft", "fft_cols", cols, [N, FOLD_CASCADES as u32]), ("water_whitecaps", "whitecap_fold", caps, [groups, groups])] {
        let wgsl = crate::shader_tests::compile(&format!("sf_water_bevy::shaders::{shader}"), &[]).expect("links");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl)) });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some(entry), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None });
        let entries: Vec<_> = bindings.into_iter().map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size[0], size[1], 1);
    }
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(WHITECAP_PX * 8), rows_per_image: Some(WHITECAP_PX) };
    encoder.copy_texture_to_buffer(out.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &back, layout }, wgpu::Extent3d { width: WHITECAP_PX, height: WHITECAP_PX, depth_or_array_layers: 1 });
    queue.submit([encoder.finish()]);
    back.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("maps"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("polls");
    let data = back.slice(..).get_mapped_range().expect("mapped").to_vec();
    let half = |b: &[u8]| crate::f16_to_f32(u16::from_le_bytes([b[0], b[1]]));
    Some(data.as_chunks::<8>().0.iter().map(|t| [half(&t[0..2]), half(&t[2..4])]).collect())
}

/// The GPU's fold and foam are the twin's at every eighth texel of a 20 m/s sea, and some of it is white.
#[test]
fn the_gpu_folds_as_the_cpu_twin() {
    let cascades = Cascades::default();
    let params = SpectrumParams { wind: WindInput { speed: 20.0, ..SpectrumParams::default().wind }, fetch: 50_000.0, ..SpectrumParams::default() };
    let sizes = Vec4::from_array(std::array::from_fn(|c| if c < cascades.len() { cascades.size(c) as f32 } else { 0.0 }));
    let s = WhitecapSettings::default();
    let step = s.step(sizes, cascades.len(), T, None).expect("on");
    let Some(map) = gpu_map(&params, &cascades, &step) else { return };
    let mut twin = FoldTwin::new(&params, &cascades, FOLD_CASCADES, N as usize, 7);
    twin.evaluate(T);
    let at = |i: u32| (i as f32 + 0.5) / WHITECAP_PX as f32 * sizes.x;
    let (mut worst, mut white, mut least) = ([0.0f32; 2], 0, 1.0f32);
    for z in (0..WHITECAP_PX).step_by(8) {
        for x in (0..WHITECAP_PX).step_by(8) {
            let [foam, fold] = map[(z * WHITECAP_PX + x) as usize];
            let want = twin.fold(at(x), at(z), 0..FOLD_CASCADES);
            let made = foam_step(0.0, want, s.threshold, s.gain, s.decay_s, 0.0);
            worst = [worst[0].max((fold - want).abs()), worst[1].max((foam - made).abs())];
            white += u32::from(foam > 0.5);
            least = least.min(want);
        }
    }
    println!("GPU against twin: fold off by {:.5}, foam by {:.5}; {white} of 4096 texels white, least fold {least:.3}", worst[0], worst[1]);
    assert!(worst[0] < 0.01 && worst[1] < 0.01 * s.gain, "{worst:?}");
    assert!(white > 0 && least < s.threshold, "nothing white to compare");
}

/// An override reaches the uniform; off makes no step; the foam a pause or a clock set back left behind is gone.
#[test]
fn an_override_changes_the_step() {
    let sizes = Vec4::new(256.0, 64.0, 16.0, 4.0);
    let s = WhitecapSettings { threshold: 0.5, gain: 8.0, decay_s: 4.0, ..WhitecapSettings::default() };
    assert_eq!(s.step(sizes, 4, 10.0, Some(9.5)), Some(FoldUniform { sizes, count: 3, dt: 0.5, decay: 4.0, threshold: 0.5, gain: 8.0 }));
    assert_eq!(WhitecapSettings { on: false, ..s }.step(sizes, 4, 10.0, Some(9.5)), None);
    for since in [None, Some(20.0)] {
        assert!(s.step(sizes, 4, 10.0, since).expect("on").dt > 1e3, "{since:?}");
    }
}
