//! Lens droplets after surfacing (`water-underwater.md` "W-LENS", slice W-LENS2): each
//! [`WaterCamera`]'s [`WaterLens`] follows its `underwater` cue ([`crate::WaterMediumCue`]) through
//! `sf_water::lens::LensWetness`, and while the lens is wet and the switch [`WATER_LENS`] is on its
//! render entity gets a [`LensUniform`] and the pass `water_lens.wesl` draws procedural drops over
//! the frame: static beads and running drops with a bead trail, refracting and blurring what is
//! behind them; a drop lives while its hash is above `1 − wet`, so they clear one by one.
//!
//! The pass also draws the soft waterline (`water-underwater.md` U4e) on a view the surface splits
//! ([`crate::soft_line_on`]), wet or dry: across a band on the line the frame is blurred along it and bent,
//! with a dark stripe on the water side and a faint rim on the air side; the drops go over it.
//!
//! The pass runs after `Core3dSystems::EarlyPostProcess` (TAA, DLSS: output resolution, unjittered,
//! so the upscaler never sees the drops) and before `Core3dSystems::PostProcess` (bloom, so refracted
//! highlights bloom; tonemapping), on `post_process_write`. On a view the underwater post splits
//! (U4a) the drops are masked to the pixels above the waterline (the post's grid or flat line).
//! Rain on the screen (`screen-rain.md`, [`LENS_RAIN`], off): the host tells the rain at the camera ([`WaterLensSky`]), and the same
//! pass draws its drops towards the picture's edges.
//!
//! A camera with a sub-viewport gets no drops (`post_process_write` would lose the other cameras'
//! pixels outside it). GPU-timed as `water_lens`; dry and not split, nothing is extracted and the pass is skipped.

use std::collections::HashMap;

use bevy_app::{App, PostUpdate};
use bevy_asset::{load_embedded_asset, Handle};
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_core_pipeline::FullscreenShader;
use bevy_ecs::prelude::*;
use bevy_math::{Vec3, Vec4};
use bevy_render::camera::ExtractedCamera;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::globals::{GlobalsBuffer, GlobalsUniform};
use bevy_render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer};
use bevy_render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FilterMode, FragmentState, LoadOp,
    Operations, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages, ShaderType, StoreOp,
    TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::sync_world::RenderEntity;
use bevy_render::view::{ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::Shader;
use bevy_transform::components::GlobalTransform;
use sf_tunables::{def, Cost, Def, Effect, FeatureSwitch, Group, Lifetime, Scope, Source};
use sf_water::lens::{LensSettings, LensWetness};
use sf_water::lens_rain::{LensRainSettings, LensSky};

use crate::medium::{MediumCue, WaterMediumCue};
use crate::render::UnderwaterBindings;
use crate::{soft_line_on, UnderwaterUniform, WaterCamera, WaterFrame, WaterMedium, WaterMediumSettings, WaterMediumUniform, WaterSystems};

/// `water.lens`: [`WaterLensSettings::lens`]`.enabled`, the lens droplets after surfacing.
pub const WATER_LENS: Def<bool> = def!(bool "water.lens" = true)
    .help("Water drops on the lens for a few seconds after the camera surfaces; off = a dry lens")
    .source(Source::Owner("2026-11-26: drops on the lens for about 4 s after surfacing (water-underwater.md W-LENS)"))
    .scope(Scope::Player)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// The feature switch on [`WATER_LENS`] (the host registers it beside the tunable; live). Off: the
/// lens stays dry and the pass never runs.
pub const LENS: FeatureSwitch = FeatureSwitch::new(&WATER_LENS).label("Lens droplets").effect(Effect::Skips).cost(&[Cost::Gpu("water_lens")]).at(file!(), line!());

/// `water.lens.rain.enabled`: [`WaterLensSettings::rain`]`.enabled`, rain on the screen (`screen-rain.md`).
pub const WATER_LENS_RAIN: Def<bool> = def!(bool "water.lens.rain.enabled" = false)
    .help("In heavy rain drops land on the screen's edges and run down; none under a roof, while aiming or in a fight")
    .source(Source::Owner("2026-12-25: at the edges, only outside, fading while aiming and fighting (screen-rain.md)"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// The feature switch on [`WATER_LENS_RAIN`]. Off: no rain on the lens, and nobody looks for a roof.
// spec: superfargoth/docs/specs/screen-rain.md
pub const LENS_RAIN: FeatureSwitch = FeatureSwitch::new(&WATER_LENS_RAIN).label("Rain on the screen").effect(Effect::Skips).cost(&[Cost::Gpu("water_lens")]).at(file!(), line!());

/// The rain at the camera, written by the host (dry by default; [`LensSky::intensity`] 0 indoors).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterLensSky(pub LensSky);

/// The lens settings (bound live by the host from [`WATER_LENS`] and `sf_water::lens::TUNABLES`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterLensSettings {
    /// The wetness rule (switch, drying time, full-wet time, a dip's wetness).
    pub lens: LensSettings,
    /// The rain's rule and drops (`sf_water::lens_rain::TUNABLES`), its switch [`WATER_LENS_RAIN`].
    pub rain: LensRainSettings,
    /// Drop cells across the screen height (`sf_water::lens::DENSITY`).
    pub density: u32,
    /// Refraction inside a drop, screen heights (`sf_water::lens::REFRACT`).
    pub refract: f32,
    /// The 4-tap blur radius inside a drop, screen heights (`sf_water::lens::BLUR`).
    pub blur: f32,
    /// Running drops' speed, screen heights per second (`sf_water::lens::TRAIL_SPEED`).
    pub trail_speed: f32,
}

impl Default for WaterLensSettings {
    fn default() -> Self {
        Self {
            lens: LensSettings { enabled: WATER_LENS.default_value(), ..LensSettings::default() },
            rain: LensRainSettings { enabled: WATER_LENS_RAIN.default_value(), ..LensRainSettings::default() },
            density: sf_water::lens::DENSITY.default_value(),
            refract: sf_water::lens::REFRACT.default_value(),
            blur: sf_water::lens::BLUR.default_value(),
            trail_speed: sf_water::lens::TRAIL_SPEED.default_value(),
        }
    }
}

/// One water camera's lens wetness (required by [`WaterCamera`]), stepped after the medium.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterLens {
    pub wetness: LensWetness,
}

impl WaterLens {
    /// How wet the lens is, 0 (dry) to 1.
    #[must_use]
    pub fn wet(&self) -> f32 {
        self.wetness.wet
    }
}

/// The lens pass's uniform (`water_lens.wesl` `Lens`; field order is the layout), on the render
/// entity of a camera whose lens is wet while the switch is on, or that draws the soft waterline.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct LensUniform {
    /// (wet 0-1, drop cells across the screen height, refraction in screen heights, blur in screen heights).
    pub look: Vec4,
    /// (running drops' speed in screen heights per s, 1 = masked above the waterline, 0, 0).
    pub motion: Vec4,
    /// The soft waterline (U4e): (1 = on, band in screen heights, dark stripe 0-1, rim 0-1).
    pub line: Vec4,
    /// The rain (wet 0-1, how much of the middle stays clear 0-1, a drop's speed in screen heights per s, the film's thinning s).
    pub rain: Vec4,
}

impl LensUniform {
    /// What the render world gets for `lens`: nothing while dry or with the switch off.
    #[must_use]
    pub fn of(lens: &WaterLens, settings: &WaterLensSettings) -> Option<Self> {
        let wet = lens.wet().clamp(0.0, 1.0);
        let rain = if settings.rain.enabled { (lens.wetness.rain * settings.rain.strength).clamp(0.0, 1.0) } else { 0.0 };
        (settings.lens.enabled && (wet > 0.0 || rain > 0.0)).then(|| {
            #[allow(clippy::cast_precision_loss)] // a small count
            let density = settings.density.max(1) as f32;
            Self { look: Vec4::new(wet, density, settings.refract.max(0.0), settings.blur.max(0.0)), motion: Vec4::new(settings.trail_speed.max(0.0), 0.0, 0.0, 0.0), line: Vec4::ZERO, rain: Vec4::new(rain, settings.rain.centre_clear.clamp(0.0, 1.0), settings.rain.run_speed.max(0.0), settings.rain.film_s) }
        })
    }

    /// With the soft waterline (U4e) of a camera on `medium`; `drops` is [`Self::of`]. Nothing when the lens
    /// is dry and there is no soft line to draw.
    #[must_use]
    pub fn with_line(drops: Option<Self>, medium: &WaterMediumUniform, settings: &WaterMediumSettings) -> Option<Self> {
        if !soft_line_on(settings, medium) {
            return drops;
        }
        let line = Vec4::new(1.0, settings.soft_band.max(0.0), settings.soft_dark.clamp(0.0, 1.0), settings.soft_sky.max(0.0));
        Some(Self { line, ..drops.unwrap_or_default() })
    }
}

/// The last water time the lens stepped at ([`WaterFrame::time`]: the host's game clock).
#[derive(Resource, Default)]
struct LensClock(Option<f64>);

/// Steps every water camera's lens by the water clock's delta with this frame's `underwater` cues and the rain at the camera.
fn update_lens(settings: Res<WaterLensSettings>, sky: Res<WaterLensSky>, frame: Res<WaterFrame>, mut clock: ResMut<LensClock>, mut cues: MessageReader<WaterMediumCue>, mut lenses: Query<(Entity, &mut WaterLens, Option<&GlobalTransform>), With<WaterCamera>>) {
    #[allow(clippy::cast_possible_truncation)] // a frame's seconds
    let dt = clock.0.map_or(0.0, |last| (frame.time - last).max(0.0) as f32);
    clock.0 = Some(frame.time);
    let cues: Vec<WaterMediumCue> = cues.read().copied().collect();
    for (camera, mut lens, at) in &mut lenses {
        let cue = cues.iter().rev().find_map(|c| match c.cue {
            MediumCue::Underwater { entered } if c.camera == camera => Some(entered),
            _ => None,
        });
        let before = lens.wetness;
        let mut next = before;
        next.update(cue, dt, &settings.lens);
        next.step_rain(&sky.0, at.map_or(Vec3::NEG_Z, |t| t.forward().as_vec3()), dt, &settings.lens, &settings.rain);
        if next != before {
            lens.wetness = next;
        }
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<WaterLensSettings>()
        .init_resource::<WaterLensSky>()
        .init_resource::<LensClock>()
        .add_systems(PostUpdate, update_lens.after(WaterSystems::Medium).before(WaterSystems::Drive));
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<LensPipelineIds>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<LensPipeline>)
        .add_systems(Render, (queue.in_set(RenderSystems::Queue), prepare.after(crate::render::prepare_underwater).in_set(RenderSystems::PrepareBindGroups)))
        .add_systems(Core3d, lens_pass.after(Core3dSystems::EarlyPostProcess).before(Core3dSystems::PostProcess));
}

/// A [`LensUniform`] on every water camera's render entity whose lens is wet ([`LensUniform::of`]) or that
/// draws the soft waterline ([`LensUniform::with_line`]), removed (with its bindings) once neither holds.
#[allow(clippy::type_complexity)]
pub(crate) fn extract(mut commands: Commands, settings: Extract<Res<WaterLensSettings>>, medium: Extract<Res<WaterMediumSettings>>, cameras: Extract<Query<(RenderEntity, Option<&WaterLens>, Option<&WaterMedium>, Has<WaterCamera>), With<bevy_camera::Camera3d>>>) {
    for (entity, lens, state, water) in &cameras {
        let mut e = commands.entity(entity);
        let drops = lens.filter(|_| water).and_then(|l| LensUniform::of(l, &settings));
        let uniform = match state.filter(|_| water) {
            Some(m) => LensUniform::with_line(drops, &m.into(), &medium),
            None => drops,
        };
        match uniform {
            Some(u) => e.insert(u),
            None => e.remove::<(LensUniform, LensBindings)>(),
        };
    }
}

/// The lens pass's bind group layout (`water_lens.wesl` group 0): view, globals (time), the lens,
/// the underwater medium and its waterline grid (the mask), a bilinear sampler, the frame's colour.
pub(crate) fn lens_layout() -> BindGroupLayoutDescriptor {
    let filtered = TextureSampleType::Float { filterable: true };
    BindGroupLayoutDescriptor::new(
        "water_lens",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<ViewUniform>(true),
                uniform_buffer::<GlobalsUniform>(false),
                uniform_buffer::<LensUniform>(false),
                uniform_buffer::<UnderwaterUniform>(false),
                texture_2d(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d(filtered),
            ),
        ),
    )
}

/// The pass's layout, shader and sampler, and the stand-ins bound when no underwater post runs (no
/// mask: an all-zero medium, a 1×1 grid).
#[derive(Resource)]
struct LensPipeline {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
    fullscreen: FullscreenShader,
    sampler: Sampler,
    no_medium: Buffer,
    no_grid: TextureView,
}

impl FromWorld for LensPipeline {
    fn from_world(world: &mut World) -> Self {
        let device = world.resource::<RenderDevice>().clone();
        let queue = world.resource::<RenderQueue>().clone();
        let mut medium = UniformBuffer::from(UnderwaterUniform::default());
        medium.write_buffer(&device, &queue);
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("water_lens_no_grid"),
            size: Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: crate::render::GRID_FORMAT,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Self {
            layout: lens_layout(),
            shader: load_embedded_asset!(world, "shaders/water_lens.wesl"),
            fullscreen: world.resource::<FullscreenShader>().clone(),
            sampler: device.create_sampler(&SamplerDescriptor { label: Some("water_lens"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..SamplerDescriptor::default() }),
            no_medium: medium.buffer().expect("written above").clone(),
            no_grid: texture.create_view(&TextureViewDescriptor::default()),
        }
    }
}

impl LensPipeline {
    /// A fullscreen triangle writing every pixel of the `post_process_write` destination.
    fn descriptor(&self, format: TextureFormat) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("water_lens".into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                entry_point: Some("lens".into()),
                targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                ..FragmentState::default()
            }),
            ..RenderPipelineDescriptor::default()
        }
    }
}

/// The pass's pipeline per view target format.
#[derive(Resource, Default)]
struct LensPipelineIds(HashMap<TextureFormat, CachedRenderPipelineId>);

/// Queues the pipeline for each wet view's target format, and the HDR one at startup (warm-up: the
/// first surfacing never waits for a compile).
fn queue(views: Query<&ViewTarget, With<LensUniform>>, pipeline: Option<Res<LensPipeline>>, cache: Res<PipelineCache>, mut ids: ResMut<LensPipelineIds>) {
    let Some(p) = pipeline else { return };
    for format in views.iter().map(ViewTarget::main_texture_format).chain(std::iter::once(TextureFormat::Rgba16Float)) {
        ids.0.entry(format).or_insert_with(|| cache.queue_render_pipeline(p.descriptor(format)));
    }
}

/// One wet view's pass this frame: its pipeline and buffers (the bind group is made in the pass:
/// the frame's colour is `post_process_write`'s source).
#[derive(Component)]
pub(crate) struct LensBindings {
    pipeline: CachedRenderPipelineId,
    lens: Buffer,
    medium: Buffer,
    grid: TextureView,
}

/// The lens uniform and buffers of each wet view; a view the underwater post splits (its
/// [`UnderwaterBindings`]) is masked by the post's medium and waterline grid.
fn prepare(
    mut commands: Commands,
    views: Query<(Entity, &LensUniform, &ViewTarget, Option<&UnderwaterBindings>)>,
    pipeline: Option<Res<LensPipeline>>,
    ids: Res<LensPipelineIds>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Some(p) = pipeline else { return };
    for (entity, uniform, target, underwater) in &views {
        let Some(pipeline) = ids.0.get(&target.main_texture_format()).copied() else {
            commands.entity(entity).remove::<LensBindings>();
            continue;
        };
        let mut uniform = *uniform;
        let (medium, grid) = if let Some((medium, grid)) = underwater.and_then(UnderwaterBindings::line_mask) {
            uniform.motion.y = 1.0;
            (medium.clone(), grid.clone())
        } else {
            uniform.line.x = 0.0;
            (p.no_medium.clone(), p.no_grid.clone())
        };
        if uniform.look.x <= 0.0 && uniform.line.x <= 0.0 && uniform.rain.x <= 0.0 {
            commands.entity(entity).remove::<LensBindings>();
            continue;
        }
        let mut buffer = UniformBuffer::from(uniform);
        buffer.write_buffer(&device, &queue);
        let Some(lens) = buffer.buffer().cloned() else { continue };
        commands.entity(entity).insert(LensBindings { pipeline, lens, medium, grid });
    }
}

/// The lens pass (`water_lens.wesl`): the soft waterline and the drops over the whole output-resolution frame, on
/// `post_process_write`. Runs only on a view with [`LensBindings`]; GPU-timed as `water_lens`.
#[allow(clippy::too_many_arguments)]
fn lens_pass(
    view: ViewQuery<(&LensBindings, &ViewTarget, &ExtractedCamera, &ViewUniformOffset)>,
    cache: Res<PipelineCache>,
    pipeline: Option<Res<LensPipeline>>,
    view_uniforms: Res<ViewUniforms>,
    globals: Res<GlobalsBuffer>,
    mut ctx: RenderContext,
) {
    let (bindings, target, camera, offset) = view.into_inner();
    if camera.viewport.is_some() {
        return;
    }
    let (Some(p), Some(render_pipeline), Some(view_binding), Some(globals_binding)) =
        (pipeline, cache.get_render_pipeline(bindings.pipeline), view_uniforms.uniforms.binding(), globals.buffer.binding())
    else {
        return;
    };
    let post = target.post_process_write();
    let group = ctx.render_device().create_bind_group(
        "water_lens",
        &cache.get_bind_group_layout(&p.layout),
        &BindGroupEntries::sequential((view_binding, globals_binding, bindings.lens.as_entire_binding(), bindings.medium.as_entire_binding(), &bindings.grid, &p.sampler, post.source)),
    );
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    #[allow(clippy::default_trait_access)]
    let ops = Operations { load: LoadOp::Clear(Default::default()), store: StoreOp::Store };
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("water_lens"),
        color_attachments: &[Some(RenderPassColorAttachment { view: post.destination, depth_slice: None, resolve_target: None, ops })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "water_lens");
    pass.set_pipeline(render_pipeline);
    pass.set_bind_group(0, &group, &[offset.offset]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}
