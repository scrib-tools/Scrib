//! The pass: the view's finished picture, shrunk into a small target, copied to a buffer that maps itself once the GPU
//! is done with it.
//!
//! Where: after `Core3dSystems::PostProcess`, before Bevy's `ui_pass` and `upscaling` (the blit to the window). There the
//! view is tonemapped, a temporal upscaler has long filled the whole output size (`EarlyPostProcess`), and no UI is in it,
//! whether it draws on this camera or on a later one. Its encoding is the view's `ResolvedCompositingSpace`, decoded as
//! Bevy's blit does.
//!
//! Not `ReadbackOnce`: it copies its image one frame after it was asked to, drawn or not, so a pass that waited for its
//! pipeline would be answered with an empty picture, and it panics if the map fails.

use bevy_app::App;
use bevy_asset::{Handle, embedded_asset, load_embedded_asset};
use bevy_camera::{Camera, CompositingSpace};
use bevy_core_pipeline::FullscreenShader;
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_core_pipeline::upscaling::upscaling;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::ScheduleConfigs;
use bevy_ecs::system::ScheduleSystem;
use bevy_math::{UVec2, Vec2, Vec4};
use bevy_render::camera::ExtractedCamera;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer};
use bevy_render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BufferDescriptor, BufferUsages, CachedPipelineState, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, Extent3d, FilterMode, FragmentState, LoadOp, MapMode, Operations, PipelineCache, RenderPassColorAttachment,
    RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages, ShaderType, SpecializedRenderPipeline,
    SpecializedRenderPipelines, StoreOp, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureDescriptor, TextureDimension, TextureFormat,
    TextureSampleType, TextureUsages, TextureViewDescriptor, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::sync_world::RenderEntity;
use bevy_render::view::{ResolvedCompositingSpace, ViewTarget};
use bevy_render::{Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderSystems};
use bevy_shader::{Shader, ShaderCacheError};
use bevy_ui_render::ui_pass;
use sf_view_bevy::GameView;

use crate::{Inbox, ViewPicture, ViewPictures};

const FORMAT: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const PIXEL: u32 = 4; // tunables: const (bytes of FORMAT)

pub(crate) fn build(app: &mut App, inbox: Inbox) {
    embedded_asset!(app, "view_picture.wesl");
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .insert_resource(Orders::new(inbox))
        .init_gpu_resource::<Shrink>()
        .init_gpu_resource::<SpecializedRenderPipelines<Shrink>>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, queue.in_set(RenderSystems::Queue).run_if(ordered))
        .add_systems(Core3d, pass_order());
}

pub(crate) fn pass_order() -> ScheduleConfigs<ScheduleSystem> {
    view_picture.after(Core3dSystems::PostProcess).before(ui_pass).before(upscaling).run_if(ordered)
}

/// What the render world has to draw this frame, and where answers go.
#[derive(Resource, Debug)]
pub(crate) struct Orders {
    pub want: Option<Order>,
    /// The last question seen to: drawn or declined. It is extracted until its answer is fetched.
    pub seen: u64,
    pub inbox: Inbox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Order {
    pub id: u64,
    pub size: UVec2,
    /// The camera, in the render world.
    pub view: Entity,
    pub pipeline: Option<CachedRenderPipelineId>,
}

impl Orders {
    pub(crate) fn new(inbox: Inbox) -> Self {
        Self { want: None, seen: 0, inbox }
    }

    fn decline(&mut self, id: u64) {
        self.want = None;
        self.seen = id;
        self.inbox.put(id, None);
    }
}

fn ordered(orders: Res<Orders>) -> bool {
    orders.want.is_some()
}

/// The open question becomes an order on the game's front view, or is declined without one.
pub(crate) fn extract(mut orders: ResMut<Orders>, pictures: Extract<Res<ViewPictures>>, cameras: Extract<Query<(RenderEntity, &Camera), GameView>>) {
    orders.want = None;
    let Some(ask) = pictures.asked.filter(|a| a.id > orders.seen) else { return };
    // Cameras on one target draw over each other: the last one has them all.
    let front = cameras
        .iter()
        .filter(|(_, c)| c.is_active && c.physical_viewport_size().is_some_and(|s| s.min_element() > 0))
        .max_by_key(|(_, c)| c.order);
    match front {
        Some((view, _)) => orders.want = Some(Order { id: ask.id, size: ask.size, view, pipeline: None }),
        None => orders.decline(ask.id),
    }
}

/// The view's part in the picture (`view_picture.wesl` `Framing`; field order is the layout).
#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub(crate) struct Framing {
    pub part: Vec4,
    pub size: Vec2,
    pub taps: UVec2,
}

/// The largest part of `asked`'s shape about the centre of the view at `corner` (`view` large) in a `texture`, and the
/// picture's size: `asked`, or that part's own where the view has fewer pixels. `None` without pixels.
pub(crate) fn frame(texture: UVec2, corner: UVec2, view: UVec2, asked: UVec2) -> Option<(Framing, UVec2)> {
    if [texture, view, asked].iter().any(|s| s.min_element() == 0) {
        return None;
    }
    let scale = (view.as_vec2() / asked.as_vec2()).min_element();
    let part = asked.as_vec2() * scale;
    let size = if scale < 1.0 { part.round().as_uvec2().max(UVec2::ONE) } else { asked };
    let corner = corner.as_vec2() + (view.as_vec2() - part) / 2.0;
    let whole = texture.as_vec2();
    // A tap averages two texels a side; a hair more than a whole number of them is rounding.
    let taps = (part / size.as_vec2() / 2.0 - 1e-3).ceil().as_uvec2().max(UVec2::ONE);
    let part = Vec4::from((corner / whole, part / whole));
    Some((Framing { part, size: size.as_vec2(), taps }, size))
}

/// `raw`'s rows, `stride` bytes apart, without their padding. `None` if they are not all there.
pub(crate) fn tight(raw: &[u8], size: UVec2, stride: u32) -> Option<ViewPicture> {
    let (row, stride) = ((size.x * PIXEL) as usize, stride as usize);
    if row == 0 || size.y == 0 || stride < row || raw.len() < stride * (size.y as usize - 1) + row {
        return None;
    }
    let rgba = raw.chunks(stride).take(size.y as usize).flat_map(|r| &r[..row]).copied().collect();
    Some(ViewPicture { size, rgba })
}

/// Layout, sampler and shader. The pipeline is made for the first order.
#[derive(Resource)]
pub(crate) struct Shrink {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    shader: Handle<Shader>,
    fullscreen: FullscreenShader,
}

impl FromWorld for Shrink {
    fn from_world(world: &mut World) -> Self {
        let filtered = TextureSampleType::Float { filterable: true };
        let entries = (texture_2d(filtered), sampler(SamplerBindingType::Filtering), uniform_buffer::<Framing>(false));
        let linear = SamplerDescriptor { label: Some("view_picture"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..SamplerDescriptor::default() };
        Self {
            layout: BindGroupLayoutDescriptor::new("view_picture", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, entries)),
            sampler: world.resource::<RenderDevice>().create_sampler(&linear),
            shader: load_embedded_asset!(world, "view_picture.wesl"),
            fullscreen: world.resource::<FullscreenShader>().clone(),
        }
    }
}

/// The defs that turn a view in `space` into linear light (as Bevy's blit).
pub(crate) fn decode(space: Option<CompositingSpace>) -> Option<&'static str> {
    match space {
        Some(CompositingSpace::Srgb) => Some("SRGB_TO_LINEAR"),
        Some(CompositingSpace::Oklab) => Some("OKLAB_TO_LINEAR"),
        Some(CompositingSpace::Linear) | None => None,
    }
}

impl SpecializedRenderPipeline for Shrink {
    type Key = Option<CompositingSpace>;

    fn specialize(&self, space: Self::Key) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("view_picture".into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs: decode(space).into_iter().map(Into::into).collect(),
                entry_point: Some("fragment".into()),
                targets: vec![Some(ColorTargetState { format: FORMAT, blend: None, write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }
}

fn queue(
    mut orders: ResMut<Orders>,
    spaces: Query<&ResolvedCompositingSpace>,
    shrink: Option<Res<Shrink>>,
    cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<Shrink>>,
) {
    let (Some(shrink), Some(order)) = (shrink, orders.want.as_mut()) else { return };
    let space = ResolvedCompositingSpace::space(spaces.get(order.view).ok());
    order.pipeline = Some(pipelines.specialize(&cache, &shrink, space));
}

/// Draws the ordered view once its pipeline is there; until then the order comes back every frame.
#[allow(clippy::too_many_arguments)]
fn view_picture(
    view: ViewQuery<(&ViewTarget, &ExtractedCamera)>,
    mut orders: ResMut<Orders>,
    shrink: Option<Res<Shrink>>,
    cache: Res<PipelineCache>,
    queue: Res<RenderQueue>,
    mut ctx: RenderContext,
) {
    let Some((order, pipeline_id)) = orders.want.filter(|o| o.view == view.entity()).and_then(|o| Some((o, o.pipeline?))) else { return };
    let (Some(shrink), Some(pipeline)) = (shrink, cache.get_render_pipeline(pipeline_id)) else {
        // What Bevy does not try again (it logged why).
        if let CachedPipelineState::Err(ShaderCacheError::ProcessShaderError(_) | ShaderCacheError::CreateShaderModule(_)) = cache.get_render_pipeline_state(pipeline_id) {
            orders.decline(order.id);
        }
        return;
    };
    let (target, camera) = view.into_inner();
    let texture = target.main_texture();
    let whole = UVec2::new(texture.width(), texture.height());
    let (corner, seen) = camera.viewport.as_ref().map_or((UVec2::ZERO, whole), |v| (v.physical_position, v.physical_size));
    let Some((framing, size)) = frame(whole, corner, seen, order.size) else {
        orders.decline(order.id);
        return;
    };
    log::debug!("sf_view_picture_bevy: {size} of a view of {seen}");

    // Made for this one picture; wgpu frees them after the submission.
    let device = ctx.render_device().clone();
    let extent = Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 };
    let small = device.create_texture(&TextureDescriptor {
        label: Some("view_picture"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: FORMAT,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let small_view = small.create_view(&TextureViewDescriptor::default());
    let row = size.x * PIXEL;
    #[allow(clippy::cast_possible_truncation)] // a row of a texture
    let stride = RenderDevice::align_copy_bytes_per_row(row as usize) as u32;
    let buffer = device.create_buffer(&BufferDescriptor {
        label: Some("view_picture"),
        size: u64::from(stride) * u64::from(size.y),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut uniform = UniformBuffer::from(framing);
    uniform.write_buffer(&device, &queue);
    let Some(binding) = uniform.binding() else { return };
    let group = device.create_bind_group(
        "view_picture",
        &cache.get_bind_group_layout(&shrink.layout),
        &BindGroupEntries::sequential((target.main_texture_view(), &shrink.sampler, binding)),
    );

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let encoder = ctx.command_encoder();
    {
        #[allow(clippy::default_trait_access)]
        let ops = Operations { load: LoadOp::Clear(Default::default()), store: StoreOp::Store };
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("view_picture"),
            color_attachments: &[Some(RenderPassColorAttachment { view: &small_view, depth_slice: None, resolve_target: None, ops })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let span = diagnostics.pass_span(&mut pass, "view_picture");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        span.end(&mut pass);
    }
    let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None };
    encoder.copy_texture_to_buffer(small.as_image_copy(), TexelCopyBufferInfo { buffer: &buffer, layout }, extent);
    let (mapped, inbox, id) = (buffer.clone(), orders.inbox.clone(), order.id);
    encoder.map_buffer_on_submit(&buffer, MapMode::Read, .., move |done| {
        let picture = done.ok().and_then(|()| mapped.slice(..).get_mapped_range().ok()).and_then(|raw| tight(&raw, size, stride));
        inbox.put(id, picture);
    });
    (orders.want, orders.seen) = (None, order.id);
}
