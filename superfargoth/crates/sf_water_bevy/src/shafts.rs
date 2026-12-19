//! Underwater light shafts, the volume (spec `water-shafts.md` "U6: froxel shafts", slice U6b1): a
//! camera froxel grid of its own per view under or split by the water, injected with the key light
//! the water scatters toward the eye (its CSM, its cloud cookie, the caustics at each froxel's depth,
//! the body's Henyey-Greenstein phase) and integrated front to back per channel
//! (`water_shafts.wesl`; CPU twin `sf_water::shafts`). Layout and maths are `sf_atmos::froxel`'s
//! (through `sf_water::shafts`): exponential slices from the eye, per-froxel jitter, a reprojected
//! history clipped to the 3×3 neighbourhood (the inject's 14² tile + apron).
//!
//! Runs only where the underwater post draws (the view carries an [`UnderwaterUniform`], so never
//! while `Above`), on High and Ultra ([`WaterQuality::shafts`]), with the switch on and the key light
//! above the horizon. The history is valid only if the volume ran on the previous render frame at the
//! same grid ([`ShaftsHistory::step`]). U6c applies the integrated volume in the post; until then the
//! post keeps U3's analytic term. GPU-timed as `water_shafts` (inject + integrate).

use std::collections::HashMap;

use bevy_app::App;
use bevy_asset::{load_embedded_asset, Handle};
use bevy_ecs::prelude::*;
use bevy_math::{IVec3, Mat4, Vec3, Vec4};
use bevy_pbr::{GpuLights, LightMeta, ShadowSamplers, ViewLightsUniformOffset, ViewShadowBindings};
use bevy_render::camera::ExtractedCamera;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::{sampler, texture_2d, texture_2d_array, texture_3d, texture_storage_3d, uniform_buffer};
use bevy_render::render_resource::{
    AddressMode, BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedComputePipelineId, ComputePassDescriptor, ComputePipelineDescriptor, Extent3d,
    FilterMode, PipelineCache, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages, ShaderType, StorageTextureAccess, Texture, TextureDescriptor, TextureDimension, TextureFormat,
    TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::sync_world::RenderEntity;
use bevy_render::texture::{FallbackImage, GpuImage};
use bevy_render::view::ExtractedView;
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::Shader;
use sf_tunables::{def, Cost, Def, Effect, FeatureSwitch, Group, Lifetime, Scope, Source, Unit};
use sf_water::caustics::{flat_refracted, key_light};
use sf_water::shafts::{frame_jitter, history_valid, inject_groups, FroxelJitter, FroxelSettings, ShaftsRun, ShaftsSettings, StoredExposure};
use sf_water::underwater::sun_term;

use crate::caustics::{light_pairs, LightItem};
use crate::render::WaterRender;
use crate::{UnderwaterCaustics, UnderwaterUniform, WaterCamera, WaterFrame, WaterMedium, WaterMediumSettings, WaterQuality, WaterWaveHeight};

/// `water.shafts`: [`WaterShaftsSettings::enabled`], the shafts volume under the water.
pub const WATER_SHAFTS: Def<bool> = def!(bool "water.shafts" = true)
    .help("Underwater light shafts: the sun's beams through the water, shadowed by hulls and piers and patterned by the caustics; off = the even underwater light")
    .source(Source::Owner("2026-11-17: froxel shafts under the water (water-underwater.md Plan U6)"))
    .scope(Scope::Player)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// The feature switch on [`WATER_SHAFTS`] (the host registers it beside the tunable; live). Off: no
/// dispatch, the post keeps its analytic term.
pub const SHAFTS: FeatureSwitch =
    FeatureSwitch::new(&WATER_SHAFTS).label("Underwater light shafts").effect(Effect::Skips).cost(&[Cost::Gpu("water_shafts")]).at(file!(), line!());

/// `water.shafts.slices`: [`WaterShaftsSettings::slices`].
pub const WATER_SHAFTS_SLICES: Def<u32> = def!("water.shafts.slices" = 48_u32)
    .range(16, 128)
    .unit(Unit::Count)
    .help("Underwater light shafts: depth slices of the volume on High (Ultra takes at least 64)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.shafts.history`: [`WaterShaftsSettings::history`].
pub const WATER_SHAFTS_HISTORY: Def<f32> = def!(float "water.shafts.history" = 0.8)
    .range(0.0, 0.95)
    .unit(Unit::Ratio)
    .help("Underwater light shafts: weight of last frame's volume (more = smoother, slower to follow the moving caustics)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// This module's tunables (the host registers and binds them, U6b2), with `sf_water::shafts::TUNABLES`
/// (near, far, strength).
pub const SHAFTS_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&WATER_SHAFTS, &WATER_SHAFTS_SLICES, &WATER_SHAFTS_HISTORY];

/// The volume's tiles across and down on High and Ultra (spec "Volume": 160 × 90, 16 px tiles at 1440p).
pub const SHAFTS_TILES: [u32; 2] = [160, 90]; // tunables: const (layout: the spec's grid, the tier picks it)

/// Ultra's fewest slices (spec "Volume", `sg.water`: 64 on Ultra).
pub const ULTRA_SLICES: u32 = 64; // tunables: const (layout: the tier's grid, spec "Volume")

/// The volume's texel format (inject A/B and the integrated volume): `Rgba16Float` is a storage
/// texture on every adapter.
const SHAFTS_FORMAT: TextureFormat = TextureFormat::Rgba16Float; // tunables: const (format: texture format)

/// The shafts settings (bound live by the host from [`SHAFTS_TUNABLES`] and `sf_water::shafts::TUNABLES`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterShaftsSettings {
    /// The switch ([`WATER_SHAFTS`]).
    pub enabled: bool,
    /// Depth slices on High ([`WATER_SHAFTS_SLICES`]).
    pub slices: u32,
    /// The history's weight ([`WATER_SHAFTS_HISTORY`]).
    pub history: f32,
    /// Near, far, strength (`sf_water::shafts`).
    pub core: ShaftsSettings,
}

impl Default for WaterShaftsSettings {
    fn default() -> Self {
        Self { enabled: WATER_SHAFTS.default_value(), slices: WATER_SHAFTS_SLICES.default_value(), history: WATER_SHAFTS_HISTORY.default_value(), core: ShaftsSettings::default() }
    }
}

impl WaterQuality {
    /// The shafts volume on this tier for `slices` asked (spec "Volume"): none on Low and Medium
    /// (U3's analytic sun term, as Crest 4); High 160 × 90 × `slices`; Ultra at least 64 slices.
    #[must_use]
    pub fn shafts(self, slices: u32) -> Option<[u32; 3]> {
        let (lo, hi) = WATER_SHAFTS_SLICES.bounds().unwrap_or((1, u32::MAX));
        let slices = match self {
            Self::Low | Self::Medium => return None,
            Self::High => slices.clamp(lo, hi),
            Self::Ultra => slices.max(ULTRA_SLICES).clamp(lo, hi),
        };
        Some([SHAFTS_TILES[0], SHAFTS_TILES[1], slices])
    }
}

/// What the render world runs this frame (main world → render world), `None` while the volume is off
/// ([`ShaftsFrame::of`]).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShaftsFrame {
    /// The grid and its reach (`ShaftsSettings::froxels`: clamped history, per-froxel jitter).
    pub froxels: FroxelSettings,
    /// `sun_term` of the key light alone (before exposure).
    pub e_key: Vec3,
    /// Unit direction toward the key light, `y > 0`.
    pub to_light: Vec3,
    /// The flat sea's refracted key light (`caustics::flat_refracted`).
    pub t0: Vec3,
    /// `water.shafts.strength`.
    pub strength: f32,
    /// The render frame (one per extract): the history's clock.
    pub frame: u32,
    /// The floating origin's cell (the history's reprojection).
    pub origin_cell: IVec3,
}

impl ShaftsFrame {
    /// The frame's volume for `lights` (`(illuminance × colour, unit direction toward it)` per
    /// directional light): `None` with the switch off, on Low or Medium, or with no key light above
    /// the horizon.
    #[must_use]
    pub fn of(settings: &WaterShaftsSettings, quality: WaterQuality, lights: &[(Vec3, Vec3)], frame: u32, origin_cell: IVec3) -> Option<Self> {
        if !settings.enabled {
            return None;
        }
        let size = quality.shafts(settings.slices)?;
        let key = key_light(lights)?;
        let (light, dir) = lights[key];
        let to_light = dir.normalize_or_zero();
        if to_light.y <= 0.0 {
            return None;
        }
        Some(Self {
            froxels: settings.core.froxels(size, settings.history),
            e_key: sun_term(light, to_light),
            to_light,
            t0: flat_refracted(to_light),
            strength: settings.core.strength.max(0.0),
            frame,
            origin_cell,
        })
    }
}

/// The camera's body as the shafts' air test needs it (render world, on the camera's render entity):
/// its waterline band, m (U4d's drive band; 0 on a flat body).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShaftsBody {
    pub band: f32,
}

/// One view's last run and reprojection inputs (render world, per view entity).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShaftsHistory {
    /// Last run's unjittered clip-from-world, eye and origin cell.
    pub prev_clip_from_world: Mat4,
    pub camera: Vec3,
    pub origin_cell: IVec3,
    /// The exposure last run's volume was stored at.
    pub exposure: StoredExposure,
    /// The render frame and grid it last ran at (`None`: never).
    pub last: Option<ShaftsRun>,
    /// Runs so far: the jitter's frame and which inject texture is written.
    pub runs: u32,
}

/// What one run reads of its history ([`ShaftsHistory::step`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaftsStep {
    /// Blend last frame's volume (it ran on the previous render frame at this grid).
    pub valid: bool,
    pub prev_clip_from_world: Mat4,
    pub prev_camera: Vec3,
    /// Render-space shift of the floating origin since the last run (added to reproject).
    pub origin_shift: Vec3,
    /// This run's exposure over the one last run's volume was stored at.
    pub history_exposure: f32,
    /// This run writes inject texture A (and reads B), else the reverse.
    pub write_a: bool,
    /// The jitter's frame index.
    pub jitter_frame: u32,
}

impl ShaftsHistory {
    /// Records a run at render frame `frame`, grid `grid`, with this frame's unjittered
    /// `clip_from_world`, eye, origin cell and exposure, and returns what it reads of the previous one: the
    /// history only if that ran on the previous render frame at the same grid (`history_valid`: an
    /// `Above` frame runs nothing, so the next run starts fresh).
    #[must_use]
    pub fn step(&mut self, frame: u32, grid: [u32; 3], clip_from_world: Mat4, camera: Vec3, origin_cell: IVec3, exposure: f32) -> ShaftsStep {
        let mut stored = self.exposure;
        let history_exposure = stored.step(exposure);
        let valid = history_valid(self.last, frame, grid);
        let step = ShaftsStep {
            valid,
            prev_clip_from_world: if valid { self.prev_clip_from_world } else { clip_from_world },
            prev_camera: if valid { self.camera } else { camera },
            origin_shift: if valid { (origin_cell - self.origin_cell).as_vec3() * sf_coords::GRID_CELL } else { Vec3::ZERO },
            history_exposure: if valid { history_exposure } else { 1.0 },
            write_a: self.runs.is_multiple_of(2),
            jitter_frame: self.runs,
        };
        *self = Self { prev_clip_from_world: clip_from_world, camera, origin_cell, exposure: stored, last: Some(ShaftsRun { frame, grid }), runs: self.runs.wrapping_add(1) };
        step
    }
}

/// The shafts uniform (`water_shafts.wesl` `Shafts`; field order is the layout).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct ShaftsUniform {
    pub world_from_clip: Mat4,
    pub prev_clip_from_world: Mat4,
    pub cookie_from_world: Mat4,
    pub camera: Vec3,
    pub exposure: f32,
    pub prev_camera: Vec3,
    pub near: f32,
    pub forward: Vec3,
    pub far: f32,
    pub origin_shift: Vec3,
    pub history: f32,
    pub size: Vec3,
    pub history_valid: u32,
    pub jitter: Vec3,
    /// Bit 0: per-froxel jitter; bit 1: the history is clipped.
    pub flags: u32,
    pub e_key: Vec3,
    pub g: f32,
    pub t0: Vec3,
    pub level: f32,
    pub to_light: Vec3,
    pub band: f32,
    pub sigma_t: Vec3,
    pub iterations: u32,
    pub sigma_s: Vec3,
    /// Bit 0: the key light has a texture; bit 1: it tiles.
    pub cookie: u32,
    pub kd: Vec3,
    pub caustics_k: f32,
    /// (the body's swell scale, froxel footprint per metre of distance, [`ShaftsStep::history_exposure`], 0).
    pub misc: Vec4,
}

impl ShaftsUniform {
    /// One view's uniform: `frame` this frame's volume, `step` its history, the view's unjittered
    /// matrices and exposure, its medium (optics, the waterline's steps) and body (level, caustics,
    /// cookie, swell), and its band.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // grid sizes
    pub fn new(frame: &ShaftsFrame, step: &ShaftsStep, view: (Mat4, Mat4, f32), under: &UnderwaterUniform, body: &UnderwaterCaustics, band: f32) -> Self {
        let (world_from_view, clip_from_view, exposure) = view;
        let f = frame.froxels;
        let optics = under.optics();
        let sigma_t = optics.extinction();
        let b = body.uniform.body;
        let cookie = body.uniform.cookie;
        Self {
            world_from_clip: world_from_view * clip_from_view.inverse(),
            prev_clip_from_world: step.prev_clip_from_world,
            cookie_from_world: body.uniform.cookie_from_world,
            camera: world_from_view.w_axis.truncate(),
            exposure,
            prev_camera: step.prev_camera,
            near: f.near,
            forward: -world_from_view.z_axis.truncate().normalize_or_zero(),
            far: f.far,
            origin_shift: step.origin_shift,
            history: f.history,
            size: Vec3::new(f.size[0] as f32, f.size[1] as f32, f.size[2] as f32),
            history_valid: u32::from(step.valid),
            jitter: Vec3::from_array(frame_jitter(f.jitter, step.jitter_frame)),
            flags: u32::from(f.jitter == FroxelJitter::PerFroxel) | (u32::from(f.clamp) << 1),
            e_key: frame.e_key,
            // U6c: the camera's body's own (`WaterLook::phase_g`, the post's `params.z`).
            g: under.params.z,
            t0: frame.t0,
            level: b.y,
            to_light: frame.to_light,
            band: band.max(0.0),
            sigma_t,
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a small count
            iterations: under.line.z.max(0.0) as u32,
            sigma_s: optics.scattering.max(Vec3::ZERO),
            cookie: u32::from(cookie.x > 0.0) | (u32::from(cookie.y > 0.0) << 1),
            kd: sigma_t * optics.kd_scale.max(0.0),
            caustics_k: frame.strength * b.x.max(0.0),
            misc: Vec4::new(b.z.max(0.0), 2.0 / (clip_from_view.y_axis.y.abs().max(1e-6) * f.size[1].max(1) as f32), step.history_exposure, 0.0),
        }
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<WaterShaftsSettings>();
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<ShaftsGpu>()
        .init_resource::<ShaftsPipelineIds>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<ShaftsPipeline>)
        .add_systems(Render, (queue.in_set(RenderSystems::Queue), prepare.in_set(RenderSystems::PrepareBindGroups)));
}

/// What [`extract`] reads of a camera.
type ShaftsCameraItem = (RenderEntity, Option<&'static WaterMedium>, Has<WaterCamera>);

/// Main world → render world: this frame's [`ShaftsFrame`] (removed while off) and every water
/// camera's [`ShaftsBody`] (its body's band, as `medium.rs` drives it).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn extract(
    mut commands: Commands,
    settings: Extract<Res<WaterShaftsSettings>>,
    (quality, water_frame): (Extract<Res<WaterQuality>>, Extract<Res<WaterFrame>>),
    (medium, height): (Extract<Res<WaterMediumSettings>>, Extract<Res<WaterWaveHeight>>),
    lights: Extract<Query<LightItem, Without<sf_view_bevy::Offscreen>>>,
    cameras: Extract<Query<ShaftsCameraItem, With<bevy_camera::Camera3d>>>,
    mut frame: Local<u32>,
) {
    *frame = frame.wrapping_add(1);
    let pairs = light_pairs(lights.iter());
    match ShaftsFrame::of(&settings, **quality, &pairs, *frame, water_frame.origin_cell) {
        Some(f) => commands.insert_resource(f),
        None => commands.remove_resource::<ShaftsFrame>(),
    }
    for (entity, m, water) in &cameras {
        match m.filter(|_| water) {
            Some(m) => commands.entity(entity).insert(ShaftsBody { band: height.band(m.medium.kind, &medium) }),
            None => commands.entity(entity).remove::<(ShaftsBody, ShaftsBindings)>(),
        };
    }
}

/// The inject's bind group layout (`water_shafts.wesl` group 0): the uniform, the water params,
/// Bevy's lights (dynamic offset), the directional shadow maps + comparison sampler, the key light's
/// texture + sampler, the caustics array + sampler, the displacement and slope arrays + their
/// sampler, the shore field + sampler, the bed slope, the history volume + its linear sampler, the
/// volume written.
pub(crate) fn inject_layout() -> BindGroupLayoutDescriptor {
    let filtered = TextureSampleType::Float { filterable: true };
    BindGroupLayoutDescriptor::new(
        "water_shafts_inject",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<ShaftsUniform>(false),
                uniform_buffer::<crate::WaterParams>(false),
                uniform_buffer::<GpuLights>(true),
                texture_2d_array(TextureSampleType::Depth),
                sampler(SamplerBindingType::Comparison),
                texture_2d(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d_array(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d_array(filtered),
                texture_2d_array(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d(filtered),
                texture_3d(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_storage_3d(SHAFTS_FORMAT, StorageTextureAccess::WriteOnly),
                // The water level map's channels A and B (M4): `textureLoad`, unfiltered.
                texture_2d_array(TextureSampleType::Float { filterable: false }),
                texture_2d_array(TextureSampleType::Float { filterable: false }),
            ),
        ),
    )
}

/// The integrate's bind group layout (`water_shafts.wesl` under `INTEGRATE`): the uniform, the
/// injected volume (`textureLoad`), the integrated volume written.
pub(crate) fn integrate_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "water_shafts_integrate",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<ShaftsUniform>(false),
                texture_3d(TextureSampleType::Float { filterable: false }),
                texture_storage_3d(SHAFTS_FORMAT, StorageTextureAccess::WriteOnly),
            ),
        ),
    )
}

#[derive(Resource)]
pub(crate) struct ShaftsPipeline {
    inject: BindGroupLayoutDescriptor,
    integrate: BindGroupLayoutDescriptor,
    /// The underwater post's group under `SHAFTS` ([`post_layout`]).
    post: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
    /// Trilinear, clamped: the history's reprojected read and the post's read of the volume.
    linear: Sampler,
}

impl FromWorld for ShaftsPipeline {
    fn from_world(world: &mut World) -> Self {
        let linear = world.resource::<RenderDevice>().create_sampler(&SamplerDescriptor {
            label: Some("water_shafts_linear"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            address_mode_w: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..SamplerDescriptor::default()
        });
        Self { inject: inject_layout(), integrate: integrate_layout(), post: post_layout(), shader: load_embedded_asset!(world, "shaders/water_shafts.wesl"), linear }
    }
}

impl ShaftsPipeline {
    fn descriptor(&self, entry: &'static str) -> ComputePipelineDescriptor {
        let integrate = entry == "integrate";
        ComputePipelineDescriptor {
            label: Some(format!("water_shafts_{entry}").into()),
            layout: vec![if integrate { self.integrate.clone() } else { self.inject.clone() }],
            shader: self.shader.clone(),
            shader_defs: if integrate { vec!["INTEGRATE".into()] } else { Vec::new() },
            entry_point: Some(entry.into()),
            zero_initialize_workgroup_memory: false,
            ..ComputePipelineDescriptor::default()
        }
    }
}

/// The inject's and integrate's pipelines (queued at startup: compiled before the first dive).
#[derive(Resource, Default)]
pub(crate) struct ShaftsPipelineIds(Option<[CachedComputePipelineId; 2]>);

pub(crate) fn queue(pipeline: Option<Res<ShaftsPipeline>>, cache: Res<PipelineCache>, mut ids: ResMut<ShaftsPipelineIds>) {
    let Some(p) = pipeline else { return };
    if ids.0.is_none() {
        ids.0 = Some([cache.queue_compute_pipeline(p.descriptor("inject")), cache.queue_compute_pipeline(p.descriptor("integrate"))]);
    }
}

/// One view's volume textures: inject A and B (current + history, swapped each run) and the
/// integrated volume, at `size`.
struct ViewVolume {
    size: [u32; 3],
    inject: [(Texture, TextureView); 2],
    integrated: (Texture, TextureView),
}

impl ViewVolume {
    fn new(device: &RenderDevice, size: [u32; 3]) -> Self {
        let make = |label: &'static str| {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D3,
                format: SHAFTS_FORMAT,
                usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&TextureViewDescriptor::default());
            (texture, view)
        };
        Self { size, inject: [make("water_shafts_a"), make("water_shafts_b")], integrated: make("water_shafts_integrated") }
    }
}

/// Per view under or split: its volume and its history (dropped on a frame it does not run).
#[derive(Resource, Default)]
pub(crate) struct ShaftsGpu {
    views: HashMap<Entity, (Option<ViewVolume>, ShaftsHistory)>,
}

/// One view's shafts this frame (render world): the bind groups, the grid and the lights' offset,
/// and the post's group (U6c, [`post_layout`]: the uniform, the integrated volume, the clamped
/// trilinear sampler). Present only on a view the volume runs for ([`prepare`]), so [`shafts_pass`]
/// dispatches for no other and the post applies it on no other.
#[derive(Component)]
pub(crate) struct ShaftsBindings {
    inject: BindGroup,
    integrate: BindGroup,
    size: [u32; 3],
    lights_offset: u32,
    pub(crate) post: BindGroup,
}

/// The underwater post's group under `SHAFTS` (U6c, `water_underwater.wesl`; group 1, or 2 beside the
/// caustics' group 1): the shafts uniform, the integrated volume (filterable) and its sampler.
#[must_use]
pub(crate) fn post_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "water_underwater_shafts",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (uniform_buffer::<ShaftsUniform>(false), texture_3d(TextureSampleType::Float { filterable: true }), sampler(SamplerBindingType::Filtering)),
        ),
    )
}

/// What [`prepare`] reads of a view: its post's medium and body (present only while the post draws,
/// so never `Above`), its band, matrices, exposure, lights and shadow maps.
type ShaftsPrepareItem = (
    Entity,
    &'static UnderwaterUniform,
    &'static UnderwaterCaustics,
    Option<&'static ShaftsBody>,
    &'static ExtractedView,
    &'static ExtractedCamera,
    Option<&'static ViewLightsUniformOffset>,
    Option<&'static ViewShadowBindings>,
);

/// What [`prepare`] binds besides the view's own: Bevy's lights and shadow samplers, the images, the
/// white stand-in for a key light without a texture.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct ShaftsInputs<'w> {
    lights: Res<'w, LightMeta>,
    samplers: Option<Res<'w, ShadowSamplers>>,
    fallback: Res<'w, FallbackImage>,
    images: Res<'w, RenderAssets<GpuImage>>,
}

/// Each view's [`ShaftsBindings`] where the volume runs: a [`ShaftsFrame`] this frame, the view under
/// or split (its [`UnderwaterUniform`]), both pipelines compiled and every input bound; else none
/// (and no history recorded, so the next run starts fresh).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn prepare(
    mut commands: Commands,
    views: Query<ShaftsPrepareItem>,
    frame: Option<Res<ShaftsFrame>>,
    pipeline: Option<Res<ShaftsPipeline>>,
    (ids, cache): (Res<ShaftsPipelineIds>, Res<PipelineCache>),
    (state, inputs): (Res<WaterRender>, ShaftsInputs),
    (device, queue): (Res<RenderDevice>, Res<RenderQueue>),
    mut gpu: ResMut<ShaftsGpu>,
) {
    let compiled = ids.0.is_some_and(|ids| ids.iter().all(|id| cache.get_compute_pipeline(*id).is_some()));
    let ready = frame.as_deref().zip(pipeline.as_deref()).filter(|_| compiled);
    let mut seen = Vec::new();
    for (entity, under, body, band, view, camera, lights_offset, shadows) in &views {
        seen.push(entity);
        let made = ready.and_then(|(frame, p)| {
            let (offset, shadows) = lights_offset.zip(shadows)?;
            let samplers = inputs.samplers.as_deref()?;
            let lights = inputs.lights.view_gpu_lights.binding()?;
            let i = state.images?;
            let get = |id| inputs.images.get(id);
            let (caustics, disp, slopes, shore, bed) = (get(i.caustics)?, get(i.displacement)?, get(i.slopes)?, get(i.shore)?, get(i.shore_bed)?);
            let (map_a, map_b) = (get(i.level_map_a)?, get(i.level_map_b)?);
            let cookie = body.cookie.and_then(|id| inputs.images.get(id)).unwrap_or(&inputs.fallback.d2);
            let size = frame.froxels.size;
            let (volume, history) = gpu.views.entry(entity).or_insert((None, ShaftsHistory::default()));
            if volume.as_ref().is_none_or(|v| v.size != size) {
                *volume = Some(ViewVolume::new(&device, size));
            }
            let volume = volume.as_ref()?;
            let world_from_view = view.world_from_view.to_matrix();
            let clip_from_world = view.clip_from_view * world_from_view.inverse();
            let step = history.step(frame.frame, size, clip_from_world, view.world_from_view.translation(), frame.origin_cell, camera.exposure);
            let uniform = ShaftsUniform::new(frame, &step, (world_from_view, view.clip_from_view, camera.exposure), under, body, band.map_or(0.0, |b| b.band));
            let mut buffer = UniformBuffer::from(uniform);
            buffer.write_buffer(&device, &queue);
            let mut params = UniformBuffer::from(state.params);
            params.write_buffer(&device, &queue);
            let (write, read) = if step.write_a { (&volume.inject[0].1, &volume.inject[1].1) } else { (&volume.inject[1].1, &volume.inject[0].1) };
            let inject = device.create_bind_group(
                "water_shafts_inject",
                &cache.get_bind_group_layout(&p.inject),
                &BindGroupEntries::sequential((
                    buffer.binding()?,
                    params.binding()?,
                    lights,
                    &shadows.directional_light_depth_texture_view,
                    &samplers.directional_light_comparison_sampler,
                    &cookie.texture_view,
                    &cookie.sampler,
                    &caustics.texture_view,
                    &caustics.sampler,
                    &disp.texture_view,
                    &slopes.texture_view,
                    &disp.sampler,
                    &shore.texture_view,
                    &shore.sampler,
                    &bed.texture_view,
                    read,
                    &p.linear,
                    write,
                    &map_a.texture_view,
                    &map_b.texture_view,
                )),
            );
            let integrate = device.create_bind_group(
                "water_shafts_integrate",
                &cache.get_bind_group_layout(&p.integrate),
                &BindGroupEntries::sequential((buffer.binding()?, write, &volume.integrated.1)),
            );
            let post = device.create_bind_group("water_underwater_shafts", &cache.get_bind_group_layout(&p.post), &BindGroupEntries::sequential((buffer.binding()?, &volume.integrated.1, &p.linear)));
            Some(ShaftsBindings { inject, integrate, size, lights_offset: offset.offset, post })
        });
        match made {
            Some(b) => commands.entity(entity).insert(b),
            None => commands.entity(entity).remove::<ShaftsBindings>(),
        };
    }
    // A view no longer under or split frees its volume and history (the next run starts fresh).
    gpu.views.retain(|e, _| seen.contains(e));
}

/// The shafts volume (`water_shafts.wesl`): inject (a 14² tile per workgroup, its apron the history
/// clip's neighbourhood), then integrate per column. Runs only on a view with [`ShaftsBindings`];
/// GPU-timed as `water_shafts`, before the underwater post that applies it (U6c).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn shafts_pass(view: ViewQuery<&ShaftsBindings>, ids: Res<ShaftsPipelineIds>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let b = view.into_inner();
    let Some([inject_id, integrate_id]) = ids.0 else { return };
    let (Some(inject), Some(integrate)) = (cache.get_compute_pipeline(inject_id), cache.get_compute_pipeline(integrate_id)) else { return };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_shafts"), timestamp_writes: None });
    let span = diagnostics.pass_span(&mut pass, "water_shafts");
    let [gx, gy, gz] = inject_groups(b.size);
    pass.set_pipeline(inject);
    pass.set_bind_group(0, &b.inject, &[b.lights_offset]);
    pass.dispatch_workgroups(gx, gy, gz);
    pass.set_pipeline(integrate);
    pass.set_bind_group(0, &b.integrate, &[]);
    pass.dispatch_workgroups(b.size[0].div_ceil(8), b.size[1].div_ceil(8), 1);
    span.end(&mut pass);
}
