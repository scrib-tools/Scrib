//! Render world: pipelines, per-view textures and bind groups, and the
//! Core3d passes (shadow map before the main pass; trace + resolve after
//! the opaque and the transmissive (water) pass; composite after Bevy's `render_sky`,
//! before transparents).

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::App;
use bevy_asset::{load_embedded_asset, AssetId, Handle};
use bevy_camera::{MainPassResolutionOverride, Viewport};
use bevy_core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d};
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_core_pipeline::FullscreenShader;

use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{IntoSystemSet, SystemSet};
use bevy_image::Image;
use bevy_math::{DVec2, IVec2, Mat4, UVec2, Vec2, Vec3, Vec4};
use bevy_pbr::resources::{AtmosphereSampler, AtmosphereTextures, AtmosphereTransform, AtmosphereTransforms, AtmosphereTransformsOffset, GpuAtmosphere};
use bevy_pbr::{main_transmissive_pass_3d, ExtractedAtmosphere, GpuAtmosphereSettings, GpuLights, GpuScatteringMedium, LightMeta, ScatteringMediumSampler, ShadowSamplers, ViewLightsUniformOffset, ViewShadowBindings};
use bevy_render::camera::{ExtractedCamera, TemporalJitter};
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::extract_component::{ComponentUniforms, DynamicUniformIndex};
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::{sampler, texture_2d, texture_2d_array, texture_2d_multisampled, texture_3d, texture_storage_3d, uniform_buffer};
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindingResource, BlendComponent, BlendFactor, BlendOperation, BlendState,
    CachedComputePipelineId, CachedRenderPipelineId, ColorTargetState, ComputePassDescriptor, ComputePipelineDescriptor, StorageTextureAccess, ColorWrites, FilterMode, FragmentState, LoadOp, MultisampleState, Operations, PipelineCache,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages,
    ShaderType, StoreOp, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::texture::{CachedTexture, GpuImage, TextureCache};
use bevy_render::view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy_render::sync_world::RenderEntity;
use sf_render_order_bevy::PassStage;
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::Shader;

use crate::env_clouds::{EnvLayer, EnvLayers};
use crate::{CloudCamera, CloudFrame};

pub(crate) fn build(app: &mut App) {
    crate::weather_map::build(app);
    crate::fog_map::build(app);
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<CloudHistory>()
        .init_resource::<CloudPipelineIds>()
        .init_resource::<FroxelPipelineIds>()
        .init_resource::<MediaPipelineId>()
        .init_resource::<CloudFrame>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<CloudPipelines>)
        .add_systems(Render, (queue_pipelines.in_set(RenderSystems::Queue), prepare_views.in_set(RenderSystems::PrepareBindGroups)))
        .add_systems(
            Core3d,
            (
                crate::weather_map::map_pass.after(Core3dSystems::Prepass).before(shadow_pass),
                // Before the froxels, the composite, the media pass and the sun visibility that read it.
                crate::fog_map::valley_pass.after(crate::weather_map::map_pass).before(Core3dSystems::MainPass),
                shadow_pass.after(Core3dSystems::Prepass).before(Core3dSystems::MainPass),
                // After the water (transmissive pass): the march and the composite stop at its depth (W-ORDER).
                trace_pass.after(main_opaque_pass_3d).after(main_transmissive_pass_3d).before(main_transparent_pass_3d),
                // After the cloud resolve and the sun visibility it reads (BG-16, BG-293).
                media_pass.after(trace_pass).after(crate::sun_visibility::sun_visibility_pass).before(main_transparent_pass_3d),
            ),
        );
}

/// Adds the composite ([`PassStage::Clouds`]) after everything that runs between
/// the opaque and the transparent pass, which includes Bevy's `render_sky`
/// (render-order.md RO-8).
pub(crate) fn finish(app: &mut App) {
    let mine = [trace_pass.into_system_set().intern(), shadow_pass.into_system_set().intern()];
    sf_render_order_bevy::add_pass(app, PassStage::Clouds, composite_pass.into_system_set().intern(), &mine, composite_pass.after(trace_pass).after(crate::shafts::shafts_pass).after(crate::sun_visibility::sun_visibility_pass));
    // The light shaft bloom (aerial-shadow.md "S3b"): reads the composited scene colour (clouds
    // block the rays, gaps make them) and adds the rays back, in the same stage after the
    // composite: after `render_sky`, the night sky and everything else before the transparents,
    // before the medium (underwater) pass and Bevy's post-processing.
    let bloom = crate::shafts::bloom_pass;
    sf_render_order_bevy::add_pass(app, PassStage::Clouds, bloom.into_system_set().intern(), &mine, bloom.after(composite_pass));
}

// -- uniform -------------------------------------------------------------------

/// GPU layout of `Clouds` in `cloud_common.wesl` (field order is the layout).
#[derive(Clone, Copy, ShaderType)]
pub(crate) struct CloudUniform {
    planet_center: Vec3,
    inner_radius: f32,
    ground_albedo: Vec3,
    base: f32,
    wind_step: Vec3,
    thickness: f32,
    origin_shift: Vec3,
    weather_tile: f32,
    weather_off: Vec2,
    shape_off: Vec2,
    detail_off: Vec2,
    shape_tile: f32,
    detail_tile: f32,
    coverage: f32,
    cloud_type: f32,
    density: f32,
    wetness: f32,
    storm: f32,
    erosion: f32,
    extinction: f32,
    ambient: f32,
    ground_bounce: f32,
    powder: f32,
    phase_g: f32,
    ms_falloff: f32,
    far: f32,
    shadow_strength: f32,
    shadow_mean: f32,
    min_steps: u32,
    max_steps: u32,
    light_steps: u32,
    ms_octaves: u32,
    frame: u32,
    checkerboard: u32,
    history_valid: u32,
    shadow_steps: u32,
    full_size: Vec2,
    half_size: Vec2,
    trace_size: Vec2,
    shadow_center: Vec3,
    shadow_x: Vec3,
    shadow_y: Vec3,
    light_dir: Vec3,
    prev_clip_from_world: Mat4,
    weather2_off: Vec2,
    cirrus_off: Vec2,
    cirrus_tile: f32,
    cirrus: f32,
    cirrus_height: f32,
    cirrus_depth: f32,
    rise: f32,
    shadow_camera: Vec3,
    fog: FogUniform,
    /// 1: the clouds draw; 0: the node runs for the fog alone.
    clouds_on: u32,
    /// World weather map (WE4b): 0 off (uniform weather), 1 per sample
    /// (High/Ultra), 2 per ray (3 lookups along the in-layer segment).
    map_on: u32,
    map_size: f32,
    map_inv_texel: f32,
    /// Window-relative texel coordinate of the origin-relative zero.
    map_offset: Vec2,
    /// Storage texel of the window's minimum corner (window mod size).
    map_wrap: Vec2,
    /// The envelope shell the trace and shadow map march: the uniform layer,
    /// grown to the map's lowest base and highest top (`WE4b`).
    shell_base: f32,
    shell_thickness: f32,
    /// Most cirrus anywhere (the map's layer C gives the local cover).
    cirrus_max: f32,
    /// 1: in the cloud colour (the old path), 2: in its own volume (`far_weather_march.wesl`).
    /// March the distant precipitation shafts and far fog by location
    /// (WE4d): the map is sampled per sample (High/Ultra) and some climate
    /// precipitates or has other fog than another.
    far_weather: u32,
    /// The history's accumulation (`sf_atmos::CloudTemporal`, WE-10 fix 1): fresh-sample
    /// weight, variance-clip γ (0: min/max clamp), 1: blue-noise march jitter.
    history_weight: f32,
    clip_gamma: f32,
    blue_noise: u32,
    /// 1: stable silhouette history (S1, `CloudEdgeStable`): block-footprint depth window, the
    /// same-population neighbour mean on a population mismatch, a filtered cloud distance.
    stable_edges: u32,
    /// 1: the clouds up to each texel's nearest surface too (`CloudNearEdges`), never with the far weather in the
    /// cloud colour (the near march holds none) or without the (distance, bank) pairs its depth is read from.
    near_edges: u32,
    /// 1: the composite splits the fog at the cloud's depth and the trace composes the far
    /// weather by distance (WE12-FIX, `FogCloudSplit`); 0: the old order.
    cloud_fog: u32,
    /// The far storm's shape (CW-1, `sf_atmos::StormShape`): 1 on (`--off stormshape`: 0, the
    /// `WE4d` far weather), the edge width and noise amplitude (m, fitted inside the band), the
    /// rain left at sea level, and the map's border band (m).
    storm_shape: u32,
    storm_edge_m: f32,
    storm_edge_noise_m: f32,
    storm_ground: f32,
    storm_band_m: f32,
    glows: [Vec4; 4],
    glow_reach: Vec4,
    /// 1: the storm cloud shape (S3, `CumulonimbusShape`); 0 (`--off cbshape`): the old profile.
    cb_shape: u32,
    /// Cloud density v2 (CL-2, `sf_atmos::density2`): 1 runs the cloudscape density on calm
    /// samples; its tiles (m), wrapped offsets, the wind direction (lean) and knobs.
    noise_v2: u32,
    shape2_tile: f32,
    mid_tile: f32,
    fine_tile: f32,
    shape2_off: Vec2,
    mid_off: Vec2,
    fine_off: Vec2,
    curl_off: Vec2,
    wind_dir: Vec2,
    octave_weights: Vec3,
    sharpness: f32,
    mid_off_y: f32,
    mid_amount: f32,
    fine_amount: f32,
    detail_erosion: f32,
    lean_m: f32,
    top_narrow: f32,
    curl_tile: f32,
    curl_m: f32,
    shadow_softness: f32,
    shadow2_steps: u32,
    /// The footprint LOD (CL-3, `sf_atmos::density2::footprint_lods`): per-texture offsets and base.
    lod_offsets: Vec3,
    lod_base: f32,
    /// The v2 lighting (CL-4/5, `sf_atmos::Light2`).
    light2_steps: u32,
    light2_eroded: u32,
    light_step0: f32,
    crease: f32,
    ambient_scale: f32,
    ambient_bottom: f32,
    powder_depth: f32,
    silver_strong: u32,
    g_fwd: f32,
    g_back: f32,
    fwd_weight: f32,
    /// The v2 weather field's offset and tile (cloudscape `cloudWeather`).
    field_off: Vec2,
    field_tile: f32,
    /// cloudscape `uSunBright`, its step count, the light LOD switch (1 = ours).
    sun_scale: f32,
    march_steps: u32,
    light_lod: u32,
    /// This frame's exposure over the one the colour history was stored at (`StoredExposure`).
    history_exposure: f32,
    deck_sun: f32,
    /// The genus table (CL-7, `sf_atmos::GenusTable`): profile knots; sharpness, wispiness, erosion, top narrowing; variety.
    genus_profile: [Vec4; GENUS_ENTRIES],
    genus_mult: [Vec4; GENUS_ENTRIES],
    genus_extra: [Vec4; GENUS_ENTRIES],
    /// 1: Catmull-Rom colour history where the 4x4 taps share the population (`CloudTemporal::cubic_history`).
    history_cubic: u32,
    /// The sculpted forms (`sf_atmos::forms`): atlas slots (0: off), cells per weather field tile, coverage to cells.
    form_slots: u32,
    form_cells: u32,
    form_fill: f32,
    /// The sun on the forms, x the deck's (`sf_atmos::forms::form_sun`).
    form_sun: f32,
    /// The forms the weather brings itself: `DrawnOwnForms::uniform`.
    form_own: Vec4,
    form_own_look: Vec4,
    /// The cube face `cloud_env.wesl` marches.
    env_face: u32,
}

impl CloudUniform {
    /// The same clouds marched into a cube face of `size` pixels with `steps` samples a ray (`env_clouds`).
    #[allow(clippy::cast_precision_loss)]
    fn for_env(self, face: u32, size: u32, steps: u32, shape: &sf_atmos::Shape2) -> Self {
        Self {
            env_face: face,
            half_size: Vec2::splat(size as f32),
            // A face spans 90 degrees.
            lod_base: sf_atmos::density2::lod_base(2.0 / size.max(1) as f32, shape),
            min_steps: self.min_steps.min(steps),
            max_steps: steps,
            march_steps: steps,
            ..self
        }
    }
}

/// Entries of the genus table.
const GENUS_ENTRIES: usize = sf_atmos::GENUS_STEPS + 1;

/// GPU layout of `Fog` in `fog.wesl` (weather.md "Fog", F2).
#[derive(Clone, Copy, Default, ShaderType)]
pub(crate) struct FogUniform {
    albedo: Vec3,
    phase_g: f32,
    height_density: f32,
    height_falloff: f32,
    height_base: f32,
    bank_density: f32,
    bank_falloff: f32,
    bank_base: f32,
    bank_coverage: f32,
    bank_sharpness: f32,
    bank_off: Vec2,
    detail_off: Vec2,
    warp_off: Vec2,
    bank_tile: f32,
    detail_tile: f32,
    warp_tile: f32,
    warp_amount: f32,
    ambient: f32,
    far: f32,
    sky_distance: f32,
    steps: u32,
    /// 1: fog draws (0: every fog term is skipped).
    enabled: u32,
    /// The view's ambient radiance the fog adds to its sky fill (`CloudFrame::fog_ambient`).
    view_ambient: Vec3,
    /// 1: the bank modulation is depth-aware (`FogBankEdges`, FOG-BANK): `dist` G and A hold
    /// (distance, bank) pairs at the window's furthest and nearest depth (`sf_atmos::bank_edges`).
    /// Fills `view_ambient`'s padding: the layout doesn't grow.
    bank_edges: u32,
    /// The height layer's precipitation share and 1 / its reach (1/m), local to the camera (`sf_atmos::FogLocal`, WE-23).
    local_share: f32,
    local_reach_inv: f32,
    /// The valley fog's map and reach (`fog_map::FogMapGpu::place`); w 0: none.
    valley: Vec4,
}

impl FogUniform {
    pub(crate) fn new(fog: Option<&sf_atmos::FogSettings>, offsets: &sf_atmos::FogOffsets, view_ambient: Vec3, steps: u32, bank_edges: bool, valley: Vec4) -> Self {
        // Without fog the flag still says the pairs are stored: the clouds read the nearest depth from them.
        let Some(f) = fog else { return Self { bank_edges: u32::from(bank_edges), ..Self::default() } };
        Self {
            albedo: f.albedo,
            phase_g: f.phase_g,
            height_density: f.height.density,
            height_falloff: f.height.falloff.max(1e-3),
            height_base: f.height.base,
            bank_density: f.banks.layer.density,
            bank_falloff: f.banks.layer.falloff.max(1e-3),
            bank_base: f.banks.layer.base,
            bank_coverage: f.banks.coverage,
            bank_sharpness: f.banks.sharpness,
            bank_off: offsets.bank,
            detail_off: offsets.detail,
            warp_off: offsets.warp,
            bank_tile: f.banks.tile,
            detail_tile: f.banks.detail_tile,
            warp_tile: f.banks.warp_tile,
            warp_amount: f.banks.warp_amount,
            ambient: f.ambient,
            far: f.far,
            sky_distance: f.sky_distance,
            steps,
            enabled: 1,
            view_ambient,
            bank_edges: u32::from(bank_edges),
            local_share: f.local.gpu().0,
            local_reach_inv: f.local.gpu().1,
            valley,
        }
    }
}

/// GPU layout of `FogLight` in `froxel_common.wesl`.
#[derive(Clone, Copy, Default, ShaderType)]
struct FogLightGpu {
    position_range: Vec4,
    color: Vec4,
}

/// GPU layout of `Froxels` in `froxel_common.wesl` (field order is the layout).
#[derive(Clone, Copy, Default, ShaderType)]
pub(crate) struct FroxelUniform {
    world_from_clip: Mat4,
    prev_clip_from_world: Mat4,
    camera: Vec3,
    exposure: f32,
    prev_camera: Vec3,
    near: f32,
    forward: Vec3,
    far: f32,
    origin_shift: Vec3,
    history: f32,
    size: Vec3,
    frame: u32,
    planet_center: Vec3,
    inner_radius: f32,
    shadow_center: Vec3,
    cloud_shadow: u32,
    shadow_x: Vec3,
    history_valid: u32,
    shadow_y: Vec3,
    n_lights: u32,
    far_map: Vec4,
    jitter: Vec3,
    enabled: u32,
    shadow_light: Vec3,
    /// Bit 0: `FroxelJitter::PerFroxel` (per-froxel rotation, history at the froxel centre);
    /// bit 1: `FroxelSettings::clamp` (history clipped to the neighbourhood, FOG-CLAMP).
    flags: u32,
    /// The far-shadow rule (`FarShadowShape`): penumbra per m, penumbra floor, bias, bias per m.
    far_vis: Vec4,
    /// Where the far shadow fades to lit (fraction of the map's half extent).
    far_fade: f32,
    /// This frame's `exposure` over the one the history volume was stored at (`StoredExposure`). Fills
    /// `far_fade`'s padding: the layout doesn't grow.
    history_exposure: f32,
    fog: FogUniform,
    lights: [FogLightGpu; sf_atmos::MAX_FOG_LIGHTS],
}

// -- pipelines -----------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Pass {
    Shadow,
    Trace,
    Resolve,
    Composite,
    FogLight,
    /// The v2 clouds' ambient irradiance (CL-4, `cloud_irradiance.wesl`): one sky direction per texel.
    Irradiance,
    /// Its sum into the 2×1 texture the trace reads (`cloud_irradiance_sum.wesl`).
    IrradianceSum,
    /// The clouds of the environment map, a cube face (`cloud_env.wesl`).
    Env,
}

#[derive(Resource)]
struct CloudPipelines {
    atmosphere: BindGroupLayoutDescriptor,
    atmosphere_msaa: BindGroupLayoutDescriptor,
    density: BindGroupLayoutDescriptor,
    resolve: BindGroupLayoutDescriptor,
    composite: BindGroupLayoutDescriptor,
    fog_light: BindGroupLayoutDescriptor,
    irradiance_sum: BindGroupLayoutDescriptor,
    fullscreen: FullscreenShader,
    shaders: [Handle<Shader>; 8],
    froxel_inject: BindGroupLayoutDescriptor,
    froxel_integrate: BindGroupLayoutDescriptor,
    froxel_shaders: [Handle<Shader>; 2],
    /// Group 0 of the translucent media pass: [`atmosphere_layout`] for compute, without the depth.
    atmosphere_compute: BindGroupLayoutDescriptor,
    /// Group 1 of the translucent media pass (`translucent_media.wesl`).
    media: BindGroupLayoutDescriptor,
    media_shader: Handle<Shader>,
    /// Group 2 of the far weather's march (`far_weather_march.wesl`); groups 0 and 1 are `atmosphere_compute` and `density`.
    far: BindGroupLayoutDescriptor,
    far_shader: Handle<Shader>,
    noise_sampler: Sampler,
    linear_sampler: Sampler,
    /// The media pass's scene depth while the view's is multisampled (never read then).
    no_depth: bevy_render::render_resource::TextureView,
    /// The composite's key aerial LUT while the view has none ([`aerial_key_none`]).
    aerial_key_none: bevy_render::render_resource::TextureView,
}

/// f16 bits of −30.0: the aerial LUTs store `ln(light)`, so this texel reads as `e^−30` ≈ 0.
// tunables: const (format: an f16 bit pattern)
pub(crate) const LN_NO_LIGHT_F16: u16 = 0xCF80;

/// A 1×1×1 key aerial LUT that holds no light, bound by the composite when the view has no key LUT
/// (`AtmosphereTextures::aerial_view_key_lut` is `None` while the vendored light shafts are off):
/// the cloud-front mask then takes nothing even if its switch is on.
fn aerial_key_none(device: &RenderDevice, queue: &RenderQueue) -> bevy_render::render_resource::TextureView {
    let texel = [LN_NO_LIGHT_F16, LN_NO_LIGHT_F16, LN_NO_LIGHT_F16, 0].map(u16::to_le_bytes).concat();
    let texture = device.create_texture_with_data(
        queue,
        &TextureDescriptor {
            label: Some("clouds_aerial_key_none"),
            size: bevy_render::render_resource::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D3,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        bevy_render::render_resource::TextureDataOrder::LayerMajor,
        &texel,
    );
    texture.create_view(&bevy_render::render_resource::TextureViewDescriptor::default())
}

pub(crate) fn atmosphere_layout(label: &'static str, msaa: bool) -> BindGroupLayoutDescriptor {
    let depth = if msaa { texture_2d_multisampled(TextureSampleType::Depth) } else { texture_2d(TextureSampleType::Depth) };
    BindGroupLayoutDescriptor::new(
        label,
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::FRAGMENT,
            (
                (0, uniform_buffer::<GpuAtmosphere>(true)),
                (1, uniform_buffer::<GpuAtmosphereSettings>(true)),
                (2, uniform_buffer::<AtmosphereTransform>(true)),
                (3, uniform_buffer::<ViewUniform>(true)),
                (4, uniform_buffer::<GpuLights>(true)),
                (5, texture_2d(TextureSampleType::default())),
                (6, texture_2d(TextureSampleType::default())),
                (7, sampler(SamplerBindingType::Filtering)),
                (8, texture_2d(TextureSampleType::default())),
                (9, texture_2d(TextureSampleType::default())),
                (10, texture_2d(TextureSampleType::default())),
                (11, texture_3d(TextureSampleType::default())),
                (12, sampler(SamplerBindingType::Filtering)),
                (13, depth),
            ),
        ),
    )
}

/// [`atmosphere_layout`] for a compute pass that reads no depth (bindings 0..12, the same
/// resources): the translucent media pass's group 0.
fn atmosphere_compute_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "atmos_translucent_media_atmosphere",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::COMPUTE,
            (
                (0, uniform_buffer::<GpuAtmosphere>(true)),
                (1, uniform_buffer::<GpuAtmosphereSettings>(true)),
                (2, uniform_buffer::<AtmosphereTransform>(true)),
                (3, uniform_buffer::<ViewUniform>(true)),
                (4, uniform_buffer::<GpuLights>(true)),
                (5, texture_2d(TextureSampleType::default())),
                (6, texture_2d(TextureSampleType::default())),
                (7, sampler(SamplerBindingType::Filtering)),
                (8, texture_2d(TextureSampleType::default())),
                (9, texture_2d(TextureSampleType::default())),
                (10, texture_2d(TextureSampleType::default())),
                (11, texture_3d(TextureSampleType::default())),
                (12, sampler(SamplerBindingType::Filtering)),
            ),
        ),
    )
}

/// GPU layout of `Media` in `translucent_media.wesl` (field order is the layout): the media
/// volume's slicing (`sf_atmos::translucent::TranslucentGrid::params`) and the far-media switch.
#[derive(Clone, Copy, Default, ShaderType)]
pub(crate) struct MediaUniform {
    pub near: f32,
    pub reach: f32,
    pub slices: f32,
    pub far_media: u32,
    /// 1: the cloud resolve runs this frame (its pipelines are built).
    pub clouds: u32,
    pub clouds_far: f32,
    pub cloud_fog: u32,
    /// The far weather volume's reach, m (0: none this frame).
    pub far_reach: f32,
    /// The scene depth's rendered size, px ([`crate::TranslucentMedia::depth_cut`]; 0: every slice is written).
    pub depth_width: f32,
    pub depth_height: f32,
}

impl FromWorld for CloudPipelines {
    #[allow(clippy::too_many_lines)] // one layout per pass, declarative
    fn from_world(world: &mut World) -> Self {
        let unfiltered = TextureSampleType::Float { filterable: false };
        let device = world.resource::<RenderDevice>();
        let linear = |address| SamplerDescriptor {
            label: Some("clouds"),
            address_mode_u: address,
            address_mode_v: address,
            address_mode_w: address,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..SamplerDescriptor::default()
        };
        // Trilinear: the v2 noise's footprint mips (CL-3) blend between levels; every v1 fetch is
        // at level 0 of single-level images, so it reads the same.
        let noise_sampler = device.create_sampler(&SamplerDescriptor {
            mipmap_filter: bevy_render::render_resource::MipmapFilterMode::Linear,
            ..linear(bevy_render::render_resource::AddressMode::Repeat)
        });
        let linear_sampler = device.create_sampler(&linear(bevy_render::render_resource::AddressMode::ClampToEdge));
        let aerial_key_none = aerial_key_none(device, world.resource::<RenderQueue>());
        Self {
            atmosphere: atmosphere_layout("clouds_atmosphere", false),
            atmosphere_msaa: atmosphere_layout("clouds_atmosphere_msaa", true),
            density: BindGroupLayoutDescriptor::new(
                "clouds_density",
                &BindGroupLayoutEntries::sequential(
                    // The far weather's march reads it in a compute pass.
                    ShaderStages::FRAGMENT | ShaderStages::COMPUTE,
                    (
                        uniform_buffer::<CloudUniform>(false),
                        texture_3d(TextureSampleType::default()),
                        texture_3d(TextureSampleType::default()),
                        texture_2d(TextureSampleType::default()),
                        sampler(SamplerBindingType::Filtering),
                        // The world weather map (WE4b), layers A, B, C.
                        texture_2d_array(TextureSampleType::default()),
                        // Spatio-temporal blue noise for the march jitter (WE-10 fix 1).
                        texture_2d_array(TextureSampleType::default()),
                        // The cloudscape curl (CL-2b); the weather noise stands in while v2 is off.
                        texture_2d(TextureSampleType::default()),
                        // The v2 ambient irradiance (CL-4, 2×1, written by `Pass::Irradiance`).
                        texture_2d(unfiltered),
                        // The v2 weather field (cloudscape `FS_WEATHER`); the weather noise stands in while v2 is off.
                        texture_2d(TextureSampleType::default()),
                        // The sculpted forms' atlas; the shape noise stands in while they are off.
                        texture_3d(TextureSampleType::default()),
                    ),
                ),
            ),
            resolve: BindGroupLayoutDescriptor::new(
                "clouds_resolve",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::FRAGMENT,
                    (
                        uniform_buffer::<CloudUniform>(false),
                        texture_2d(TextureSampleType::default()),
                        texture_2d(unfiltered),
                        texture_2d(TextureSampleType::default()),
                        texture_2d(unfiltered),
                        sampler(SamplerBindingType::Filtering),
                        // The clouds up to the nearest surface: this frame's and the history's.
                        texture_2d(unfiltered),
                        texture_2d(unfiltered),
                    ),
                ),
            ),
            composite: BindGroupLayoutDescriptor::new(
                "clouds_composite",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::FRAGMENT,
                    (
                        uniform_buffer::<CloudUniform>(false),
                        texture_2d(unfiltered),
                        texture_2d(unfiltered),
                        texture_2d(unfiltered),
                        uniform_buffer::<FroxelUniform>(false),
                        texture_3d(TextureSampleType::default()),
                        sampler(SamplerBindingType::Filtering),
                        // The light shaft occlusion (`shafts.rs`): its uniform and blurred mask.
                        uniform_buffer::<bevy_pbr::GpuAtmosphereLightShafts>(false),
                        texture_2d(TextureSampleType::default()),
                        // The sun-visibility pass (`sun_visibility.rs`): its switch and result.
                        uniform_buffer::<crate::sun_visibility::SunVisUseUniform>(false),
                        texture_2d(TextureSampleType::default()),
                        // Sky shafts on cloud pixels: the key aerial LUT (vendored LSO) or a stand-in.
                        texture_3d(TextureSampleType::default()),
                        // The far weather's volume.
                        texture_3d(TextureSampleType::default()),
                        // The clouds up to each texel's nearest surface.
                        texture_2d(unfiltered),
                        // The valley fog's optical depth.
                        texture_3d(TextureSampleType::default()),
                    ),
                ),
            ),
            fog_light: BindGroupLayoutDescriptor::new(
                "clouds_fog_light",
                &BindGroupLayoutEntries::single(ShaderStages::FRAGMENT, uniform_buffer::<CloudUniform>(false)),
            ),
            irradiance_sum: BindGroupLayoutDescriptor::new(
                "clouds_irradiance_sum",
                &BindGroupLayoutEntries::single(ShaderStages::FRAGMENT, texture_2d(unfiltered)),
            ),
            froxel_inject: BindGroupLayoutDescriptor::new(
                "atmos_froxel_inject",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::COMPUTE,
                    (
                        uniform_buffer::<FroxelUniform>(false),
                        uniform_buffer::<GpuLights>(true),
                        texture_2d(unfiltered),
                        texture_2d(TextureSampleType::default()),
                        sampler(SamplerBindingType::Filtering),
                        texture_2d(TextureSampleType::default()),
                        texture_2d(TextureSampleType::default()),
                        sampler(SamplerBindingType::Filtering),
                        texture_2d_array(TextureSampleType::Depth),
                        sampler(SamplerBindingType::Comparison),
                        texture_3d(TextureSampleType::default()),
                        texture_storage_3d(FROXEL, StorageTextureAccess::WriteOnly),
                        // The valley fog's map.
                        texture_2d(TextureSampleType::default()),
                    ),
                ),
            ),
            froxel_integrate: BindGroupLayoutDescriptor::new(
                "atmos_froxel_integrate",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::COMPUTE,
                    (uniform_buffer::<FroxelUniform>(false), texture_3d(unfiltered), texture_storage_3d(FROXEL, StorageTextureAccess::WriteOnly)),
                ),
            ),
            froxel_shaders: [load_embedded_asset!(world, "shaders/froxel_inject.wesl"), load_embedded_asset!(world, "shaders/froxel_integrate.wesl")],
            atmosphere_compute: atmosphere_compute_layout(),
            media: BindGroupLayoutDescriptor::new(
                "atmos_translucent_media",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::COMPUTE,
                    (
                        uniform_buffer::<FroxelUniform>(false),
                        texture_3d(TextureSampleType::default()),
                        sampler(SamplerBindingType::Filtering),
                        texture_2d(unfiltered),
                        uniform_buffer::<MediaUniform>(false),
                        texture_storage_3d(FROXEL, StorageTextureAccess::WriteOnly),
                        // The resolved clouds, the bank noise, the sun visibility, the key aerial LUT.
                        texture_2d(unfiltered),
                        texture_2d(unfiltered),
                        texture_2d(TextureSampleType::default()),
                        sampler(SamplerBindingType::Filtering),
                        uniform_buffer::<crate::sun_visibility::SunVisUseUniform>(false),
                        texture_2d(TextureSampleType::default()),
                        texture_3d(TextureSampleType::default()),
                        texture_3d(TextureSampleType::default()),
                        // The valley fog's optical depth.
                        texture_3d(TextureSampleType::default()),
                        // The scene depth.
                        texture_2d(TextureSampleType::Depth),
                    ),
                ),
            ),
            media_shader: load_embedded_asset!(world, "shaders/translucent_media.wesl"),
            far: BindGroupLayoutDescriptor::new(
                "atmos_far_weather",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::COMPUTE,
                    (texture_storage_3d(FROXEL, StorageTextureAccess::WriteOnly), texture_3d(TextureSampleType::default())),
                ),
            ),
            far_shader: load_embedded_asset!(world, "shaders/far_weather_march.wesl"),
            fullscreen: world.resource::<FullscreenShader>().clone(),
            shaders: [
                load_embedded_asset!(world, "shaders/cloud_shadow.wesl"),
                load_embedded_asset!(world, "shaders/cloud_trace.wesl"),
                load_embedded_asset!(world, "shaders/cloud_resolve.wesl"),
                load_embedded_asset!(world, "shaders/cloud_composite.wesl"),
                load_embedded_asset!(world, "shaders/fog_light.wesl"),
                load_embedded_asset!(world, "shaders/cloud_irradiance.wesl"),
                load_embedded_asset!(world, "shaders/cloud_irradiance_sum.wesl"),
                load_embedded_asset!(world, "shaders/cloud_env.wesl"),
            ],
            noise_sampler,
            no_depth: device
                .create_texture(&TextureDescriptor {
                    label: Some("atmos_media_no_depth"),
                    size: bevy_render::render_resource::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: TextureFormat::Depth32Float,
                    usage: TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&bevy_render::render_resource::TextureViewDescriptor::default()),
            linear_sampler,
            aerial_key_none,
        }
    }
}

pub(crate) const HDR: TextureFormat = TextureFormat::Rgba16Float;
/// Froxel volumes (weather.md: RGBA16F scattering/extinction, and the integrated light/transmittance).
const FROXEL: TextureFormat = TextureFormat::Rgba16Float;
/// The fog light texture (`fog_light.wesl`): the sky fill, the key
/// light's colour and direction. 32-bit: the sun's illuminance overflows f16.
const FOG_LIGHT_TEXELS: u32 = 3;
const FOG_LIGHT: TextureFormat = TextureFormat::Rgba32Float;
/// The translucent media pass's workgroup side (`translucent_media.wesl`, 8×8×1: one texel each).
// tunables: const (layout: the shader's workgroup size)
pub(crate) const MEDIA_GROUP: u32 = 8;
/// Bank-march samples per traced pixel (weather.md: the far fog, 16 steps).
pub(crate) const FOG_STEPS: u32 = 16;
/// R: cloud distance; G: the bank modulation of the fog (`fog.wesl`); B: the
/// cut depth, the scene distance that stopped the march, or `far` for an
/// "open" texel that saw sky (weather.md "Clouds", Rendering 4-5;
/// research/clouds-upsampling.md). A: spare.
const DIST: TextureFormat = TextureFormat::Rgba32Float;

impl CloudPipelines {
    fn descriptor(&self, pass: Pass, samples: u32) -> RenderPipelineDescriptor {
        let atmosphere = if samples > 1 { self.atmosphere_msaa.clone() } else { self.atmosphere.clone() };
        let mut shader_defs = Vec::new();
        if samples > 1 {
            shader_defs.push("MULTISAMPLED".into());
        }
        let target = |format| Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL });
        let (layout, entry, targets, sample_count, shader) = match pass {
            Pass::Shadow => (vec![atmosphere, self.density.clone()], "shadow", vec![target(TextureFormat::R8Unorm)], 1, &self.shaders[0]),
            Pass::Trace => (vec![atmosphere, self.density.clone()], "trace", vec![target(HDR), target(DIST), target(HDR)], 1, &self.shaders[1]),
            Pass::Resolve => (vec![atmosphere, self.resolve.clone()], "resolve", vec![target(HDR), target(DIST), target(HDR)], 1, &self.shaders[2]),
            Pass::FogLight => (vec![atmosphere, self.fog_light.clone()], "fog_light", vec![target(FOG_LIGHT)], 1, &self.shaders[4]),
            Pass::Irradiance => (vec![atmosphere, self.fog_light.clone()], "irradiance", vec![target(FOG_LIGHT)], 1, &self.shaders[5]),
            Pass::IrradianceSum => (vec![atmosphere, self.irradiance_sum.clone()], "irradiance_sum", vec![target(FOG_LIGHT)], 1, &self.shaders[6]),
            Pass::Env => (vec![atmosphere, self.density.clone()], "env_march", vec![target(HDR)], 1, &self.shaders[7]),
            Pass::Composite => (
                vec![atmosphere, self.composite.clone()],
                "composite",
                vec![Some(ColorTargetState {
                    format: HDR,
                    blend: Some(BlendState {
                        color: BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::SrcAlpha, operation: BlendOperation::Add },
                        alpha: BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add },
                    }),
                    write_mask: ColorWrites::ALL,
                })],
                samples,
                &self.shaders[3],
            ),
        };
        RenderPipelineDescriptor {
            label: Some(format!("clouds_{entry}_{samples}").into()),
            layout,
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: shader.clone(),
                shader_defs,
                entry_point: Some(entry.into()),
                targets,
                ..FragmentState::default()
            }),
            multisample: MultisampleState { count: sample_count, ..MultisampleState::default() },
            ..RenderPipelineDescriptor::default()
        }
    }
}

#[derive(Resource, Default)]
struct CloudPipelineIds(HashMap<(Pass, u32), CachedRenderPipelineId>);

/// The froxel compute pipelines (inject, integrate), queued with the first cloud camera.
#[derive(Resource, Default)]
struct FroxelPipelineIds(Option<(CachedComputePipelineId, CachedComputePipelineId)>);

/// The translucent media compute pipeline, queued with the first cloud camera (or planned view).
#[derive(Resource, Default)]
struct MediaPipelineId(Option<CachedComputePipelineId>, /* the far weather's march */ Option<CachedComputePipelineId>);

impl CloudPipelines {
    #[allow(clippy::unused_self)] // a method so pipelines read alike
    fn compute(&self, layout: &BindGroupLayoutDescriptor, shader: &Handle<Shader>, entry: &'static str) -> ComputePipelineDescriptor {
        ComputePipelineDescriptor {
            label: Some(format!("atmos_froxel_{entry}").into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some(entry.into()),
            zero_initialize_workgroup_memory: false,
            ..ComputePipelineDescriptor::default()
        }
    }
}

fn queue_pipelines(
    views: Query<&Msaa, With<CloudCamera>>,
    pipelines: Option<Res<CloudPipelines>>,
    cache: Res<PipelineCache>,
    mut ids: ResMut<CloudPipelineIds>,
    (mut froxel_ids, mut media_id): (ResMut<FroxelPipelineIds>, ResMut<MediaPipelineId>),
    frame: Res<CloudFrame>,
    mut plan: Option<ResMut<bevy_pbr::precache::ViewPipelinePlan>>,
) {
    let Some(pipelines) = pipelines else { return };
    // BG-233: the planned camera targets as well as the cloud cameras (a session that starts
    // indoors exits with them built), while the cloud or fog passes are switched on (the
    // froxel passes: their own switch), whatever the weather does now.
    let planned: Vec<u32> = match &plan {
        Some(p) if frame.planned => p.views().iter().map(|v| v.msaa_samples).collect(),
        _ => Vec::new(),
    };
    let plan_froxels = frame.planned_froxels && !planned.is_empty();
    if froxel_ids.0.is_none() && frame.planned_froxels && (!views.is_empty() || plan_froxels) {
        froxel_ids.0 = Some((
            cache.queue_compute_pipeline(pipelines.compute(&pipelines.froxel_inject, &pipelines.froxel_shaders[0], "inject")),
            cache.queue_compute_pipeline(pipelines.compute(&pipelines.froxel_integrate, &pipelines.froxel_shaders[1], "integrate")),
        ));
    }
    for samples in views.iter().map(Msaa::samples).chain(planned.iter().copied()) {
        let env = frame.env.enabled.then_some(Pass::Env);
        for pass in [Pass::Shadow, Pass::Trace, Pass::Resolve, Pass::Composite, Pass::FogLight, Pass::Irradiance, Pass::IrradianceSum].into_iter().chain(env) {
            let id = *ids.0.entry((pass, samples)).or_insert_with(|| cache.queue_render_pipeline(pipelines.descriptor(pass, samples)));
            if planned.contains(&samples)
                && let Some(plan) = plan.as_deref_mut()
            {
                plan.note("clouds", id);
            }
        }
    }
    if let (Some(plan), Some((inject, integrate)), false) = (plan.as_deref_mut(), froxel_ids.0, !plan_froxels) {
        plan.note("clouds", inject);
        plan.note("clouds", integrate);
    }
    // The translucent media pass runs with every cloud view, froxels or not (BG-16).
    if media_id.0.is_none() && (!views.is_empty() || !planned.is_empty()) {
        media_id.0 = Some(cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("atmos_translucent_media".into()),
            layout: vec![pipelines.atmosphere_compute.clone(), pipelines.media.clone()],
            shader: pipelines.media_shader.clone(),
            entry_point: Some("media".into()),
            zero_initialize_workgroup_memory: false,
            ..ComputePipelineDescriptor::default()
        }));
    }
    if media_id.1.is_none() && media_id.0.is_some() {
        media_id.1 = Some(cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("atmos_far_weather".into()),
            layout: vec![pipelines.atmosphere_compute.clone(), pipelines.density.clone(), pipelines.far.clone()],
            shader: pipelines.far_shader.clone(),
            entry_point: Some("march".into()),
            zero_initialize_workgroup_memory: false,
            ..ComputePipelineDescriptor::default()
        }));
    }
    if let (Some(plan), Some(media), Some(far), false) = (plan.as_deref_mut(), media_id.0, media_id.1, planned.is_empty()) {
        plan.note("clouds", media);
        plan.note("clouds", far);
    }
}

// -- per view ------------------------------------------------------------------

struct History {
    prev_clip_from_world: Mat4,
    origin: bevy_math::DVec3,
    frame: u32,
    size: UVec2,
    /// Last frame's camera position and froxel grid (none: no froxel history).
    camera: Vec3,
    froxels: Option<[u32; 3]>,
    /// The exposure last frame's histories (the cloud colour, the froxel light) were stored at.
    exposure: sf_atmos::StoredExposure,
}

#[derive(Resource, Default)]
struct CloudHistory(HashMap<Entity, History>);

#[derive(Component)]
struct CloudView {
    /// Colour, distance, and the colour up to the nearest surface (`CloudNearEdges`).
    trace: [CachedTexture; 3],
    /// The fog light texture and its bind group, when fog draws.
    fog_light: Option<(CachedTexture, BindGroup)>,
    /// The v2 ambient irradiance while v2 runs (CL-4): the directions texture and its bind group, then
    /// the 2×1 texture the trace reads and the group that sums the directions into it.
    irradiance: Option<[(CachedTexture, BindGroup); 2]>,
    history: [CachedTexture; 3],
    atmosphere: BindGroup,
    density: BindGroup,
    /// The environment map's clouds while they are on: the camera's layer, and this frame's faces with their `density` group.
    env: Option<(Arc<EnvLayer>, Vec<(u32, BindGroup)>)>,
    resolve: BindGroup,
    composite: BindGroup,
    samples: u32,
    shadow_image: Option<AssetId<Image>>,
    /// Rows of the shadow map to render this frame (time slicing).
    /// The froxel passes, when the froxels run.
    froxels: Option<FroxelPass>,
    /// The translucent media pass (BG-16), once the shared volume image exists on the GPU.
    media: Option<MediaPass>,
    /// The far weather's march, while it has its own volume: its atmosphere group (it reads `density`
    /// as group 1), its own group, the volume's size.
    far: Option<MediaPass>,
    shadow_rows: (u32, u32),
}

/// The froxel passes' bind groups and dispatch sizes (F3).
struct FroxelPass {
    inject: BindGroup,
    integrate: BindGroup,
    size: [u32; 3],
}

/// The translucent media pass of one view: its atmosphere group, its own group, the volume's size.
struct MediaPass {
    atmosphere: BindGroup,
    group: BindGroup,
    size: [u32; 3],
}

pub(crate) fn cached(cache: &mut TextureCache, device: &RenderDevice, label: &'static str, size: UVec2, format: TextureFormat) -> CachedTexture {
    cache.get(
        device,
        TextureDescriptor {
            label: Some(label),
            size: bevy_render::render_resource::Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
    )
}

/// A froxel volume: written by a compute pass, sampled by the next.
pub(crate) fn cached_3d(cache: &mut TextureCache, device: &RenderDevice, label: &'static str, size: [u32; 3]) -> CachedTexture {
    cache.get(
        device,
        TextureDescriptor {
            label: Some(label),
            size: bevy_render::render_resource::Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D3,
            format: FROXEL,
            usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
    )
}

/// Per-frame values the froxel uniform shares with the clouds'.
struct FroxelFrame {
    origin_shift: Vec3,
    planet_center: Vec3,
    inner_radius: f32,
    frame: u32,
    /// This frame's exposure over the one last frame's volume was stored at.
    history_exposure: f32,
    /// The far shadow map's image is bound (not a stand-in).
    far_map: bool,
    /// [`FogUniform::valley`].
    valley: Vec4,
}

/// Whether the froxels may blend last frame's volume: they run, ran last frame (`prev_grid`, the
/// grid recorded in `History::froxels`, `None` on a frame they were off) at the same grid, and
/// this is not the view's first frame. A frame with the froxels off (`sky.froxels.enabled`, FS-L2)
/// records `None`, so the first frame back starts from a fresh sample, never a stale history.
pub(crate) fn froxel_history_valid(settings: Option<sf_atmos::FroxelSettings>, prev_grid: Option<[u32; 3]>, frame: u32) -> bool {
    settings.is_some_and(|s| prev_grid == Some(s.size)) && frame > 0
}

/// The froxel uniform for one view; `settings` None: the froxels are off
/// (`enabled` 0, the composite fogs everything analytically). `prev`: last
/// frame's clip-from-world, camera and froxel grid.
#[allow(clippy::cast_precision_loss)]
fn froxel_uniform(frame: &CloudFrame, view: &ExtractedView, exposure: f32, settings: Option<sf_atmos::FroxelSettings>, prev: (Mat4, Vec3, Option<[u32; 3]>), f: FroxelFrame) -> FroxelUniform {
    let s = settings.unwrap_or_default();
    let mut lights = [FogLightGpu::default(); sf_atmos::MAX_FOG_LIGHTS];
    let n_lights = frame.fog_lights.len().min(sf_atmos::MAX_FOG_LIGHTS);
    for (gpu, l) in lights.iter_mut().zip(&frame.fog_lights) {
        *gpu = FogLightGpu { position_range: l[0], color: l[1] };
    }
    let shadow = frame.shadow.filter(|_| frame.clouds);
    FroxelUniform {
        world_from_clip: view.world_from_view.to_matrix() * view.clip_from_view.inverse(),
        prev_clip_from_world: prev.0,
        camera: view.world_from_view.translation(),
        exposure,
        prev_camera: prev.1,
        near: s.near,
        forward: view.world_from_view.forward().as_vec3(),
        far: s.far,
        origin_shift: f.origin_shift,
        history: s.history,
        size: Vec3::new(s.size[0] as f32, s.size[1] as f32, s.size[2] as f32),
        frame: f.frame,
        planet_center: f.planet_center,
        inner_radius: f.inner_radius,
        shadow_center: shadow.map_or(Vec3::ZERO, |b| b.center),
        cloud_shadow: u32::from(shadow.is_some()),
        shadow_x: shadow.map_or(Vec3::X, |b| b.x),
        history_valid: u32::from(froxel_history_valid(settings, prev.2, f.frame)),
        shadow_y: shadow.map_or(Vec3::Y, |b| b.y),
        #[allow(clippy::cast_possible_truncation)]
        n_lights: n_lights as u32,
        far_map: frame.far_map.as_ref().filter(|_| f.far_map).map_or(Vec4::ZERO, |m| m.1),
        // The sample's place inside its froxel this frame (weather.md "Temporal sampling").
        jitter: Vec3::from_array(sf_atmos::froxel::frame_jitter(s.jitter, f.frame)),
        enabled: u32::from(settings.is_some()),
        // The sun the cloud and terrain shadow maps were made for (none: neither applies).
        shadow_light: frame.shadow.map_or(Vec3::ZERO, |b| b.light_dir),
        flags: u32::from(s.jitter == sf_atmos::FroxelJitter::PerFroxel) | (u32::from(s.clamp) << 1),
        // `sky.far_shadow.*` (shared with the aerial view LUT's height shadow).
        far_vis: frame.far_shape.froxel_vec(),
        far_fade: frame.far_shape.fade_start,
        history_exposure: f.history_exposure,
        fog: FogUniform::new(frame.fog.as_ref(), &frame.fog_offsets, frame.fog_ambient, FOG_STEPS, frame.fog_bank_edges, f.valley),
        lights,
    }
}

/// Group 0 of a pass that reads Bevy's atmosphere as `render_sky` does ([`atmosphere_layout`]): the
/// five dynamic uniforms (atmosphere, settings, transforms, view, lights), the view's LUTs and
/// samplers, the depth.
/// The envelope shell the trace and the shadow map march (WE4b): the uniform layer's base and top
/// (at least 1 m thick), grown to the weather map's lowest base and highest top, and the most cirrus.
/// The sun-visibility march's cloud layer is the same shell.
pub(crate) fn cloud_shell(weather: &sf_atmos::CloudWeather, map: Option<&crate::weather_map::MapView>) -> (f32, f32, f32) {
    let shell = (weather.base, weather.base + weather.thickness.max(1.0), weather.cirrus);
    map.map_or(shell, |v| (shell.0.min(v.envelope[0]), shell.1.max(v.envelope[1]), shell.2.max(v.envelope[2])))
}

/// [`atmosphere_group`] on [`atmosphere_compute_layout`] (no depth).
fn atmosphere_compute_group(
    device: &RenderDevice,
    cache: &PipelineCache,
    layout: &BindGroupLayoutDescriptor,
    uniforms: [bevy_render::render_resource::BindingResource<'_>; 5],
    luts: &AtmosphereTextures,
    (medium_sampler, atmosphere_sampler): (&ScatteringMediumSampler, &AtmosphereSampler),
) -> BindGroup {
    let [a0, a1, a2, a3, a4] = uniforms;
    device.create_bind_group(
        "atmos_translucent_media_atmosphere",
        &cache.get_bind_group_layout(layout),
        &BindGroupEntries::with_indices((
            (0, a0),
            (1, a1),
            (2, a2),
            (3, a3),
            (4, a4),
            (5, &luts.medium_density_lut.default_view),
            (6, &luts.medium_scattering_lut.default_view),
            (7, medium_sampler.sampler()),
            (8, &luts.transmittance_lut.default_view),
            (9, &luts.multiscattering_lut.default_view),
            (10, &luts.sky_view_lut.default_view),
            (11, &luts.aerial_view_lut.default_view),
            (12, &**atmosphere_sampler),
        )),
    )
}

pub(crate) fn atmosphere_group(
    device: &RenderDevice,
    cache: &PipelineCache,
    (label, layout): (&'static str, &BindGroupLayoutDescriptor),
    uniforms: [bevy_render::render_resource::BindingResource<'_>; 5],
    luts: &AtmosphereTextures,
    (medium_sampler, atmosphere_sampler): (&ScatteringMediumSampler, &AtmosphereSampler),
    depth_view: &bevy_render::render_resource::TextureView,
) -> BindGroup {
    let [a0, a1, a2, a3, a4] = uniforms;
    device.create_bind_group(
        label,
        &cache.get_bind_group_layout(layout),
        &BindGroupEntries::with_indices((
            (0, a0),
            (1, a1),
            (2, a2),
            (3, a3),
            (4, a4),
            (5, &luts.medium_density_lut.default_view),
            (6, &luts.medium_scattering_lut.default_view),
            (7, medium_sampler.sampler()),
            (8, &luts.transmittance_lut.default_view),
            (9, &luts.multiscattering_lut.default_view),
            (10, &luts.sky_view_lut.default_view),
            (11, &luts.aerial_view_lut.default_view),
            (12, &**atmosphere_sampler),
            (13, depth_view),
        )),
    )
}

/// The atmosphere resources the clouds' group 0 is built from (the same
/// bindings as Bevy's `render_sky`).
pub(crate) type AtmosphereResources<'w> = (
    Res<'w, ComponentUniforms<GpuAtmosphere>>,
    Res<'w, ComponentUniforms<GpuAtmosphereSettings>>,
    Res<'w, AtmosphereTransforms>,
    Res<'w, ViewUniforms>,
    Res<'w, LightMeta>,
    Res<'w, RenderAssets<GpuScatteringMedium>>,
    Res<'w, ScatteringMediumSampler>,
    Res<'w, AtmosphereSampler>,
);

type ViewItem = (
    Entity,
    &'static ExtractedView,
    &'static ExtractedAtmosphere,
    &'static AtmosphereTextures,
    &'static ViewDepthStencilTexture,
    &'static Msaa,
    Option<&'static MainPassResolutionOverride>,
    &'static ExtractedCamera,
    Option<&'static ViewShadowBindings>,
    Option<&'static TemporalJitter>,
    Option<&'static crate::shafts::ShaftsView>,
    Option<&'static crate::sun_visibility::SunVisView>,
    &'static crate::fog_map::ValleyFogView,
    Has<bevy_pbr::AtmosphereEnvironmentMap>,
);

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn prepare_views(
    mut commands: Commands,
    views: Query<ViewItem, With<CloudCamera>>,
    frame: Res<CloudFrame>,
    pipelines: Option<Res<CloudPipelines>>,
    (cache, ids, media_id): (Res<PipelineCache>, Res<CloudPipelineIds>, Res<MediaPipelineId>),
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut textures: ResMut<TextureCache>,
    (mut history, mut env_layers): (ResMut<CloudHistory>, ResMut<EnvLayers>),
    images: Res<RenderAssets<GpuImage>>,
    shadow_samplers: Option<Res<ShadowSamplers>>,
    (map, fog_map): (Option<Res<crate::weather_map::WeatherMapGpu>>, Option<Res<crate::fog_map::FogMapGpu>>),
    atmos: AtmosphereResources,
) {
    let (atmosphere_uniforms, settings_uniforms, transforms, view_uniforms, lights, media, medium_sampler, atmosphere_sampler) = atmos;
    let Some(pipelines) = pipelines else { return };
    let Some(noise) = frame.images.noise.as_ref().filter(|_| frame.active) else { return };
    let (Some(shape), Some(detail), Some(weather), Some(blue_noise)) = (images.get(&noise.shape), images.get(&noise.detail), images.get(&noise.weather), images.get(&noise.blue_noise)) else { return };
    // The curl (CL-2b) while v2 runs; any 2-D texture otherwise (the shader never reads it then).
    let curl_view = frame.curl.as_ref().and_then(|c| images.get(c)).map_or(&weather.texture_view, |g| &g.texture_view);
    // The v2 weather field, likewise.
    let field_view = frame.field.as_ref().and_then(|c| images.get(c)).map_or(&weather.texture_view, |g| &g.texture_view);
    let (Some(a0), Some(a1), Some(a2), Some(a3), Some(a4)) = (
        atmosphere_uniforms.binding(),
        settings_uniforms.binding(),
        transforms.uniforms().binding(),
        view_uniforms.uniforms.binding(),
        lights.view_gpu_lights.binding(),
    ) else {
        return;
    };
    let s = frame.settings;
    let (Some(map), Some(fog_map)) = (map, fog_map) else { return };
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let (map_on, map_size, map_inv_texel, map_offset, map_wrap) = match map.active {
        Some(v) => {
            let o = DVec2::new(frame.origin.x, frame.origin.z) / v.texel_m - v.window.as_dvec2();
            let wrap = IVec2::new(v.window.x.rem_euclid(v.size), v.window.y.rem_euclid(v.size));
            (if s.quality.map_per_sample { 1 } else { 2 }, v.size as f32, (1.0 / v.texel_m) as f32, o.as_vec2(), wrap.as_vec2())
        }
        None => (0, 1.0, 0.0, Vec2::ZERO, Vec2::ZERO),
    };
    let shell = cloud_shell(&s.weather, map.active.as_ref());
    let mut far_weather = 0;
    let band_m = map.active.map_or(sf_weather::BORDER_BAND_M, |v| v.band_m);
    let storm = frame.storm_shape.fitted(band_m);
    if let Some(v) = map.active {
        far_weather = u32::from(map_on == 1 && s.quality.far_weather && v.envelope[3] > 0.5);
        // Its own volume (BG-291) once the march is built; the old `stormshape` arm only lives in the trace.
        let ready = media_id.1.is_some_and(|id| cache.get_compute_pipeline(id).is_some());
        if far_weather == 1 && frame.clouds && frame.far_volume && storm.enabled && ready {
            far_weather = 2;
        }
    }
    let mut env_live = Vec::new();
    for (entity, view, atmosphere, luts, depth, msaa, resolution, camera, shadow_maps, jitter, shafts, sun_vis, valley, has_env) in &views {
        if media.get(atmosphere.medium).is_none() { continue }
        let Some(depth_view) = depth.attachment.depth_stencil_views().depth_only_view() else { continue };
        let full = resolution.map_or(UVec2::new(view.viewport.z, view.viewport.w), |r| r.0).max(UVec2::ONE);
        let half = (full + 1) / 2;
        let checker = s.quality.checkerboard;
        let trace_size = if checker { (half + 1) / 2 } else { half };

        // Jittered like the rays the trace casts (Bevy's view uniform under TAA/DLSS):
        // an unjittered previous matrix fetched the history a sub-pixel off every
        // frame, so the clouds swam even with the camera still.
        let mut clip_from_view = view.clip_from_view;
        if let Some(jitter) = jitter {
            jitter.jitter_projection(&mut clip_from_view, full.as_vec2());
        }
        let clip_from_world = clip_from_view * view.world_from_view.to_matrix().inverse();
        let h = history.0.entry(entity).or_insert(History { prev_clip_from_world: clip_from_world, origin: frame.origin, frame: 0, size: UVec2::ZERO, camera: Vec3::ZERO, froxels: None, exposure: sf_atmos::StoredExposure::default() });
        let valid = h.size == half && h.frame > 0;
        #[allow(clippy::cast_possible_truncation)]
        let origin_shift = (frame.origin - h.origin).as_vec3();
        let frame_index = h.frame;
        // `camera.exposure` is final here (`AutoExposure` overwrites it in `RenderSystems::CreateViews`).
        let history_exposure = h.exposure.step(camera.exposure);
        let prev = (h.prev_clip_from_world, h.camera, h.froxels);
        let planet_center = atmosphere.world_to_atmosphere.inverse().transform_point3(Vec3::ZERO);
        let shadow = frame.shadow;
        let v2 = frame.shape2.unwrap_or_else(|| crate::CloudShape2::default().0.snapped());
        let look2 = frame.light2.unwrap_or_else(|| crate::CloudLight2::default().0);
        // The sculpted forms once their atlas is on the GPU; the shape noise otherwise (never read then).
        let forms = frame.forms.as_ref().filter(|_| frame.noise_v2).and_then(|f| images.get(&f.atlas).map(|g| (f, &g.texture_view)));
        let own_forms = forms.and_then(|(f, _)| f.own).map_or([Vec4::ZERO, Vec4::new(1.0, 1.0, 1.0, 0.0)], |own| own.uniform(s.weather.wind));
        let forms_view = forms.map_or(&shape.texture_view, |(_, view)| view);
        // v2 waits for its curl to reach the GPU too (the shape and detail are bound already).
        let v2_on = frame.noise_v2
            && frame.curl.as_ref().is_some_and(|c| images.get(c).is_some())
            && frame.field.as_ref().is_some_and(|c| images.get(c).is_some());
        #[allow(clippy::cast_precision_loss)]
        let uniform = CloudUniform {
            planet_center,
            inner_radius: atmosphere.inner_radius,
            ground_albedo: atmosphere.ground_albedo,
            base: s.weather.base,
            wind_step: Vec3::new(frame.wind_step.x, 0.0, frame.wind_step.y),
            thickness: s.weather.thickness.max(1.0),
            origin_shift,
            weather_tile: s.look.weather_tile,
            weather_off: frame.offsets.weather,
            shape_off: frame.offsets.shape,
            detail_off: frame.offsets.detail,
            shape_tile: s.look.shape_tile,
            detail_tile: s.look.detail_tile,
            coverage: s.weather.coverage,
            cloud_type: s.weather.cloud_type,
            density: s.weather.density,
            wetness: s.weather.wetness,
            storm: s.weather.storm,
            erosion: s.weather.erosion,
            extinction: if v2_on { v2.extinction(s.look.extinction, sf_atmos::CloudLook::default().extinction) } else { s.look.extinction },
            ambient: s.look.ambient,
            ground_bounce: s.look.ground_bounce,
            powder: s.look.powder,
            phase_g: s.look.phase_g,
            ms_falloff: s.look.ms_falloff,
            far: s.look.far,
            shadow_strength: s.look.shadow_strength,
            shadow_mean: frame.shadow_mean,
            min_steps: s.quality.min_steps,
            max_steps: s.quality.max_steps.max(s.quality.min_steps),
            light_steps: s.quality.light_steps,
            ms_octaves: s.quality.ms_octaves,
            frame: frame_index,
            checkerboard: u32::from(checker),
            history_valid: u32::from(valid),
            shadow_steps: s.quality.shadow_steps,
            full_size: full.as_vec2(),
            half_size: half.as_vec2(),
            trace_size: trace_size.as_vec2(),
            shadow_center: shadow.map_or(Vec3::ZERO, |b| b.center),
            shadow_x: shadow.map_or(Vec3::X, |b| b.x),
            shadow_y: shadow.map_or(Vec3::Y, |b| b.y),
            light_dir: shadow.map_or(Vec3::Y, |b| b.light_dir),
            prev_clip_from_world: h.prev_clip_from_world,
            weather2_off: frame.offsets.weather2,
            cirrus_off: frame.offsets.cirrus,
            cirrus_tile: s.look.cirrus_tile,
            cirrus: s.weather.cirrus,
            cirrus_height: s.weather.cirrus_height,
            cirrus_depth: s.look.cirrus_depth,
            rise: frame.offsets.rise,
            shadow_camera: shadow.map_or(Vec3::ZERO, |b| b.camera),
            fog: FogUniform::new(frame.fog.as_ref(), &frame.fog_offsets, frame.fog_ambient, FOG_STEPS, frame.fog_bank_edges, fog_map.place),
            clouds_on: u32::from(frame.clouds),
            map_on,
            map_size,
            map_inv_texel,
            map_offset,
            map_wrap,
            shell_base: shell.0,
            shell_thickness: shell.1 - shell.0,
            cirrus_max: shell.2,
            far_weather,
            history_weight: frame.temporal.fresh_weight.clamp(0.01, 1.0),
            clip_gamma: frame.temporal.clip_gamma.max(0.0),
            blue_noise: u32::from(frame.temporal.blue_noise),
            history_cubic: u32::from(frame.temporal.cubic_history),
            stable_edges: u32::from(frame.cloud_edge_stable),
            near_edges: u32::from(frame.cloud_near_edges && frame.fog_bank_edges && far_weather != 1),
            cloud_fog: u32::from(frame.fog_cloud_split),
            storm_shape: u32::from(storm.enabled),
            storm_edge_m: storm.edge_m,
            storm_edge_noise_m: storm.edge_noise_m,
            storm_ground: storm.ground_fraction,
            storm_band_m: band_m,
            glows: frame.glows,
            glow_reach: frame.glow_reach,
            cb_shape: u32::from(frame.cb_shape),
            noise_v2: u32::from(v2_on),
            shape2_tile: v2.shape_tile_m,
            mid_tile: v2.mid_tile_m,
            fine_tile: v2.fine_tile_m,
            shape2_off: frame.offsets2.shape,
            mid_off: frame.offsets2.mid,
            fine_off: frame.offsets2.fine,
            curl_off: frame.offsets2.curl,
            wind_dir: s.weather.wind.normalize_or(Vec2::X),
            octave_weights: Vec3::from(sf_atmos::density2::octave_weights(v2.roughness)),
            sharpness: v2.sharpness,
            mid_off_y: frame.offsets2.mid_y,
            mid_amount: v2.mid_amount,
            fine_amount: v2.fine_amount,
            detail_erosion: v2.erosion,
            lean_m: v2.lean_m,
            top_narrow: v2.top_narrow,
            curl_tile: v2.curl_tile_m,
            curl_m: v2.curl_m,
            shadow_softness: v2.shadow_softness,
            shadow2_steps: v2.shadow_steps.max(1),
            lod_offsets: Vec3::from(sf_atmos::density2::lod_offsets(&v2)),
            // One traced pixel's angle over the full trace target (the half-res history).
            lod_base: sf_atmos::density2::lod_base(2.0 / (view.clip_from_view.y_axis.y.abs().max(1e-6) * half.y.max(1) as f32), &v2),
            light2_steps: look2.steps.max(1),
            light2_eroded: look2.eroded_samples,
            light_step0: look2.step0_m.max(1.0),
            crease: look2.crease,
            ambient_scale: look2.ambient_scale,
            ambient_bottom: look2.ambient_bottom,
            powder_depth: look2.powder_depth_m,
            silver_strong: u32::from(look2.strong_silver),
            g_fwd: look2.g_fwd,
            g_back: look2.g_back,
            fwd_weight: look2.fwd_weight,
            field_off: frame.offsets2.field,
            field_tile: v2.field_tile_m,
            sun_scale: look2.sun_scale,
            march_steps: look2.march_steps.max(1),
            light_lod: u32::from(look2.light_lod),
            history_exposure,
            deck_sun: frame.deck_sun,
            form_slots: forms.map_or(0, |(f, _)| f.slots),
            form_cells: forms.map_or(1, |(f, _)| f.place.cells),
            form_fill: forms.map_or(0.0, |(f, _)| f.place.fill),
            form_sun: forms.map_or(1.0, |(f, _)| sf_atmos::forms::form_sun(s.deck.sun, f.sun)),
            form_own: own_forms[0],
            form_own_look: own_forms[1],
            env_face: 0,
            genus_profile: v2.genus.entries.map(|e| Vec4::from(e.profile)),
            genus_mult: v2.genus.entries.map(|e| Vec4::new(e.sharpness, e.wispiness, e.erosion, e.top_narrow)),
            genus_extra: v2.genus.entries.map(|e| Vec4::new(e.variety, e.anvil, e.form_share, e.forms.packed())),
        };
        h.prev_clip_from_world = clip_from_world;
        h.origin = frame.origin;
        h.frame = h.frame.wrapping_add(1);
        h.size = half;
        h.camera = view.world_from_view.translation();

        let mut buffer = UniformBuffer::from(uniform);
        buffer.write_buffer(&device, &queue);
        let Some(uniform_binding) = buffer.binding() else { continue };

        let trace = [
            cached(&mut textures, &device, "clouds_trace", trace_size, HDR),
            cached(&mut textures, &device, "clouds_trace_dist", trace_size, DIST),
            cached(&mut textures, &device, "clouds_trace_near", trace_size, HDR),
        ];
        let even = frame_index.is_multiple_of(2);
        let a = [
            cached(&mut textures, &device, "clouds_history_a", half, HDR),
            cached(&mut textures, &device, "clouds_history_a_dist", half, DIST),
            cached(&mut textures, &device, "clouds_history_a_near", half, HDR),
        ];
        let b = [
            cached(&mut textures, &device, "clouds_history_b", half, HDR),
            cached(&mut textures, &device, "clouds_history_b_dist", half, DIST),
            cached(&mut textures, &device, "clouds_history_b_near", half, HDR),
        ];
        // (write, read) by frame parity.
        let ([w_color, w_dist, w_near], [r_color, r_dist, r_near]) = if even { (a, b) } else { (b, a) };

        let samples = msaa.samples();
        let atmosphere_layout = if samples > 1 { &pipelines.atmosphere_msaa } else { &pipelines.atmosphere };
        let atmosphere_group = atmosphere_group(
            &device,
            &cache,
            ("clouds_atmosphere", atmosphere_layout),
            [a0.clone(), a1.clone(), a2.clone(), a3.clone(), a4.clone()],
            luts,
            (&medium_sampler, &atmosphere_sampler),
            depth_view,
        );
        // The v2 ambient irradiance (CL-4) while v2 runs: one texel per sky direction and altitude
        // (`Pass::Irradiance`), summed into 2 texels (`Pass::IrradianceSum`).
        let irradiance_directions =
            cached(&mut textures, &device, "clouds_irradiance_directions", UVec2::new(sf_atmos::light2::IRRADIANCE_DIRECTIONS, 2), FOG_LIGHT);
        let irradiance_texture = cached(&mut textures, &device, "clouds_irradiance", UVec2::new(2, 1), FOG_LIGHT);
        let density_group = |uniform: BindingResource<'_>| device.create_bind_group(
            "clouds_density",
            &cache.get_bind_group_layout(&pipelines.density),
            &BindGroupEntries::sequential((
                uniform,
                &shape.texture_view,
                &detail.texture_view,
                &weather.texture_view,
                &pipelines.noise_sampler,
                &map.view,
                &blue_noise.texture_view,
                curl_view,
                &irradiance_texture.default_view,
                field_view,
                forms_view,
            )),
        );
        let density = density_group(uniform_binding.clone());
        let env = (has_env && frame.clouds && frame.env.enabled).then(|| {
            env_live.push(entity);
            let size = frame.env.size.max(1);
            let (layer, due) = env_layers.next(&device, entity, size);
            let marches = due.into_iter().filter_map(|face| {
                let mut buffer = UniformBuffer::from(uniform.for_env(face, size, frame.env.steps.max(1), &v2));
                buffer.write_buffer(&device, &queue);
                Some((face, density_group(buffer.binding()?)))
            });
            let marches = marches.collect();
            (layer, marches)
        });
        let resolve = device.create_bind_group(
            "clouds_resolve",
            &cache.get_bind_group_layout(&pipelines.resolve),
            &BindGroupEntries::sequential((
                uniform_binding.clone(),
                &trace[0].default_view,
                &trace[1].default_view,
                &r_color.default_view,
                &r_dist.default_view,
                &pipelines.linear_sampler,
                &trace[2].default_view,
                &r_near.default_view,
            )),
        );
        let fog_texture = cached(&mut textures, &device, "clouds_fog_light", UVec2::new(FOG_LIGHT_TEXELS, 1), FOG_LIGHT);
        // The froxels (F3): run when fog draws and the sun's shadow maps are bound.
        let cloud_shadow = images.get(&frame.images.shadow);
        let settings = frame.froxels.filter(|_| frame.fog.is_some() && shadow_maps.is_some() && shadow_samplers.is_some() && cloud_shadow.is_some());
        let froxel_uniform = froxel_uniform(&frame, view, camera.exposure, settings, prev, FroxelFrame {
            origin_shift,
            planet_center,
            inner_radius: atmosphere.inner_radius,
            frame: frame_index,
            history_exposure,
            far_map: frame.far_map.as_ref().is_some_and(|(image, _)| images.get(image).is_some()),
            valley: fog_map.place,
        });
        h.froxels = settings.map(|f| f.size);
        let mut froxel_buffer = UniformBuffer::from(froxel_uniform);
        froxel_buffer.write_buffer(&device, &queue);
        let Some(froxel_binding) = froxel_buffer.binding() else { continue };
        let size = settings.map_or([1, 1, 1], |f| f.size);
        // The froxels integrate into their own texture (the composite and the media pass read
        // it); the shared `FroxelVolume` image is the media pass's output (BG-16).
        let integrated = cached_3d(&mut textures, &device, "atmos_froxels_integrated", size);
        let integrated_view = &integrated.default_view;
        let froxels = match (settings, shadow_maps, shadow_samplers.as_deref(), cloud_shadow) {
            (Some(_), Some(maps), Some(shadow_samplers), Some(cloud_shadow)) => {
                let (a, b) = (cached_3d(&mut textures, &device, "atmos_froxels_a", size), cached_3d(&mut textures, &device, "atmos_froxels_b", size));
                let (write, read) = if even { (a, b) } else { (b, a) };
                let far_map = frame.far_map.as_ref().and_then(|(image, _)| images.get(image)).map_or(&cloud_shadow.texture_view, |g| &g.texture_view);
                let inject = device.create_bind_group(
                    "atmos_froxel_inject",
                    &cache.get_bind_group_layout(&pipelines.froxel_inject),
                    &BindGroupEntries::sequential((
                        froxel_binding.clone(),
                        a4.clone(),
                        &fog_texture.default_view,
                        &weather.texture_view,
                        &pipelines.noise_sampler,
                        &cloud_shadow.texture_view,
                        far_map,
                        &pipelines.linear_sampler,
                        &maps.directional_light_depth_texture_view,
                        &shadow_samplers.directional_light_comparison_sampler,
                        &read.default_view,
                        &write.default_view,
                        &fog_map.view,
                    )),
                );
                let integrate = device.create_bind_group(
                    "atmos_froxel_integrate",
                    &cache.get_bind_group_layout(&pipelines.froxel_integrate),
                    &BindGroupEntries::sequential((froxel_binding.clone(), &write.default_view, integrated_view)),
                );
                Some(FroxelPass { inject, integrate, size })
            }
            _ => None,
        };
        // The light shaft occlusion's uniform and mask, or a stand-in that masks nothing.
        let shafts_none = shafts.is_none().then(|| {
            let mut buffer = UniformBuffer::from(bevy_pbr::GpuAtmosphereLightShafts::default());
            buffer.write_buffer(&device, &queue);
            (buffer, cached(&mut textures, &device, "shafts_none", UVec2::ONE, TextureFormat::R16Float))
        });
        let shafts_inputs = shafts
            .map(|s| (s.occlusion.binding(), &s.result().default_view))
            .or_else(|| shafts_none.as_ref().map(|(buffer, texture)| (buffer.binding(), &texture.default_view)));
        let Some((Some(shafts_binding), shafts_view)) = shafts_inputs else { continue };
        // The sun-visibility pass's switch and result, or a stand-in that is off.
        let sun_vis_none = sun_vis.is_none().then(|| {
            let mut buffer = UniformBuffer::from(crate::sun_visibility::SunVisUseUniform::default());
            buffer.write_buffer(&device, &queue);
            (buffer, cached(&mut textures, &device, "sun_vis_none", UVec2::ONE, crate::sun_visibility::OUTPUT))
        });
        let sun_vis_inputs = sun_vis
            .map(|s| (s.use_uniform.binding(), s.output_view()))
            .or_else(|| sun_vis_none.as_ref().map(|(buffer, texture)| (buffer.binding(), &texture.default_view)));
        let Some((Some(sun_vis_binding), sun_vis_view)) = sun_vis_inputs else { continue };
        // Until the trace and the resolve are built their textures hold no clouds to read.
        let resolved = [Pass::Trace, Pass::Resolve].iter().all(|p| ids.0.get(&(*p, samples)).is_some_and(|id| cache.get_render_pipeline(*id).is_some()));
        let key_lut = luts.aerial_view_key_lut.as_ref().map_or(&pipelines.aerial_key_none, |t| &t.default_view);
        // The far weather's volume (two halves of slices), or a stand-in nobody reads (`far_weather` not 2).
        let tiles = frame.froxels.unwrap_or_default().size;
        let far_size = if far_weather == 2 { [tiles[0], tiles[1], 2 * sf_atmos::storm::STORM_SEGMENTS] } else { [1, 1, 2] };
        let far_texture = cached_3d(&mut textures, &device, "atmos_far_weather", far_size);
        let compute_atmosphere = atmosphere_compute_group(
            &device,
            &cache,
            &pipelines.atmosphere_compute,
            [a0.clone(), a1.clone(), a2.clone(), a3.clone(), a4.clone()],
            luts,
            (&medium_sampler, &atmosphere_sampler),
        );
        let far = (far_weather == 2).then(|| MediaPass {
            atmosphere: compute_atmosphere.clone(),
            group: device.create_bind_group("atmos_far_weather", &cache.get_bind_group_layout(&pipelines.far), &BindGroupEntries::sequential((&far_texture.default_view, key_lut))),
            size: far_size,
        });
        let far_reach = if far_weather == 2 { 0.5 * map_size / map_inv_texel.max(1e-9) } else { 0.0 };
        // The translucent media pass, once the shared image exists on the GPU.
        // Its columns end at the scene depth: single-sample, and the view at the texture's corner.
        let depth_cut = frame.media_depth_cut && msaa.samples() == 1 && view.viewport.x == 0 && view.viewport.y == 0;
        let depth_size = if depth_cut { full.as_vec2() } else { Vec2::ZERO };
        let media = frame.volume.as_ref().and_then(|(image, size, params)| Some((images.get(image)?, *size, *params))).and_then(|(image, size, params)| {
            let mut buffer = UniformBuffer::from(MediaUniform { near: params.x, reach: params.y, slices: params.z, far_media: u32::from(frame.far_media), clouds: u32::from(resolved), clouds_far: s.look.far, cloud_fog: u32::from(frame.fog_cloud_split), far_reach, depth_width: depth_size.x, depth_height: depth_size.y });
            buffer.write_buffer(&device, &queue);
            let group = device.create_bind_group(
                "atmos_translucent_media",
                &cache.get_bind_group_layout(&pipelines.media),
                &BindGroupEntries::sequential((
                    froxel_binding.clone(),
                    integrated_view,
                    &pipelines.linear_sampler,
                    &fog_texture.default_view,
                    buffer.binding()?,
                    &image.texture_view,
                    &w_color.default_view,
                    &w_dist.default_view,
                    &weather.texture_view,
                    &pipelines.noise_sampler,
                    sun_vis_binding.clone(),
                    sun_vis_view,
                    key_lut,
                    &far_texture.default_view,
                    valley.volume(),
                    if msaa.samples() == 1 { depth_view } else { &pipelines.no_depth },
                )),
            );
            Some(MediaPass { atmosphere: compute_atmosphere, group, size })
        });
        let composite = device.create_bind_group(
            "clouds_composite",
            &cache.get_bind_group_layout(&pipelines.composite),
            &BindGroupEntries::sequential((
                uniform_binding.clone(),
                &w_color.default_view,
                &w_dist.default_view,
                &fog_texture.default_view,
                froxel_binding,
                integrated_view,
                &pipelines.linear_sampler,
                shafts_binding,
                shafts_view,
                sun_vis_binding,
                sun_vis_view,
                key_lut,
                &far_texture.default_view,
                &w_near.default_view,
                valley.volume(),
            )),
        );
        let irradiance = v2_on.then(|| {
            let group = device.create_bind_group(
                "clouds_irradiance",
                &cache.get_bind_group_layout(&pipelines.fog_light),
                &BindGroupEntries::single(uniform_binding.clone()),
            );
            let sum = device.create_bind_group(
                "clouds_irradiance_sum",
                &cache.get_bind_group_layout(&pipelines.irradiance_sum),
                &BindGroupEntries::single(&irradiance_directions.default_view),
            );
            [(irradiance_directions.clone(), group), (irradiance_texture.clone(), sum)]
        });
        let fog_light = frame.fog.is_some().then(|| {
            let group = device.create_bind_group(
                "clouds_fog_light",
                &cache.get_bind_group_layout(&pipelines.fog_light),
                &BindGroupEntries::single(uniform_binding),
            );
            (fog_texture, group)
        });
        commands.entity(entity).insert(CloudView {
            trace,
            irradiance,
            fog_light,
            history: [w_color, w_dist, w_near],
            atmosphere: atmosphere_group,
            density,
            env,
            resolve,
            composite,
            samples,
            shadow_image: shadow.map(|_| frame.images.shadow.id()),
            shadow_rows: shadow.map_or((0, 0), |b| (b.rows.start, b.rows.count)),
            froxels,
            media,
            far,
        });
    }
    env_layers.keep(&env_live);
}

// -- passes --------------------------------------------------------------------

pub(crate) type AtmosphereOffsets = (
    &'static DynamicUniformIndex<GpuAtmosphere>,
    &'static DynamicUniformIndex<GpuAtmosphereSettings>,
    &'static AtmosphereTransformsOffset,
    &'static ViewUniformOffset,
    &'static ViewLightsUniformOffset,
);

pub(crate) fn offsets(o: (&DynamicUniformIndex<GpuAtmosphere>, &DynamicUniformIndex<GpuAtmosphereSettings>, &AtmosphereTransformsOffset, &ViewUniformOffset, &ViewLightsUniformOffset)) -> [u32; 5] {
    [o.0.index(), o.1.index(), o.2.index(), o.3.offset, o.4.offset]
}

#[allow(clippy::unnecessary_wraps)] // color attachment slots are options
fn attachment(view: &bevy_render::render_resource::TextureView) -> Option<RenderPassColorAttachment<'_>> {
    Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Load, store: StoreOp::Store } })
}

/// One fullscreen triangle; `rows` (start, count) limits it to a band of the target.
fn fullscreen(
    ctx: &mut RenderContext,
    label: &'static str,
    targets: &[Option<RenderPassColorAttachment<'_>>],
    pipeline: &bevy_render::render_resource::RenderPipeline,
    groups: [(&BindGroup, &[u32]); 2],
    rows: Option<(u32, u32, u32)>,
) {
    // GPU timer per pass (`render/<label>/elapsed_gpu` under Bevy's `RenderDiagnosticsPlugin`).
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some(label),
        color_attachments: targets,
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, label);
    if let Some((width, start, count)) = rows {
        pass.set_scissor_rect(0, start, width, count);
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, groups[0].0, groups[0].1);
    pass.set_bind_group(1, groups[1].0, groups[1].1);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}

/// One compute dispatch with its GPU timer (`render/<label>/elapsed_gpu`).
pub(crate) fn compute(ctx: &mut RenderContext, label: &'static str, pipeline: &bevy_render::render_resource::ComputePipeline, group: (&BindGroup, &[u32]), groups: [u32; 3]) {
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some(label), timestamp_writes: None });
    let span = diagnostics.pass_span(&mut pass, label);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group.0, group.1);
    pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
    span.end(&mut pass);
}

fn shadow_pass(
    view: ViewQuery<(&CloudView, AtmosphereOffsets)>,
    ids: Res<CloudPipelineIds>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
) {
    let (cloud, offs) = view.into_inner();
    let Some(id) = cloud.shadow_image else { return };
    let Some(image) = images.get(id) else { return };
    let Some(pipeline) = ids.0.get(&(Pass::Shadow, cloud.samples)).and_then(|id| cache.get_render_pipeline(*id)) else { return };
    let (start, count) = cloud.shadow_rows;
    let size = image.texture_descriptor.size;
    if count == 0 || start + count > size.height {
        return;
    }
    let offsets = offsets(offs);
    let groups = [(&cloud.atmosphere, &offsets[..]), (&cloud.density, &[][..])];
    fullscreen(&mut ctx, "clouds_shadow", &[attachment(&image.texture_view)], pipeline, groups, Some((size.width, start, count)));
}

fn trace_pass(
    view: ViewQuery<(&CloudView, AtmosphereOffsets)>,
    ids: Res<CloudPipelineIds>,
    (froxel_ids, media_id): (Res<FroxelPipelineIds>, Res<MediaPipelineId>),
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (cloud, offs) = view.into_inner();
    let get = |pass| ids.0.get(&(pass, cloud.samples)).and_then(|id| cache.get_render_pipeline(*id));
    let offsets = offsets(offs);
    // The v2 clouds' ambient (CL-4), before the trace reads its 2 texels: the sky per direction, then the sum.
    if let (Some(targets), Some(directions), Some(sum)) = (cloud.irradiance.as_ref(), get(Pass::Irradiance), get(Pass::IrradianceSum)) {
        for ((texture, group), (label, pipeline)) in targets.iter().zip([("clouds_irradiance", directions), ("clouds_irradiance_sum", sum)]) {
            fullscreen(&mut ctx, label, &[attachment(&texture.default_view)], pipeline, [(&cloud.atmosphere, &offsets), (group, &[])], None);
        }
    }
    // The environment map's clouds (`env_clouds`), after the ambient they read too.
    if let (Some((layer, marches)), Some(pipeline)) = (cloud.env.as_ref(), get(Pass::Env)) {
        for (face, group) in marches {
            fullscreen(&mut ctx, "clouds_env", &[attachment(layer.face(*face))], pipeline, [(&cloud.atmosphere, &offsets), (group, &[])], None);
            layer.done(*face);
        }
        layer.frame_done();
    }
    // The fog's per-frame lighting (66 texels) for the composite.
    if let (Some((texture, group)), Some(pipeline)) = (cloud.fog_light.as_ref(), get(Pass::FogLight)) {
        fullscreen(&mut ctx, "clouds_fog_light", &[attachment(&texture.default_view)], pipeline, [(&cloud.atmosphere, &offsets), (group, &[])], None);
    }
    // The froxels (F3), after the fog light they read: inject, then integrate.
    let froxel_pipelines = froxel_ids.0.and_then(|(a, b)| cache.get_compute_pipeline(a).zip(cache.get_compute_pipeline(b)));
    if let (Some(froxels), Some((inject, integrate))) = (cloud.froxels.as_ref(), froxel_pipelines) {
        let [x, y, _] = froxels.size;
        // A 14×14 tile per workgroup (its apron is the history clip's neighbourhood, FOG-CLAMP).
        let [gx, gy, gz] = sf_atmos::froxel::inject_groups(froxels.size);
        compute(&mut ctx, "atmos_froxel_inject", inject, (&froxels.inject, &offsets[4..5]), [gx, gy, gz]);
        compute(&mut ctx, "atmos_froxel_integrate", integrate, (&froxels.integrate, &[]), [x.div_ceil(8), y.div_ceil(8), 1]);
    }
    // The far weather's volume, before the composite and the media pass that read it.
    if let (Some(far), Some(pipeline)) = (cloud.far.as_ref(), media_id.1.and_then(|id| cache.get_compute_pipeline(id))) {
        let [x, y, _] = far.size;
        let diagnostics = ctx.diagnostic_recorder();
        let diagnostics = diagnostics.as_deref();
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("atmos_far_weather"), timestamp_writes: None });
        let span = diagnostics.pass_span(&mut pass, "atmos_far_weather");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &far.atmosphere, &offsets);
        pass.set_bind_group(1, &cloud.density, &[]);
        pass.set_bind_group(2, &far.group, &[]);
        pass.dispatch_workgroups(x.div_ceil(MEDIA_GROUP), y.div_ceil(MEDIA_GROUP), 1);
        span.end(&mut pass);
    }
    let (Some(trace), Some(resolve)) = (get(Pass::Trace), get(Pass::Resolve)) else { return };
    fullscreen(
        &mut ctx,
        "clouds_trace",
        &cloud.trace.each_ref().map(|t| attachment(&t.default_view)),
        trace,
        [(&cloud.atmosphere, &offsets), (&cloud.density, &[])],
        None,
    );
    fullscreen(
        &mut ctx,
        "clouds_resolve",
        &cloud.history.each_ref().map(|t| attachment(&t.default_view)),
        resolve,
        [(&cloud.atmosphere, &offsets), (&cloud.resolve, &[])],
        None,
    );
}

/// The translucent media volume (BG-16): after the froxels, the fog light, the cloud resolve and the
/// sun visibility it reads, before the blended surfaces that read it. Its own pipeline: they are
/// fogged whether or not the cloud trace is ready (`MediaUniform::clouds`).
fn media_pass(view: ViewQuery<(&CloudView, AtmosphereOffsets)>, media_id: Res<MediaPipelineId>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let (cloud, offs) = view.into_inner();
    let offsets = offsets(offs);
    if let (Some(media), Some(pipeline)) = (cloud.media.as_ref(), media_id.0.and_then(|id| cache.get_compute_pipeline(id))) {
        let [x, y, _] = media.size;
        let diagnostics = ctx.diagnostic_recorder();
        let diagnostics = diagnostics.as_deref();
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("atmos_translucent_media"), timestamp_writes: None });
        let span = diagnostics.pass_span(&mut pass, "atmos_translucent_media");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &media.atmosphere, &offsets);
        pass.set_bind_group(1, &media.group, &[]);
        pass.dispatch_workgroups(x.div_ceil(MEDIA_GROUP), y.div_ceil(MEDIA_GROUP), 1);
        span.end(&mut pass);
    }
}

/// Skipped on a view whose camera is fully under water ([`bevy_pbr::SkyOccluded`], set by the water
/// plugin from the camera's medium): its clouds, height and bank fog, froxels and rain curtain lie
/// above the surface, and the underwater post fogs those pixels instead (water.md "Underwater" Plan
/// (a): else the view is fogged twice). The waterline split (U4) gates per pixel with its mask.
#[allow(clippy::type_complexity)]
fn composite_pass(
    view: ViewQuery<(&CloudView, &ViewTarget, &ExtractedCamera, Option<&MainPassResolutionOverride>, AtmosphereOffsets), Without<bevy_pbr::SkyOccluded>>,
    ids: Res<CloudPipelineIds>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (cloud, target, camera, resolution, offs) = view.into_inner();
    let Some(pipeline) = ids.0.get(&(Pass::Composite, cloud.samples)).and_then(|id| cache.get_render_pipeline(*id)) else { return };
    let offsets = offsets(offs);
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("clouds_composite"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "clouds_composite");
    if let Some(v) = Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution) {
        #[allow(clippy::cast_precision_loss)]
        pass.set_viewport(v.physical_position.x as f32, v.physical_position.y as f32, v.physical_size.x as f32, v.physical_size.y as f32, v.depth.start, v.depth.end);
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &cloud.atmosphere, &offsets);
    pass.set_bind_group(1, &cloud.composite, &[]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}


// -- extraction ----------------------------------------------------------------

type CameraItem = (RenderEntity, Has<CloudCamera>);

fn extract(
    mut commands: Commands,
    frame: Extract<Res<CloudFrame>>,
    cameras: Extract<Query<CameraItem, With<bevy_camera::Camera3d>>>,
) {
    commands.insert_resource(frame.clone());
    for (entity, cloud) in &cameras {
        let mut e = commands.entity(entity);
        if cloud && frame.active {
            e.insert(CloudCamera);
        } else {
            e.remove::<(CloudCamera, CloudView)>();
        }
    }
}

/// Whether some view marches the far weather into its volume this frame.
#[cfg(test)]
pub(crate) fn far_weather_runs(world: &mut World) -> bool {
    world.query::<&CloudView>().iter(world).any(|v| v.far.is_some() && v.media.is_some())
}

/// Whether some view has all its environment clouds marched.
#[cfg(test)]
pub(crate) fn env_marched(world: &mut World) -> bool {
    world.query::<&CloudView>().iter(world).any(|v| v.env.as_ref().is_some_and(|(l, _)| l.whole()))
}
