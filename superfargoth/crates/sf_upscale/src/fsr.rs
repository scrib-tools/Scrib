//! FSR 3.1.4 for one view. After `bevy_framegen` 0.1.2 `src/fsr/{mod,upscaler}.rs` (MIT, `THIRD_PARTY_NOTICES.md`); added
//! here: the renderer's own exposure and pre-exposure ([`ExposureSource`]).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

use sp_fidelity::error::FfxErrorCode;
use sp_fidelity::fsr3upscaler::{
    FFX_FSR3UPSCALER_ENABLE_AUTO_EXPOSURE, FFX_FSR3UPSCALER_ENABLE_DEPTH_INFINITE, FFX_FSR3UPSCALER_ENABLE_DEPTH_INVERTED,
    FFX_FSR3UPSCALER_ENABLE_HIGH_DYNAMIC_RANGE, FfxFsr3UpscalerContext, FfxFsr3UpscalerContextDescription,
    FfxFsr3UpscalerDispatchDescription, ffx_fsr3_upscaler_context_create, ffx_fsr3_upscaler_context_dispatch,
};
use sp_fidelity::types::{FFX_RESOURCE_STATE_COMPUTE_READ, FfxDimensions2D, FfxFloatCoords2D, FfxResource};
use wgpu::TextureFormat::{R8Unorm, R16Float, R32Float, R32Uint, Rg16Float, Rgba16Float, Rgba32Float};

use crate::backend::{self, FfxWgpuBackend};

/// The wgpu features FSR needs. On DirectX 12 subgroups also need the DXC shader compiler.
pub fn required_features() -> wgpu::Features {
    use wgpu::Features as F;
    // Wave operations; typed storage beyond WebGPU's core formats; `InterlockedMin` on a texture; the Lanczos lookup
    // table; linear sampling of 32-bit floats.
    F::SUBGROUP
        | F::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
        | F::TEXTURE_ATOMIC
        | F::TEXTURE_FORMAT_16BIT_NORM
        | F::FLOAT32_FILTERABLE
}

#[derive(Clone, Debug, thiserror::Error)]
pub enum UpscaleError {
    #[error("the graphics device lacks {0:?}")]
    MissingFeatures(wgpu::Features),
    #[error("{what}: {message}")]
    Fsr { what: &'static str, message: String },
}

/// Who says how bright the picture is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ExposureSource {
    /// FSR estimates it from the picture.
    #[default]
    Auto,
    /// [`UpscaleInputs::exposure`], every frame.
    Given,
}

/// What [`FsrUpscaler::record`] reads and writes for one frame. The inputs are exactly the render resolution large: an
/// engine that renders into the corner of a larger target copies it out first.
#[derive(Clone, Copy, Debug)]
pub struct UpscaleInputs<'a> {
    /// The frame, scene-linear, before tonemapping. `Rgba16Float`, free of NaN: the history never forgets one.
    pub color: &'a wgpu::Texture,
    /// Reversed-Z depth with an infinite far plane. `R32Float`.
    pub depth: &'a wgpu::Texture,
    /// Where each pixel came from, without jitter. `Rg16Float`.
    pub motion_vectors: &'a wgpu::Texture,
    /// One texel, `R32Float`: what the unexposed picture is multiplied by for the screen. Read with
    /// [`ExposureSource::Given`] only.
    pub exposure: Option<&'a wgpu::Texture>,
    /// The upscaled frame. `Rgba16Float` with `STORAGE_BINDING`, the output resolution large.
    pub output: &'a wgpu::Texture,
    /// Scales `motion_vectors` to pixels of the render resolution, current to previous frame.
    pub motion_vector_scale: [f32; 2],
    /// How far the jitter moved the picture, in pixels of the render resolution.
    pub jitter: [f32; 2],
    /// Strength of the sharpening pass, 0 to 1; 0 leaves it out.
    pub sharpness: f32,
    /// Milliseconds since the last frame.
    pub delta_ms: f32,
    /// What `color` was multiplied by already.
    pub pre_exposure: f32,
    pub near: f32,
    pub far: f32,
    /// Vertical field of view in radians.
    pub fov_y: f32,
    /// Metres in one unit of `near`.
    pub metres_per_unit: f32,
    /// Forget the frames before this one: after a camera cut.
    pub reset: bool,
}

/// Lets the upscaler move between threads as one.
struct Isolated<T>(T);

// SAFETY: sp-fidelity shares its backend through `Rc<RefCell<_>>`, the only reason its contexts are not `Send`; what the
// `Rc` points to are wgpu handles and plain data. The one value put in here, `Inner`, owns every clone of its `Rc`: they
// are made in the constructor that fills it, sit in private fields and are never handed out. So moving it moves all of
// them, and only the thread that has the value touches the counts. No `Sync`: sharing takes the `Mutex`.
#[allow(unsafe_code)]
unsafe impl Send for Isolated<Inner> {}

/// An FSR 3.1 upscaler for one view at one pair of resolutions. Building one compiles about ten pipelines: do it off the
/// frame.
pub struct FsrUpscaler {
    // A mutex for the `Sync` an ECS component needs; never contended.
    inner: Mutex<Isolated<Inner>>,
    render_size: [u32; 2],
    output_size: [u32; 2],
    exposure: ExposureSource,
}

struct Inner {
    backend: Rc<RefCell<FfxWgpuBackend>>,
    context: FfxFsr3UpscalerContext,
    dilated_depth: wgpu::Texture,
    dilated_motion_vectors: wgpu::Texture,
    reconstructed_previous_depth: wgpu::Texture,
}

impl std::fmt::Debug for FsrUpscaler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FsrUpscaler")
            .field("render_size", &self.render_size)
            .field("output_size", &self.output_size)
            .field("exposure", &self.exposure)
            .finish_non_exhaustive()
    }
}

impl FsrUpscaler {
    /// Compiles the pipelines and allocates the history for upscaling `render_size` to `output_size` (equal sizes:
    /// anti-aliasing alone).
    pub fn new(device: &wgpu::Device, render_size: [u32; 2], output_size: [u32; 2], exposure: ExposureSource) -> Result<Self, UpscaleError> {
        let missing = required_features() - device.features();
        if !missing.is_empty() {
            return Err(UpscaleError::MissingFeatures(missing));
        }
        scoped(device, "creating the upscaler", || {
            let (backend, backend_interface) = backend::ffx_get_interface_wgpu(device);
            let mut context = FfxFsr3UpscalerContext::default();
            let auto = if exposure == ExposureSource::Auto { FFX_FSR3UPSCALER_ENABLE_AUTO_EXPOSURE } else { 0 };
            let description = FfxFsr3UpscalerContextDescription {
                flags: FFX_FSR3UPSCALER_ENABLE_HIGH_DYNAMIC_RANGE
                    | FFX_FSR3UPSCALER_ENABLE_DEPTH_INVERTED
                    | FFX_FSR3UPSCALER_ENABLE_DEPTH_INFINITE
                    | auto,
                max_render_size: dimensions(render_size),
                max_upscale_size: dimensions(output_size),
                fp_message: None,
                backend_interface,
            };
            ffx_fsr3_upscaler_context_create(&mut context, &description).map_err(ffx("creating the upscaler"))?;
            backend
                .borrow_mut()
                .warm_up(&[R16Float, R32Uint, R8Unorm, Rgba16Float, Rgba32Float])
                .map_err(ffx("compiling pipelines"))?;
            let shared = |label, format| storage_texture(device, label, render_size, format);
            Ok(Self {
                inner: Mutex::new(Isolated(Inner {
                    backend,
                    context,
                    dilated_depth: shared("fsr_dilated_depth", R32Float),
                    dilated_motion_vectors: shared("fsr_dilated_motion_vectors", Rg16Float),
                    reconstructed_previous_depth: shared("fsr_reconstructed_previous_depth", R32Uint),
                })),
                render_size,
                output_size,
                exposure,
            })
        })
    }

    pub fn render_size(&self) -> [u32; 2] {
        self.render_size
    }

    pub fn output_size(&self) -> [u32; 2] {
        self.output_size
    }

    pub fn exposure(&self) -> ExposureSource {
        self.exposure
    }

    /// Records one frame into `encoder` and gives it back, also when the upscaling failed (its output is then
    /// undefined for this frame, and the encoder stays valid).
    pub fn record(&mut self, encoder: wgpu::CommandEncoder, inputs: &UpscaleInputs<'_>) -> (wgpu::CommandEncoder, Result<(), UpscaleError>) {
        let inner = &mut self.inner.get_mut().unwrap_or_else(PoisonError::into_inner).0;
        let mut backend = inner.backend.borrow_mut();
        let command_list = backend.ffx_get_command_list_wgpu(encoder);
        let mut resource =
            |texture: &wgpu::Texture, name| backend.ffx_get_resource_wgpu(texture, name, FFX_RESOURCE_STATE_COMPUTE_READ);
        let description = FfxFsr3UpscalerDispatchDescription {
            command_list,
            color: resource(inputs.color, "color"),
            depth: resource(inputs.depth, "depth"),
            motion_vectors: resource(inputs.motion_vectors, "motion vectors"),
            exposure: match inputs.exposure {
                Some(texture) if self.exposure == ExposureSource::Given => resource(texture, "exposure"),
                _ => FfxResource::default(),
            },
            dilated_depth: resource(&inner.dilated_depth, "dilated depth"),
            dilated_motion_vectors: resource(&inner.dilated_motion_vectors, "dilated motion"),
            reconstructed_prev_nearest_depth: resource(&inner.reconstructed_previous_depth, "reconstructed previous depth"),
            output: resource(inputs.output, "output"),
            jitter_offset: coords(inputs.jitter),
            motion_vector_scale: coords(inputs.motion_vector_scale),
            render_size: dimensions(self.render_size),
            upscale_size: dimensions(self.output_size),
            enable_sharpening: inputs.sharpness > 0.0,
            sharpness: inputs.sharpness.clamp(0.0, 1.0),
            frame_time_delta: inputs.delta_ms,
            pre_exposure: inputs.pre_exposure,
            reset: inputs.reset,
            camera_near: inputs.near,
            camera_far: inputs.far,
            camera_fov_angle_vertical: inputs.fov_y,
            view_space_to_meters_factor: inputs.metres_per_unit,
            ..Default::default()
        };
        drop(backend);
        let dispatched = ffx_fsr3_upscaler_context_dispatch(&mut inner.context, &description);
        let mut backend = inner.backend.borrow_mut();
        let encoder = backend.ffx_take_command_list_wgpu(command_list).expect("the encoder put in above");
        // The dispatch does not report a job that stopped.
        let stopped = backend.take_job_error();
        let result = match (dispatched, stopped) {
            (_, Some(error)) => Err(UpscaleError::Fsr { what: "upscaling", message: error.message }),
            (Err(code), None) => Err(ffx("upscaling")(code)),
            (Ok(()), None) => Ok(()),
        };
        (encoder, result)
    }

    #[cfg(test)]
    fn compiled(&mut self) -> usize {
        self.inner.get_mut().unwrap_or_else(PoisonError::into_inner).0.backend.borrow().compiled()
    }
}

/// Runs `create`, and reports what wgpu rejected in it instead of panicking.
fn scoped<T>(device: &wgpu::Device, what: &'static str, create: impl FnOnce() -> Result<T, UpscaleError>) -> Result<T, UpscaleError> {
    use wgpu::ErrorFilter::{Internal, OutOfMemory, Validation};
    let mut scopes = [Validation, OutOfMemory, Internal].map(|filter| device.push_error_scope(filter));
    // The last one pushed is popped first, also on a panic.
    scopes.reverse();
    let created = create();
    let mut error = None;
    for scope in scopes {
        error = backend::resolved(scope.pop()).or(error);
    }
    match error {
        Some(error) => Err(UpscaleError::Fsr { what, message: error.to_string() }),
        None => created,
    }
}

fn ffx(what: &'static str) -> impl Fn(FfxErrorCode) -> UpscaleError {
    move |code| UpscaleError::Fsr { what, message: format!("FidelityFX error {code:#010x}") }
}

fn storage_texture(device: &wgpu::Device, label: &str, [width, height]: [u32; 2], format: wgpu::TextureFormat) -> wgpu::Texture {
    use wgpu::TextureUsages as U;
    let atomic = if format == R32Uint { U::STORAGE_ATOMIC } else { U::empty() };
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: U::STORAGE_BINDING | U::TEXTURE_BINDING | U::COPY_SRC | U::COPY_DST | atomic,
        view_formats: &[],
    })
}

fn dimensions([width, height]: [u32; 2]) -> FfxDimensions2D {
    FfxDimensions2D { width, height }
}

fn coords([x, y]: [f32; 2]) -> FfxFloatCoords2D {
    FfxFloatCoords2D { x, y }
}

#[cfg(test)]
#[expect(clippy::cast_precision_loss, clippy::cast_possible_wrap, reason = "small test pictures")]
#[path = "fsr_tests.rs"]
mod tests;
