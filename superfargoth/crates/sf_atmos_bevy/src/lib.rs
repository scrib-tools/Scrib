//! Volumetric clouds for Bevy (weather.md "Clouds"): the thin render plugin
//! over [`sf_atmos`].
//!
//! - [`CloudsPlugin`] generates the tiling noise (background thread), keeps
//!   [`Clouds`] (the settings the weather drives) and the wind scroll, and
//!   renders the clouds for every camera with [`CloudCamera`] that also has
//!   Bevy's `AtmosphereSettings`:
//!   1. a raymarch at reduced resolution (one pixel of each 2×2 half-res
//!      block per frame, or every half-res pixel at Ultra), lit through the
//!      atmosphere LUTs, stopped by the main depth buffer;
//!   2. a temporal resolve into a half-resolution history (reprojection by
//!      cloud distance, wind and floating-origin shifts; neighborhood clamp);
//!   3. a depth-aware upsample composited over the sky and the opaque scene,
//!      after Bevy's `render_sky` and before transparents.
//! - Cloud shadows: a 1024² map along the sun direction, given to the light
//!   with [`CloudShadowLight`] as a tiled `DirectionalLightTexture` around
//!   the camera (every PBR material receives it). Toroidal (texels fixed in
//!   the world, the light anchored in 2 km steps) and time-sliced: one band
//!   of rows per frame (`CloudQuality::shadow_slices`, `sf_atmos::shadow`).
//! - Fog ([`Fog`], weather.md "Fog", F2): the same node draws the height fog
//!   and the ground-fog banks. The trace marches the banks' noise (16 steps,
//!   quadratic, to `FogSettings::far`) and stores a modulation per traced
//!   pixel; the composite applies both exponential layers' closed-form
//!   optical depth to each full-resolution pixel's own depth, lit by the key
//!   light and the sky-view LUT, in front of the clouds. Runs with the
//!   clouds off too ([`Clouds::enabled`]); costs nothing without fog. The
//!   fog's isotropic fill adds the camera's ambient light ([`view_ambient`],
//!   [`Fog::view_ambient`]) to the sky's, so a host's night ambient floor
//!   lights the fog as it lights the ground (WE-9).
//! - GPU timers: each pass is a `RenderDiagnosticsPlugin` span
//!   (`clouds_shadow`, `clouds_trace`, `clouds_resolve`, `clouds_composite`; `shafts` for the
//!   light shaft occlusion's mask and blurs, [`LightShafts`]; `sun_visibility` for the per-pixel
//!   sun visibility march and resolve, [`SunVisibility`]).
//! - Floating origin: the app reports the absolute position of the
//!   origin-relative frame in [`CloudsOrigin`]; texture offsets carry it as a
//!   phase (tiles divide 16 384 m), so clouds never move on origin shifts.
//!
//! Provenance: the density/lighting math in `shaders/` and the noise
//! generators in `sf_atmos` are ported from the owner's Megalophobia project
//! (MIT OR Apache-2.0, ARCHITECTURE §10, 2026-10-12); the architecture
//! (shell, reduced resolution, temporal, LUT lighting, shadow map) is new.

mod aerial_shadow;
mod env_clouds;
mod light2;
mod noise2;
mod shape2;
mod forms;
mod fog_map;
mod fog_translucents;
mod render;
mod shafts;
mod sun_visibility;
mod transparent;
mod weather_map;
#[cfg(test)]
mod env_clouds_gpu_tests;
#[cfg(test)]
mod far_weather_gpu_tests;
#[cfg(test)]
mod shader_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod aerial_shadow_tests;
#[cfg(test)]
mod shafts_tests;
#[cfg(test)]
mod sun_visibility_tests;

pub use aerial_shadow::{
    aerial_height_shadow, wanted_height_shadow, AerialShadow, FarShadowShape, AERIAL_SHADOW, AERIAL_SHADOW_SWITCH, FAR_SHADOW_BIAS, FAR_SHADOW_BIAS_PER_M,
    FAR_SHADOW_FADE_START, FAR_SHADOW_PENUMBRA_MIN, FAR_SHADOW_PENUMBRA_PER_M,
};
pub use env_clouds::{EnvClouds, CLOUDS_ENV, CLOUDS_ENV_FLAT_SHARE, CLOUDS_ENV_SIZE, CLOUDS_ENV_STEPS, CLOUDS_ENV_SWITCH};
pub use fog_translucents::FogTranslucentsPlugin;
pub use shafts::{
    track_sun, LightShafts, ShaftsBloomCamera, ShaftsCamera, ShaftsSun, ShaftsViewParams, SHAFTS_BLOOM, SHAFTS_BLOOM_MAX, SHAFTS_BLOOM_RADIUS,
    SHAFTS_BLOOM_SCALE, SHAFTS_BLOOM_THRESHOLD, SHAFTS_BLOOM_TINT, SHAFTS_ENABLED, SHAFTS_LENGTH, SHAFTS_LOBE_G, SHAFTS_OCCLUSION,
    SHAFTS_OCCLUSION_DEPTH, SHAFTS_OFFSCREEN_FADE, SHAFTS_PASSES, SHAFTS_TAPS, SHAFTS,
};
pub use light2::{CloudLight2, AMBIENT_SCALE, CREASE, SUN_SCALE};
pub use forms::{CloudForms, DrawnForms, DrawnOwnForms, FormsState, FORMS, FORMS_CELL, FORMS_FILL, FORMS_SUN};
pub use shape2::{
    v2_bound, CloudShape2, CURL_M, EROSION, EXTINCTION, FINE_AMOUNT, FINE_TILE, MID_AMOUNT, MID_TILE, ROUGHNESS, SHAPE_TILE,
    SHARPNESS,
};
pub use noise2::{CloudNoise2, Noise2Images, Noise2State, NOISE_DETAIL_KIND, NOISE_SHAPE_KIND, NOISE_V2};
pub use sun_visibility::{aerial_hook, SunVisCamera, SunVisViewParams, SunVisibility, SUN_VIS, SUN_VIS_ADAPTIVE, SUN_VIS_ENABLED, SUN_VIS_HISTORY, SUN_VIS_MAX_DISTANCE, SUN_VIS_SAMPLES, SUN_VIS_SKY, SUN_VIS_SKY_DISTANCE};

/// This crate's tunables (`sky.aerial.*`, `sky.far_shadow.*`, `sky.froxels.*`, `sky.shafts.*`, `sky.sun_vis.*`), for the game's
/// catalogue (`bevyrrowind tunables --md`).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &TRANSLUCENT_FOG_REACH,
    &TRANSLUCENT_FAR_MEDIA, &TRANSLUCENT_DEPTH_CUT, &FAR_WEATHER_VOLUME, &CLOUD_NEAR_EDGES, &VALLEY_FADE, &VALLEY_GROUND_RADIUS,
    &CLOUDS_ENV, &CLOUDS_ENV_SIZE, &CLOUDS_ENV_STEPS, &CLOUDS_ENV_FLAT_SHARE,
    &AERIAL_SHADOW,
    &FAR_SHADOW_PENUMBRA_PER_M,
    &FAR_SHADOW_PENUMBRA_MIN,
    &FAR_SHADOW_BIAS,
    &FAR_SHADOW_BIAS_PER_M,
    &FAR_SHADOW_FADE_START,
    &SHAFTS_ENABLED,
    &SHAFTS_OCCLUSION,
    &SHAFTS_OCCLUSION_DEPTH,
    &SHAFTS_PASSES,
    &SHAFTS_TAPS,
    &SHAFTS_LENGTH,
    &SHAFTS_OFFSCREEN_FADE,
    &SHAFTS_LOBE_G,
    &SHAFTS_BLOOM,
    &SHAFTS_BLOOM_SCALE,
    &SHAFTS_BLOOM_THRESHOLD,
    &SHAFTS_BLOOM_MAX,
    &SHAFTS_BLOOM_TINT,
    &SHAFTS_BLOOM_RADIUS,
    &SUN_VIS_ENABLED,
    &SUN_VIS_SAMPLES,
    &SUN_VIS_ADAPTIVE,
    &NOISE_V2,
    &NOISE_SHAPE_KIND,
    &NOISE_DETAIL_KIND,
    &SHAPE_TILE,
    &MID_TILE,
    &MID_AMOUNT,
    &FINE_TILE,
    &FINE_AMOUNT,
    &EROSION,
    &ROUGHNESS,
    &shape2::CURL_TILE,
    &CURL_M,
    &shape2::LEAN,
    &shape2::TOP_NARROW,
    &SHARPNESS,
    &EXTINCTION,
    &shape2::FIELD_TILE,
    &shape2::SHADOW_SOFTNESS,
    &shape2::SHADOW_STEPS,
    &shape2::MIP_BIAS,
    &FORMS,
    &FORMS_CELL,
    &FORMS_FILL,
    &FORMS_SUN,
    &light2::LIGHT_STEPS,
    &SUN_SCALE,
    &light2::MARCH_STEPS,
    &light2::LIGHT_LOD,
    &light2::LIGHT_STEP0,
    &light2::LIGHT_ERODED,
    &CREASE,
    &AMBIENT_SCALE,
    &light2::AMBIENT_BOTTOM,
    &light2::POWDER_DEPTH,
    &light2::SILVER_LINING,
    &light2::G_FWD,
    &light2::G_BACK,
    &light2::FWD_WEIGHT,
    &SUN_VIS_MAX_DISTANCE,
    &SUN_VIS_HISTORY,
    &SUN_VIS_SKY,
    &SUN_VIS_SKY_DISTANCE,
    &FROXELS_ENABLED,
    &FROXELS_LOCAL_LIGHT_SCALE,
    &CLOUD_CHECKERBOARD,
    &CLOUD_HISTORY_CUBIC,
];
pub use transparent::{FroxelFogExt, FroxelFogMaterial, FroxelVolume};
pub use weather_map::CloudWeatherMap;
pub use fog_map::{FogGround, VALLEY_FADE, VALLEY_GROUND_RADIUS, ValleyFogLook};

use std::sync::{Arc, Mutex};

use bevy_app::{App, Plugin, PostUpdate, Startup, Update};
use bevy_asset::{embedded_asset, Assets, Handle, RenderAssetUsages};
use bevy_camera::Camera;
use bevy_ecs::prelude::*;
use bevy_image::{CompressedImageFormats, Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor, ImageType};
use bevy_camera::visibility::ViewVisibility;
use bevy_light::{AmbientLight, DirectionalLight, DirectionalLightTexture, GlobalAmbientLight, PointLight};
use bevy_math::{DVec3, Vec2, Vec3, Vec4};
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor, TextureViewDimension};
use bevy_shader::load_shader_library;
use bevy_time::Time;
use bevy_transform::components::GlobalTransform;
use bevy_transform::TransformSystems;
use sf_atmos::scroll::TileOffsets;
use sf_atmos::{CloudScroll, CloudSettings, CloudTemporal, FogDrift, FogOffsets, FogSettings, FroxelSettings, NoiseVolumes, ShadowRows, ShadowSlicer, DETAIL_SIZE, SHAPE_SIZE, WEATHER_SIZE};

pub use sf_atmos;

/// Half the side of the cloud shadow map's coverage, meters (16 km square).
pub const SHADOW_HALF_EXTENT: f32 = 8_192.0;

/// The shadow light's world anchor moves in steps of this many meters
/// (the map is toroidal: texels stay put while the camera moves inside a cell).
pub const SHADOW_ANCHOR_CELL: f64 = 2_048.0;

/// The cloud renderer. `settings` seeds [`Clouds`]; `seed` the noise.
#[derive(Clone, Debug, Default)]
pub struct CloudsPlugin {
    pub settings: CloudSettings,
    /// Seeds [`Fog`] (default: no fog).
    pub fog: FogSettings,
    pub seed: u64,
}

/// Strike glows the cloud march lights at once.
pub const GLOWS: usize = 4;
/// A strike glow's light falls to half this far from it unless [`GlowReach`] says otherwise, meters.
pub const GLOW_REACH_M: f32 = 2_500.0;

/// Each of [`Clouds::glows`]' reach, meters.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct GlowReach(pub [f32; GLOWS]);

impl Default for GlowReach {
    fn default() -> Self {
        Self([GLOW_REACH_M; GLOWS])
    }
}

/// What the clouds render with this frame. Weather writes `settings`.
#[derive(Resource, Clone, Debug)]
pub struct Clouds {
    pub settings: CloudSettings,
    /// Draw the clouds (off: nothing renders, no cost).
    pub enabled: bool,
    /// Cloud shadows on the [`CloudShadowLight`].
    pub shadows: bool,
    /// In-cloud lightning glows (`WE4e`): render-space position, intensity (0: unused).
    pub glows: [Vec4; GLOWS],
    /// How the resolve accumulates the cloud history (WE-10 fix 1; the `cloud_history` A/B).
    pub temporal: CloudTemporal,
}

/// Height fog, ground-fog banks and the far fog (weather.md "Fog", F2), drawn
/// by the same node as the clouds: the banks are marched in the cloud trace,
/// the analytic layers applied per pixel in the composite. Weather writes
/// `settings`; with no fog (or `enabled` off) the fog terms cost nothing.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Fog {
    pub settings: FogSettings,
    pub enabled: bool,
    /// The froxel volume near the camera (F3: god rays, shadowed and point-lit
    /// fog); `None` is the Low preset (analytic layers only). High by default.
    pub froxels: Option<FroxelSettings>,
    /// How much of the camera's ambient light ([`view_ambient`]) the fog
    /// in-scatters on top of the sky fill: [`sf_atmos::VIEW_AMBIENT_IN_FOG`]
    /// (1, the same light as the surfaces) by default, 0 the sky alone.
    pub view_ambient: f32,
}

/// `sky.froxels.enabled`: the froxel volume runs (feature-switches.md "Live in Bevy", slice FS-L2). Off,
/// [`CloudFrame::froxels`] is `None` whatever [`Fog::froxels`] holds: the inject and integrate passes
/// (with the inject's cascade, far-map and cloud-shadow taps) are not dispatched, their ping-pong
/// volumes are not requested (the texture cache frees them), [`FroxelVolume`] shrinks to its 1×1×1
/// stand-in marked unwritten (transparent materials fall back to the analytic fog); the analytic
/// height fog, the banks and Bevy's aerial perspective keep drawing. On, the volume comes back with
/// its temporal history invalid for the first frame (no stale smear).
pub const FROXELS_ENABLED: sf_tunables::Def<bool> = sf_tunables::def!(bool "sky.froxels.enabled" = true)
    .help("Volumetric fog near the camera (god rays, shadowed and lamp-lit fog); off keeps the analytic height fog and the sky's haze, and skips the froxel passes")
    .source(sf_tunables::Source::Owner("2026-11-23"))
    .group(sf_tunables::Group::Sky)
    .scope(sf_tunables::Scope::Player)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.froxels.local_light_scale`: multiplies the luminous intensity of the point lights lit into the
/// froxels ([`CloudFrame::fog_lights`]), not the light they cast on surfaces: how strongly lamps and
/// glowing things tint the fog around them.
pub const FROXELS_LOCAL_LIGHT_SCALE: sf_tunables::Def<f32> = sf_tunables::def!(float "sky.froxels.local_light_scale" = 1.0)
    .range(0.0, 500.0)
    .unit(sf_tunables::Unit::Ratio)
    .help("How strongly lamps and glowing things light the volumetric fog around them (1 = physical; surfaces are not affected)")
    .source(sf_tunables::Source::Guess)
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// [`FROXELS_LOCAL_LIGHT_SCALE`]'s live value.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct FogLightScale(pub f32);

impl Default for FogLightScale {
    fn default() -> Self {
        Self(FROXELS_LOCAL_LIGHT_SCALE.default_value())
    }
}

/// The feature switch on [`FROXELS_ENABLED`] (declared here; registered with it by
/// `add_froxel_switch`, slice FS-2b). Its cost is the two compute passes' GPU spans. Fog itself has no tunable yet
/// ([`Fog::enabled`] is the game's), so it requires nothing.
pub const FROXELS: sf_tunables::FeatureSwitch = sf_tunables::FeatureSwitch::new(&FROXELS_ENABLED)
    .label("Volumetric fog (froxels)")
    .category(sf_tunables::Category::Sky)
    .effect(sf_tunables::Effect::Skips)
    .cost(&[sf_tunables::Cost::Gpu("atmos_froxel_inject"), sf_tunables::Cost::Gpu("atmos_froxel_integrate")])
    .at(file!(), line!());

/// [`FROXELS_ENABLED`]'s live value (on by default).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FroxelsEnabled(pub bool);

impl Default for FroxelsEnabled {
    fn default() -> Self {
        Self(true)
    }
}

/// `sky.translucent_fog.reach_m`: how far the translucent media volume reaches ([`FroxelVolume`]: the
/// froxels' slices continued at the same ratio per slice, `sf_atmos::translucent::TranslucentGrid`).
/// A blended surface past it takes the last slice's medium.
pub const TRANSLUCENT_FOG_REACH: sf_tunables::Def<f32> = sf_tunables::def!(float "sky.translucent_fog.reach_m" = 32_000.0)
    .range(1_000.0, 200_000.0)
    .unit(sf_tunables::Unit::Meters)
    .help("How far the fog and haze volume that blended surfaces read reaches; past it they take its last slice")
    .source(sf_tunables::Source::BevyDefault("bevy_pbr::AtmosphereSettings::aerial_view_lut_max_distance"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.translucent_fog.far_media`: blended surfaces get the analytic fog layers past the froxels
/// and the aerial perspective, as opaque pixels do from the composite and `render_sky` (BG-16;
/// Hillaire 2020, EGSR, section 5.4). Off: the froxels' fog alone, held at their far end.
pub const TRANSLUCENT_FAR_MEDIA: sf_tunables::Def<bool> = sf_tunables::def!(bool "sky.translucent_fog.far_media" = true)
    .help("Blended surfaces (energy fields, glass, sails, smoke) take the far fog and the sky's haze like solid ones; off = only the near volumetric fog reaches them")
    .source(sf_tunables::Source::Industry("Hillaire 2020 (EGSR) section 5.4; UE Sky Atmosphere aerial perspective volume on transparent meshes"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.translucent_fog.depth_cut` (BG-357): the media pass stops each tile's column behind the furthest solid
/// pixel there: blended surfaces are depth tested, so nothing reads the texels past it. The same picture; off
/// is the A/B arm. Off with MSAA (the pass reads a single-sample depth).
pub const TRANSLUCENT_DEPTH_CUT: sf_tunables::Def<bool> = sf_tunables::def!(bool "sky.translucent_fog.depth_cut" = true)
    .help("The fog volume for blended surfaces is only computed as far as the solid scene behind them, not through the ground and walls: same picture, less GPU time")
    .source(sf_tunables::Source::Industry("UE5 volumetric fog, r.VolumetricFog.ConservativeDepth: froxels behind the scene depth are skipped"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.far_weather.volume` (BG-291, BG-293): distant rain curtains and fog by location in their own volume,
/// read at each pixel's own distance. Off: in the half-resolution cloud colour (the A/B arm: blocky ridges,
/// all or none of a curtain on a blended surface inside it).
pub const FAR_WEATHER_VOLUME: sf_tunables::Def<bool> = sf_tunables::def!(bool "sky.far_weather.volume" = true)
    .help("Distant rain and fog are read at each pixel's own distance; off = drawn with the clouds at half resolution (blocky along far ridges)")
    .source(sf_tunables::Source::Industry("Wronski 2014 and Hillaire 2015 camera volumes of light and transmittance; Hillaire 2020 section 5.4"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.clouds.near_edges` (BG-291): [`CloudNearEdges`].
pub const CLOUD_NEAR_EDGES: sf_tunables::Def<bool> = sf_tunables::def!(bool "sky.clouds.near_edges" = true)
    .help("Clouds in front of a far ridge reach its outline; off = they stop short of it in blocks")
    .source(sf_tunables::Source::Industry("UE5 volumetric clouds and Nubis: the min and max depth of each low-resolution texel, depth-aware upsample; Hillaire 2020"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// The feature switch on [`TRANSLUCENT_FAR_MEDIA`]; its cost is the media pass's GPU span.
pub const TRANSLUCENT_MEDIA: sf_tunables::FeatureSwitch = sf_tunables::FeatureSwitch::new(&TRANSLUCENT_FAR_MEDIA)
    .label("Far fog and haze on blended surfaces")
    .category(sf_tunables::Category::Sky)
    .effect(sf_tunables::Effect::Hides)
    .cost(&[sf_tunables::Cost::Gpu("atmos_translucent_media")])
    .at(file!(), line!());

/// The translucent media volume's settings (bound from the `sky.translucent_fog.*` tunables).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct TranslucentMedia {
    /// [`TRANSLUCENT_FOG_REACH`].
    pub reach_m: f32,
    /// [`TRANSLUCENT_FAR_MEDIA`].
    pub far_media: bool,
    /// [`FAR_WEATHER_VOLUME`].
    pub far_volume: bool,
    /// [`TRANSLUCENT_DEPTH_CUT`].
    pub depth_cut: bool,
}

impl Default for TranslucentMedia {
    fn default() -> Self {
        Self { reach_m: TRANSLUCENT_FOG_REACH.default_value(), far_media: TRANSLUCENT_FAR_MEDIA.default_value(), far_volume: FAR_WEATHER_VOLUME.default_value(), depth_cut: TRANSLUCENT_DEPTH_CUT.default_value() }
    }
}

impl Fog {
    /// The froxel grid that runs this frame: the settings, while the fog draws and the switch is on.
    #[must_use]
    pub fn running_froxels(&self, switch: FroxelsEnabled) -> Option<FroxelSettings> {
        self.froxels.filter(|_| self.settings.any() && self.plans_froxels(switch))
    }

    /// Whether the froxels can run this session (their pipelines are planned, BG-233): the switches
    /// alone, not whether the weather has fog now (a session that starts indoors has none yet).
    #[must_use]
    pub fn plans_froxels(&self, switch: FroxelsEnabled) -> bool {
        self.froxels.is_some() && self.enabled && switch.0
    }
}

/// The fog bank modulation is depth-aware at depth edges (FOG-BANK, FG-7; on by default): the
/// trace records it at the nearest and furthest depth of its window and the composite
/// interpolates by each pixel's depth ([`sf_atmos::bank_edges`]). `false`: the furthest-depth
/// value alone, picked by population (the old path, an A/B).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FogBankEdges(pub bool);

impl Default for FogBankEdges {
    fn default() -> Self {
        Self(true)
    }
}

/// The clouds sit inside the fog column (WE12-FIX, WE-12; on by default): the composite
/// evaluates the fog to the cloud's depth too and puts only that part in front of the clouds
/// ([`sf_atmos::compose_fog_split`]), and the trace composes the far weather in front of the
/// deck or behind it by distance. `false`: the old order, the whole column and the far weather
/// in front of the clouds (wrong from above or inside the deck; the A/B).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FogCloudSplit(pub bool);

impl Default for FogCloudSplit {
    fn default() -> Self {
        Self(true)
    }
}

/// Stable cloud silhouettes (S1, WE-14; on by default): under the checkerboard the trace takes
/// its depth window over the whole block ([`sf_atmos::temporal::depth_window`]) and classes the
/// block along its centre ray, so a block's open/cut class doesn't flip with the checkerboard
/// phase; a texel whose history was rejected shows the mean of its same-population neighbours
/// ([`sf_atmos::temporal::mismatch_fallback`]) and the stored cloud distance is accumulated like
/// the colour (the composite's occlusion test reads it). `false` (`--off cloudedge`): the old
/// window centred on the traced pixel, the raw sample and the last sample's distance (the A/B).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloudEdgeStable(pub bool);

impl Default for CloudEdgeStable {
    fn default() -> Self {
        Self(true)
    }
}

/// Low clouds in front of far terrain follow its outline (BG-291; [`CLOUD_NEAR_EDGES`]): a trace texel that sees a ridge and
/// the sky behind it keeps its clouds up to the sky AND up to the ridge, and the ridge's pixels take the second
/// ([`sf_atmos::cloud_edges`]). `false`: the sky's alone, which the ridge's pixels drop as lying behind them (the A/B).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloudNearEdges(pub bool);

impl Default for CloudNearEdges {
    fn default() -> Self {
        Self(CLOUD_NEAR_EDGES.default_value())
    }
}

/// The storm cloud shape (S3, WE-15; on by default): in a storm the shape noise runs in world
/// altitude, the top follows coverage (domed cells), an anvil spreads near the top, the base is
/// ragged and cells shrink by threshold toward the region edge (`sf_atmos::combine_density_shaped`).
/// Calm decks never change. `false` (`--off cbshape`): the old storm profile (the A/B).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CumulonimbusShape(pub bool);

impl Default for CumulonimbusShape {
    fn default() -> Self {
        Self(true)
    }
}

/// The far storm's shape (CW-1, [`sf_atmos::StormShape`]; on by default): distant rain hangs
/// under the clouds' thick cores, its region edge is re-blended over `edge_m` with noise, and
/// the far medium is integrated analytically. `enabled: false` (`--off stormshape`): the `WE4d`
/// far weather (the region column, the A/B). A game sets the edge in metres through its adapter.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct FarStormShape(pub sf_atmos::StormShape);

/// A height-field shadow for the froxels' sun light past the cascades (the
/// terrain's shadow-height map, handed over by the app): `Rg16Float` texels of
/// (shadow height − base, occluder distance), meters; `params` = render-space
/// (min x, min z, 1 / extent, base height), extent 0 = none.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct FogShadowHeights {
    pub image: Option<Handle<Image>>,
    pub params: Vec4,
}

/// The absolute world position (meters) of the origin of origin-relative
/// coordinates (`big_space`: the floating origin cell's corner). Apps without
/// a floating origin leave it at zero. Write it before [`CloudSystems::Drive`]
/// in the frame the origin moves, or the clouds jump by a cell for a frame.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct CloudsOrigin(pub DVec3);

/// The plugin's systems.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloudSystems {
    /// `PostUpdate`, after transform propagation: wind, texture offsets from
    /// [`CloudsOrigin`], the shadow light, and the frame's uniform data.
    Drive,
}

/// Render clouds for this camera (it also needs Bevy's `AtmosphereSettings`).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct CloudCamera;

/// The directional light (the sun) that receives the cloud shadow map.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct CloudShadowLight;

/// The noise and shadow-map images (the noise appears once generated).
#[derive(Resource, Clone, Debug, Default)]
pub struct CloudImages {
    pub noise: Option<NoiseImages>,
    pub shadow: Handle<Image>,
}

#[derive(Clone, Debug)]
pub struct NoiseImages {
    pub shape: Handle<Image>,
    pub detail: Handle<Image>,
    pub weather: Handle<Image>,
    /// Spatio-temporal blue noise for the march jitter ([`STBN_KTX2`]).
    pub blue_noise: Handle<Image>,
}

#[derive(Resource, Default)]
struct NoiseJob(Arc<Mutex<Option<NoiseVolumes>>>);

#[derive(Resource, Default)]
struct Scroll(CloudScroll);

#[derive(Resource, Default)]
struct Slicer(ShadowSlicer);

#[derive(Resource, Default)]
struct Drift(FogDrift);

/// Per-frame values the render world needs (extracted).
#[derive(Resource, Clone, Debug, Default)]
#[allow(clippy::struct_excessive_bools, reason = "independent per-frame switches")]
pub(crate) struct CloudFrame {
    pub active: bool,
    /// The cloud or fog passes are switched on, whatever the weather (their pipelines are planned
    /// for the camera targets, BG-233).
    pub planned: bool,
    /// The froxel passes too ([`Fog::plans_froxels`]).
    pub planned_froxels: bool,
    /// The clouds draw (`active` may hold for the fog alone).
    pub clouds: bool,
    pub glows: [Vec4; GLOWS],
    /// [`GlowReach`].
    pub glow_reach: Vec4,
    pub settings: CloudSettings,
    pub temporal: CloudTemporal,
    /// The fog, when it draws.
    pub fog: Option<FogSettings>,
    /// [`FogBankEdges`].
    pub fog_bank_edges: bool,
    /// [`FogCloudSplit`].
    pub fog_cloud_split: bool,
    /// [`CloudEdgeStable`].
    pub cloud_edge_stable: bool,
    /// [`CloudNearEdges`].
    pub cloud_near_edges: bool,
    /// [`CumulonimbusShape`].
    pub cb_shape: bool,
    /// The cloudscape density runs ([`shape2::v2_bound`]); its knobs (tiles snapped), offsets and
    /// curl image (CL-2).
    pub noise_v2: bool,
    pub shape2: Option<sf_atmos::Shape2>,
    pub light2: Option<sf_atmos::Light2>,
    pub offsets2: sf_atmos::TileOffsets2,
    pub curl: Option<Handle<Image>>,
    /// The v2 weather field (cloudscape `FS_WEATHER`) while v2 runs.
    pub field: Option<Handle<Image>>,
    /// The sculpted forms ([`forms`]) while they are on and baked, on the v2 density only.
    pub forms: Option<DrawnForms>,
    /// [`FarStormShape`].
    pub storm_shape: sf_atmos::StormShape,
    /// [`FarShadowShape`] (the froxels' far-shadow rule).
    pub far_shape: FarShadowShape,
    /// The camera's ambient radiance × [`Fog::view_ambient`] (linear RGB),
    /// added to the fog's sky fill.
    pub fog_ambient: Vec3,
    pub fog_offsets: FogOffsets,
    pub offsets: TileOffsets,
    /// Wind displacement this frame (world X, Z), meters.
    pub wind_step: Vec2,
    pub origin: DVec3,
    /// The cloud shadow map's mean (`CloudSettings::mean_shadow`), and the share of the key light the clouds scatter.
    pub shadow_mean: f32,
    pub deck_sun: f32,
    pub images: CloudImages,
    /// Shadow map basis: center, light-plane axes (× half extent), toward the light.
    pub shadow: Option<ShadowBasis>,
    /// The froxel grid, when the froxels run (F3).
    pub froxels: Option<FroxelSettings>,
    /// The point lights lit into the froxels: (position, range), (colour × cd).
    pub fog_lights: Vec<[Vec4; 2]>,
    /// The terrain's shadow-height map and its params ([`FogShadowHeights`]).
    pub far_map: Option<(Handle<Image>, Vec4)>,
    /// The translucent media volume ([`FroxelVolume`]: transparent materials read it): its image,
    /// size and lookup params (near, reach, slices, written), written by the media pass.
    pub volume: Option<(Handle<Image>, [u32; 3], Vec4)>,
    /// [`TranslucentMedia::far_media`].
    pub far_media: bool,
    /// [`TranslucentMedia::depth_cut`].
    pub media_depth_cut: bool,
    /// [`TranslucentMedia::far_volume`].
    pub far_volume: bool,
    /// [`EnvClouds`].
    pub env: EnvClouds,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ShadowBasis {
    pub center: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub light_dir: Vec3,
    /// The camera (each texel holds its repeat nearest the camera).
    pub camera: Vec3,
    pub rows: ShadowRows,
}

impl Plugin for CloudsPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "shaders/cloud_common.wesl");
        load_shader_library!(app, "shaders/cloud_density.wesl");
        load_shader_library!(app, "shaders/fog.wesl");
        load_shader_library!(app, "shaders/valley_fog.wesl");
        load_shader_library!(app, "shaders/key_light.wesl");
        load_shader_library!(app, "shaders/fog_bank.wesl");
        load_shader_library!(app, "shaders/bank_edges.wesl");
        load_shader_library!(app, "shaders/froxel_common.wesl");
        load_shader_library!(app, "shaders/far_weather.wesl");
        load_shader_library!(app, "shaders/storm_march.wesl");
        load_shader_library!(app, "shaders/shafts_common.wesl");
        load_shader_library!(app, "shaders/sun_visibility.wesl");
        load_shader_library!(app, "shaders/sun_vis_common.wesl");
        embedded_asset!(app, "shaders/sun_vis_march.wesl");
        embedded_asset!(app, "shaders/sun_vis_resolve.wesl");
        embedded_asset!(app, "shaders/shafts_mask.wesl");
        embedded_asset!(app, "shaders/shafts_blur.wesl");
        embedded_asset!(app, "shaders/shafts_bloom.wesl");
        embedded_asset!(app, "shaders/shafts_apply.wesl");
        embedded_asset!(app, "shaders/transparent_fog.wesl");
        embedded_asset!(app, "shaders/cloud_trace.wesl");
        embedded_asset!(app, "shaders/cloud_resolve.wesl");
        embedded_asset!(app, "shaders/cloud_composite.wesl");
        embedded_asset!(app, "shaders/cloud_shadow.wesl");
        embedded_asset!(app, "shaders/fog_light.wesl");
        embedded_asset!(app, "shaders/cloud_irradiance.wesl");
        embedded_asset!(app, "shaders/cloud_env.wesl");
        embedded_asset!(app, "shaders/cloud_env_apply.wesl");
        embedded_asset!(app, "shaders/cloud_irradiance_sum.wesl");
        embedded_asset!(app, "shaders/froxel_inject.wesl");
        embedded_asset!(app, "shaders/froxel_integrate.wesl");
        embedded_asset!(app, "shaders/translucent_media.wesl");
        embedded_asset!(app, "shaders/far_weather_march.wesl");
        embedded_asset!(app, "shaders/fog_map.wesl");
        embedded_asset!(app, "shaders/valley_march.wesl");

        let job = NoiseJob::default();
        let slot = job.0.clone();
        let seed = self.seed;
        std::thread::Builder::new()
            .name("cloud noise".into())
            .spawn(move || {
                let started = std::time::Instant::now();
                let volumes = NoiseVolumes::generate(seed);
                log::info!("cloud noise generated in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
                if let Ok(mut s) = slot.lock() {
                    *s = Some(volumes);
                }
            })
            .ok();

        if !app.is_plugin_added::<sf_render_order_bevy::RenderOrderPlugin>() {
            // `TranslucentFog` and the `translucent_fog` shader module `transparent_fog.wesl` imports.
            app.add_plugins(sf_render_order_bevy::RenderOrderPlugin);
        }
        app.insert_resource(Clouds { settings: self.settings, enabled: true, shadows: true, glows: [Vec4::ZERO; GLOWS], temporal: CloudTemporal::default() })
            .insert_resource(Fog { settings: self.fog, enabled: true, froxels: Some(FroxelSettings::high()), view_ambient: sf_atmos::VIEW_AMBIENT_IN_FOG })
            .init_resource::<GlowReach>()
            .init_resource::<FogBankEdges>()
            .init_resource::<FogCloudSplit>()
            .init_resource::<CloudEdgeStable>()
            .init_resource::<CloudNearEdges>()
            .init_resource::<CumulonimbusShape>()
            .init_resource::<FarStormShape>()
            .init_resource::<FogShadowHeights>()
            .init_resource::<FroxelVolume>()
            .add_plugins(bevy_pbr::MaterialPlugin::<FroxelFogMaterial>::default())
            .add_systems(PostUpdate, (transparent::update_volume, transparent::fix_new_materials).chain().before(CloudSystems::Drive))
            .init_resource::<Drift>()
            .insert_resource(job)
            .init_resource::<Scroll>()
            .init_resource::<Slicer>()
            .init_resource::<CloudsOrigin>()
            .init_resource::<CloudImages>()
            .init_resource::<CloudFrame>()
            .add_systems(Startup, create_shadow_image)
            .add_systems(Update, (poll_noise, noise2::update_noise2, forms::update_forms).chain())
            .add_systems(PostUpdate, drive.in_set(CloudSystems::Drive).after(TransformSystems::Propagate));
        add_froxel_switch(app);
        // AS (aerial-shadow.md): the far-shadow tunables and the aerial view LUT's height shadow.
        aerial_shadow::build(app);
        // CL-1 (weather/clouds.md "Port source: cloudscape"): the noise v2 tunables and textures.
        noise2::build(app);
        // CL-2 (clouds.md Design 2): the cloudscape density's knobs.
        shape2::build(app);
        // The sculpted cloud forms (weather/cloud-forms.md): the switch, the placement, the bake.
        forms::build(app);
        // CL-4/5 (clouds.md Design 4-5): the cloudscape lighting's knobs.
        light2::build(app);
        // LSO (aerial-shadow.md "S3"): the light shaft occlusion's tunables and passes.
        shafts::build(app);
        // A2 (aerial-shadow.md "Architecture review"): the sun-visibility pass and its tunables.
        sun_visibility::build(app);
        env_clouds::build(app);
        render::build(app);
    }

    fn finish(&self, app: &mut App) {
        render::finish(app);
    }
}

/// `sky.clouds.checkerboard`: the cloud trace runs a quarter of the half-resolution pixels per frame
/// ([`sf_atmos::CloudQuality::checkerboard`], on in every preset but `ULTRA`). Off traces every half-res
/// pixel each frame: about 4x the trace pass, edges 2.68 -> 1.80 half-res texels wide (`sf_atmos`
/// `temporal_edge_tests`, 2026-12-14). Live: the trace target is sized per frame.
pub const CLOUD_CHECKERBOARD: sf_tunables::Def<bool> = sf_tunables::def!(bool "sky.clouds.checkerboard" = true)
    .help("Clouds trace a quarter of their pixels per frame (cheap, softer edges); off traces them all every frame (sharper, about 4x the trace cost)")
    .source(sf_tunables::Source::BevyDefault("sf_atmos::CloudQuality::HIGH.checkerboard"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.clouds.history.cubic` ([`CloudTemporal::cubic_history`], WE-23): the resolve fetches the colour
/// history with a Catmull-Rom filter (4x4 taps) where they all hold the texel's population, bilinear
/// elsewhere. Off: bilinear everywhere (the edge width 2.68 half-res texels instead of 2.11, the A/B).
pub const CLOUD_HISTORY_CUBIC: sf_tunables::Def<bool> = sf_tunables::def!(bool "sky.clouds.history.cubic" = true)
    .help("Clouds keep sharper edges over time (a finer filter on last frame's clouds); off: the softer filter")
    .source(sf_tunables::Source::Industry("TAA history resampled with Catmull-Rom (Jimenez 2016 Filmic SMAA); edge 2.68 -> 2.11 half-res texels, sf_atmos print_cloud_edge_width"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// FS-L2 (feature-switches.md "Live in Bevy"): [`FroxelsEnabled`] and its tunable [`FROXELS_ENABLED`].
fn add_froxel_switch(app: &mut App) {
    app.init_resource::<FroxelsEnabled>();
    let _bound = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &FROXELS_ENABLED).bind_resource(|f: &mut FroxelsEnabled, on| f.0 = on);
    sf_tunables_bevy::TunablesAppExt::add_feature_switch(app, &FROXELS);
    app.init_resource::<FogLightScale>();
    let _bound = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &FROXELS_LOCAL_LIGHT_SCALE).bind_resource(|s: &mut FogLightScale, v| s.0 = v);
    app.init_resource::<TranslucentMedia>();
    let _bound = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &TRANSLUCENT_FOG_REACH).bind_resource(|m: &mut TranslucentMedia, v| m.reach_m = v);
    let _bound = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &TRANSLUCENT_FAR_MEDIA).bind_resource(|m: &mut TranslucentMedia, on| m.far_media = on);
    let _bound = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &TRANSLUCENT_DEPTH_CUT).bind_resource(|m: &mut TranslucentMedia, on| m.depth_cut = on);
    let _bound = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &FAR_WEATHER_VOLUME).bind_resource(|m: &mut TranslucentMedia, on| m.far_volume = on);
    app.init_resource::<CloudNearEdges>();
    let _bound = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &CLOUD_NEAR_EDGES).bind_resource(|c: &mut CloudNearEdges, on| c.0 = on);
    sf_tunables_bevy::TunablesAppExt::add_feature_switch(app, &TRANSLUCENT_MEDIA);
    let _bound = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &CLOUD_CHECKERBOARD)
        .bind_resource(|c: &mut Clouds, on| c.settings.quality.checkerboard = on);
    let _bound = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &CLOUD_HISTORY_CUBIC)
        .bind_resource(|c: &mut Clouds, on| c.temporal.cubic_history = on);
}

fn create_shadow_image(mut images: ResMut<Assets<Image>>, mut cloud_images: ResMut<CloudImages>, clouds: Res<Clouds>) {
    let size = clouds.settings.quality.shadow_size.max(16);
    let mut image = Image::new_target_texture(size, size, TextureFormat::R8Unorm, None);
    image.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;
    image.data = Some(vec![255; (size * size) as usize]);
    // Bevy samples light textures with the first decal image's sampler:
    // bilinear (soft but crisp edges at 16 m texels) and repeating (tiled).
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::default()
    });
    cloud_images.shadow = images.add(image);
}

fn noise_image(size: Extent3d, dimension: TextureDimension, data: Vec<u8>, format: TextureFormat) -> Image {
    Image::new(size, dimension, data, format, RenderAssetUsages::RENDER_WORLD)
}

fn poll_noise(job: Res<NoiseJob>, mut images: ResMut<Assets<Image>>, mut cloud_images: ResMut<CloudImages>) {
    if cloud_images.noise.is_some() {
        return;
    }
    let Some(volumes) = job.0.lock().ok().and_then(|mut s| s.take()) else { return };
    let cube = |n: u32| Extent3d { width: n, height: n, depth_or_array_layers: n };
    cloud_images.noise = Some(NoiseImages {
        shape: images.add(noise_image(cube(SHAPE_SIZE), TextureDimension::D3, volumes.shape, TextureFormat::Rg8Unorm)),
        detail: images.add(noise_image(cube(DETAIL_SIZE), TextureDimension::D3, volumes.detail, TextureFormat::R8Unorm)),
        weather: images.add(noise_image(
            Extent3d { width: WEATHER_SIZE, height: WEATHER_SIZE, depth_or_array_layers: 1 },
            TextureDimension::D2,
            volumes.weather,
            TextureFormat::Rgba8Unorm,
        )),
        blue_noise: images.add(blue_noise_image()),
    });
}

/// Spatio-temporal blue noise (NVIDIA STBN, 128² × 32 layers, Wolfe et al. 2022) for the cloud
/// march jitter: the texture Bevy 0.20 ships in `bevy_pbr` behind its `bluenoise_texture`
/// feature (MIT/Apache with Bevy), read from our vendored copy so that feature's other users
/// (contact shadows, SSR) keep their noise. The shaders read `.x`.
const STBN_KTX2: &[u8] = include_bytes!("../../../vendor/bevy_pbr/src/bluenoise/stbn.ktx2");

/// [`STBN_KTX2`] as a 2D array image; a 1×1 one (the shaders then fall back to gradient noise)
/// if this build can't decode KTX2.
fn blue_noise_image() -> Image {
    let decoded = Image::from_buffer(STBN_KTX2, ImageType::Extension("ktx2"), CompressedImageFormats::NONE, false, ImageSampler::Default, RenderAssetUsages::RENDER_WORLD);
    let mut image = decoded.unwrap_or_else(|e| {
        log::error!("cloud blue noise: {e}; the march jitter falls back to gradient noise");
        noise_image(Extent3d { width: 1, height: 1, depth_or_array_layers: 2 }, TextureDimension::D2, vec![0; 8], TextureFormat::Rgba8Unorm)
    });
    image.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
    image
}

type ShadowLightItem = (Entity, &'static mut GlobalTransform, Has<DirectionalLightTexture>, Option<&'static bevy_pbr::DirectionalLightAtmosphereScatter>);
type ShadowLightFilter = (With<CloudShadowLight>, With<DirectionalLight>, Without<CloudCamera>);
/// Point lights the froxels may light (disjoint from the shadow light's mutable transform).
type FogLightQuery<'w, 's> = Query<'w, 's, (&'static PointLight, &'static GlobalTransform, &'static ViewVisibility), Without<DirectionalLight>>;
/// The fog and its A/B switches, as one [`drive`] parameter (Bevy's 16-parameter limit).
/// The v2 clouds' inputs to [`drive`] (CL-2..CL-5): the bound images, the v2 switch and state, the knobs.
type CloudV2Inputs<'w> = (Res<'w, CloudImages>, Res<'w, CloudNoise2>, Res<'w, Noise2State>, Res<'w, CloudShape2>, Res<'w, CloudLight2>, (Res<'w, CloudForms>, Res<'w, FormsState>));

type FogSwitches<'w> = (Res<'w, Fog>, Res<'w, FogBankEdges>, Res<'w, FogCloudSplit>, Res<'w, FarStormShape>, (Res<'w, CloudEdgeStable>, Res<'w, CloudNearEdges>, Res<'w, EnvClouds>), Res<'w, CumulonimbusShape>, Res<'w, FarShadowShape>, Res<'w, FroxelsEnabled>);

/// Advances the wind, computes the texture offsets, places the shadow
/// light's texture around the camera, and fills [`CloudFrame`]. Runs after
/// transform propagation so the camera and origin are this frame's.
#[allow(clippy::too_many_arguments)]
fn drive(
    mut commands: Commands,
    time: Res<Time>,
    (clouds, glow_reach): (Res<Clouds>, Res<GlowReach>),
    (fog, bank_edges, cloud_split, storm_shape, (edge_stable, near_edges, env), cb_shape, far_shape, froxels_on): FogSwitches,
    origin: Res<CloudsOrigin>,
    (images, noise2_want, noise2_state, shape2, look2, (forms_want, forms_state)): CloudV2Inputs,
    mut scroll: ResMut<Scroll>,
    mut slicer: ResMut<Slicer>,
    mut drift: ResMut<Drift>,
    mut frame: ResMut<CloudFrame>,
    cameras: Query<(&GlobalTransform, &Camera, Option<&AmbientLight>), With<CloudCamera>>,
    global_ambient: Option<Res<GlobalAmbientLight>>,
    mut lights: Query<ShadowLightItem, ShadowLightFilter>,
    point_lights: FogLightQuery,
    heights: Res<FogShadowHeights>,
    (volume, media, light_scale, weather_map): (Res<FroxelVolume>, Res<TranslucentMedia>, Res<FogLightScale>, Option<Res<CloudWeatherMap>>),
) {
    let s = clouds.settings;
    let dt = time.delta_secs_f64();
    scroll.0.advance(s.weather.wind, s.look.evolve, dt, s.look.shape_tile);
    let active_camera = cameras.iter().find(|(_, c, _)| c.is_active);
    let camera = active_camera.map(|(t, _, _)| t.translation());
    let ambient = view_ambient(active_camera.and_then(|(_, _, a)| a), global_ambient.as_deref());
    // A foggy valley elsewhere on the weather map draws from here too (weather/fog.md "Valley fog").
    let fog_on = fog.enabled && (fog.settings.any() || weather_map.as_ref().is_some_and(|m| m.valley_most() > 0.0));
    if fog_on {
        drift.0.advance(fog.settings.wind, dt);
    }
    let active = (clouds.enabled || fog_on) && camera.is_some() && images.noise.is_some();

    let mut shadow = None;
    // The clouds scatter what the sky gets of the sun (its `DirectionalLightAtmosphereScatter`), not the whole beam.
    let mut deck_sun = s.deck.sun;
    for (entity, mut transform, has_texture, scatter) in &mut lights {
        deck_sun = s.deck.sun * scatter.map_or(1.0, |s| s.0);
        let want = active && clouds.enabled && clouds.shadows;
        if want != has_texture {
            if want {
                commands.entity(entity).insert(DirectionalLightTexture { image: images.shadow.clone(), tiled: true });
            } else {
                commands.entity(entity).remove::<DirectionalLightTexture>();
            }
        }
        let Some(cam) = camera.filter(|_| want) else {
            slicer.0.invalidate();
            continue;
        };
        // Toroidal map (`sf_atmos::shadow`): the light texture repeats and the
        // light sits at a world anchor that moves in whole cells, so texels
        // stay fixed in the world (no swimming, across origin shifts too) and
        // can refresh a band of rows per frame.
        let absolute = origin.0 + cam.as_dvec3();
        #[allow(clippy::cast_possible_truncation)]
        let cell = [(absolute.x / SHADOW_ANCHOR_CELL).floor() as i64, (absolute.z / SHADOW_ANCHOR_CELL).floor() as i64];
        #[allow(clippy::cast_precision_loss)]
        let anchor = (DVec3::new(cell[0] as f64 * SHADOW_ANCHOR_CELL, 0.0, cell[1] as f64 * SHADOW_ANCHOR_CELL) - origin.0).as_vec3();
        let rotation = transform.rotation();
        *transform = GlobalTransform::from(bevy_transform::components::Transform {
            translation: anchor,
            rotation,
            scale: Vec3::new(SHADOW_HALF_EXTENT, SHADOW_HALF_EXTENT, 1.0),
        });
        let light_dir = rotation * Vec3::Z;
        // A turn of the light moves the pattern near the camera by about
        // (anchor distance + 1 km of near field) × angle.
        let lever = (cam - anchor).with_y(0.0).length() + 1_000.0;
        let rows = slicer.0.rows(s.quality.shadow_size.max(16), s.quality.shadow_slices, cell, light_dir, &s.weather, lever);
        shadow = Some(ShadowBasis {
            center: anchor,
            x: rotation * Vec3::X * SHADOW_HALF_EXTENT,
            y: rotation * Vec3::Y * SHADOW_HALF_EXTENT,
            light_dir,
            camera: cam,
            rows,
        });
    }

    let noise_v2 = v2_bound(*noise2_want, &noise2_state, &images);
    let shape2 = shape2.0.snapped();
    *frame = CloudFrame {
        noise_v2,
        shape2: Some(shape2),
        light2: Some(look2.0),
        offsets2: scroll.0.offsets2([origin.0.x, origin.0.z], &shape2),
        curl: noise2_state.images().filter(|_| noise_v2).map(|i| i.curl.clone()),
        field: noise2_state.images().filter(|_| noise_v2).map(|i| i.field.clone()),
        forms: forms_state.drawn(&forms_want, shape2.field_tile_m).filter(|_| noise_v2),
        active,
        planned: clouds.enabled || fog.enabled,
        planned_froxels: fog.plans_froxels(*froxels_on),
        clouds: clouds.enabled,
        fog: fog_on.then_some(fog.settings),
        fog_bank_edges: bank_edges.0,
        fog_cloud_split: cloud_split.0,
        cloud_edge_stable: edge_stable.0,
        cloud_near_edges: near_edges.0,
        cb_shape: cb_shape.0,
        storm_shape: storm_shape.0,
        far_shape: *far_shape,
        fog_ambient: sf_atmos::fog_fill(Vec3::ZERO, ambient, fog.view_ambient),
        fog_offsets: drift.0.offsets([origin.0.x, origin.0.z], &fog.settings.banks),
        glows: clouds.glows,
        glow_reach: Vec4::from_array(glow_reach.0),
        settings: s,
        temporal: clouds.temporal,
        offsets: scroll.0.offsets([origin.0.x, origin.0.z], &s.look),
        #[allow(clippy::cast_possible_truncation)]
        wind_step: s.weather.wind * dt as f32,
        origin: origin.0,
        deck_sun,
        shadow_mean: s.mean_shadow(shadow.map_or(1.0, |b: ShadowBasis| b.light_dir.y)),
        froxels: fog.running_froxels(*froxels_on),
        fog_lights: camera.zip(fog.running_froxels(*froxels_on)).map(|(cam, f)| fog_lights(cam, &f, light_scale.0, &point_lights)).unwrap_or_default(),
        far_map: heights.image.clone().map(|i| (i, heights.params)),
        volume: Some((volume.image.clone(), volume.size, volume.params)),
        far_media: media.far_media,
        media_depth_cut: media.depth_cut,
        far_volume: media.far_volume,
        env: *env,
        images: images.clone(),
        shadow,
    };
}

/// The cloud shadow map's mean transmission for a sky `mean_cover` (`[0, 1]`) at
/// `shadow_strength`, without breaks (`CloudSettings::mean_shadow`).
#[must_use]
pub fn mean_cloud_shadow(mean_cover: f32, shadow_strength: f32) -> f32 {
    (1.0 - mean_cover.clamp(0.0, 1.0) * shadow_strength.clamp(0.0, 1.0) * 0.6).clamp(0.0, 1.0)
}

/// The flat ambient radiance that lights the camera's surfaces (linear RGB,
/// `color × brightness`, as Bevy's PBR shades `AmbientLight`): the camera's
/// own [`AmbientLight`] when it has one, else the [`GlobalAmbientLight`]
/// (Bevy's rule). The fog adds it to its sky fill ([`Fog::view_ambient`]).
pub fn view_ambient(camera: Option<&AmbientLight>, global: Option<&GlobalAmbientLight>) -> Vec3 {
    let (color, brightness) = match (camera, global) {
        (Some(a), _) => (a.color, a.brightness),
        (None, Some(g)) => (g.color, g.brightness),
        (None, None) => return Vec3::ZERO,
    };
    let c = color.to_linear();
    Vec3::new(c.red, c.green, c.blue) * brightness
}

/// The point lights the froxels light (weather.md "Fog", F3: lanterns in fog):
/// visible ones whose range reaches into the froxel range, nearest first, at
/// most `max_lights`. Colour × luminous intensity (lm / 4π, as Bevy shades
/// point lights) × `scale` ([`FROXELS_LOCAL_LIGHT_SCALE`]); unshadowed (a named limit: Bevy's cube shadow maps aren't
/// sampled in the fog).
fn fog_lights(camera: Vec3, froxels: &FroxelSettings, scale: f32, lights: &FogLightQuery) -> Vec<[Vec4; 2]> {
    let mut found: Vec<(f32, [Vec4; 2])> = lights
        .iter()
        .filter(|(l, _, v)| v.get() && l.intensity > 0.0 && l.range > 0.0)
        .filter_map(|(l, t, _)| {
            let p = t.translation();
            let d = p.distance(camera);
            (d < froxels.far + l.range).then(|| {
                let c = l.color.to_linear();
                let cd = scale * l.intensity / (4.0 * std::f32::consts::PI);
                (d, [p.extend(l.range), Vec4::new(c.red * cd, c.green * cd, c.blue * cd, 0.0)])
            })
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.truncate((froxels.max_lights as usize).min(sf_atmos::MAX_FOG_LIGHTS));
    found.into_iter().map(|(_, l)| l).collect()
}
