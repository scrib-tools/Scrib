//! The pass (`shaders/haze.wesl`): one fullscreen triangle after the temporal upscaler and before bloom, on `post_process_write`, on
//! every camera with a [`HeatPicture`]. GPU-timed as `heat_haze`.

use std::collections::HashMap;

use bevy_app::App;
use bevy_asset::{Handle, embedded_asset, load_embedded_asset};
use bevy_camera::{Camera, MainPassResolutionOverride, Viewport};
use bevy_core_pipeline::FullscreenShader;
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryItem;
use bevy_math::{UVec2, Vec2, Vec4};
use bevy_render::camera::ExtractedCamera;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy_render::render_resource::binding_types::{sampler, texture_2d, texture_depth_2d, uniform_buffer};
use bevy_render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, CachedRenderPipelineId, ColorTargetState, ColorWrites, FilterMode, FragmentState, LoadOp, Operations,
    PipelineCache, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages, ShaderType, StoreOp,
    TextureFormat, TextureSampleType, TextureUsages, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::sync_component::SyncComponent;
use bevy_render::view::{ViewDepthStencilTexture, ViewTarget};
use bevy_render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::Shader;
use sf_heat::{Drawn, MAX_SOURCES, PLUME_END, View, layer};

/// No pixel is moved farther, half pictures.
const MOST: f32 = 0.1; // tunables: const (maths: a source at the eye cannot smear the whole picture)

/// One source (`haze.wesl` `Source`): [`Drawn`].
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct Source {
    place: Vec4,
    shape: Vec4,
    turn: Vec4,
    spread: Vec4,
    bounds: Vec4,
}

impl From<Drawn> for Source {
    fn from(d: Drawn) -> Self {
        Self { place: d.place, shape: d.shape, turn: d.turn, spread: d.spread, bounds: d.bounds }
    }
}

/// What is hot in this camera's picture and how the camera looks at it, all from the eye (`haze.wesl` `Haze`; the order is the
/// layout). Only while something is.
#[derive(Component, Clone, Copy, Debug, PartialEq, ShaderType)]
pub struct HeatPicture {
    /// The look through the middle of the picture, one metre deep; then two numbers that turn a depth into metres.
    ahead: Vec4,
    /// What one half picture to the right adds to it, and one up.
    right: Vec4,
    up: Vec4,
    /// Rows of the projection: from a place to its x and y in the picture, times its depth; and to its depth.
    to_x: Vec4,
    to_y: Vec4,
    forward: Vec4,
    /// Pixels of the depth picture that are drawn, how many sources, how far the noise has risen.
    frame: Vec4,
    /// The part of the picture that holds them all.
    bounds: Vec4,
    /// Radii at which a plume ends, depths at which a layer ends, the farthest a pixel is moved.
    limits: Vec4,
    sources: [Source; MAX_SOURCES],
}

impl HeatPicture {
    pub(crate) fn new(view: &View, drawn: &[Drawn], risen: f32) -> Self {
        let m = view.clip_from_view;
        let (wide, high) = (view.right / m.x_axis.x, view.up / m.y_axis.y);
        let mut sources = [Source::default(); MAX_SOURCES];
        for (to, from) in sources.iter_mut().zip(drawn) {
            *to = (*from).into();
        }
        let bounds = drawn.iter().map(|d| d.bounds).reduce(|a, b| {
            let (least, most) = (a.min(b), a.max(b));
            Vec4::new(least.x, least.y, most.z, most.w)
        });
        #[allow(clippy::cast_precision_loss)] // a few
        let count = drawn.len().min(MAX_SOURCES) as f32;
        Self {
            ahead: (view.forward + wide * m.z_axis.x + high * m.z_axis.y).extend(m.z_axis.z),
            right: wide.extend(m.w_axis.z),
            up: high.extend(0.0),
            to_x: (view.right * m.x_axis.x - view.forward * m.z_axis.x).extend(0.0),
            to_y: (view.up * m.y_axis.y - view.forward * m.z_axis.y).extend(0.0),
            forward: view.forward.extend(0.0),
            frame: Vec4::new(1.0, 1.0, count, risen),
            bounds: bounds.unwrap_or_default(),
            limits: Vec4::new(PLUME_END, layer::TOP, MOST, 0.0),
            sources,
        }
    }

    /// How many sources it holds.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn count(&self) -> usize {
        self.frame.z as usize
    }

    /// How strongly each source is there.
    #[cfg(test)]
    pub(crate) fn strengths(&self) -> Vec<f32> {
        self.sources[..self.count()].iter().map(|s| s.shape.y).collect()
    }

    /// The part of the picture that may be bent: left, bottom, right, top, from -1 to 1.
    #[must_use]
    pub fn bounds(&self) -> Vec4 {
        self.bounds
    }
}

impl SyncComponent<RenderApp> for HeatPicture {
    type Target = (Self, Bindings);
}

impl ExtractComponent<RenderApp> for HeatPicture {
    type QueryData = &'static Self;
    type QueryFilter = With<Camera>;
    type Out = Self;

    fn extract_component(item: QueryItem<Self::QueryData>) -> Option<Self> {
        Some(*item)
    }
}

pub(crate) fn build(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    embedded_asset!(app, "shaders/haze.wesl");
    app.add_plugins(ExtractComponentPlugin::<HeatPicture>::default());
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<PipelineIds>()
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<HeatPipeline>)
        .add_systems(Render, (queue.in_set(RenderSystems::Queue), prepare.in_set(RenderSystems::PrepareBindGroups)))
        .add_systems(Core3d, heat_pass.after(Core3dSystems::EarlyPostProcess).before(Core3dSystems::PostProcess));
}

/// `haze.wesl` group 0: what is hot, the main pass's depth, a bilinear sampler, the picture so far.
fn layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "heat_haze",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (uniform_buffer::<HeatPicture>(false), texture_depth_2d(), sampler(SamplerBindingType::Filtering), texture_2d(TextureSampleType::Float { filterable: true })),
        ),
    )
}

#[derive(Resource)]
struct HeatPipeline {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
    fullscreen: FullscreenShader,
    sampler: Sampler,
}

impl FromWorld for HeatPipeline {
    fn from_world(world: &mut World) -> Self {
        Self {
            layout: layout(),
            shader: load_embedded_asset!(world, "shaders/haze.wesl"),
            fullscreen: world.resource::<FullscreenShader>().clone(),
            sampler: world.resource::<RenderDevice>().create_sampler(&SamplerDescriptor {
                label: Some("heat_haze"),
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                ..SamplerDescriptor::default()
            }),
        }
    }
}

/// The pipeline per format of the picture.
#[derive(Resource, Default)]
struct PipelineIds(HashMap<TextureFormat, CachedRenderPipelineId>);

fn queue(views: Query<&ViewTarget, With<HeatPicture>>, pipeline: Option<Res<HeatPipeline>>, cache: Res<PipelineCache>, mut ids: ResMut<PipelineIds>) {
    let Some(p) = pipeline else { return };
    for format in views.iter().map(ViewTarget::main_texture_format) {
        ids.0.entry(format).or_insert_with(|| {
            cache.queue_render_pipeline(RenderPipelineDescriptor {
                label: Some("heat_haze".into()),
                layout: vec![p.layout.clone()],
                vertex: p.fullscreen.to_vertex_state(),
                fragment: Some(FragmentState {
                    shader: p.shader.clone(),
                    entry_point: Some("heat_haze".into()),
                    targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                    ..FragmentState::default()
                }),
                ..RenderPipelineDescriptor::default()
            })
        });
    }
}

/// One view's pass this frame (the bind group is made in the pass: the picture so far is `post_process_write`'s source).
#[derive(Component)]
pub struct Bindings {
    pipeline: CachedRenderPipelineId,
    picture: Buffer,
}

/// The pixels the main pass draws of a target: fewer under an upscaler, from the same corner.
fn drawn_size(viewport: Option<&Viewport>, resolution: Option<&MainPassResolutionOverride>, target: UVec2) -> Vec2 {
    Viewport::from_viewport_and_override(viewport, resolution).map_or(target, |v| v.physical_size.min(target)).max(UVec2::ONE).as_vec2()
}

fn prepare(
    mut commands: Commands,
    views: Query<(Entity, &HeatPicture, &ViewTarget, &ExtractedCamera, Option<&MainPassResolutionOverride>)>,
    ids: Res<PipelineIds>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    for (entity, picture, target, camera, resolution) in &views {
        let (Some(pipeline), Some(size)) = (ids.0.get(&target.main_texture_format()).copied(), camera.physical_target_size) else {
            commands.entity(entity).remove::<Bindings>();
            continue;
        };
        let drawn = drawn_size(camera.viewport.as_ref(), resolution, size);
        let mut buffer = UniformBuffer::from(HeatPicture { frame: Vec4::new(drawn.x, drawn.y, picture.frame.z, picture.frame.w), ..*picture });
        buffer.write_buffer(&device, &queue);
        let Some(picture) = buffer.buffer().cloned() else { continue };
        commands.entity(entity).insert(Bindings { pipeline, picture });
    }
}

fn heat_pass(view: ViewQuery<(&Bindings, &ViewTarget, &ExtractedCamera, &ViewDepthStencilTexture)>, cache: Res<PipelineCache>, pipeline: Option<Res<HeatPipeline>>, mut ctx: RenderContext) {
    let (bindings, target, camera, depth) = view.into_inner();
    let texture = depth.texture();
    if camera.viewport.is_some() || texture.sample_count() > 1 || !texture.usage().contains(TextureUsages::TEXTURE_BINDING) {
        return;
    }
    let (Some(p), Some(render_pipeline), Some(depth)) = (pipeline, cache.get_render_pipeline(bindings.pipeline), depth.attachment.depth_stencil_views().depth_only_view()) else {
        return;
    };
    let post = target.post_process_write();
    let group = ctx.render_device().create_bind_group(
        "heat_haze",
        &cache.get_bind_group_layout(&p.layout),
        &BindGroupEntries::sequential((bindings.picture.as_entire_binding(), depth, &p.sampler, post.source)),
    );
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    #[allow(clippy::default_trait_access)]
    let ops = Operations { load: LoadOp::Clear(Default::default()), store: StoreOp::Store };
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("heat_haze"),
        color_attachments: &[Some(RenderPassColorAttachment { view: post.destination, depth_slice: None, resolve_target: None, ops })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "heat_haze");
    pass.set_pipeline(render_pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An upscaler draws a corner of the depth picture; the haze must read that corner.
    #[test]
    fn the_depth_is_read_where_the_main_pass_drew() {
        let target = UVec2::new(1920, 1080);
        assert_eq!(drawn_size(None, None, target), Vec2::new(1920.0, 1080.0));
        assert_eq!(drawn_size(None, Some(&MainPassResolutionOverride(UVec2::new(1280, 720))), target), Vec2::new(1280.0, 720.0));
    }
}
