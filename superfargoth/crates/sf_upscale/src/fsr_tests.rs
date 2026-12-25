//! FSR on a real device (a software one will do), with pictures whose right answer is known. After `bevy_framegen`
//! 0.1.2 `tests/fsr.rs` and `tests/common/mod.rs` (MIT).

use half::f16;
use sp_fidelity::blob_accessors::ffx_get_permutation_blob_by_index;

use super::*;
use crate::{backend::naga_workarounds, size};

const NEAR: f32 = 0.1;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn gpu(features: wgpu::Features) -> Gpu {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = futures_lite::future::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("an adapter");
    let lacks = features - adapter.features();
    println!("{} lacks {lacks:?}", adapter.get_info().name);
    let descriptor = wgpu::DeviceDescriptor {
        required_features: features | (adapter.features() & wgpu::Features::SHADER_F16),
        required_limits: adapter.limits(),
        ..Default::default()
    };
    let (device, queue) = futures_lite::future::block_on(adapter.request_device(&descriptor)).expect("a device");
    device.on_uncaptured_error(std::sync::Arc::new(|error| panic!("wgpu: {error}")));
    Gpu { device, queue }
}

impl Gpu {
    fn texture<T: bytemuck::Pod>(&self, size: [u32; 2], format: wgpu::TextureFormat, texels: &[T]) -> wgpu::Texture {
        let texture = storage_texture(&self.device, "test", size, format);
        self.write(&texture, texels);
        texture
    }

    fn write<T: bytemuck::Pod>(&self, texture: &wgpu::Texture, texels: &[T]) {
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: texture.format().block_copy_size(None).map(|texel| texel * texture.width()),
            rows_per_image: None,
        };
        self.queue.write_texture(texture.as_image_copy(), bytemuck::cast_slice(texels), layout, texture.size());
    }

    /// The red channel of an `Rgba16Float` texture.
    fn read(&self, texture: &wgpu::Texture) -> Vec<f32> {
        let row = 8 * texture.width();
        let pitch = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(pitch * texture.height()),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: None };
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, texture.size());
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |result| result.expect("mapped"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("polled");
        let mapped = buffer.slice(..).get_mapped_range().expect("mapped");
        mapped
            .chunks(pitch as usize)
            .flat_map(|line| line[..row as usize].chunks(8).map(|t| f16::from_le_bytes([t[0], t[1]]).to_f32()))
            .collect()
    }
}

fn gray(values: impl IntoIterator<Item = f32>) -> Vec<[f16; 4]> {
    values.into_iter().map(|v| [v, v, v, 1.0].map(f16::from_f32)).collect()
}

fn pixels([width, height]: [u32; 2]) -> impl Iterator<Item = [f32; 2]> {
    (0..height).flat_map(move |y| (0..width).map(move |x| [x as f32 + 0.5, y as f32 + 0.5]))
}

/// How close two pictures are, in dB (values 0 to 1).
fn psnr(a: &[f32], b: &[f32]) -> f32 {
    let sum: f32 = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum();
    -10.0 * (sum / a.len() as f32).max(1e-12).log10()
}

/// A still picture finer than a rendered pixel, `u` and `v` in 0..1 of the screen.
fn detail(u: f32, v: f32) -> f32 {
    let (x, y) = (u * 320.0, v * 180.0);
    let stripes = ((x * 0.9 + y * 0.35) * 0.55).sin() > 0.0;
    let rings = ((x - 160.0).hypot(y - 90.0) * 0.31).sin() > 0.0;
    if stripes ^ rings { 0.8 } else { 0.15 }
}

const OUTPUT: [u32; 2] = [320, 180];

/// The still picture out of jittered renderings of it, each multiplied by `pre_exposure(frame)`.
fn converge(gpu: &Gpu, ratio: f32, jitter_sign: f32, source: ExposureSource, pre_exposure: impl Fn(u32) -> f32) -> Vec<f32> {
    let render = size::render_size(OUTPUT, ratio);
    let count = (render[0] * render[1]) as usize;
    let mut upscaler = FsrUpscaler::new(&gpu.device, render, OUTPUT, source).expect("built");
    let color = storage_texture(&gpu.device, "color", render, Rgba16Float);
    let depth = gpu.texture(render, R32Float, &vec![NEAR / 10.0; count]);
    let motion = gpu.texture(render, Rg16Float, &vec![[f16::ZERO; 2]; count]);
    let exposure = gpu.texture([1, 1], R32Float, &[1.0f32]);
    let output = storage_texture(&gpu.device, "output", OUTPUT, Rgba16Float);
    let phases = size::jitter_phases(render[0], OUTPUT[0]);
    let compiled = upscaler.compiled();
    let frames = phases * 3;
    for frame in 0..frames {
        let jitter = size::jitter(frame, phases);
        let bright = pre_exposure(frame);
        let picture = pixels(render).map(|[x, y]| bright * detail((x - jitter[0]) / render[0] as f32, (y - jitter[1]) / render[1] as f32));
        gpu.write(&color, &gray(picture));
        let encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let (encoder, result) = upscaler.record(encoder, &UpscaleInputs {
            color: &color,
            depth: &depth,
            motion_vectors: &motion,
            exposure: Some(&exposure),
            output: &output,
            motion_vector_scale: render.map(|n| -(n as f32)),
            jitter: jitter.map(|n| n * jitter_sign),
            sharpness: 0.0,
            delta_ms: 16.6,
            pre_exposure: bright,
            near: NEAR,
            far: f32::MAX,
            fov_y: 0.8,
            metres_per_unit: 1.0,
            reset: frame == 0,
        });
        result.expect("upscaled");
        gpu.queue.submit([encoder.finish()]);
    }
    assert_eq!(upscaler.compiled(), compiled, "something was compiled while frames ran");
    let last = pre_exposure(frames - 1);
    gpu.read(&output).into_iter().map(|v| v / last).collect()
}

/// Every output pixel averaged over its area.
fn truth() -> Vec<f32> {
    let at = |i: u32| (i as f32 + 0.5) / 4.0 - 0.5;
    pixels(OUTPUT)
        .map(|[x, y]| (0..16).map(|i| detail((x + at(i % 4)) / OUTPUT[0] as f32, (y + at(i / 4)) / OUTPUT[1] as f32)).sum::<f32>() / 16.0)
        .collect()
}

/// One rendering without jitter, each output pixel the nearest rendered one.
fn enlarged(ratio: f32) -> Vec<f32> {
    let render = size::render_size(OUTPUT, ratio);
    let at = |n: f32, axis: usize| ((n / OUTPUT[axis] as f32 * render[axis] as f32).floor() + 0.5) / render[axis] as f32;
    pixels(OUTPUT).map(|[x, y]| detail(at(x, 0), at(y, 1))).collect()
}

/// Every pass of the upscaler is WGSL that naga takes, in full and in half precision.
#[test]
fn every_pass_compiles() {
    let mut seen = 0;
    for pass in 0..11 {
        // Every 17th of the 256 combinations of switches: each switch on and off, in under two seconds.
        for permutation in (0..256).step_by(17) {
            let Ok(blob) = ffx_get_permutation_blob_by_index(
                sp_fidelity::types::FfxEffect::Fsr3Upscaler,
                pass,
                sp_fidelity::types::FFX_BIND_COMPUTE_SHADER_STAGE,
                permutation,
            ) else {
                continue;
            };
            let Some(source) = sp_fidelity::shaders::ffx_get_wgsl_source(&blob) else { continue };
            let source = naga_workarounds(source, wgpu::Backend::Vulkan);
            let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("pass {pass} {permutation}: {e}"));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("pass {pass} {permutation}: {e:?}"));
            seen += 1;
        }
    }
    println!("{seen} shader variants");
    assert!(seen >= 11, "{seen}");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn detail_finer_than_a_pixel_comes_back_and_the_jitter_has_a_sign() {
    let gpu = gpu(required_features());
    for ratio in [1.5, 2.0] {
        let picture = converge(&gpu, ratio, 1.0, ExposureSource::Auto, |_| 1.0);
        assert_eq!(picture.len(), (OUTPUT[0] * OUTPUT[1]) as usize);
        assert!(picture.iter().all(|v| v.is_finite()));
        let right = psnr(&picture, &truth());
        let wrong = psnr(&converge(&gpu, ratio, -1.0, ExposureSource::Auto, |_| 1.0), &truth());
        let plain = psnr(&enlarged(ratio), &truth());
        println!("x{ratio}: FSR {right:.1} dB, one frame enlarged {plain:.1} dB, jitter negated {wrong:.1} dB");
        assert!(right > plain + 2.0 && right > wrong + 2.0);
    }
}

/// The renderer adapts its exposure while the scene stands still: the history follows.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_change_of_the_given_exposure_leaves_the_picture_alone() {
    let gpu = gpu(required_features());
    let still = converge(&gpu, 1.5, 1.0, ExposureSource::Given, |_| 1.0);
    let adapting = converge(&gpu, 1.5, 1.0, ExposureSource::Given, |frame| 0.25 * 1.03f32.powi(frame as i32));
    let near = psnr(&adapting, &still);
    println!("still against adapting: {near:.1} dB; still against the truth {:.1} dB", psnr(&still, &truth()));
    assert!(near > 25.0, "{near}");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn what_the_device_cannot_do_is_an_error() {
    let gpu = gpu(required_features());
    let wide = [gpu.device.limits().max_texture_dimension_2d + 8, 64];
    assert!(FsrUpscaler::new(&gpu.device, [64, 64], wide, ExposureSource::Auto).is_err());
    let plain = self::gpu(wgpu::Features::empty());
    let refused = FsrUpscaler::new(&plain.device, [64, 64], [96, 96], ExposureSource::Auto);
    assert!(matches!(refused, Err(UpscaleError::MissingFeatures(_))), "{refused:?}");
}
