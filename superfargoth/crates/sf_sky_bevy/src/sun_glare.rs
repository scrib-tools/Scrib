//! The sun's glare over what stands before it (spec: `docs/specs/sun-glare.md`; the settings are
//! `sf_sky::glare`). [`crate::night`] draws the glow around the sun into the sky, so a tree before the sun cuts it off like paper; in a
//! lens it goes over the tree. After the temporal upscaler and before bloom, two small passes: `measure` finds how much of the disk
//! is seen, into one pixel that settles over some frames, and `sun_glare` adds the light. GPU-timed together as `sun_glare`.
//!
//! A camera has a [`SunGlare`] only while the switch is on and the sun stands in its picture: else nothing is extracted, bound or
//! drawn. None with MSAA, in a sub-viewport or through an orthographic camera.
//!
//! Ported from the Renzora engine (<https://github.com/renzora/engine>, commit `b16ad202f`, `crates/renzora_atmosphere/src/glare.{rs,wesl}`;
//! MIT OR Apache-2.0); the shader's head lists what changed.

use std::collections::HashMap;

use bevy_app::{App, PostUpdate};
use bevy_asset::{Handle, embedded_asset, load_embedded_asset};
use bevy_camera::{Camera, Camera3d, CameraUpdateSystems, MainPassResolutionOverride, Projection};
use bevy_core_pipeline::FullscreenShader;
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryItem;
use bevy_math::{UVec2, Vec4};
use bevy_render::camera::ExtractedCamera;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy_render::render_resource::binding_types::{texture_2d, texture_depth_2d, uniform_buffer};
use bevy_render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendComponent, BlendFactor, BlendOperation, BlendState, Buffer, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, Extent3d, FragmentState, LoadOp, Operations, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor,
    ShaderStages, ShaderType, StoreOp, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::sync_component::SyncComponent;
use bevy_render::view::{Msaa, ViewDepthStencilTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy_render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::Shader;
use bevy_time::{Real, Time};
use bevy_transform::TransformSystems;
use bevy_transform::components::GlobalTransform;
use sf_sky::glare::{ENABLED, GLOW_ENABLED, GLOW_STRENGTH, SETTLE, SPREAD, STRENGTH, SWITCH, may_glare, settled};
use sf_tunables_bevy::TunablesAppExt;

use crate::{CurrentSky, SkyCamera, SkyConfig, WeatherState};

/// The glare goes on this far outside the picture, in half pictures, so that it can fade.
const MARGIN: f32 = 0.25; // tunables: const (maths: time to settle to nothing, no look)
/// How much of the disk is seen and how bright the sky is.
const MEASURE: TextureFormat = TextureFormat::Rgba16Float;

/// The settings, bound from `sf_sky::glare`'s tunables.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SunGlareSettings {
    pub enabled: bool,
    pub strength: f32,
    pub spread_deg: f32,
    pub settle_s: f32,
}

impl Default for SunGlareSettings {
    fn default() -> Self {
        Self { enabled: ENABLED.default_value(), strength: STRENGTH.default_value(), spread_deg: SPREAD.default_value(), settle_s: SETTLE.default_value() }
    }
}

/// How strong the glow round the sun is, wherever it is drawn (`sky.sun_glow.*`): the player's switch and slider.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SunGlow {
    pub enabled: bool,
    pub strength: f32,
}

impl Default for SunGlow {
    fn default() -> Self {
        Self { enabled: GLOW_ENABLED.default_value(), strength: GLOW_STRENGTH.default_value() }
    }
}

impl SunGlow {
    /// The glow's share under this weather: 0 when the player wants none.
    pub(crate) fn share(&self, weather: &sf_sky::Weather) -> f32 {
        if self.enabled { weather.sun_glare.clamp(0.0, 1.0) * self.strength } else { 0.0 }
    }
}

/// `sun_glare.wesl` `Glare`.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct Uniform {
    pub(crate) sun: Vec4,
    pub(crate) glow: Vec4,
    pub(crate) wide: Vec4,
    pub(crate) frame: Vec4,
}

/// The sun glares into this camera.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SunGlare {
    pub(crate) uniform: Uniform,
    /// How much of this frame's measurement counts.
    pub(crate) fresh: f32,
}

impl SyncComponent<RenderApp> for SunGlare {
    type Target = (Self, Bindings, Settled);
}

impl ExtractComponent<RenderApp> for SunGlare {
    type QueryData = &'static Self;
    type QueryFilter = With<Camera>;
    type Out = Self;

    fn extract_component(item: QueryItem<Self::QueryData>) -> Option<Self> {
        Some(*item)
    }
}

pub(crate) fn build(app: &mut App) {
    type S = SunGlareSettings;
    app.init_resource::<S>();
    let _enabled = app.add_tunable(&ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _strength = app.add_tunable(&STRENGTH).bind_resource(|s: &mut S, v| s.strength = v);
    let _spread = app.add_tunable(&SPREAD).bind_resource(|s: &mut S, v| s.spread_deg = v);
    let _settle = app.add_tunable(&SETTLE).bind_resource(|s: &mut S, v| s.settle_s = v);
    app.init_resource::<SunGlow>();
    let _glow = app.add_tunable(&GLOW_ENABLED).bind_resource(|s: &mut SunGlow, v| s.enabled = v);
    let _glow_strength = app.add_tunable(&GLOW_STRENGTH).bind_resource(|s: &mut SunGlow, v| s.strength = v);
    app.add_feature_switch(&SWITCH);
    app.add_systems(
        PostUpdate,
        (aim.run_if(|s: Res<S>| s.enabled), clear.run_if(|s: Res<S>| s.is_changed() && !s.enabled)).after(TransformSystems::Propagate).after(CameraUpdateSystems),
    );
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    embedded_asset!(app, "shaders/sun_glare.wesl");
    app.add_plugins(ExtractComponentPlugin::<SunGlare>::default());
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<PipelineIds>()
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<GlarePipeline>)
        .add_systems(Render, (queue.in_set(RenderSystems::Queue), prepare.in_set(RenderSystems::PrepareBindGroups)))
        .add_systems(Core3d, glare_pass.after(Core3dSystems::EarlyPostProcess).before(Core3dSystems::PostProcess));
}

// -- main world ----------------------------------------------------------------

type CameraItem = (Entity, &'static Camera, &'static mut Camera3d, &'static GlobalTransform, &'static Projection, Option<&'static Msaa>, Has<SunGlare>);

/// Gives each sky camera with the sun in its picture its [`SunGlare`], and takes it from the others.
fn aim(
    mut commands: Commands,
    (settings, glow): (Res<SunGlareSettings>, Res<SunGlow>),
    (sky, config, weather): (Res<CurrentSky>, Res<SkyConfig>, Res<WeatherState>),
    time: Res<Time<Real>>,
    // cameras: all (a camera opts in with SkyCamera)
    mut cameras: Query<CameraItem, With<SkyCamera>>,
    // cameras: all (one that is no sky camera any more)
    gone: Query<Entity, (With<SunGlare>, Without<SkyCamera>)>,
) {
    for entity in &gone {
        commands.entity(entity).remove::<SunGlare>();
    }
    let (sun, look) = (&sky.0.sun, &config.0.sun_disk);
    let clear = glow.share(&weather.0);
    let light = sun.transmittance * (sun.under_deck() * clear);
    let radius = look.angular_size * 0.5;
    for (entity, camera, mut camera_3d, transform, projection, msaa, has) in &mut cameras {
        let plain = camera.is_active && camera.viewport.is_none() && !matches!(projection, Projection::Orthographic(_)) && msaa.is_some_and(|m| *m == Msaa::Off);
        let toward = transform.rotation().inverse() * sun.direction;
        if !plain || light.max_element() <= 0.0 || !may_glare(&camera.clip_from_view(), toward, radius, MARGIN) {
            if has {
                commands.entity(entity).remove::<SunGlare>();
            }
            continue;
        }
        let usages = TextureUsages::from(camera_3d.depth_texture_usages);
        if !usages.contains(TextureUsages::TEXTURE_BINDING) {
            camera_3d.depth_texture_usages = (usages | TextureUsages::TEXTURE_BINDING).into();
        }
        commands.entity(entity).insert(SunGlare {
            uniform: Uniform {
                sun: sun.direction.extend(radius),
                glow: crate::night::sun_glow(&sky.0, look, clear).extend(look.glare_size),
                wide: (sun.transmittance / sf_sky::luminance(sun.transmittance).max(1e-6) * settings.strength * clear).extend(settings.spread_deg.to_radians()),
                frame: Vec4::ZERO,
            },
            fresh: settled(time.delta_secs(), settings.settle_s),
        });
    }
}

// cameras: all (whatever had one)
fn clear(mut commands: Commands, cameras: Query<Entity, With<SunGlare>>) {
    for entity in &cameras {
        commands.entity(entity).remove::<SunGlare>();
    }
}

// -- render world --------------------------------------------------------------

#[derive(Resource)]
struct GlarePipeline {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
    fullscreen: FullscreenShader,
}

impl FromWorld for GlarePipeline {
    fn from_world(world: &mut World) -> Self {
        Self {
            layout: BindGroupLayoutDescriptor::new(
                "sun_glare",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::FRAGMENT,
                    (uniform_buffer::<ViewUniform>(true), uniform_buffer::<Uniform>(false), texture_depth_2d(), texture_2d(TextureSampleType::Float { filterable: false })),
                ),
            ),
            shader: load_embedded_asset!(world, "shaders/sun_glare.wesl"),
            fullscreen: world.resource::<FullscreenShader>().clone(),
        }
    }
}

impl GlarePipeline {
    fn descriptor(&self, entry: &'static str, format: TextureFormat, blend: BlendState) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some(entry.into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState { format, blend: Some(blend), write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }
}

/// The measuring pipeline, and the drawing one per format of the picture.
#[derive(Resource, Default)]
struct PipelineIds {
    measure: Option<CachedRenderPipelineId>,
    draw: HashMap<TextureFormat, CachedRenderPipelineId>,
}

fn queue(views: Query<&ViewTarget, With<SunGlare>>, pipeline: Option<Res<GlarePipeline>>, cache: Res<PipelineCache>, mut ids: ResMut<PipelineIds>) {
    let Some(p) = pipeline else { return };
    let part = |src_factor, dst_factor| BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
    for format in views.iter().map(ViewTarget::main_texture_format) {
        let settle = part(BlendFactor::Constant, BlendFactor::OneMinusConstant);
        ids.measure.get_or_insert_with(|| cache.queue_render_pipeline(p.descriptor("measure", MEASURE, BlendState { color: settle, alpha: settle })));
        let add = BlendState { color: part(BlendFactor::One, BlendFactor::One), alpha: part(BlendFactor::Zero, BlendFactor::One) };
        ids.draw.entry(format).or_insert_with(|| cache.queue_render_pipeline(p.descriptor("sun_glare", format, add)));
    }
}

/// One view's glare this frame.
#[derive(Component)]
pub struct Bindings {
    uniform: Buffer,
    fresh: f32,
}

/// One view's settled measurement: a single pixel, kept while the sun is in the picture (a new texture is black: nothing seen).
#[derive(Component)]
pub struct Settled(TextureView);

/// The pixels the main pass draws of a target: fewer under an upscaler, from the same corner.
fn drawn_size(resolution: Option<&MainPassResolutionOverride>, target: UVec2) -> UVec2 {
    resolution.map_or(target, |r| r.0.min(target)).max(UVec2::ONE)
}

type PrepareItem = (Entity, &'static SunGlare, &'static ExtractedCamera, Option<&'static MainPassResolutionOverride>, Has<Settled>);

fn prepare(
    mut commands: Commands,
    views: Query<PrepareItem>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    for (entity, glare, camera, resolution, kept) in &views {
        let Some(target) = camera.physical_target_size else { continue };
        let drawn = drawn_size(resolution, target).as_vec2();
        let mut buffer = UniformBuffer::from(Uniform { frame: Vec4::new(drawn.x, drawn.y, 0.0, 0.0), ..glare.uniform });
        buffer.write_buffer(&device, &queue);
        let Some(uniform) = buffer.buffer().cloned() else { continue };
        commands.entity(entity).insert(Bindings { uniform, fresh: glare.fresh });
        if !kept {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some("sun_glare_settled"),
                size: Extent3d::default(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: MEASURE,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            commands.entity(entity).insert(Settled(texture.create_view(&TextureViewDescriptor::default())));
        }
    }
}

type PassItem = (&'static Bindings, &'static Settled, &'static ViewTarget, &'static ViewUniformOffset, &'static ViewDepthStencilTexture);

fn glare_pass(view: ViewQuery<PassItem>, uniforms: Res<ViewUniforms>, ids: Res<PipelineIds>, cache: Res<PipelineCache>, pipeline: Option<Res<GlarePipeline>>, mut ctx: RenderContext) {
    let (bindings, kept, target, offset, depth) = view.into_inner();
    let texture = depth.texture();
    if texture.sample_count() > 1 || !texture.usage().contains(TextureUsages::TEXTURE_BINDING) {
        return;
    }
    let ready = |id: Option<&CachedRenderPipelineId>| id.and_then(|id| cache.get_render_pipeline(*id));
    let (Some(measure), Some(draw)) = (ready(ids.measure.as_ref()), ready(ids.draw.get(&target.main_texture_format()))) else { return };
    let (Some(p), Some(view_binding), Some(depth)) = (pipeline, uniforms.uniforms.binding(), depth.attachment.depth_stencil_views().depth_only_view()) else { return };
    let layout = cache.get_bind_group_layout(&p.layout);
    let group = |source: &TextureView| {
        ctx.render_device().create_bind_group("sun_glare", &layout, &BindGroupEntries::sequential((view_binding.clone(), bindings.uniform.as_entire_binding(), depth, source)))
    };
    let (picture, settled) = (group(target.main_texture_view()), group(&kept.0));
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let encoder = ctx.command_encoder();
    let time = diagnostics.time_span(encoder, "sun_glare");
    for (pipeline, group, attachment) in [
        (measure, &picture, RenderPassColorAttachment { view: &kept.0, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Load, store: StoreOp::Store } }),
        (draw, &settled, target.get_unsampled_color_attachment()),
    ] {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("sun_glare"),
            color_attachments: &[Some(attachment)],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_blend_constant(bevy_color::LinearRgba { red: bindings.fresh, green: bindings.fresh, blue: bindings.fresh, alpha: bindings.fresh }.into());
        pass.set_bind_group(0, group, &[offset.offset]);
        pass.draw(0..3, 0..1);
    }
    time.end(encoder);
}

#[cfg(test)]
#[path = "sun_glare_tests.rs"]
mod tests;
