//! Where what falls from the sky lands, as a picture the birth of a particle can read (`particles.md` "Rain on the ground"): splashes
//! on the ground and on roofs, drips from their edges.
//!
//! Whoever has a depth map along the way things fall says so in [`Landing`]; it knows no particles, and they know no rain.
//! `bevy_hanabi` 0.20 can declare a depth picture but writes no valid shader for it (`texture_depth_2d<f32>`, its `lib.rs:855`): so the
//! map is copied into a plain one, once after each redraw and only while somebody asks ([`Landing::seen_by`]).

use bevy_app::App;
use bevy_asset::{Assets, Handle, RenderAssetUsages, load_embedded_asset};
use bevy_core_pipeline::FullscreenShader;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::IntoSystemSet;
use bevy_image::Image;
use bevy_math::Mat4;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::texture_depth_2d;
use bevy_render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FragmentState, Operations, PipelineCache,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, ShaderStages, TextureDimension, TextureFormat, TextureUsages,
};
use bevy_render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy_render::sync_world::MainEntity;
use bevy_render::texture::GpuImage;
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy_shader::Shader;

use crate::PassStage;

/// The picture's edge, texels. A map of another size is read at the nearest.
const SIZE: u32 = 512; // tunables: const (capacity: the map there is has as many)
/// The depth in two halves, coarse steps of 1/1024 and the rest times 1024: one half float alone is 8 cm wrong over 160 m.
const FORMAT: TextureFormat = TextureFormat::Rg16Float;

/// A depth map (reverse Z, orthographic, 0 where nothing is) seen along the way things fall.
#[derive(Clone, Debug, PartialEq)]
pub struct LandingMap {
    pub image: Handle<Image>,
    /// From the render space of the frame it is written in.
    pub clip_from_render: Mat4,
    /// Another number for every redraw.
    pub redraw: u64,
}

/// What stops the things that fall.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Landing {
    /// `None`: nothing falls, or nobody knows where it lands.
    pub map: Option<LandingMap>,
    /// Render-space height of the water, which the map does not have.
    pub floor: Option<f32>,
    /// The map for who cannot bind a depth texture ([`landing_depth_text`] reads it); always the same picture.
    pub picture: Handle<Image>,
    /// The camera for which somebody reads the picture; `None`: nobody, nothing is copied.
    pub seen_by: Option<Entity>,
}

/// WGSL: `fx_land_depth(texel) -> f32`, the map's depth there, 0 where nothing is or beyond its edge. `texture`: the name under which
/// [`Landing::picture`] is bound.
#[must_use]
pub fn landing_depth_text(texture: &str) -> String {
    include_str!("landing_depth.wgsl").replace("LANDING_PICTURE", texture)
}

pub(crate) fn init(app: &mut App) {
    if !app.world().contains_resource::<Landing>() {
        let picture = app.world_mut().get_resource_mut::<Assets<Image>>().map(|mut images| {
            let mut image = Image::new_fill(Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 }, TextureDimension::D2, &[0; 4], FORMAT, RenderAssetUsages::RENDER_WORLD);
            image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
            images.add(image)
        });
        app.insert_resource(Landing { picture: picture.unwrap_or_default(), ..Landing::default() });
    }
    if app.world().contains_resource::<bevy_asset::io::embedded::EmbeddedAssetRegistry>() {
        bevy_asset::embedded_asset!(app, "landing.wesl");
    }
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

#[derive(Resource, Default)]
struct Asked(Landing);

fn extract(mut to: ResMut<Asked>, from: Extract<Res<Landing>>) {
    if to.0 != **from {
        to.0 = from.clone();
    }
}

#[derive(Resource)]
struct Copying {
    layout: BindGroupLayoutDescriptor,
    pipeline: Option<CachedRenderPipelineId>,
    fullscreen: FullscreenShader,
    shader: Handle<Shader>,
    /// The redraw the picture shows.
    done: Option<u64>,
}

impl FromWorld for Copying {
    fn from_world(world: &mut World) -> Self {
        let entries = BindGroupLayoutEntries::single(ShaderStages::FRAGMENT, texture_depth_2d());
        Self {
            layout: BindGroupLayoutDescriptor::new("landing", &entries),
            pipeline: None,
            fullscreen: world.resource::<FullscreenShader>().clone(),
            shader: load_embedded_asset!(world, "landing.wesl"),
            done: None,
        }
    }
}

fn queue(asked: Res<Asked>, cache: Res<PipelineCache>, mut copying: ResMut<Copying>) {
    if asked.0.seen_by.is_none() || asked.0.map.is_none() || copying.pipeline.is_some() {
        return;
    }
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("landing".into()),
        layout: vec![copying.layout.clone()],
        vertex: copying.fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: copying.shader.clone(),
            entry_point: Some("copy".into()),
            targets: vec![Some(ColorTargetState { format: FORMAT, blend: None, write_mask: ColorWrites::ALL })],
            ..FragmentState::default()
        }),
        ..RenderPipelineDescriptor::default()
    });
    copying.pipeline = Some(id);
}

/// After the shadow passes of this view, which draw the map.
fn copy(view: ViewQuery<&'static MainEntity>, asked: Res<Asked>, mut copying: ResMut<Copying>, images: Res<RenderAssets<GpuImage>>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let Some(map) = &asked.0.map else { return };
    if asked.0.seen_by != Some(view.into_inner().id()) || copying.done == Some(map.redraw) {
        return;
    }
    let pipeline = copying.pipeline.and_then(|id| cache.get_render_pipeline(id));
    let (Some(pipeline), Some(from), Some(to)) = (pipeline, images.get(&map.image), images.get(&asked.0.picture)) else { return };
    let group = ctx.render_device().create_bind_group("landing", &cache.get_bind_group_layout(&copying.layout), &BindGroupEntries::single(&from.texture_view));
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("landing"),
        color_attachments: &[Some(RenderPassColorAttachment { view: &to.texture_view, depth_slice: None, resolve_target: None, ops: Operations::default() })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
    drop(pass);
    copying.done = Some(map.redraw);
}
