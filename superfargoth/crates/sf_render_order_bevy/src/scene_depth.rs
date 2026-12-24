//! How far away the solid scene is behind each pixel, as a picture a translucent can bind (`particles.md` "Soft edges"): a card that
//! nears a wall fades instead of being cut by it.
//!
//! `bevy_hanabi` binds no depth when it draws, only pictures; so the view's depth is copied into one, of a fixed size: a soft edge
//! needs no more, and a picture that never changes keeps the bind groups of all who hold it. Copied after the water, whose depth
//! counts, only in frames in which somebody asks ([`SceneDepth::seen_by`]).

use bevy_app::App;
use bevy_asset::{Assets, Handle, RenderAssetUsages, load_embedded_asset};
use bevy_camera::{Camera3d, MainPassResolutionOverride, Viewport};
use bevy_core_pipeline::FullscreenShader;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::IntoSystemSet;
use bevy_image::Image;
use bevy_render::camera::ExtractedCamera;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::{texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer};
use bevy_render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FragmentState, Operations, PipelineCache,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, ShaderStages, TextureDimension, TextureFormat, TextureUsages,
};
use bevy_render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy_render::sync_world::MainEntity;
use bevy_render::texture::GpuImage;
use bevy_render::view::{Msaa, ViewDepthStencilTexture, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy_shader::Shader;

use crate::PassStage;

const SIZE: (u32, u32) = (960, 540); // tunables: const (capacity: a soft edge is wider than a texel of this at any resolution)
/// As the depth buffer has it: near / distance along the view's axis, 0 for the sky. Half floats keep that to 1 in 2000 of the
/// distance.
const FORMAT: TextureFormat = TextureFormat::R16Float;

/// The solid scene's depth behind what is drawn translucent.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneDepth {
    pub image: Handle<Image>,
    /// The camera through which somebody sees something with a soft edge; `None`: nobody, nothing is copied. Whoever has something
    /// writes it each frame.
    pub seen_by: Option<Entity>,
}

pub(crate) fn init(app: &mut App) {
    if !app.world().contains_resource::<SceneDepth>() {
        let image = app.world_mut().get_resource_mut::<Assets<Image>>().map(|mut images| {
            let mut image = Image::new_fill(Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 }, TextureDimension::D2, &[0; 2], FORMAT, RenderAssetUsages::RENDER_WORLD);
            image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
            images.add(image)
        });
        app.insert_resource(SceneDepth { image: image.unwrap_or_default(), seen_by: None });
    }
    if app.world().contains_resource::<bevy_asset::io::embedded::EmbeddedAssetRegistry>() {
        bevy_asset::embedded_asset!(app, "scene_depth.wesl");
    }
    app.add_systems(bevy_app::Last, readable.run_if(resource_changed::<SceneDepth>));
}

/// Once the renderer is there.
pub(crate) fn finish(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
    if !render.world().contains_resource::<RenderDevice>() {
        return;
    }
    render
        .init_resource::<Asked>()
        .init_resource::<Copying>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, queue.in_set(RenderSystems::Queue));
    crate::add_pass(app, PassStage::Night, copy.into_system_set().intern(), &[], copy);
}

/// Its depth buffer can be bound.
fn readable(depth: Res<SceneDepth>, mut cameras: Query<&mut Camera3d>) {
    let bit = TextureUsages::TEXTURE_BINDING.bits();
    if let Some(mut camera) = depth.seen_by.and_then(|e| cameras.get_mut(e).ok())
        && camera.depth_texture_usages.0 & bit == 0
    {
        camera.depth_texture_usages.0 |= bit;
    }
}

#[derive(Resource, Default)]
struct Asked(SceneDepth);

fn extract(mut to: ResMut<Asked>, from: Extract<Res<SceneDepth>>) {
    if to.0 != **from {
        to.0 = from.clone();
    }
}

#[derive(Resource)]
struct Copying {
    /// From one sample a pixel, from several.
    layouts: [BindGroupLayoutDescriptor; 2],
    pipelines: [Option<CachedRenderPipelineId>; 2],
    fullscreen: FullscreenShader,
    shader: Handle<Shader>,
}

impl FromWorld for Copying {
    fn from_world(world: &mut World) -> Self {
        let one = BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (uniform_buffer::<ViewUniform>(true), texture_depth_2d()));
        let many = BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (uniform_buffer::<ViewUniform>(true), texture_depth_2d_multisampled()));
        Self {
            layouts: [BindGroupLayoutDescriptor::new("scene_depth", &one), BindGroupLayoutDescriptor::new("scene_depth_multisampled", &many)],
            pipelines: [None; 2],
            fullscreen: world.resource::<FullscreenShader>().clone(),
            shader: load_embedded_asset!(world, "scene_depth.wesl"),
        }
    }
}

type Views = (&'static ViewDepthStencilTexture, &'static ViewUniformOffset, &'static Msaa, &'static ExtractedCamera, &'static MainEntity, Option<&'static MainPassResolutionOverride>);

fn queue(asked: Res<Asked>, views: Query<(&MainEntity, &Msaa)>, cache: Res<PipelineCache>, mut copying: ResMut<Copying>) {
    let Some(eye) = asked.0.seen_by else { return };
    for (_, msaa) in views.iter().filter(|(e, _)| e.id() == eye) {
        let many = usize::from(msaa.samples() > 1);
        if copying.pipelines[many].is_none() {
            let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
                label: Some("scene_depth".into()),
                layout: vec![copying.layouts[many].clone()],
                vertex: copying.fullscreen.to_vertex_state(),
                fragment: Some(FragmentState {
                    shader: copying.shader.clone(),
                    shader_defs: if many == 1 { vec!["MULTISAMPLED".into()] } else { Vec::new() },
                    entry_point: Some("copy".into()),
                    targets: vec![Some(ColorTargetState { format: FORMAT, blend: None, write_mask: ColorWrites::ALL })],
                    ..FragmentState::default()
                }),
                ..RenderPipelineDescriptor::default()
            });
            copying.pipelines[many] = Some(id);
        }
    }
}

fn copy(view: ViewQuery<Views>, asked: Res<Asked>, copying: Res<Copying>, images: Res<RenderAssets<GpuImage>>, uniforms: Res<ViewUniforms>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let (depth, offset, msaa, camera, of, resolution) = view.into_inner();
    if asked.0.seen_by != Some(of.id()) || !depth.texture().usage().contains(TextureUsages::TEXTURE_BINDING) {
        return;
    }
    // An empty view draws nothing.
    if Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution).is_some_and(|v| v.physical_size.x == 0 || v.physical_size.y == 0) {
        return;
    }
    let many = usize::from(msaa.samples() > 1);
    let pipeline = copying.pipelines[many].and_then(|id| cache.get_render_pipeline(id));
    let bound = depth.attachment.depth_stencil_views().depth_only_view();
    let (Some(pipeline), Some(to), Some(uniforms), Some(bound)) = (pipeline, images.get(&asked.0.image), uniforms.uniforms.binding(), bound) else { return };
    let group = ctx.render_device().create_bind_group("scene_depth", &cache.get_bind_group_layout(&copying.layouts[many]), &BindGroupEntries::sequential((uniforms, bound)));
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("scene_depth"),
        color_attachments: &[Some(RenderPassColorAttachment { view: &to.texture_view, depth_slice: None, resolve_target: None, ops: Operations::default() })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[offset.offset]);
    pass.draw(0..3, 0..1);
}
