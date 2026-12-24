//! Sky visibility (gi.md "Outdoors" O1): how much of the sky each point sees, multiplying the sky's
//! diffuse and specular light and the flat ambient, never the sun or lamps. By day an alley, an eave
//! or the ground under a bridge is darker than open ground.
//!
//! - **Heights:** the exposure packs (`crate::exposure`: casters' heights over the near and far shelter
//!   maps), the near casters' undersides (light comes in under an eave, a bridge or a stall's roof) and the terrain's height clipmap ([`SkyTerrain`], given by the host). While this is on the
//!   shelter maps run in clear weather too ([`SkyVisibilityWanted`]); the weather layer's flags are
//!   untouched.
//! - **Passes** (`sky_visibility.wesl`), after the depth prepass: `march` at reduced resolution walks the
//!   height field in a few directions per pixel, `blur` removes its 4x4 pattern. One GPU span,
//!   `sky_visibility`.
//! - **Use:** mesh-view binding 57 (`bevy_pbr` patch "SW") holds the result and its view depth; the
//!   vendored `apply_pbr_lighting` reads it (`view.wesl` `surface_sky_visibility`, four texels weighted by
//!   depth) for every material lit through it in a view with surface weather. No new shader def or
//!   view key: off is a uniform value (1 everywhere) and runs no pass.
//! - **Refractive surfaces** (water, BG-279) are in no depth prepass: their pixels hold the scene behind
//!   them (a river's bed). The march keeps a second layer for them: where the pixel's ray crosses one of
//!   the [`RefractivePlanes`] in front of the prepass point, the visibility of that crossing (normal up,
//!   the rest level, so waves don't move it). Pipelines with `sf_render_order_bevy::REFRACTIVE_DEF` read
//!   that layer; elsewhere it holds the first one.
//! - A camera without a single-sampled depth prepass goes without it.

use std::num::NonZeroU64;

use bevy_app::{App, PostUpdate};
use bevy_asset::{AssetServer, Handle, embedded_asset, load_embedded_asset};
use bevy_camera::{Camera, MainPassResolutionOverride};
use bevy_core_pipeline::prepass::{DepthPrepass, ViewPrepassTextures};
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::{Mat4, UVec2, Vec4};
use bevy_pbr::SurfaceWeatherView;
use bevy_render::camera::ExtractedCamera;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::{
    storage_buffer_read_only_sized, texture_2d, texture_2d_array, texture_depth_2d, texture_storage_2d,
    uniform_buffer, uniform_buffer_sized,
};
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferDescriptor,
    BufferInitDescriptor, BufferUsages, CachedComputePipelineId, ComputePassDescriptor, ComputePipelineDescriptor,
    Extent3d, PipelineCache, ShaderStages, StorageTextureAccess, TextureDescriptor, TextureDimension, TextureFormat,
    TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy_render::texture::GpuImage;
use bevy_render::view::{Msaa, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy_render::{Extract, Render, RenderApp, RenderStartup, RenderSystems};
use sf_render_order_bevy::{RefractivePlane, RefractivePlanes};
use sf_tunables::{Cost, Def, Effect, FeatureSwitch, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::exposure::ExposureGpu;
use crate::{SurfaceSystems, SurfaceUniform, SurfaceWeatherCamera};

/// `gi.sky.enabled`: [`SkyVisibilitySettings::on`]. On by default since the owner saw it in Balmora (2026-12-14).
pub const SKY_ENABLED: Def<bool> = def!(bool "gi.sky.enabled" = true)
    .help("Outdoors, the sky lights a point only as far as it sees the sky: alleys, eaves and bridges are darker than open ground")
    .source(Source::Owner("2026-12-14"));

/// The live switch of [`SKY_ENABLED`].
pub const SKY_SWITCH: FeatureSwitch = FeatureSwitch::new(&SKY_ENABLED)
    .label("Blocked sky light outdoors (sky visibility)")
    .effect(Effect::Skips)
    .cost(&[Cost::Gpu("sky_visibility"), Cost::Gpu("surface_underside")])
    .at(file!(), line!());

/// `gi.sky.strength`: [`SkyVisibilitySettings::strength`].
pub const SKY_STRENGTH: Def<f32> = def!(float "gi.sky.strength" = 1.0)
    .range(0.0, 4.0)
    .help("How hard blocked sky darkens: the visibility to this power (0 none, 1 as measured)")
    .source(Source::Guess);

/// `gi.sky.floor`: [`SkyVisibilitySettings::floor`].
pub const SKY_FLOOR: Def<f32> = def!(float "gi.sky.floor" = 0.25)
    .range(0.0, 1.0)
    .help("Share of the sky light left where no sky is seen: stands in for light bounced off the ground and walls")
    .source(Source::Guess);

/// `gi.sky.leaf_pass`: [`SkyVisibilitySettings::leaf_pass`].
pub const SKY_LEAF_PASS: Def<f32> = def!(float "gi.sky.leaf_pass" = 0.6)
    .range(0.0, 1.0)
    .help("Share of the sky light a tree's leaves let through")
    .source(Source::Guess);

/// `gi.sky.directions`: [`SkyVisibilitySettings::directions`].
pub const SKY_DIRECTIONS: Def<u32> = def!(count "gi.sky.directions" = 4)
    .range(2, 16)
    .help("Directions walked per pixel; neighbouring pixels turn them, so the blur sees 16 times as many")
    .source(Source::Guess);

/// `gi.sky.steps`: [`SkyVisibilitySettings::steps`].
pub const SKY_STEPS: Def<u32> = def!(count "gi.sky.steps" = 10)
    .range(4, 32)
    .help("Steps per direction, each longer than the last by one ratio from the first step to the reach")
    .source(Source::Guess);

/// `gi.sky.first_step_m`: [`SkyVisibilitySettings::first_step_m`]. Two texels of the near height map.
pub const SKY_FIRST_STEP_M: Def<f32> = def!(float "gi.sky.first_step_m" = 0.25)
    .range(0.1, 2.0)
    .unit(Unit::Meters)
    .help("The first step: two texels of the near height map; closer is the screen-space ambient occlusion's")
    .source(Source::Guess);

/// `gi.sky.reach_m`: [`SkyVisibilitySettings::reach_m`].
pub const SKY_REACH_M: Def<f32> = def!(float "gi.sky.reach_m" = 48.0)
    .range(8.0, 400.0)
    .unit(Unit::Meters)
    .help("How far a roof, wall or hill can block the sky")
    .source(Source::Guess);

/// `gi.sky.resolution_divisor`: [`SkyVisibilitySettings::divisor`].
pub const SKY_DIVISOR: Def<u32> = def!(count "gi.sky.resolution_divisor" = 2)
    .range(1, 4)
    .help("Screen pixels per result pixel each way (2 = half resolution)")
    .source(Source::Guess);

/// `gi.sky.near_share`: [`SkyVisibilitySettings::near_share`].
pub const SKY_NEAR_SHARE: Def<f32> = def!(float "gi.sky.near_share" = 0.95)
    .range(0.1, 1.0)
    .help("The fine near height map is read out to this share of its half width (64 m), the coarse far one beyond")
    .source(Source::Guess);

/// `gi.sky.terrain_first_m`: [`SkyVisibilitySettings::terrain_first_m`].
pub const SKY_TERRAIN_FIRST_M: Def<f32> = def!(float "gi.sky.terrain_first_m" = 1.0)
    .range(0.0, 16.0)
    .unit(Unit::Meters)
    .help("The terrain blocks the sky from this far on; closer, small bumps would darken themselves")
    .source(Source::Guess);

/// `gi.sky.lift_texels`: [`SkyVisibilitySettings::lift_texels`].
pub const SKY_LIFT_TEXELS: Def<f32> = def!(float "gi.sky.lift_texels" = 1.5)
    .range(0.0, 8.0)
    .help("The march starts this many height map texels off the surface: lower darkens surfaces by themselves, higher loses low blockers")
    .source(Source::Guess);

/// `gi.sky.blur_tolerance`: [`SkyVisibilitySettings::blur_tolerance`].
pub const SKY_BLUR_TOLERANCE: Def<f32> = def!(float "gi.sky.blur_tolerance" = 0.02)
    .range(0.001, 0.5)
    .help("The blur mixes pixels this close in depth (share of the view depth): lower keeps the pattern, higher bleeds over edges")
    .source(Source::Guess);

/// `gi.sky.wall_step_m`: [`SkyVisibilitySettings::wall_step_m`]. Two texels of the near height map.
pub const SKY_WALL_STEP_M: Def<f32> = def!(float "gi.sky.wall_step_m" = 0.25)
    .range(0.1, 2.0)
    .unit(Unit::Meters)
    .help("Under a roof, walls are looked for this often between two steps: longer lets light through thinner walls, shorter costs more")
    .source(Source::Guess);

/// `gi.sky.wall_samples`: [`SkyVisibilitySettings::wall_samples`].
pub const SKY_WALL_SAMPLES: Def<u32> = def!(count "gi.sky.wall_samples" = 12)
    .range(0, 32)
    .help("At most this many looks for a wall per step, only under a roof (12: none is missed out to about 7 m)")
    .source(Source::Guess);

/// What the sky visibility does (bound to the `gi.sky.*` tunables by [`build`]).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SkyVisibilitySettings {
    pub on: bool,
    /// The visibility's exponent: 0 no darkening, 1 as measured.
    pub strength: f32,
    /// The share of the sky light left where none of the sky is seen.
    pub floor: f32,
    /// The share of the sky light leaves let through.
    pub leaf_pass: f32,
    pub directions: u32,
    pub steps: u32,
    pub first_step_m: f32,
    pub reach_m: f32,
    /// Screen pixels per result pixel, each way.
    pub divisor: u32,
    /// The near map hands over to the far one at this share of its half width.
    pub near_share: f32,
    /// The terrain blocks from this far on.
    pub terrain_first_m: f32,
    /// How far the march starts off the surface, in map texels.
    pub lift_texels: f32,
    /// The blur's depth tolerance, share of the view depth.
    pub blur_tolerance: f32,
    /// Under a roof: how often walls are looked for between two steps, and at most how many times.
    pub wall_step_m: f32,
    pub wall_samples: u32,
}

impl Default for SkyVisibilitySettings {
    fn default() -> Self {
        Self {
            on: SKY_ENABLED.default_value(),
            strength: SKY_STRENGTH.default_value(),
            floor: SKY_FLOOR.default_value(),
            leaf_pass: SKY_LEAF_PASS.default_value(),
            directions: SKY_DIRECTIONS.default_value(),
            steps: SKY_STEPS.default_value(),
            first_step_m: SKY_FIRST_STEP_M.default_value(),
            reach_m: SKY_REACH_M.default_value(),
            divisor: SKY_DIVISOR.default_value(),
            near_share: SKY_NEAR_SHARE.default_value(),
            terrain_first_m: SKY_TERRAIN_FIRST_M.default_value(),
            lift_texels: SKY_LIFT_TEXELS.default_value(),
            blur_tolerance: SKY_BLUR_TOLERANCE.default_value(),
            wall_step_m: SKY_WALL_STEP_M.default_value(),
            wall_samples: SKY_WALL_SAMPLES.default_value(),
        }
    }
}

/// The terrain's height clipmap (`R32Float` array) and its parameter buffer, as
/// `sf_terrain_bevy::TerrainHeightsGpu` holds them; the host copies the handles. Without it only
/// casters block the sky.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct SkyTerrain {
    pub heights: Handle<Image>,
    pub params: Handle<ShaderBuffer>,
}

/// The sky visibility runs this frame (on, and a surface weather camera can show it): the shelter
/// maps must hold the casters' heights whatever the weather.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkyVisibilityWanted(pub bool);

type SkyCameras<'w, 's> = Query<'w, 's, (&'static Camera, Option<&'static Msaa>), (With<SurfaceWeatherCamera>, With<DepthPrepass>)>;

/// Before the shelter: whether it must run, and the uniform's `sky` slot.
pub(crate) fn update(
    settings: Res<SkyVisibilitySettings>,
    cameras: SkyCameras,
    mut wanted: ResMut<SkyVisibilityWanted>,
    mut uniform: ResMut<SurfaceUniform>,
) {
    let shown = cameras.iter().any(|(c, msaa)| c.is_active && msaa.is_none_or(|m| m.samples() == 1));
    let now = SkyVisibilityWanted(settings.on && settings.strength > 0.0 && settings.floor < 1.0 && shown);
    if *wanted != now {
        *wanted = now;
    }
    #[allow(clippy::cast_precision_loss)]
    let sky = if now.0 { Vec4::new(settings.strength, settings.floor, settings.divisor as f32, 0.0) } else { Vec4::ZERO };
    if uniform.sky != sky {
        uniform.sky = sky;
    }
}

/// x, y: visibility and view depth (m) of the prepass's point; z, w: of the refractive layer's.
const FORMAT: TextureFormat = TextureFormat::Rgba32Float;
/// The refractive planes the march crosses (`SkyParams::planes`); more are left out.
pub(crate) const MAX_PLANES: usize = 8; // tunables: const (capacity: uniform array)
/// `SkyParams` in `sky_visibility.wesl`: two matrices, six `vec4` and two per plane.
pub(crate) const PARAM_SLOTS: usize = 14 + 2 * MAX_PLANES; // tunables: const (layout: uniform size)
/// A plane without bounds: this far each way (m).
const UNBOUNDED: f32 = 1.0e30; // tunables: const (sentinel: no bounds)
/// The terrain parameter slots the march reads (through `P_HEIGHT`'s ten levels).
const TERRAIN_SLOTS: usize = 26; // tunables: const (layout: buffer size)

/// The march's and the blur's results at one size.
struct Targets {
    size: UVec2,
    marched: TextureView,
    blurred: TextureView,
}

/// Render world: the passes and what they hold.
#[derive(Resource)]
pub(crate) struct SkyGpu {
    layout: BindGroupLayoutDescriptor,
    march: CachedComputePipelineId,
    blur: CachedComputePipelineId,
    params: Buffer,
    /// The parameters of this frame and what [`Self::params`] holds.
    wanted: Vec<u8>,
    written: Vec<u8>,
    targets: Option<Targets>,
    /// Bound while the pass is off (the uniform then says so) and where a pass reads nothing.
    blank: TextureView,
    blank_heights: TextureView,
    blank_terrain: Buffer,
    divisor: u32,
    terrain: Option<SkyTerrain>,
    active: bool,
    /// This frame's view and its march and blur groups.
    ready: Option<(Entity, BindGroup, BindGroup)>,
}

impl SkyGpu {
    /// What the lit materials bind (mesh-view binding 57).
    pub fn view(&self) -> &TextureView {
        self.targets.as_ref().filter(|_| self.active).map_or(&self.blank, |t| &t.blurred)
    }

    /// Whether this frame's pass fills [`Self::view`] (else the uniform must say "off").
    pub fn active(&self) -> bool {
        self.active
    }
}

fn texture(device: &RenderDevice, label: &'static str, size: UVec2, format: TextureFormat) -> TextureView {
    let (usage, dimension) = if format == FORMAT {
        (TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING, TextureViewDimension::D2)
    } else {
        (TextureUsages::TEXTURE_BINDING, TextureViewDimension::D2Array)
    };
    device
        .create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor { dimension: Some(dimension), ..TextureViewDescriptor::default() })
}

impl FromWorld for SkyGpu {
    fn from_world(world: &mut World) -> Self {
        let shader = load_embedded_asset!(world.resource::<AssetServer>(), "sky_visibility.wesl");
        let device = world.resource::<RenderDevice>();
        let unfiltered = TextureSampleType::Float { filterable: false };
        let layout = BindGroupLayoutDescriptor::new(
            "sky_visibility",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::COMPUTE,
                (
                    uniform_buffer::<ViewUniform>(true),
                    uniform_buffer_sized(false, NonZeroU64::new((PARAM_SLOTS * 16) as u64)),
                    texture_depth_2d(),
                    texture_2d(unfiltered),
                    texture_2d(unfiltered),
                    texture_2d_array(unfiltered),
                    storage_buffer_read_only_sized(false, None),
                    texture_storage_2d(FORMAT, StorageTextureAccess::WriteOnly),
                    texture_2d(unfiltered),
                    texture_2d(unfiltered),
                ),
            ),
        );
        let cache = world.resource::<PipelineCache>();
        let pipeline = |entry: &'static str| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some(format!("sky_visibility_{entry}").into()),
                layout: vec![layout.clone()],
                shader: shader.clone(),
                entry_point: Some(entry.into()),
                zero_initialize_workgroup_memory: false,
                ..ComputePipelineDescriptor::default()
            })
        };
        Self {
            march: pipeline("march"),
            blur: pipeline("blur"),
            params: device.create_buffer(&BufferDescriptor {
                label: Some("sky_visibility_params"),
                size: (PARAM_SLOTS * 16) as u64,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            wanted: Vec::new(),
            written: Vec::new(),
            targets: None,
            blank: texture(device, "sky_visibility_blank", UVec2::ONE, FORMAT),
            blank_heights: texture(device, "sky_visibility_no_terrain", UVec2::ONE, TextureFormat::R32Float),
            blank_terrain: device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("sky_visibility_no_terrain"),
                contents: &[0; TERRAIN_SLOTS * 16],
                usage: BufferUsages::STORAGE,
            }),
            divisor: 1,
            terrain: None,
            active: false,
            ready: None,
            layout,
        }
    }
}

/// `SkyParams` of `sky_visibility.wesl`. `far`: whether the far pack holds a map (the near one does, or
/// nothing runs). `planes`: the refractive surfaces' levels, the first [`MAX_PLANES`].
#[allow(clippy::cast_precision_loss)]
pub(crate) fn params(s: &SkyVisibilitySettings, u: &SurfaceUniform, far: bool, planes: &[RefractivePlane]) -> Vec<u8> {
    let level = |on: bool, shelter: Vec4, canopy: Vec4| [if on { 1.0 } else { 0.0 }, shelter.y, canopy.z, shelter.z];
    let first = s.first_step_m.max(0.01);
    let rows = [
        level(true, u.shelter, u.canopy),
        level(far, u.far_shelter, u.far_canopy),
        [s.directions.max(1) as f32, s.steps.max(1) as f32, first, s.reach_m.max(first)],
        [s.leaf_pass, s.divisor.max(1) as f32, s.near_share, s.terrain_first_m],
        [s.lift_texels, s.blur_tolerance, s.wall_step_m.max(0.01), s.wall_samples as f32],
    ];
    let shown = &planes[..planes.len().min(MAX_PLANES)];
    let mut plane_rows = vec![[shown.len() as f32, 0.0, 0.0, 0.0]];
    for i in 0..MAX_PLANES {
        let (level, [lo, hi]) = shown.get(i).map_or((0.0, [bevy_math::Vec2::ZERO; 2]), |p| {
            (p.level, p.bounds.unwrap_or([bevy_math::Vec2::splat(-UNBOUNDED), bevy_math::Vec2::splat(UNBOUNDED)]))
        });
        plane_rows.push([lo.x, lo.y, hi.x, hi.y]);
        plane_rows.push([level, 0.0, 0.0, 0.0]);
    }
    let clips = [u.shelter_clip_from_world, u.far_clip_from_world];
    clips
        .iter()
        .flat_map(Mat4::to_cols_array)
        .chain(rows.into_iter().flatten())
        .chain(plane_rows.into_iter().flatten())
        .flat_map(f32::to_le_bytes)
        .collect()
}

/// Decides this frame's pass (before `render::extract_view` binds its result): wanted, the near pack
/// holds a map, the pipelines are ready.
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value, clippy::type_complexity)]
pub(crate) fn extract(
    wanted: Extract<Res<SkyVisibilityWanted>>,
    settings: Extract<Res<SkyVisibilitySettings>>,
    terrain: Extract<Option<Res<SkyTerrain>>>,
    uniform: Extract<Res<SurfaceUniform>>,
    planes: Extract<Option<Res<RefractivePlanes>>>,
    cameras: Extract<Query<&Camera, (With<SurfaceWeatherCamera>, With<DepthPrepass>)>>,
    exposure: Option<Res<ExposureGpu>>,
    gpu: Option<ResMut<SkyGpu>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
) {
    let (Some(mut gpu), Some(exposure)) = (gpu, exposure) else { return };
    gpu.ready = None;
    // The whole target: an upscaler's smaller main pass uses its corner.
    let target = cameras.iter().filter(|c| c.is_active).filter_map(Camera::physical_target_size).reduce(UVec2::max);
    let pipelines = cache.get_compute_pipeline(gpu.march).is_some() && cache.get_compute_pipeline(gpu.blur).is_some();
    let ready = wanted.0 && pipelines && exposure.valid() && uniform.shelter.x > 0.0;
    let Some(target) = target.filter(|t| ready && t.min_element() > 0) else {
        gpu.active = false;
        return;
    };
    gpu.active = true;
    gpu.divisor = settings.divisor.max(1);
    let size = (target + gpu.divisor - 1) / gpu.divisor;
    if gpu.targets.as_ref().is_none_or(|t| t.size != size) {
        gpu.targets = Some(Targets {
            size,
            marched: texture(&device, "sky_visibility_marched", size, FORMAT),
            blurred: texture(&device, "sky_visibility", size, FORMAT),
        });
    }
    gpu.terrain = terrain.as_deref().cloned();
    let far = exposure.far_valid() && uniform.far_shelter.x > 0.0;
    let planes = planes.as_deref().map_or(&[][..], |p| p.0.as_slice());
    gpu.wanted = params(&settings, &uniform, far, planes);
}

#[allow(clippy::too_many_arguments)]
fn prepare(
    gpu: Option<ResMut<SkyGpu>>,
    exposure: Option<Res<ExposureGpu>>,
    views: Query<(Entity, &ViewPrepassTextures), With<SurfaceWeatherView>>,
    view_uniforms: Res<ViewUniforms>,
    images: Res<RenderAssets<GpuImage>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
) {
    let (Some(mut gpu), Some(exposure)) = (gpu, exposure) else { return };
    let gpu = &mut *gpu;
    // Here and not in `extract`, which holds up both threads.
    if gpu.active && gpu.wanted != gpu.written {
        queue.write_buffer(&gpu.params, 0, &gpu.wanted);
        gpu.written.clone_from(&gpu.wanted);
    }
    let (true, Some(targets), Some(view_uniform)) = (gpu.active, &gpu.targets, view_uniforms.uniforms.binding()) else { return };
    let Some((entity, depth)) = views.iter().find_map(|(e, t)| Some((e, t.depth_only_view()?))) else { return };
    let terrain = gpu.terrain.as_ref().and_then(|t| Some((&images.get(&t.heights)?.texture_view, &buffers.get(&t.params)?.buffer)));
    let (heights, terrain_params) = terrain.unwrap_or((&gpu.blank_heights, &gpu.blank_terrain));
    let layout = cache.get_bind_group_layout(&gpu.layout);
    let group = |out: &TextureView, read: &TextureView| {
        device.create_bind_group(
            "sky_visibility",
            &layout,
            &BindGroupEntries::sequential((
                view_uniform.clone(),
                gpu.params.as_entire_binding(),
                depth,
                exposure.current_view(),
                exposure.far_view(),
                heights,
                terrain_params.as_entire_binding(),
                out,
                read,
                exposure.undersides(),
            )),
        )
    };
    gpu.ready = Some((entity, group(&targets.marched, &gpu.blank), group(&targets.blurred, &targets.marched)));
}

fn pass(
    view: ViewQuery<(Entity, &ExtractedCamera, Option<&MainPassResolutionOverride>, &ViewUniformOffset), With<SurfaceWeatherView>>,
    gpu: Option<Res<SkyGpu>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (entity, camera, main_size, offset) = view.into_inner();
    let Some(gpu) = gpu else { return };
    let Some((_, march_group, blur_group)) = gpu.ready.as_ref().filter(|r| r.0 == entity) else { return };
    let (Some(march), Some(blur), Some(size)) = (
        cache.get_compute_pipeline(gpu.march),
        cache.get_compute_pipeline(gpu.blur),
        main_size.map(|s| **s).or(camera.physical_viewport_size),
    ) else {
        return;
    };
    let groups = (size + gpu.divisor - 1) / gpu.divisor;
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "sky_visibility");
    for (label, pipeline, group) in [("sky_visibility_march", march, march_group), ("sky_visibility_blur", blur, blur_group)] {
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some(label), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[offset.offset]);
        pass.dispatch_workgroups(groups.x.div_ceil(8), groups.y.div_ceil(8), 1);
    }
    span.end(ctx.command_encoder());
}

/// The tunables and the main-world side; the passes when there is a renderer.
pub(crate) fn build(app: &mut App) {
    use SkyVisibilitySettings as S;
    app.init_resource::<S>()
        .init_resource::<SkyVisibilityWanted>()
        .add_systems(PostUpdate, update.in_set(SurfaceSystems).before(crate::shelter::update_shelter));
    let _ = app.add_tunable(&SKY_ENABLED).bind_resource(|s: &mut S, v| s.on = v);
    let _ = app.add_tunable(&SKY_STRENGTH).bind_resource(|s: &mut S, v| s.strength = v);
    let _ = app.add_tunable(&SKY_FLOOR).bind_resource(|s: &mut S, v| s.floor = v);
    let _ = app.add_tunable(&SKY_LEAF_PASS).bind_resource(|s: &mut S, v| s.leaf_pass = v);
    let _ = app.add_tunable(&SKY_DIRECTIONS).bind_resource(|s: &mut S, v| s.directions = v);
    let _ = app.add_tunable(&SKY_STEPS).bind_resource(|s: &mut S, v| s.steps = v);
    let _ = app.add_tunable(&SKY_FIRST_STEP_M).bind_resource(|s: &mut S, v| s.first_step_m = v);
    let _ = app.add_tunable(&SKY_REACH_M).bind_resource(|s: &mut S, v| s.reach_m = v);
    let _ = app.add_tunable(&SKY_DIVISOR).bind_resource(|s: &mut S, v| s.divisor = v);
    let _ = app.add_tunable(&SKY_NEAR_SHARE).bind_resource(|s: &mut S, v| s.near_share = v);
    let _ = app.add_tunable(&SKY_TERRAIN_FIRST_M).bind_resource(|s: &mut S, v| s.terrain_first_m = v);
    let _ = app.add_tunable(&SKY_LIFT_TEXELS).bind_resource(|s: &mut S, v| s.lift_texels = v);
    let _ = app.add_tunable(&SKY_BLUR_TOLERANCE).bind_resource(|s: &mut S, v| s.blur_tolerance = v);
    let _ = app.add_tunable(&SKY_WALL_STEP_M).bind_resource(|s: &mut S, v| s.wall_step_m = v);
    let _ = app.add_tunable(&SKY_WALL_SAMPLES).bind_resource(|s: &mut S, v| s.wall_samples = v);
    app.add_feature_switch(&SKY_SWITCH);
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    embedded_asset!(app, "sky_visibility.wesl");
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<SkyGpu>)
        .add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups))
        .add_systems(Core3d, pass.after(Core3dSystems::Prepass).before(Core3dSystems::MainPass));
}
