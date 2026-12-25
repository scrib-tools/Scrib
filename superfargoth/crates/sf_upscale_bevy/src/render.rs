//! Preparation and node. The size a view renders at is Bevy's `MainPassResolutionOverride`, as DLSS sets it, so every
//! pass that follows DLSS follows this.

use bevy_app::App;
use bevy_asset::{AssetServer, embedded_asset, load_embedded_asset};
use bevy_camera::{Camera, CameraMainTextureUsages, MainPassResolutionOverride, Projection};
use bevy_core_pipeline::prepass::ViewPrepassTextures;
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_core_pipeline::tonemapping::{AdaptedExposureView, ViewExposureTexture};
use bevy_ecs::prelude::*;
use bevy_math::{UVec2, Vec2, Vec4Swizzles};
use bevy_render::camera::{ExtractedCamera, MipBias, TemporalJitter};
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_resource::binding_types::{texture_2d, texture_depth_2d, texture_storage_2d};
use bevy_render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedComputePipelineId, CommandEncoderDescriptor, ComputePassDescriptor,
    ComputePipelineDescriptor, Extent3d, PipelineCache, ShaderStages, StorageTextureAccess, TexelCopyBufferLayout, Texture, TextureDescriptor,
    TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::sync_world::RenderEntity;
use bevy_render::view::{ExtractedView, Msaa, ViewTarget, prepare_view_targets};
use bevy_render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup, RenderSystems};
use bevy_tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use bevy_time::Time;
use sf_upscale::{ExposureSource, FsrUpscaler, UpscaleError, UpscaleInputs, required_features, size};

use crate::{FsrSupport, FsrUpscaling};

pub(crate) fn embed(app: &mut App) {
    embedded_asset!(app, "fsr_inputs.wgsl");
}

pub(crate) fn build(app: &mut App, support: FsrSupport) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    let Some(device) = render_app.world().get_resource::<RenderDevice>() else { return };
    let lacks = required_features() - device.features();
    if !lacks.is_empty() {
        log::info!("FSR is not available: the graphics device lacks {lacks:?}");
        return;
    }
    support.set(true);
    render_app
        .insert_resource(support)
        .add_systems(RenderStartup, init_copy)
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, prepare.in_set(RenderSystems::PrepareViews).before(prepare_view_targets).run_if(any_with_component::<FsrView>))
        .add_systems(Core3d, fsr_upscaling.in_set(Core3dSystems::EarlyPostProcess).run_if(any_with_component::<FsrView>));
}

/// A camera's settings this frame, in the render world.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct FsrView {
    settings: FsrUpscaling,
    near: f32,
    fov_y: f32,
}

/// What an upscaler is built for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    render: UVec2,
    output: UVec2,
    exposure: ExposureSource,
}

/// A camera's upscaler, from the first frame with [`FsrUpscaling`] to the last.
#[derive(Component, Default)]
pub(crate) struct FsrState {
    gate: Gate,
    building: Option<(Shape, Task<Result<FsrUpscaler, UpscaleError>>)>,
    built: Option<Built>,
    frame: u32,
}

struct Built {
    shape: Shape,
    upscaler: FsrUpscaler,
    color: Target,
    depth: Target,
    motion: Target,
    exposure: Target,
    /// It has no history yet.
    fresh: bool,
}

struct Target {
    texture: Texture,
    view: TextureView,
}

impl Target {
    fn new(device: &RenderDevice, label: &'static str, size: UVec2, format: TextureFormat, usage: TextureUsages) -> Self {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: usage | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Self { view: texture.create_view(&TextureViewDescriptor::default()), texture }
    }
}

impl Built {
    fn new(device: &RenderDevice, shape: Shape, upscaler: FsrUpscaler) -> Self {
        let input = |label, format| Target::new(device, label, shape.render, format, TextureUsages::STORAGE_BINDING);
        Self {
            shape,
            upscaler,
            color: input("fsr_color", TextureFormat::Rgba16Float),
            depth: input("fsr_depth", TextureFormat::R32Float),
            motion: input("fsr_motion", TextureFormat::Rg16Float),
            exposure: Target::new(device, "fsr_exposure", UVec2::ONE, TextureFormat::R32Float, TextureUsages::COPY_DST),
            fresh: true,
        }
    }
}

/// Holds a rebuild back while the shape keeps changing: a window edge that is dragged changes it every frame.
#[derive(Default, Debug)]
struct Gate {
    wanted: Option<Shape>,
    steady: u32,
}

impl Gate {
    const STEADY_FRAMES: u32 = 12; // tunables: const (only delays a rebuild while a window is dragged; as bevy_framegen)

    fn opens(&mut self, shape: Shape) -> bool {
        if self.wanted == Some(shape) {
            self.steady = self.steady.saturating_add(1);
        } else {
            self.steady = if self.wanted.is_none() { Self::STEADY_FRAMES } else { 0 };
            self.wanted = Some(shape);
        }
        self.steady >= Self::STEADY_FRAMES
    }
}

/// The pass that cuts the rendered corner out of the full-size targets.
#[derive(Resource)]
pub(crate) struct Copy {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedComputePipelineId,
}

fn init_copy(mut commands: Commands, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let written = |format| texture_storage_2d(format, StorageTextureAccess::WriteOnly);
    let unfiltered = || texture_2d(TextureSampleType::Float { filterable: false });
    let layout = BindGroupLayoutDescriptor::new(
        "fsr_inputs",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                unfiltered(),
                texture_depth_2d(),
                unfiltered(),
                written(TextureFormat::Rgba16Float),
                written(TextureFormat::R32Float),
                written(TextureFormat::Rg16Float),
            ),
        ),
    );
    let pipeline = cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("fsr_inputs".into()),
        layout: vec![layout.clone()],
        shader: load_embedded_asset!(assets.as_ref(), "fsr_inputs.wgsl"),
        ..Default::default()
    });
    commands.insert_resource(Copy { layout, pipeline });
}

fn extract(mut commands: Commands, mut main: ResMut<MainWorld>, had: Query<(), With<FsrView>>) {
    // cameras: all (each is asked whether it has FsrUpscaling, or had it; the others are left alone)
    let mut cameras = main.query::<(RenderEntity, &Camera, &Projection, Option<&mut FsrUpscaling>)>();
    for (view, camera, projection, settings) in cameras.iter_mut(&mut main) {
        match (settings, projection) {
            (Some(mut settings), Projection::Perspective(lens)) if camera.is_active => {
                commands.entity(view).insert(FsrView { settings: *settings, near: lens.near, fov_y: lens.fov }).insert_if_new(FsrState::default());
                if settings.reset {
                    settings.reset = false;
                }
            }
            // Only from a view that had it: the resolution may be DLSS's.
            _ if had.contains(view) => {
                commands.entity(view).remove::<(FsrView, FsrState, MainPassResolutionOverride)>();
            }
            _ => {}
        }
    }
}

type Prepared = (
    Entity,
    &'static ExtractedView,
    &'static ExtractedCamera,
    &'static Msaa,
    &'static FsrView,
    &'static mut FsrState,
    &'static mut CameraMainTextureUsages,
    &'static mut TemporalJitter,
    &'static mut MipBias,
    Has<AdaptedExposureView>,
);

/// Builds upscalers off the frame, and says how this frame is rendered: size, jitter, mip bias.
fn prepare(
    mut commands: Commands,
    mut views: Query<Prepared>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    (copy, pipelines): (Res<Copy>, Res<PipelineCache>),
    support: Res<FsrSupport>,
) {
    for (entity, view, camera, msaa, fsr, mut state, mut usages, mut jitter, mut mip_bias, adapted) in &mut views {
        let state = &mut *state;
        usages.0 |= TextureUsages::STORAGE_BINDING;
        let output = view.viewport.zw();
        let shape = Shape {
            render: size::render_size(output.to_array(), fsr.settings.ratio).into(),
            output,
            // As DLSS: the renderer's exposure where a pass adapts it, its own estimate elsewhere.
            exposure: if adapted { ExposureSource::Given } else { ExposureSource::Auto },
        };
        let whole = view.viewport.xy() == UVec2::ZERO && camera.physical_target_size == Some(output);
        let fits = whole && output.min_element() > 0 && view.target_format == TextureFormat::Rgba16Float && *msaa == Msaa::Off;
        if fits && support.available() {
            build_off_the_frame(state, shape, &device, &support);
        }
        let ready = fits && support.available() && pipelines.get_compute_pipeline(copy.pipeline).is_some();
        let Some(built) = state.built.as_ref().filter(|b| ready && b.shape == shape) else {
            // Full resolution, still, as sharp as without an upscaler.
            jitter.offset = Vec2::ZERO;
            mip_bias.0 = 0.0;
            commands.entity(entity).remove::<MainPassResolutionOverride>();
            continue;
        };
        state.frame = state.frame.wrapping_add(1);
        let moved = size::jitter(state.frame, size::jitter_phases(shape.render.x, output.x));
        // Bevy's offset moves the picture the other way.
        jitter.offset = -Vec2::from(moved);
        // Every frame: extraction writes the camera's own over it.
        mip_bias.0 = size::mip_bias(shape.render.x, output.x);
        commands.entity(entity).insert(MainPassResolutionOverride(shape.render));
        if adapted {
            let exposure = camera.exposure * view.color_grading.global.exposure.exp2();
            queue.write_texture(built.exposure.texture.as_image_copy(), &exposure.to_le_bytes(), TexelCopyBufferLayout::default(), Extent3d::default());
        }
    }
}

fn build_off_the_frame(state: &mut FsrState, shape: Shape, device: &RenderDevice, support: &FsrSupport) {
    let open = state.gate.opens(shape);
    if let Some((of, task)) = &mut state.building
        && let Some(done) = check_ready(task)
    {
        let of = *of;
        state.building = None;
        match done {
            Ok(upscaler) if of == shape => {
                log::info!("FSR: {} to {}", shape.render, shape.output);
                state.built = Some(Built::new(device, shape, upscaler));
            }
            Ok(_) => {}
            Err(error) => {
                log::error!("FSR is off: {error}");
                support.set(false);
            }
        }
    }
    if open && support.available() && state.building.is_none() && state.built.as_ref().is_none_or(|b| b.shape != shape) {
        let device = device.wgpu_device().clone();
        let build = async move { FsrUpscaler::new(&device, shape.render.to_array(), shape.output.to_array(), shape.exposure) };
        state.building = Some((shape, AsyncComputeTaskPool::get().spawn(build)));
    }
}

type Drawn = (
    &'static FsrView,
    &'static mut FsrState,
    &'static MainPassResolutionOverride,
    &'static ExtractedCamera,
    &'static TemporalJitter,
    &'static ViewTarget,
    &'static ViewPrepassTextures,
    Option<&'static ViewExposureTexture>,
);

pub(crate) fn fsr_upscaling(
    view: ViewQuery<Drawn>,
    (copy, pipelines): (Res<Copy>, Res<PipelineCache>),
    device: Res<RenderDevice>,
    time: Res<Time>,
    support: Res<FsrSupport>,
    mut ctx: RenderContext,
) {
    let (fsr, mut state, render, camera, jitter, target, prepass, view_exposure) = view.into_inner();
    let Some(built) = state.built.as_mut().filter(|b| b.shape.render == render.0) else { return };
    let (Some(depth), Some(motion), Some(pipeline)) = (&prepass.depth, &prepass.motion_vectors, pipelines.get_compute_pipeline(copy.pipeline)) else {
        return;
    };
    let post = target.post_process_write();
    let bind_group = device.create_bind_group(
        "fsr_inputs",
        &pipelines.get_bind_group_layout(&copy.layout),
        &BindGroupEntries::sequential((
            post.source,
            &depth.texture.default_view,
            &motion.texture.default_view,
            &built.color.view,
            &built.depth.view,
            &built.motion.view,
        )),
    );
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "fsr_upscaling");
    {
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("fsr_inputs"), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        let groups = built.shape.render.map(|n| n.div_ceil(8));
        pass.dispatch_workgroups(groups.x, groups.y, 1);
    }
    let given = built.shape.exposure == ExposureSource::Given;
    let exposure = view_exposure.map_or(&*built.exposure.texture, |e| e.0.texture());
    let encoder = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("fsr") });
    let (encoder, result) = built.upscaler.record(encoder, &UpscaleInputs {
        color: &built.color.texture,
        depth: &built.depth.texture,
        motion_vectors: &built.motion.texture,
        exposure: Some(exposure),
        output: post.destination_texture,
        // Bevy's are how far a pixel came, in shares of the picture.
        motion_vector_scale: (-render.0.as_vec2()).to_array(),
        jitter: (-jitter.offset).to_array(),
        sharpness: fsr.settings.sharpness,
        // A pause or a hitch is no frame rate.
        delta_ms: (time.delta_secs() * 1000.0).clamp(0.1, 100.0),
        pre_exposure: if given { camera.exposure } else { 1.0 },
        near: fsr.near,
        far: f32::MAX,
        fov_y: fsr.fov_y,
        metres_per_unit: fsr.settings.metres_per_unit,
        reset: fsr.settings.reset || built.fresh,
    });
    built.fresh = false;
    if let Err(error) = result {
        log::error!("FSR is off: {error}");
        support.set(false);
    }
    ctx.add_command_buffer(encoder.finish());
    time_span.end(ctx.command_encoder());
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
