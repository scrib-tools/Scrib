//! Bevy plugin for `sf_water` (water.md "Ocean surface", "Water pass", "Shoreline and depth
//! colour", "Water bodies at any height"): GPU FFT ocean cascades from the same `h0` as the CPU
//! twin, a camera-centred clipmap surface with a horizon skirt, shore attenuation from the
//! `water.shore` field, optics by region, and the water pass (a colour + depth snapshot of the
//! opaque scene, the water draw in Bevy's transmissive phase, so the sky, clouds and fog cover it
//! afterwards by its depth, render-order.md "Frame graph"; SSPR local reflections of the snapshot,
//! W-SSPR; a motion-vector redraw for DLSS/TAA).
//!
//! The host (an app or adapter) owns the inputs: [`OceanSpectrum`] (sea state, seed, cascades:
//! the twin's), [`WaterFrame`] (time, floating-origin cell, rest level), [`WaterLook`] (optics),
//! [`WaterShoreInput`] and
//! [`WaterRegionsInput`] (bake products), [`WaterQuality`], [`WaterReflections`], [`WaterRain`] (rain
//! rings, R1); it marks the camera ([`WaterCamera`])
//! and surface entities ([`OceanSurface`] for the ocean, [`WaterSurface`] for lakes, pools and
//! interior water at their own level, [`WaterMeshSurface`] for a body on its own mesh: a lake
//! polygon, a river ribbon), with the camera's render layers. Systems in
//! [`WaterSystems::Drive`] (`PostUpdate`) turn them into GPU state; order the host's systems
//! before it.
//!
//! Wave and optics code follows bevy-aqua (MIT OR Apache-2.0; `THIRD_PARTY_NOTICES.md`).

mod caustics;
mod caustics_below;
#[cfg(test)]
mod caustics_tests;
pub mod fall;
pub mod fall_foot;
#[cfg(test)]
mod fall_tests;
mod flow;
pub mod foam;
pub mod foam_field;
pub mod foam_swash;
mod foam_field_pass;
pub mod level_map;
#[cfg(test)]
mod level_map_tests;
#[cfg(test)]
mod level_map_gpu_tests;
pub mod reactive;
mod reactive_pass;
mod reactive_tunables;
#[cfg(test)]
mod reactive_tests;
pub mod water_map;
#[cfg(test)]
mod rest_tests;
#[cfg(test)]
mod foam_tests;
#[cfg(test)]
mod foam_field_app_tests;
#[cfg(test)]
mod foam_field_gpu_tests;
#[cfg(test)]
mod local_swell_gpu_tests;
#[cfg(test)]
mod thin_film_gpu_tests;
#[cfg(test)]
mod foam_gpu_tests;
#[cfg(test)]
mod foam_swash_gpu_tests;
#[cfg(test)]
mod flow_tests;
mod gate;
#[cfg(test)]
mod gate_tests;
mod lens;
#[cfg(test)]
mod lens_tests;
mod material;
mod medium;
#[cfg(test)]
mod medium_tests;
mod rain;
pub mod rest;
pub mod mesh;
mod passes;
#[cfg(test)]
mod passes_tests;
#[cfg(test)]
mod mesh_body_tests;
mod render;
#[cfg(test)]
mod shader_tests;
mod shafts;
#[cfg(test)]
mod shafts_tests;
pub mod crest_light;
#[cfg(test)]
mod crest_light_gpu_tests;
pub mod far_waves;
#[cfg(test)]
mod far_waves_gpu_tests;
pub mod long_swell;
pub mod sea_join;
pub mod whitecaps;
#[cfg(test)]
mod whitecaps_gpu_tests;

use std::sync::Arc;

use bevy_app::{App, Plugin, PostUpdate, PreStartup};
use bevy_asset::{embedded_asset, Assets, Handle, RenderAssetUsages};
use bevy_camera::primitives::{Aabb, Frustum};
use bevy_camera::visibility::{NoFrustumCulling, Visibility};
use bevy_camera::{Camera, MainPassResolutionOverride};
use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_light::NotShadowCaster;
use bevy_material::AlphaMode;
use bevy_math::{DVec2, IVec3, UVec2, Vec2, Vec3, Vec3Swizzles, Vec4};
use bevy_mesh::{Mesh, Mesh3d};
use sf_render_order_bevy::{DrawBand, RefractivePlane, RefractivePlanes, RenderOrderPlugin};
use bevy_pbr::{MaterialPlugin, MeshMaterial3d, ScreenSpaceTransmission, StandardMaterial};
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor, TextureViewDimension};
use bevy_shader::load_shader_library;
use bevy_transform::TransformSystems;
use bevy_transform::components::GlobalTransform;
use sf_tunables::{Def, Group, Scope, Source, def};
use sf_water::{blended_level, mirror_plane, origin_phase, plane_distance, sea_distance, WaterLevels, Cascades, OpticsMap, PlaneCandidate, SeaTransition, SeaWind, ShoreField, ShoreSettings, ShoreWaves, SpectrumParams, WaterOptics, H0, REPEAT_PERIOD};
use sf_water::level_map::LevelMapLayout;

pub use material::{LocalSwellUniform, WaterExt, WaterKey, WaterMaterial, WaterParams};
pub use level_map::{add_level_map_input, uniform_for, LevelMapFrame, LevelMapInput, LevelMapInputs, LevelMapPrepare, LevelMapRefresh, LevelMapSettings, LevelMapUniform, LevelMapWork, MAX_LEVELS};
pub use rest::{RestBodies, RestBody, RestBodySource, RestLevels, RestSnapshot};
/// The local swell around a shore square (`sf_water::LocalSwell`; S3b): `sf_shore_bevy` publishes [`WaterLocalSwell`],
/// the host hands the same swell to the CPU water query (`WorldspaceWater::set_local_swell`).
pub use sf_water::LocalSwell;
pub use flow::{
    phases as flow_phases, WaterFlowSettings, WATER_FLOW_ADVECT_SCALE, WATER_FLOW_ANISOTROPY, WATER_FLOW_CYCLE_S, WATER_FLOW_DIRECTIONS, WATER_FLOW_DRIFT_MPS, WATER_FLOW_FINE_RATIO, WATER_FLOW_FOAM, WATER_FLOW_FOAM_FULL_MPS, WATER_FLOW_FOAM_START_MPS, WATER_FLOW_NOISE_CELL_M, WATER_FLOW_NORMAL_GAIN,
    WATER_FLOW_PHASE_NOISE, WATER_FLOW_RIPPLES, WATER_FLOW_RIPPLE_FULL_MPS, WATER_FLOW_RIPPLE_SLOPE, WATER_FLOW_RIPPLE_TILE_M, WATER_FLOW_STREAK, WATER_JOIN_FADE, WATER_JOIN_LOOK,
};
pub use rain::{WaterRain, WaterRainSettings, RAIN_CLOCK_WRAP_S, WATER_RAIN_RIPPLE_FADE_FAR_M, WATER_RAIN_RIPPLE_FADE_NEAR_M, WATER_RAIN_RIPPLE_STRENGTH};
pub use gate::{gate_stats, GateStats, WaterGate, WaterGateSettings, MAX_GATE_BOXES, WATER_GATE_IDLE_FFT_S, WATER_GATE_MARGIN_M, WATER_GATE_VISIBLE};
pub use passes::{main_pass_extent, snapshot_size, MainPassReport, MainPassSize, WaterPassSettings, WATER_TARGETS_RENDER_RESOLUTION, WATER_VELOCITY_DEPTH_TEST};
pub use caustics::{
    CausticsArray, CausticsDepthMode, CausticsDims, CausticsFrame, CausticsGuard, CausticsUniform, WaterCausticsSettings, CAUSTICS, CAUSTICS_EVERY_PLANE, CAUSTICS_TUNABLES, MAX_CAUSTICS_PLANES, WATER_CAUSTICS, WATER_CAUSTICS_MARGIN_M,
    WATER_CAUSTICS_LAND_ONCE, WATER_CAUSTICS_MAX_RATIO, WATER_CAUSTICS_PLANES, WATER_CAUSTICS_EVERY_PLANE, WATER_CAUSTICS_STRENGTH, WATER_CAUSTICS_DEPTH_MODE, WATER_CAUSTICS_MIP_DOWNSAMPLE,
    WaterCausticsSlots, light_pairs, LightItem,
};
/// The light the water reads: shared with the other surfaces no lighting pass shades. [`WaterLightTransmittance`]: `water-underwater.md` "U3-T".
pub use sf_render_order_bevy::{LightTransmittance as WaterLightTransmittance, view_ambient};
pub use caustics_below::{CausticsBody, UnderwaterCaustics, UnderwaterCausticsUniform};
pub use shafts::{ShaftsBody, ShaftsFrame, ShaftsHistory, ShaftsStep, ShaftsUniform, WaterShaftsSettings, SHAFTS, SHAFTS_TILES, SHAFTS_TUNABLES, ULTRA_SLICES, WATER_SHAFTS, WATER_SHAFTS_HISTORY, WATER_SHAFTS_SLICES};
pub use lens::{LensUniform, WaterLens, WaterLensSettings, WaterLensSky, LENS, LENS_RAIN, WATER_LENS, WATER_LENS_RAIN};
pub use medium::{
    eye_medium, post_on, sky_occluded, soft_line_on, surface_light, view_medium_texels, MediumCue, UnderwaterUniform, WaterBelow, BELOW, TRANSLUCENT_FOG, WATER_BELOW, WATER_TRANSLUCENT_FOG, WaterMedium, WaterMediumCue, WaterMediumSettings, WaterMediumUniform, WaterMediums, WaterWaveHeight, LINE_FLAT, LINE_GRID, LINE_WHOLE, NO_WATER_DEPTH_M,
    UNDERWATER, WATERLINE, WATER_MEDIUM_HYSTERESIS_M, WATER_UNDERWATER, WATER_UNDERWATER_KD_SCALE, WATER_UNDERWATER_SKY_FILL, WATER_WATERLINE, WATER_WATERLINE_SOFT, WATERLINE_SOFT,
};

/// This crate's tunables (the host binds them: [`WaterGateSettings`], [`WaterMediumSettings`],
/// [`WaterRainSettings`], [`WaterFlowSettings`]).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &WATER_GATE_VISIBLE,
    &WATER_GATE_MARGIN_M,
    &WATER_GATE_IDLE_FFT_S,
    &WATER_UNDERWATER,
    &WATER_MEDIUM_HYSTERESIS_M,
    &WATER_UNDERWATER_KD_SCALE,
    &WATER_UNDERWATER_SKY_FILL,
    &WATER_WATERLINE,
    &WATER_WATERLINE_SOFT,
    &WATER_BELOW,
    &WATER_TRANSLUCENT_FOG,
    &WATER_REFLECTION_SECOND_BOUNCE,
    &WATER_REFLECTION_SLIP,
    &WATER_REFLECTION_BLEND,
    &WATER_SHOW,
    &WATER_LENS,
    &WATER_LENS_RAIN,
    &sf_water::waterline::WATERLINE_GRID,
    &sf_water::waterline::WATERLINE_ITERATIONS,
    &WATER_RAIN_RIPPLE_STRENGTH,
    &WATER_RAIN_RIPPLE_FADE_NEAR_M,
    &WATER_RAIN_RIPPLE_FADE_FAR_M,
    &WATER_FLOW_CYCLE_S,
    &WATER_FLOW_ADVECT_SCALE,
    &WATER_FLOW_PHASE_NOISE,
    &WATER_FLOW_NOISE_CELL_M,
    &WATER_FLOW_NORMAL_GAIN,
    &WATER_FLOW_FOAM_START_MPS,
    &WATER_FLOW_FOAM_FULL_MPS,
    &WATER_FLOW_FOAM,
    &WATER_FLOW_RIPPLES,
    &WATER_FLOW_RIPPLE_SLOPE,
    &WATER_FLOW_RIPPLE_TILE_M,
    &WATER_FLOW_FINE_RATIO,
    &WATER_FLOW_STREAK,
    &WATER_FLOW_DRIFT_MPS,
    &WATER_FLOW_ANISOTROPY,
    &WATER_FLOW_DIRECTIONS,
    &WATER_FLOW_RIPPLE_FULL_MPS,
    &WATER_JOIN_FADE,
    &WATER_JOIN_LOOK,
    &fall::WATER_FALLS,
    &fall::WATER_FALL_WHITE,
    &fall::WATER_FALL_HOLES,
    &fall::WATER_FALL_STRAND_M,
    &fall::WATER_FALL_STREAK,
    &fall::WATER_FALL_RELIEF,
    &fall_foot::WATER_FALL_FOAM,
    &fall_foot::WATER_FALL_FOAM_WIDTH,
    &fall_foot::WATER_FALL_PLUNGE,
    &fall_foot::WATER_FALL_PULSE_S,
    &fall_foot::WATER_FALL_NEAR,
    &foam::WATER_FOAM_LOOK,
    &foam::WATER_FOAM_TEXTURE,
    &foam::WATER_FOAM_AMOUNT,
    &foam::WATER_FOAM_TILE_M,
    &foam::WATER_FOAM_PATCH_M,
    &foam::WATER_FOAM_SOFT_FRESH,
    &foam::WATER_FOAM_SOFT_AGED,
    &foam::WATER_FOAM_BLUR_MIPS,
    &foam::WATER_FOAM_RELIEF_M,
    &foam::WATER_FOAM_ALBEDO,
    &foam::WATER_FOAM_ALBEDO_AGED,
    &foam::WATER_FOAM_AGED_TINT,
    &foam::WATER_FOAM_ROUGHNESS,
    &foam::WATER_FOAM_AIR,
    &foam::WATER_FOAM_AIR_DEPTH_M,
    &foam::WATER_FOAM_BLEND_EXPONENT,
    &foam::WATER_FOAM_GRAIN,
    &foam::WATER_FOAM_STYLE,
    &foam::WATER_FOAM_BUBBLE_M,
    &foam::WATER_FOAM_COLOR,
    &foam::WATER_FOAM_WHITEWATER_M,
    &foam::WATER_FOAM_COVER_ROUGHNESS,
    &foam_field::WATER_FOAM_FIELD,
    &foam_field::WATER_FOAM_TEXEL_M,
    &foam_field::WATER_FOAM_FAR_TEXEL_M,
    &foam_field::WATER_FOAM_FAR_EVERY_S,
    &foam_field::WATER_FOAM_SETTLED_S,
    &foam_field::WATER_FOAM_FRESH_S,
    &foam_field::WATER_FOAM_CRESTS,
    &foam_field::WATER_FOAM_SHORE,
    &foam_field::WATER_FOAM_CHURN,
    &foam_field::WATER_FOAM_CHURN_START_MPS,
    &foam_field::WATER_FOAM_CHURN_FULL_MPS,
    &foam_field::WATER_FOAM_WASH_M,
    &foam_field::WATER_FOAM_CONTACT,
    &foam_field::WATER_FOAM_CONTACT_FULL_MPS,
    &foam_field::WATER_FOAM_CONTACT_STILL,
    &foam_field::WATER_FOAM_CONTACT_RATE,
    &foam_field::WATER_FOAM_CONTACT_COVER,
    &foam_field::WATER_FOAM_CONTACT_SLOPE,
    &long_swell::WATER_SEA_LONG_SWELL,
    &sea_join::WATER_SEA_EVEN_JOIN,
    &sea_join::WATER_SEA_OUTER_SURF,
    &whitecaps::WATER_WHITECAPS,
    &whitecaps::WATER_WHITECAPS_THRESHOLD,
    &whitecaps::WATER_WHITECAPS_GAIN,
    &whitecaps::WATER_WHITECAPS_DECAY_S,
    &whitecaps::WATER_CHOPPINESS,
    &far_waves::WATER_SEA_FAR_WAVES,
    &crest_light::WATER_CREST_LIGHT,
    &crest_light::WATER_CREST_LIGHT_STRENGTH,
    &crest_light::WATER_CREST_LIGHT_FALLOFF,
    &reactive::WATER_REACTIVE,
    &reactive::WATER_REACTIVE_STRENGTH,
    &reactive::WATER_REACTIVE_LASTS_S,
    &reactive::WATER_REACTIVE_WAVE_M,
    &reactive::WATER_REACTIVE_SPLASH,
    &reactive::WATER_REACTIVE_MAX_HEIGHT_M,
    &reactive::WATER_REACTIVE_TEXEL_M,
    &reactive::WATER_REACTIVE_ACROSS,
    &reactive::WATER_REACTIVE_RIM_M,
    &reactive::WATER_REACTIVE_SMOOTH,
    &reactive::WATER_REACTIVE_BODIES,
    &reactive::WATER_REACTIVE_REST_MPS,
    &reactive::WATER_REACTIVE_SETTLE_S,
    &reactive::WATER_REACTIVE_MAX_TICKS,
    &reactive::WATER_REACTIVE_FOAM,
    &reactive::WATER_REACTIVE_FOAM_START_MPS,
    &reactive::WATER_REACTIVE_FOAM_FULL_MPS,
    &reactive::WATER_REACTIVE_FOAM_CURRENT,
    &reactive::WATER_REACTIVE_CLEAR_M,
    &reactive::WATER_REACTIVE_HELD_LIFT,
    &water_map::WATER_MAP_REFRESH_S,
    &WATER_VELOCITY_DEPTH_TEST,
    &WATER_TARGETS_RENDER_RESOLUTION,
    &WATER_CLIPMAP_BASE_SPACING,
    &WATER_CLIPMAP_RINGS,
    &WATER_CASCADES,
];

/// FFT grid per cascade at High/Ultra (water.md: 256²); Low and Medium use 128².
pub const RESOLUTION: usize = 256;
/// Cascades the GPU evaluates at most.
pub const MAX_CASCADES: usize = 4;
/// Optics table entries ([`WaterRegionsInput::looks`]).
pub const MAX_LOOKS: usize = 8;

/// The ocean's sea state. Use the **same** values for the CPU twin (`sf_water::WaveTwin::new`
/// with this seed and cascades): the twin is then the GPU's cascade 0 by construction.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct OceanSpectrum {
    /// The sea state (with a transition: the one it is heading to).
    pub params: SpectrumParams,
    pub cascades: Cascades,
    pub seed: u32,
    /// A running weather transition (W-WIND): the sea is `mix(from, params, weight(t))` on the
    /// [`WaterFrame`] clock. Set by [`WaterWind`]'s system, or by the host.
    pub transition: Option<SeaTransition>,
}

impl Default for OceanSpectrum {
    fn default() -> Self {
        Self { params: SpectrumParams::default(), cascades: Cascades::default(), seed: 1, transition: None }
    }
}

impl OceanSpectrum {
    /// The sea state the transition comes from.
    pub fn from_params(&self) -> Option<SpectrumParams> {
        self.transition.map(|t| SpectrumParams { wind: t.from, ..self.params })
    }

    /// The transition's weight at `t` (1 without one).
    pub fn weight(&self, t: f64) -> f32 {
        self.transition.map_or(1.0, |tr| tr.weight(t))
    }
}

/// The weather's wind for the sea (W-WIND, water.md "Weather coupling"). The host writes `weather`
/// (the mean wind 10 m above the sea, m/s, as the velocity it blows toward) every frame and
/// inserts `sea` (the low-pass and transition state, with its override); a system then keeps
/// [`OceanSpectrum`]'s wind and transition on it. `sea: None` (the default) leaves
/// [`OceanSpectrum`] as the host set it.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct WaterWind {
    pub weather: Option<Vec2>,
    pub sea: Option<SeaWind>,
}

/// The FFT's quality tier (water.md "Performance budgets"): Low 2 × 128², Medium 3 × 128², High
/// 4 × 256² with the longest cascade every second frame (amortised), Ultra 4 × 256² every frame.
/// Fewer cascades drop the shortest (chop); the CPU twin is cascade 0 at every tier.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WaterQuality {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

impl WaterQuality {
    /// FFT grid per cascade.
    #[must_use]
    pub fn resolution(self) -> usize {
        match self {
            Self::Low | Self::Medium => 128,
            Self::High | Self::Ultra => RESOLUTION,
        }
    }

    /// Cascades evaluated (at most the spectrum's).
    #[must_use]
    pub fn cascades(self) -> usize {
        match self {
            Self::Low => 2,
            Self::Medium => 3,
            Self::High | Self::Ultra => MAX_CASCADES,
        }
    }

    /// The longest cascade runs every second frame.
    #[must_use]
    pub fn amortised(self) -> bool {
        self == Self::High
    }

    /// SSPR texel size in render pixels (water.md "Performance budgets"): none on Low (the
    /// environment map only), ½ resolution on Medium, full on High and Ultra.
    #[must_use]
    pub fn sspr_scale(self) -> Option<u32> {
        match self {
            Self::Low => None,
            Self::Medium => Some(2),
            Self::High | Self::Ultra => Some(1),
        }
    }

    /// The meniscus film refracts the strip above the waterline (`water-underwater.md` U4c): High and
    /// Ultra only (`sg.water`'s Extremely Low to Medium keep the post in its 0.1 ms row).
    #[must_use]
    pub fn waterline_refraction(self) -> bool {
        matches!(self, Self::High | Self::Ultra)
    }
}

/// `water.cascades`: [`WaterCascades`].
pub const WATER_CASCADES: Def<u32> = def!(count "water.cascades" = 0)
    .range(0, 4) // MAX_CASCADES
    .help("Wave cascades drawn, longest first (256, 64, 16, 4 m tiles by default); 0 = the quality tier's own (Low 2, Medium 3, High and Ultra 4). The fourth holds the ripples under about 0.25 m; the caustics follow the last one drawn")
    .source(Source::Guess)
    .lifetime(sf_tunables::Lifetime::Live)
    .group(Group::Water);

/// How many cascades the FFT runs and the surface samples (main world, bound live by the host): 0 is
/// the tier's own count ([`WaterQuality::cascades`]).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaterCascades(pub u32);

impl WaterCascades {
    /// The count for `quality` with a spectrum of `spectrum` cascades.
    #[must_use]
    pub fn count(self, quality: WaterQuality, spectrum: usize) -> usize {
        let asked = if self.0 == 0 { quality.cascades() } else { self.0 as usize };
        asked.min(spectrum).min(MAX_CASCADES)
    }
}

/// Local reflections on the water (water.md "Water pass, refraction, reflections"): screen-space
/// planar reflections (SSPR, Cichocki 2017) of the opaque snapshot in the plane of the nearest
/// body below the camera ([`sf_water::blended_level`]); the environment map where SSPR misses
/// (sky, off screen) and on surfaces too far from that level.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterReflections {
    /// SSPR on, where the [`WaterQuality`] tier has it; off: the environment map only.
    pub sspr: bool,
    /// How far the wave normal tilts the reflection lookup: 1 = the mirror law, 0 = a flat mirror.
    pub wave_distortion: f32,
    /// [`WATER_REFLECTION_SECOND_BOUNCE`].
    pub second_bounce: bool,
    /// [`WATER_REFLECTION_SLIP`].
    pub slip: f32,
    /// [`WATER_REFLECTION_BLEND`].
    pub blend: f32,
}

/// `water.reflection.blend`: the picture mirrors in one level a frame. Between two waters it slides from one level to the other
/// while the farther one is at most this share farther away than the nearer.
pub const WATER_REFLECTION_BLEND: Def<f32> = def!(float "water.reflection.blend" = 0.5)
    .range(0.02, 2.0)
    .help("Between two waters of different height: how gradually the mirror goes over from one to the other (low = at once, with a snap)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reflection.slip`: on sloping water, and on level water beside another level, how far (radians) a mirror image may lie from its place before the sky's image takes
/// over; gone at three times this. 0.02 is 1.1 degrees, some 27 of 1440 lines at a 60 degree view: less than a ripple moves it.
pub const WATER_REFLECTION_SLIP: Def<f32> = def!(float "water.reflection.slip" = 0.02)
    .range(0.002, 0.3)
    .help("Sloping rivers: how far off (radians) a mirrored bank may lie before the sky's image replaces it (higher: more local reflections, less true)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reflection.second_bounce`: a ripple tilted so far that it reflects downwards sees more water, not the
/// environment map's ground (a flat grey under the horizon): the ray bounces once more and goes on to the sky.
pub const WATER_REFLECTION_SECOND_BOUNCE: Def<bool> = def!(bool "water.reflection.second_bounce" = true)
    .help("Ripples that reflect downwards show the water and the sky it mirrors (off = the sky image's grey ground)")
    .source(Source::Guess)
    .group(Group::Water);

/// What [`WATER_SHOW`] offers, in the order of `water_material.wesl` `show_terms`; the last two are its slopes, not its light.
pub const WATER_PARTS: &[&str] = &["water", "sky", "downward ripples", "mirrored land", "glitter", "own colour", "bed", "foam", "largest part", "normals", "rings and wakes"];

/// `water.show`: one part of the water's light alone, at its true brightness, or which part is the largest.
pub const WATER_SHOW: Def<&'static str> = def!(choice "water.show" = "water")
    .choices(WATER_PARTS)
    .help("Show one part of the water's light alone, colour each place by its largest part, or show its normals: all, or only what things in it make")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .group(Group::Water);

/// The part of [`WATER_PARTS`] the water shows ([`WATER_SHOW`]); 0 = the water.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaterShow(pub u8);

impl WaterShow {
    /// The part named `name` (the water itself for an unknown one).
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self(WATER_PARTS.iter().position(|p| *p == name).and_then(|i| u8::try_from(i).ok()).unwrap_or(0))
    }
}

impl Default for WaterReflections {
    fn default() -> Self {
        Self { sspr: true, wave_distortion: 0.6, second_bounce: WATER_REFLECTION_SECOND_BOUNCE.default_value(), slip: WATER_REFLECTION_SLIP.default_value(), blend: WATER_REFLECTION_BLEND.default_value() }
    }
}

/// The breaker foam on every water surface (SF-1, `sf_water::SurfFoam`, the host's
/// `ShoreSettings::surf_foam`): kept apart from the baked shore field so pools and the ocean before
/// its bake follow the same switch (`--off surffoam`: `enabled` false).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterSurfFoam(pub sf_water::SurfFoam);

/// Per-frame inputs the host sets before [`WaterSystems::Drive`].
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterFrame {
    /// Draw the ocean this frame.
    pub enabled: bool,
    /// Water time, seconds (the CPU twin's `step(t)` clock).
    pub time: f64,
    /// The floating origin's grid cell (`sf_water::origin_phase`).
    pub origin_cell: IVec3,
    /// The ocean's rest level in render space (world Y relative to the origin cell).
    pub level: f32,
}

/// The local swell around a live shore square for the water draw and the CPU query (`shore-sim.md` S3b; water-look
/// doc 2.5): the shore publishes it each frame while its square runs and removes it when it stops. [`WaterPlugin`] gives
/// the ocean the local swell in render space under the floating origin; the host hands the same world-frame swell to
/// `WorldspaceWater::set_local_swell`.
#[derive(Resource, Clone, Debug)]
pub struct WaterLocalSwell {
    /// `sea_at` components, the square's frame (world XZ) and depths.
    pub swell: LocalSwell,
    /// Seconds the shore's clock stepped last frame (phases at t - dt for the water's motion vectors).
    pub dt: f32,
}

/// The ocean's look: optics per metre and the surface terms.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterLook {
    pub absorption: Vec3,
    pub scattering: Vec3,
    pub roughness: f32,
    /// Screen refraction offset, metres at the surface.
    pub refraction: f32,
    /// Whitecap brightness scale (0 = none).
    pub whitecaps: f32,
    /// Shore foam band intensity (0 = none).
    pub shore_foam: f32,
    /// Contact foam: water depth (m) below which foam shows at shores and objects (0 = none).
    pub contact_depth: f32,
    /// Caustics scale on the bed (U5c, `WaterOptics::caustics`; 0 = none, 1 = physical).
    pub caustics: f32,
    /// Henyey-Greenstein asymmetry of the light the water scatters (U6c, `WaterOptics::phase_g`): the
    /// shafts' phase and their analytic remainder past the volume, read by the underwater post.
    pub phase_g: f32,
}

impl Default for WaterLook {
    fn default() -> Self {
        Self::from_optics(&WaterOptics::default())
    }
}

impl WaterLook {
    #[must_use]
    pub fn from_optics(o: &WaterOptics) -> Self {
        Self {
            absorption: Vec3::from(o.absorption),
            scattering: Vec3::from(o.scattering),
            roughness: o.roughness,
            refraction: o.refraction_strength,
            whitecaps: o.foam.whitecaps,
            shore_foam: 0.8 * o.foam.shore,
            contact_depth: 0.35 * o.foam.contact,
            caustics: o.caustics,
            phase_g: o.phase_g,
        }
    }

    /// The look's three entries in the optics table (`WaterParams::looks`, `water_material.wesl`
    /// `table_look`).
    #[must_use]
    fn table(&self) -> [Vec4; 3] {
        [self.absorption.extend(self.whitecaps), self.scattering.extend(self.contact_depth), Vec4::new(self.roughness, self.shore_foam, self.caustics, 0.0)]
    }
}


/// The `water.shore` bake product of the ocean (`sf_water::ShoreField`), world coordinates.
#[derive(Resource, Clone, Debug, Default)]
pub struct WaterShoreInput {
    pub field: Option<Arc<ShoreField>>,
}

/// Optics by area for the ocean: a cell map of indices into `looks` (≤ [`MAX_LOOKS`]).
#[derive(Resource, Clone, Debug, Default)]
pub struct WaterRegionsInput {
    pub map: Option<Arc<OpticsMap>>,
    pub looks: Vec<WaterLook>,
}

/// `water.clipmap.base_spacing`: the clipmap's finest ring spacing (metres; the High preset reaches the
/// shore window's 72 m / 1536 cells, water-seams.md M4). Read at start (the mesh is built from it).
pub const WATER_CLIPMAP_BASE_SPACING: Def<f32> = def!(float "water.clipmap.base_spacing" = 0.03125)
    .range(0.015, 0.5)
    .unit(sf_tunables::Unit::Meters)
    .help("Water clipmap: metres between vertices of the finest ring (each ring doubles; High 0.03125 = 72 m / 1536 x 2/3)")
    .source(Source::Reference("water-seams.md M4: the finest ring reaches the shore window's cells (High 0.03125 m, 10 rings)"))
    .group(Group::Water)
    .lifetime(sf_tunables::Lifetime::Restart);

/// `water.clipmap.rings`: the clipmap's rings (each 128 quads, doubling). Read at start.
pub const WATER_CLIPMAP_RINGS: Def<u32> = def!(count "water.clipmap.rings" = 10)
    .range(4, 14)
    .unit(sf_tunables::Unit::Count)
    .help("Water clipmap: rings (each double the last; High 10 rings with 0.03125 m keeps the ~1 km extent)")
    .source(Source::Reference("water-seams.md M4: High 0.03125 m, 10 rings (+3 x 128^2 vertices)"))
    .group(Group::Water)
    .lifetime(sf_tunables::Lifetime::Restart);

/// The clipmap's shape (water.md "Mesh"; `water.clipmap.base_spacing`, `water.clipmap.rings`; High: 10
/// rings of 128², 0.03125 m, M4).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ClipmapSettings {
    pub base_spacing: f32,
    pub quads: u32,
    pub rings: u32,
    /// Horizon skirt radius, metres.
    pub skirt: f32,
    /// Wave displacement fades out by this distance (the skirt is flat).
    pub displacement_range: f32,
}

impl Default for ClipmapSettings {
    fn default() -> Self {
        Self {
            base_spacing: WATER_CLIPMAP_BASE_SPACING.default_value(),
            quads: 128,
            rings: WATER_CLIPMAP_RINGS.default_value(),
            skirt: 32_000.0,
            displacement_range: 900.0,
        }
    }
}

/// The camera that draws the water (snapshot, water pass, velocity). It requires Bevy's
/// [`ScreenSpaceTransmission`] with 0 steps: the water draws in the transmissive phase (W-ORDER)
/// without Bevy's colour copy (the water reads its own snapshot).
#[derive(Component, Clone, Copy, Debug, Default)]
#[require(ScreenSpaceTransmission = water_transmission(), WaterMedium, WaterLens)]
pub struct WaterCamera;

/// No transmission copy (`steps: 0`): only the phase placement is used.
fn water_transmission() -> ScreenSpaceTransmission {
    ScreenSpaceTransmission { steps: 0, ..ScreenSpaceTransmission::default() }
}

/// The ocean surface entity: the plugin adds the clipmap mesh and the material. Give it the
/// camera's render layers.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct OceanSurface;

/// A water body at its own level (water.md "Water bodies at any height"): a lake (bounded,
/// fetch-scaled chop), a pool or an interior's water (`Bounds`: unbounded, flat, ripples). Drawn
/// with the ocean's material and cascades; visible while its entity is. Give it the camera's
/// render layers.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct WaterSurface {
    /// Rest level, render-space Y.
    pub level: f32,
    /// Render-space XZ rectangle (min, max); `None`: everywhere (an interior's water plane).
    pub bounds: Option<[Vec2; 2]>,
    /// Amplitude scale of the swell (cascades 0-1) and of the chop (2-3).
    pub swell: f32,
    pub chop: f32,
    pub look: WaterLook,
}

impl WaterSurface {
    /// A still pool or interior water plane: no swell, wind ripples only.
    #[must_use]
    pub fn pool(level: f32, look: WaterLook) -> Self {
        Self { level, bounds: None, swell: 0.0, chop: 0.12, look }
    }
}

/// A water body on a host mesh (water.md "Water bodies at any height": a lake's polygon at its
/// level, a river's ribbon sloping downstream; UE's water body meshes). The plugin gives the entity
/// `mesh` as its [`Mesh3d`] and the water material on the mesh-body vertex path ([`WaterKey`]):
/// vertex positions go through the entity's transform (the host owns its `Transform`, render space
/// as every other mesh under the floating origin; identity: positions are render-space XZ and
/// rest-surface Y). The surface is flat (no swell, no vertex displacement) with the chop's
/// ripples in its normal, and Bevy frustum-culls it by its `Aabb` like any mesh. It is a shown body
/// for the visibility gate (its world box) and the SSPR plane choice (its box's mid level, exact
/// for a lake; a sloped river mirrors exactly only near that level) while its entity is visible.
///
/// A river ribbon may carry [`mesh::ATTRIBUTE_WATER_FLOW`]: its ripples then ride the flow
/// (flow-advected normals and speed foam, [`WaterFlowSettings`]). Meshes need `ATTRIBUTE_POSITION` and triangles;
/// both faces draw (the surface is seen from below when diving).
#[derive(Component, Clone, Debug, PartialEq)]
#[require(bevy_transform::components::Transform, Visibility)]
pub struct WaterMeshSurface {
    /// The body's surface mesh; changing it swaps the entity's [`Mesh3d`].
    pub mesh: Handle<Mesh>,
    /// Amplitude scale of the chop cascades (2-3) in the normal.
    pub chop: f32,
    pub look: WaterLook,
    /// A falling sheet ([`Self::falling`]): nothing mirrors in its plane.
    pub falls: bool,
    /// Water that slopes ([`Self::sloping`]): the levels of the whole of it, shared by its tiles. `None`: level, one plane.
    pub levels: Option<Arc<WaterLevels>>,
}

impl WaterMeshSurface {
    /// Still water on `mesh`: a pool's wind ripples ([`WaterSurface::pool`]'s chop).
    #[must_use]
    pub fn still(mesh: Handle<Mesh>, look: WaterLook) -> Self {
        Self { mesh, chop: WaterSurface::pool(0.0, look).chop, look, falls: false, levels: None }
    }

    /// A tile of a water that slopes. All tiles of one water share `levels` (around the tiles' own origin): its mirror plane follows
    /// what the camera sees ([`sf_water::mirror_plane`]), a pixel too far from that plane keeps the environment map
    /// ([`WATER_REFLECTION_SLIP`]), and the water's passes rest while no tile is in view or near.
    #[must_use]
    pub fn sloping(mesh: Handle<Mesh>, look: WaterLook, levels: Arc<WaterLevels>) -> Self {
        Self { levels: Some(levels), ..Self::still(mesh, look) }
    }

    /// Part of a water that slopes: drawn with one material for all tiles of a look, another for all its sheets, as none of its
    /// parameters is its own.
    fn slopes(&self) -> bool {
        self.falls || self.levels.is_some()
    }

    /// Water in free fall on `mesh`, with [`mesh::ATTRIBUTE_WATER_FLOW`], normals, [`mesh::ATTRIBUTE_WATER_FALL`] and
    /// [`mesh::ATTRIBUTE_WATER_SHEET`] (`sf_water::FallSheet`): the river's look where it is level, the fall's where it is steep
    /// ([`fall`]). The host shows it while [`fall::WaterFallSettings::shown`].
    #[must_use]
    pub fn falling(mesh: Handle<Mesh>, look: WaterLook) -> Self {
        Self { falls: true, ..Self::still(mesh, look) }
    }

    /// The body as the material and the SSPR see it, from its render-space box `[lo, hi]`.
    fn surface(&self, world: [Vec3; 2]) -> WaterSurface {
        WaterSurface { level: f32::midpoint(world[0].y, world[1].y), bounds: None, swell: 0.0, chop: self.chop, look: self.look }
    }
}

/// A water entity's mesh-body part: the component, and its `Aabb` and transform once Bevy (or
/// `attach_mesh_surface`) has them.
pub(crate) type BodyMesh = (Option<&'static WaterMeshSurface>, Option<(&'static Aabb, &'static GlobalTransform)>);

/// What a water entity is this frame.
#[derive(Clone, Copy, Debug)]
pub(crate) enum WaterBody {
    Ocean,
    /// A clipmap body at its own level.
    Surface(WaterSurface),
    /// A mesh body as the material sees it ([`WaterMeshSurface::surface`]), and its render-space box.
    Mesh(WaterSurface, [Vec3; 2]),
    /// A falling sheet: as a mesh body, but no plane anything mirrors in.
    Fall(WaterSurface, [Vec3; 2]),
    /// A mesh body whose mesh has no bounds yet (not loaded): neither drawn by the gate nor the SSPR.
    Pending,
}

impl WaterBody {
    /// [`Self::rank`] of mesh bodies.
    pub(crate) const MESH_RANK: u8 = 2;

    pub(crate) fn of(surface: Option<&WaterSurface>, ocean: bool, (mesh, placed): (Option<&WaterMeshSurface>, Option<(&Aabb, &GlobalTransform)>)) -> Self {
        match (surface, mesh, placed) {
            (Some(w), _, _) => Self::Surface(*w),
            (None, Some(m), Some((aabb, t))) => {
                let world = world_box(aabb, t);
                if m.falls { Self::Fall(m.surface(world), world) } else { Self::Mesh(m.surface(world), world) }
            }
            (None, None, _) if ocean => Self::Ocean,
            // A mesh body before its `Aabb`.
            _ => Self::Pending,
        }
    }

    /// Which body's parameters the passes take: the ocean first, then clipmap bodies, then mesh bodies, falls last.
    fn rank(&self) -> u8 {
        match self {
            Self::Ocean => 0,
            Self::Surface(_) => 1,
            Self::Mesh(..) | Self::Pending => Self::MESH_RANK,
            Self::Fall(..) => Self::MESH_RANK + 1,
        }
    }
}

/// The render-space box of a mesh body: its `Aabb` through its transform.
pub(crate) fn world_box(aabb: &Aabb, transform: &GlobalTransform) -> [Vec3; 2] {
    let a = transform.affine();
    let m = a.matrix3;
    let abs = bevy_math::Mat3A::from_cols(m.x_axis.abs(), m.y_axis.abs(), m.z_axis.abs());
    let c = Vec3::from(a.transform_point3a(aabb.center));
    let h = Vec3::from(abs * aabb.half_extents);
    [c - h, c + h]
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaterSystems {
    /// `PostUpdate`, after transform propagation: spectrum upload, targets, material, render state.
    Drive,
    /// `PostUpdate`, after transform propagation and before [`Self::Drive`]: the host's system that
    /// updates the cameras' [`WaterMedium`] ([`WaterMediums::update`]).
    Medium,
}

/// The plugin's images (GPU-written ones too, so materials and readbacks can hold handles).
#[derive(Resource, Clone, Debug)]
pub struct WaterImages {
    /// `h0` upload (`sf_water::H0::gpu_texels`), one layer per cascade, then the same for a
    /// transition's `from` sea state (W-WIND).
    pub h0: Handle<Image>,
    /// (Dx, h, Dz, ∂Dx/∂z) per cascade, written by the FFT pass every frame.
    pub displacement: Handle<Image>,
    /// Last frame's displacement (motion vectors), with the levels `far_waves` reads.
    pub prev_displacement: Handle<Image>,
    /// (∂h/∂x, ∂h/∂z, ∂Dx/∂x, ∂Dz/∂z) per cascade, with mips.
    pub slopes: Handle<Image>,
    /// The sea's whitecaps over the longest tile ([`whitecaps`]): (foam, fold, 0, 0), with mips.
    pub whitecaps: Handle<Image>,
    pub snapshot_color: Handle<Image>,
    pub snapshot_depth: Handle<Image>,
    /// SSPR output (`Rgba16Float`, premultiplied colour + confidence), at the snapshot size / the
    /// tier's [`WaterQuality::sspr_scale`].
    pub reflection: Handle<Image>,
    /// The shore field (`Rgba16Float`: distance, openness, shoreward direction) or a 1×1 open-sea stand-in.
    pub shore: Handle<Image>,
    /// The bed slope (`R16Float`, W-GERSTNER-DEPTH) over the shore field, or a 1×1 beach slope.
    pub shore_bed: Handle<Image>,
    /// The optics map (`R8Uint`) or a 1×1 zero.
    pub regions: Handle<Image>,
    /// The caustics array (U5b1 draws it, U5c reads it; `caustics::caustics_image`), sized by
    /// `caustics::size_caustics`; a 1×1×1 stand-in of 1 while no tier draws caustics.
    pub caustics: Handle<Image>,
    /// Its size (`None`: the stand-in).
    pub caustics_dims: Option<CausticsDims>,
    /// The rivers' own ripples (`flow::ripples_image`, FL-2).
    pub ripples: Handle<Image>,
    /// The foam texture (`sf_water::foam_pattern`).
    pub foam: Handle<Image>,
    /// The carried foam ([`foam_field`]): near and far layer of (all foam, its fresh part, the water's level, its depth).
    pub foam_field: Handle<Image>,
    /// What bodies change about the water at rest ([`reactive`]): (height, slope XZ, the resting level).
    pub reactive: Handle<Image>,
    /// The water level map's channel A `Rgba32Float` (level, ground, weight, mesh share; M2-M4), `levels`
    /// layers of `texels`²; the map is drawn into the GPU textures of these images and sampled by the water draw.
    pub level_map_a: Handle<Image>,
    /// The water level map's channel B `Rgba16Float` (flow x, flow z, foam, sea share `S`; M2-M4).
    pub level_map_b: Handle<Image>,
    /// The layout the two map images were made at.
    pub level_map_layout: LevelMapLayout,
    /// Swash's baked foam look-up maps (F1, `foam_swash.rs`).
    pub foam_swash: foam_swash::FoamSwashHandles,
    /// The shore window's simulation look inputs (F1, `foam_swash.rs` `FoamLookImages`).
    pub foam_look: foam_swash::FoamLookImages,
    /// FFT grid of the wave images.
    pub resolution: usize,
    snapshot_size: UVec2,
    reflection_size: UVec2,
}

impl WaterImages {
    /// Stand-in 1×1 images for every binding: for a host or test that draws water with no ocean behind it (the shore
    /// patches' test, S3a).
    #[must_use]
    pub fn placeholder(assets: &mut Assets<Image>) -> Self {
        #[allow(clippy::cast_possible_truncation)]
        let one = |assets: &mut Assets<Image>, format: TextureFormat, array: bool| {
            let mut i = image(
                Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                TextureDimension::D2,
                format,
                TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                None,
            );
            if array {
                i.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
            }
            assets.add(i)
        };
        let one_array = |assets: &mut Assets<Image>, format: TextureFormat| {
            let mut i = image(
                Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                TextureDimension::D2,
                format,
                TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                None,
            );
            i.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
            assets.add(i)
        };
        Self {
            h0: one(assets, TextureFormat::Rgba32Float, true),
            displacement: one(assets, TextureFormat::Rgba16Float, true),
            prev_displacement: one(assets, TextureFormat::Rgba16Float, true),
            slopes: one(assets, TextureFormat::Rgba16Float, true),
            whitecaps: one(assets, TextureFormat::Rgba16Float, true),
            snapshot_color: one(assets, TextureFormat::Rgba16Float, false),
            snapshot_depth: one(assets, TextureFormat::R32Float, false),
            reflection: one(assets, TextureFormat::Rgba16Float, false),
            shore: one(assets, TextureFormat::Rgba16Float, false),
            shore_bed: one(assets, TextureFormat::R16Float, false),
            regions: one(assets, TextureFormat::R8Uint, false),
            caustics: assets.add(caustics::caustics_image(None)),
            caustics_dims: None,
            ripples: one(assets, TextureFormat::Rgba16Float, false),
            foam: one(assets, TextureFormat::Rgba16Float, false),
            foam_field: one(assets, TextureFormat::Rgba16Float, true),
            reactive: one(assets, TextureFormat::Rgba16Float, false),
            level_map_a: one_array(assets, TextureFormat::Rgba32Float),
            level_map_b: one_array(assets, TextureFormat::Rgba16Float),
            level_map_layout: LevelMapLayout { levels: 1, texels: 1, finest: 1.0 },
            foam_swash: foam_swash::FoamSwashHandles::placeholder(assets),
            foam_look: foam_swash::FoamLookImages::placeholder(assets),
            resolution: 1,
            snapshot_size: UVec2::ONE,
            reflection_size: UVec2::ONE,
        }
    }
}

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        // Water draws first among the translucents (water.md "Render order").
        if !app.is_plugin_added::<RenderOrderPlugin>() {
            app.add_plugins(RenderOrderPlugin);
        }
        load_shader_library!(app, "shaders/water_local_swell.wesl");
        load_shader_library!(app, "shaders/water_crest_light.wesl");
        load_shader_library!(app, "shaders/water_thin_film.wesl");
        load_shader_library!(app, "shaders/water_common.wesl");
        load_shader_library!(app, "shaders/water_shore.wesl");
        load_shader_library!(app, "shaders/water_light.wesl");
        load_shader_library!(app, "shaders/water_foam.wesl");
        load_shader_library!(app, "shaders/water_foam_swash.wesl");
        load_shader_library!(app, "shaders/water_fall.wesl");
        embedded_asset!(app, "shaders/water_material.wesl");
        embedded_asset!(app, "shaders/water_fft.wesl");
        embedded_asset!(app, "shaders/water_whitecaps.wesl");
        embedded_asset!(app, "shaders/water_foam_field.wesl");
        embedded_asset!(app, "shaders/water_reactive.wesl");
        embedded_asset!(app, "shaders/water_gate.wesl");
        embedded_asset!(app, "shaders/water_mips.wesl");
        embedded_asset!(app, "shaders/water_snapshot.wesl");
        embedded_asset!(app, "shaders/water_sspr.wesl");
        embedded_asset!(app, "shaders/water_velocity.wesl");
        embedded_asset!(app, "shaders/water_underwater.wesl");
        embedded_asset!(app, "shaders/water_waterline.wesl");
        embedded_asset!(app, "shaders/water_lens.wesl");
        embedded_asset!(app, "shaders/water_shafts.wesl");
        embedded_asset!(app, "shaders/water_caustics.wesl");
        embedded_asset!(app, "shaders/water_level_map.wesl");
        embedded_asset!(app, "shaders/rest_level_map.wesl");
        embedded_asset!(app, "shaders/water_foam_bake.wesl");
        app.init_resource::<OceanSpectrum>()
            .init_resource::<WaterFrame>()
            .init_resource::<WaterWind>()
            .init_resource::<H0Cache>()
            .init_resource::<WaterWaveHeight>()
            .init_resource::<WaterLook>()
            .init_resource::<long_swell::LongSwellSettings>()
            .init_resource::<sea_join::SeaJoinSettings>()
            .init_resource::<whitecaps::WhitecapSettings>()
            .init_resource::<far_waves::FarWaveSettings>()
            .init_resource::<crest_light::CrestLightSettings>()
            .init_resource::<WaterShoreInput>()
            .init_resource::<WaterRegionsInput>()
            .init_resource::<WaterQuality>()
            .init_resource::<WaterCascades>()
            .init_resource::<WaterReflections>()
            .init_resource::<WaterShow>()
            .init_resource::<WaterSurfFoam>()
            .init_resource::<WaterRain>()
            .init_resource::<WaterRainSettings>()
            .init_resource::<WaterFlowSettings>()
            .init_resource::<fall::WaterFallSettings>()
            .init_resource::<fall_foot::WaterFootSettings>()
            .init_resource::<fall_foot::WaterFallFeet>()
            .init_resource::<foam::WaterFoamSettings>()
            .init_resource::<foam_swash::FoamSwashMaps>()
            .init_resource::<foam::WaterFoamFiles>()
            .init_resource::<foam_field::FoamFieldSettings>()
            .init_resource::<foam_field::WaterFoamSources>()
            .init_resource::<foam_field::FoamField>()
            .init_resource::<reactive::WaterReactiveSettings>()
            .init_resource::<reactive::WaterBodies>()
            .init_resource::<reactive::ReactiveWater>()
            .init_resource::<water_map::WaterCoverInput>()
            .init_resource::<water_map::WaterMaps>()
            .init_resource::<ClipmapSettings>()
            .init_resource::<WaterGateSettings>()
            .init_resource::<WaterPassSettings>()
            .init_resource::<MainPassReport>()
            .init_resource::<gate::WetTilesCache>()
            .init_resource::<LevelMapSettings>()
            .init_resource::<level_map::LevelMap>()
            .init_resource::<render::WaterRender>()
            .add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .configure_sets(PostUpdate, WaterSystems::Drive.after(TransformSystems::Propagate).after(bevy_camera::visibility::VisibilitySystems::UpdateFrusta))
            .add_systems(PreStartup, create_images)
            .add_systems(
                PostUpdate,
                (depth_usages, size_waves, (follow_wind, long_swell::follow, whitecaps::follow_choppiness, upload_spectrum).chain(), upload_bakes, size_targets, flow::follow_anisotropy, foam::follow_texture, caustics::size_caustics, caustics::caustics_light, attach_surface, attach_mesh_surface, gate::update_tiles, gate::gate_views, (water_map::follow, reactive::follow, foam_field::follow, level_map::size_images, level_map::follow).chain(), drive).chain().in_set(WaterSystems::Drive),
            );
        medium::build(app);
        lens::build(app);
        render::build(app);
        rest::build(app);
        caustics::build(app);
        shafts::build(app);
    }

    fn finish(&self, app: &mut App) {
        render::finish(app);
    }
}

// -- images -----------------------------------------------------------------------------

fn sampler(mode: ImageAddressMode) -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: mode,
        address_mode_v: mode,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::default()
    })
}

#[allow(clippy::cast_possible_truncation)]
fn image(size: Extent3d, dimension: TextureDimension, format: TextureFormat, usage: TextureUsages, data: Option<Vec<u8>>) -> Image {
    let mut image = Image::new_uninit(size, dimension, format, RenderAssetUsages::all());
    image.data = data;
    image.texture_descriptor.usage = usage;
    if dimension == TextureDimension::D2 && size.depth_or_array_layers > 1 {
        image.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
    }
    image
}

/// IEEE half from f32 (normal range; enough for constant fills).
#[must_use]
pub fn f16_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = i32::try_from((b >> 23) & 0xFF).unwrap_or(0) - 127 + 15;
    if x == 0.0 || exp <= 0 {
        return sign;
    }
    if exp >= 31 {
        return sign | 0x7C00;
    }
    sign | (u16::try_from(exp).unwrap_or(0) << 10) | u16::try_from((b >> 13) & 0x3FF).unwrap_or(0)
}

/// f32 from IEEE half.
#[must_use]
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exp = i32::from((h >> 10) & 0x1F);
    let frac = f32::from(h & 0x3FF);
    match exp {
        0 => sign * frac * 2f32.powi(-24),
        31 => sign * f32::INFINITY,
        _ => sign * (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    }
}


/// Mip levels of the wave images: down to 8×8 (each level is a dispatch).
#[must_use]
pub fn wave_mips(n: usize) -> u32 {
    (usize::BITS - n.max(1).leading_zeros()).min(6)
}

/// The FFT's images at grid `n`: (h0, displacement, prev displacement, slopes).
#[allow(clippy::cast_possible_truncation)]
fn wave_images(n: usize) -> [Image; 4] {
    let n32 = n as u32;
    let layers = MAX_CASCADES as u32;
    let array = Extent3d { width: n32, height: n32, depth_or_array_layers: layers };
    // h0: the sea state, then a transition's `from` (W-WIND), MAX_CASCADES layers each.
    let pair = Extent3d { depth_or_array_layers: 2 * layers, ..array };
    let h0 = image(pair, TextureDimension::D2, TextureFormat::Rgba32Float, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, Some(vec![0; n * n * MAX_CASCADES * 2 * 16]));
    let gpu = TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC;
    let mut displacement = image(array, TextureDimension::D2, TextureFormat::Rgba16Float, gpu, None);
    displacement.texture_descriptor.mip_level_count = wave_mips(n);
    displacement.sampler = sampler(ImageAddressMode::Repeat);
    let mut prev = image(array, TextureDimension::D2, TextureFormat::Rgba16Float, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, None);
    prev.texture_descriptor.mip_level_count = wave_mips(n);
    prev.sampler = sampler(ImageAddressMode::Repeat);
    let mut slopes = image(array, TextureDimension::D2, TextureFormat::Rgba16Float, gpu, None);
    slopes.texture_descriptor.mip_level_count = wave_mips(n);
    slopes.sampler = sampler(ImageAddressMode::Repeat);
    [h0, displacement, prev, slopes]
}

/// One shore texel of open deep water (`sf_water::ShoreField::encode_rgba16f`: the range, open, no direction).
fn open_sea_texel() -> Vec<u8> {
    [ShoreSettings::default().range, 1.0, 0.0, 0.0].iter().flat_map(|v| sf_water::shore::f16_bits(*v).to_le_bytes()).collect()
}

fn shore_image(width: u32, height: u32, data: Vec<u8>) -> Image {
    let mut i = image(Extent3d { width, height, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::Rgba16Float, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, Some(data));
    i.sampler = sampler(ImageAddressMode::ClampToEdge);
    i
}

/// One bed-slope texel (`sf_water::ShoreField::encode_slope_r16f`): a uniform slope everywhere.
fn beach_slope_texel(slope: f32) -> Vec<u8> {
    sf_water::shore::f16_bits(slope).to_le_bytes().to_vec()
}

/// The bed slope (W-GERSTNER-DEPTH): a second texture because the shore field's four channels are
/// all taken; it shares the field's extent and its sampler (bilinear, clamped).
fn bed_image(width: u32, height: u32, data: Vec<u8>) -> Image {
    image(Extent3d { width, height, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::R16Float, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, Some(data))
}

fn regions_image(width: u32, height: u32, data: Vec<u8>) -> Image {
    image(Extent3d { width, height, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::R8Uint, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, Some(data))
}

/// One channel of the water level map as a Bevy image (`levels` layers of `texels`², storage-written by the
/// compose pass and read by the water draw with `textureLoad`; M4).
pub(crate) fn level_map_image(layout: LevelMapLayout, format: TextureFormat) -> Image {
    let mut i = image(
        Extent3d { width: layout.texels, height: layout.texels, depth_or_array_layers: layout.levels },
        TextureDimension::D2,
        format,
        TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC | TextureUsages::COPY_DST,
        None,
    );
    i.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
    i
}

fn create_images(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    quality: Res<WaterQuality>,
    flow: Res<WaterFlowSettings>,
    settings: Res<LevelMapSettings>,
    mut foam_swash: ResMut<foam_swash::FoamSwashMaps>,
) {
    let n = quality.resolution();
    let [h0, displacement, prev, slopes] = wave_images(n);
    let map_layout = settings.layout();
    let foam_look = foam_swash::FoamLookImages::placeholder(&mut images);
    let baked = foam_swash.ensure(&mut images);
    let water_images = WaterImages {
        h0: images.add(h0),
        displacement: images.add(displacement),
        prev_displacement: images.add(prev),
        slopes: images.add(slopes),
        whitecaps: images.add(whitecaps::image()),
        snapshot_color: images.add(snapshot_image(UVec2::ONE, TextureFormat::Rgba16Float)),
        snapshot_depth: images.add(snapshot_image(UVec2::ONE, TextureFormat::R32Float)),
        reflection: images.add(reflection_image(UVec2::ONE)),
        shore: images.add(shore_image(1, 1, open_sea_texel())),
        shore_bed: images.add(bed_image(1, 1, beach_slope_texel(ShoreSettings::default().beach_slope))),
        regions: images.add(regions_image(1, 1, vec![0])),
        caustics: images.add(caustics::caustics_image(None)),
        caustics_dims: None,
        ripples: images.add(flow::ripples_image(flow.anisotropy)),
        foam: images.add(flow::foam_image(&sf_water::foam_pattern::generated(foam::STAND_IN_PX), foam::STAND_IN_PX)),
        foam_field: images.add(foam_field::field_image()),
        reactive: images.add(reactive::drawn_image()),
        level_map_a: images.add(level_map_image(map_layout, TextureFormat::Rgba32Float)),
        level_map_b: images.add(level_map_image(map_layout, TextureFormat::Rgba16Float)),
        level_map_layout: map_layout,
        foam_swash: baked,
        foam_look,
        resolution: n,
        snapshot_size: UVec2::ONE,
        reflection_size: UVec2::ONE,
    };
    commands.insert_resource(water_images);
}

fn snapshot_image(size: UVec2, format: TextureFormat) -> Image {
    image(
        Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
        TextureDimension::D2,
        format,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        None,
    )
}

/// The SSPR output: written by the resolve (storage), sampled by the water draw.
fn reflection_image(size: UVec2) -> Image {
    let mut i = image(
        Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba16Float,
        TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
        None,
    );
    i.sampler = sampler(ImageAddressMode::ClampToEdge);
    i
}


// -- systems ----------------------------------------------------------------------------

/// Re-creates the wave images when the quality tier changes their grid.
fn size_waves(quality: Res<WaterQuality>, images: Option<ResMut<WaterImages>>, mut assets: ResMut<Assets<Image>>) {
    let Some(mut images) = images else { return };
    let n = quality.resolution();
    if n == images.resolution {
        return;
    }
    let [h0, displacement, prev, slopes] = wave_images(n);
    images.h0 = assets.add(h0);
    images.displacement = assets.add(displacement);
    images.prev_displacement = assets.add(prev);
    images.slopes = assets.add(slopes);
    images.resolution = n;
}

/// One sea state's `h0` layers on the GPU grid (the key of [`H0Cache`]).
#[derive(Clone, Debug, PartialEq)]
struct H0Key {
    params: SpectrumParams,
    cascades: Cascades,
    seed: u32,
    n: usize,
}

impl H0Key {
    fn of(spectrum: &OceanSpectrum, params: SpectrumParams, n: usize) -> Self {
        Self { params, cascades: spectrum.cascades.clone(), seed: spectrum.seed, n }
    }

    /// `MAX_CASCADES` layers of n² texels, 16 bytes each (`H0::gpu_texels`).
    fn generate(&self) -> Vec<u8> {
        let n = self.n;
        let mut data = vec![0u8; n * n * MAX_CASCADES * 16];
        for c in 0..self.cascades.len().min(MAX_CASCADES) {
            let h0 = H0::generate(&self.params, &self.cascades, c, n, self.seed);
            for (i, t) in h0.gpu_texels(&self.params).iter().enumerate() {
                let at = (c * n * n + i) * 16;
                for (j, v) in t.iter().enumerate() {
                    data[at + j * 4..at + j * 4 + 4].copy_from_slice(&v.to_le_bytes());
                }
            }
        }
        data
    }
}

/// The last few sea states' `h0` layers: a transition's `from` is the previous sea state, and the
/// wind worker hands its result to [`upload_spectrum`] here.
#[derive(Resource, Default)]
struct H0Cache(Vec<(H0Key, Arc<Vec<u8>>)>);

impl H0Cache {
    const KEEP: usize = 3;

    fn get_or_generate(&mut self, key: &H0Key) -> Arc<Vec<u8>> {
        if let Some((_, bytes)) = self.0.iter().find(|(k, _)| k == key) {
            return bytes.clone();
        }
        let bytes = Arc::new(key.generate());
        self.put(key.clone(), bytes.clone());
        bytes
    }

    fn put(&mut self, key: H0Key, bytes: Arc<Vec<u8>>) {
        self.0.retain(|(k, _)| *k != key);
        self.0.push((key, bytes));
        if self.0.len() > Self::KEEP {
            self.0.remove(0);
        }
    }
}

/// The wind worker's state: a sea state being generated off the main thread, then waiting for the
/// running transition to finish.
#[derive(Default)]
struct SeaWork {
    job: Option<(H0Key, std::thread::JoinHandle<Vec<u8>>)>,
    pending: Option<SpectrumParams>,
}

/// The sea follows [`WaterWind`] (W-WIND): [`SeaWind`] decides when a new sea state starts; its
/// `h0` (~9 ms of CPU for 4 × 256²) is generated on a worker thread, and the transition is
/// committed to [`OceanSpectrum`] (start = now) once the layers are ready and the last transition
/// is done, so the GPU, the CPU twin and the shore waves switch together. A snap (the first
/// weather, a clock reset, the override) commits at once.
fn follow_wind(
    frame: Res<WaterFrame>,
    mut wind: ResMut<WaterWind>,
    mut spectrum: ResMut<OceanSpectrum>,
    images: Option<Res<WaterImages>>,
    mut cache: ResMut<H0Cache>,
    mut work: Local<SeaWork>,
) {
    let t = frame.time;
    if let Some((key, handle)) = work.job.take() {
        if !handle.is_finished() {
            work.job = Some((key, handle));
            return;
        }
        if let Ok(bytes) = handle.join() {
            cache.put(key.clone(), Arc::new(bytes));
        }
        // (A panicked worker: the upload regenerates the layers on this thread.)
        work.pending = Some(key.params);
    }
    let weather = wind.weather;
    let Some(sea) = wind.bypass_change_detection().sea.as_mut() else { return };
    if let Some(next) = work.pending {
        if spectrum.weight(t) >= 1.0 {
            let from = spectrum.params.wind;
            spectrum.params = next;
            spectrum.transition = Some(SeaTransition { from, start: t, duration: f64::from(sea.settings.blend_s.max(1e-3)) });
            work.pending = None;
        }
        return;
    }
    if !sea.update(weather, t) {
        return;
    }
    let next = SpectrumParams { wind: sea.wind(), ..spectrum.params };
    match (sea.transition(), images) {
        (Some(_), Some(images)) => {
            let key = H0Key::of(&spectrum, next, images.resolution);
            let job = key.clone();
            match std::thread::Builder::new().name("water-sea-state".into()).spawn(move || job.generate()) {
                Ok(handle) => work.job = Some((key, handle)),
                Err(_) => work.pending = Some(next),
            }
        }
        _ => {
            if spectrum.params != next || spectrum.transition.is_some() {
                spectrum.params = next;
                spectrum.transition = None;
            }
        }
    }
}

/// Uploads `h0` when the sea state or the grid changes: layers `0..MAX_CASCADES` the sea state,
/// `MAX_CASCADES..` the one a transition comes from (water.md "Weather changes": the FFT blends
/// them, `FftParams::blend`). Layers come from [`H0Cache`] (the wind worker's, the last sea state)
/// or are generated here. The same layers give the waterline drive its wave height (U4d,
/// [`WaterWaveHeight::hs`]): the larger of the two sea states' through a transition.
fn upload_spectrum(
    spectrum: Res<OceanSpectrum>,
    images: Option<Res<WaterImages>>,
    mut assets: ResMut<Assets<Image>>,
    mut cache: ResMut<H0Cache>,
    mut height: ResMut<WaterWaveHeight>,
    mut done: Local<Option<(OceanSpectrum, usize)>>,
) {
    let Some(images) = images else { return };
    let n = images.resolution;
    if done.as_ref().is_some_and(|(s, r)| s == &*spectrum && *r == n) {
        return;
    }
    let to = cache.get_or_generate(&H0Key::of(&spectrum, spectrum.params, n));
    let from = spectrum.from_params().map(|f| cache.get_or_generate(&H0Key::of(&spectrum, f, n)));
    let hs = |bytes: &[u8]| sf_water::waterline::significant_height(texel_variance(bytes));
    let hs = from.as_deref().map_or(0.0, |f| hs(f)).max(hs(&to));
    let shore_amp = height.shore_amp;
    height.set_if_neq(WaterWaveHeight { hs, shore_amp });
    let mut data = Vec::with_capacity(to.len() * 2);
    data.extend_from_slice(&to);
    data.extend_from_slice(from.as_deref().unwrap_or(&to));
    if let Some(mut image) = assets.get_mut(&images.h0) {
        image.data = Some(data);
    }
    *done = Some((spectrum.clone(), n));
}

/// The height variance of `h0` layers as [`H0Key::generate`] lays them out (`H0::gpu_texels`:
/// `[re, im, cycles, 0]` little-endian f32 per texel): `2·Σ(re² + im²)`, as
/// `sf_water::H0::realized_variance` summed over the layers.
fn texel_variance(bytes: &[u8]) -> f64 {
    let f = |b: &[u8]| f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    2.0 * bytes.as_chunks::<16>().0.iter().map(|t| f(&t[0..4]).powi(2) + f(&t[4..8]).powi(2)).sum::<f64>()
}

/// Uploads the shore field and the optics map when the host changes them.
#[allow(clippy::cast_possible_truncation)]
fn upload_bakes(shore: Res<WaterShoreInput>, regions: Res<WaterRegionsInput>, images: Option<ResMut<WaterImages>>, mut assets: ResMut<Assets<Image>>) {
    let Some(mut images) = images else { return };
    if shore.is_changed() {
        images.shore = match &shore.field {
            Some(f) => assets.add(shore_image(f.width as u32, f.height as u32, f.encode_rgba16f())),
            None => assets.add(shore_image(1, 1, open_sea_texel())),
        };
        let slope = shore.field.as_ref().map_or(ShoreSettings::default().beach_slope, |f| f.settings.beach_slope);
        images.shore_bed = match shore.field.as_ref().and_then(|f| Some((f, f.encode_slope_r16f()?))) {
            Some((f, data)) => assets.add(bed_image(f.width as u32, f.height as u32, data)),
            None => assets.add(bed_image(1, 1, beach_slope_texel(slope))),
        };
    }
    if regions.is_changed() {
        images.regions = match &regions.map {
            Some(m) => assets.add(regions_image(m.width as u32, m.height as u32, m.index.clone())),
            None => assets.add(regions_image(1, 1, vec![0])),
        };
    }
}

/// Keeps the snapshot targets at the view's main pass size and the SSPR image at that size / the
/// tier's texel scale (1×1 without SSPR). An upscaler's render resolution (DLSS: Bevy's
/// `MainPassResolutionOverride`) exists only on the render world's view, so with
/// `water.targets.render_resolution` the size is the one the render world reports
/// ([`MainPassReport`]); off, or before a report, the main world's own (the target's).
#[allow(clippy::type_complexity, clippy::needless_pass_by_value)]
fn size_targets(
    cameras: Query<(Entity, &Camera, Option<&MainPassResolutionOverride>), With<WaterCamera>>,
    (quality, reflections, passes, report): (Res<WaterQuality>, Res<WaterReflections>, Res<WaterPassSettings>, Res<MainPassReport>),
    images: Option<ResMut<WaterImages>>,
    mut assets: ResMut<Assets<Image>>,
) {
    let Some(mut images) = images else { return };
    let Some((entity, camera, resolution)) = cameras.iter().next() else { return };
    let target_size = camera.physical_target_size().unwrap_or(UVec2::ONE);
    let own = main_pass_extent(camera.viewport.as_ref(), resolution, target_size);
    let size = snapshot_size(passes.targets_render_resolution, entity, target_size, own, report.get(entity));
    if size != images.snapshot_size {
        images.snapshot_color = assets.add(snapshot_image(size, TextureFormat::Rgba16Float));
        images.snapshot_depth = assets.add(snapshot_image(size, TextureFormat::R32Float));
        images.snapshot_size = size;
    }
    let reflection = sspr_scale(*quality, *reflections).map_or(UVec2::ONE, |s| UVec2::new(size.x.div_ceil(s), size.y.div_ceil(s)));
    if reflection != images.reflection_size {
        images.reflection = assets.add(reflection_image(reflection));
        images.reflection_size = reflection;
    }
}

/// The SSPR texel scale in use (`None`: off by setting or tier).
fn sspr_scale(quality: WaterQuality, reflections: WaterReflections) -> Option<u32> {
    quality.sspr_scale().filter(|_| reflections.sspr)
}

/// Gives [`OceanSurface`] and [`WaterSurface`] entities the clipmap mesh and the water material.
#[allow(clippy::type_complexity)]
fn attach_surface(
    mut commands: Commands,
    surfaces: Query<Entity, (Or<(With<OceanSurface>, With<WaterSurface>)>, Without<Mesh3d>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
    images: Option<Res<WaterImages>>,
    clip: Res<ClipmapSettings>,
) {
    let Some(images) = images else { return };
    for e in &surfaces {
        let material = water_material(&images, false);
        commands.entity(e).try_insert((Mesh3d(meshes.add(mesh::clipmap(&clip))), MeshMaterial3d(materials.add(material)), NotShadowCaster, NoFrustumCulling, DrawBand::Refractive));
    }
}

/// The water material on the clipmap (`mesh` false) or the mesh-body vertex path.
fn water_material(images: &WaterImages, mesh: bool) -> WaterMaterial {
    WaterMaterial {
        // `specular_transmission` > 0 puts the water in Bevy's transmissive phase on a
        // `WaterCamera` (W-ORDER: after the opaque pass, before the sky, clouds and fog); the
        // water shader never reads it. `DrawBand::Refractive` keeps it first among the
        // translucents on a camera without `ScreenSpaceTransmission` (the fallback phase).
        base: StandardMaterial { alpha_mode: AlphaMode::Blend, specular_transmission: 1.0, ..StandardMaterial::default() },
        extension: WaterExt::new(images, WaterParams::default()).with_mesh(mesh),
    }
}

/// Gives [`WaterMeshSurface`] entities their mesh and the water material on the mesh-body path,
/// frustum-culled (Bevy keeps the `Aabb` on the mesh; it is set here at once when the mesh is
/// loaded, so the gate and the SSPR see the body on its first frame); a changed `mesh` swaps the
/// entity's [`Mesh3d`].
#[allow(clippy::type_complexity)]
fn attach_mesh_surface(
    mut commands: Commands,
    new: Query<(Entity, &WaterMeshSurface), Without<MeshMaterial3d<WaterMaterial>>>,
    mut changed: Query<(&WaterMeshSurface, &mut Mesh3d, &mut MeshMaterial3d<WaterMaterial>), (Changed<WaterMeshSurface>, With<MeshMaterial3d<WaterMaterial>>)>,
    meshes: Res<Assets<Mesh>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
    images: Option<Res<WaterImages>>,
    mut shared: Local<Vec<(WaterLook, f32, bool, Handle<WaterMaterial>)>>,
) {
    use bevy_camera::primitives::MeshAabb;
    let Some(images) = images else { return };
    // Each material is uploaded and bound anew every frame: the tiles and sheets of sloping waters share one for each look.
    let mut material = |body: &WaterMeshSurface| {
        if !body.slopes() {
            return materials.add(water_material(&images, true));
        }
        if let Some((.., m)) = shared.iter().find(|(look, chop, falls, _)| *look == body.look && *falls == body.falls && chop.to_bits() == body.chop.to_bits()) {
            return m.clone();
        }
        let m = materials.add(water_material(&images, true));
        shared.push((body.look, body.chop, body.falls, m.clone()));
        m
    };
    for (e, body) in &new {
        let mut entity = commands.entity(e);
        entity.try_insert((Mesh3d(body.mesh.clone()), MeshMaterial3d(material(body)), NotShadowCaster, DrawBand::Refractive));
        if let Some(aabb) = meshes.get(&body.mesh).and_then(MeshAabb::get_aabb) {
            entity.try_insert(aabb);
        }
    }
    for (body, mut mesh, mut drawn) in &mut changed {
        if body.slopes() {
            drawn.set_if_neq(MeshMaterial3d(material(body)));
        }
        if mesh.0 != body.mesh {
            mesh.0 = body.mesh.clone();
        }
    }
}

/// Inputs of [`params`] shared by every surface this frame.
struct Shared<'a> {
    frame: &'a WaterFrame,
    spectrum: &'a OceanSpectrum,
    clip: &'a ClipmapSettings,
    shore: &'a WaterShoreInput,
    regions: &'a WaterRegionsInput,
    surf: &'a sf_water::SurfFoam,
    cascades: usize,
    /// SSPR this frame: (plane level, texel scale, wave distortion).
    reflection: Option<(f32, u32, f32)>,
    /// [`WaterReflections::slip`].
    slip: f32,
    second_bounce: bool,
    show: WaterShow,
    /// The shore waves of this sea state on the shore field (W-GERSTNER), and last frame's time.
    shore_waves: Option<ShoreWaves>,
    prev_time: f64,
    /// The rain rings' uniform slots this frame (R1, `rain::slots`; zero: no rings).
    rain: [Vec4; 2],
    /// The river flow's uniform slots this frame (`flow::slots`; read only on flowing mesh bodies).
    flow: [Vec4; 6],
    /// The falling water's uniform slots this frame (`fall::slots`; read only on falling sheets).
    fall: [Vec4; 2],
    /// The foam's uniform slots this frame (`foam::slots`; all zero: the foam before).
    foam: [Vec4; 6],
    /// Where the carried foam's tiers lie ([`foam_field::FoamField::slots`]; zero: none).
    foam_field: [Vec4; 4],
    /// Where the reacting window lies ([`reactive::ReactiveWater::slots`]; zero: calm).
    reactive: [Vec4; 2],
    /// The surface seen from below (U2, `WaterBelow::slot`): (light rgb, on).
    below: Vec4,
    /// Caustics from above this frame (U5c, [`WaterCausticsSlots`]; the body's look goes in per body).
    caustics: WaterCausticsSlots,
    /// The local swell around the shore square in world XZ (S3b; `None`: off), and the shore clock's last step, s.
    local_swell: Option<&'a LocalSwell>,
    local_dt: f32,
    /// The shore window's simulation foam look inputs (F1; `None`: off).
    foam_look: Option<&'a foam_swash::WaterFoamLook>,
    /// The sea's whitecaps are drawn (`water.whitecaps`).
    whitecaps: bool,
    /// `water.sea_outer_surf`.
    outer_surf: f32,
    /// `WaterParams::far_waves` ([`far_waves::slot`]).
    far_waves: Vec4,
    /// `WaterParams::crest_light` ([`crest_light::CrestLightSettings::slots`]).
    crest_light: Vec4,
    /// The water level map's frame this frame (M2-M4; `None`: no map).
    level_map: Option<&'a LevelMapFrame>,
    /// The sloping levels of the map's rest bodies drawn by their own meshes (`water-seams.md` J5 amended,
    /// `RestBody::drawn`): a mesh sharing one of them is its body's mesh and reads the map's owner (`join.x`).
    drawn_levels: Vec<Arc<WaterLevels>>,
    /// Some rest body of the map is drawn by its own mesh: the clipmap leaves it its pixels (`join.y`).
    any_drawn: bool,
    /// The look of the held water the ocean draws from the map ([`held_look`]; `None`: the sea's own).
    held_look: Option<WaterLook>,
}

/// Render-space XZ of world XZ `p` under the floating origin.
#[allow(clippy::cast_possible_truncation)]
fn render_xz(p: DVec2, cell: IVec3) -> Vec2 {
    let g = f64::from(sf_coords::GRID_CELL);
    Vec2::new((p.x - f64::from(cell.x) * g) as f32, (p.y - f64::from(cell.z) * g) as f32)
}

/// The local swell as the material's uniform (S3b): the square's centre in render space under the floating origin
/// ([`render_xz`]), the axes unchanged, the components and depths as packed.
#[must_use]
fn local_swell_uniform(swell: &LocalSwell, dt: f32, outer_surf: f32, origin_cell: IVec3) -> LocalSwellUniform {
    let at = render_xz(DVec2::new(f64::from(swell.at.x), f64::from(swell.at.y)), origin_cell);
    let mut wave = [Vec4::ZERO; 12];
    let mut amp = [Vec4::ZERO; 12];
    for i in 0..12 {
        wave[i] = Vec4::from_array(swell.wave[i]);
        amp[i] = Vec4::from_array(swell.amp[i]);
    }
    LocalSwellUniform {
        wave,
        amp,
        heading: Vec4::new(swell.heading[0], swell.heading[1], swell.shelf, swell.far),
        frame: Vec4::new(at.x, at.y, swell.domain, 1.0),
        axes: Vec4::new(swell.ex.x, swell.ex.y, swell.ez.x, swell.ez.y),
        step: Vec4::new(dt, swell.reach, f32::from(u8::from(swell.even)), outer_surf),
    }
}

/// The water's parameters for one surface this frame (`surface`: `None` for the ocean; `slopes`: [`WaterMeshSurface::slopes`]).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::too_many_lines)] // one long struct literal
fn params(s: &Shared, look: &WaterLook, surface: Option<&WaterSurface>, slopes: bool, in_map: bool) -> WaterParams {
    let frame = s.frame;
    let spectrum = s.spectrum;
    let mut phase = [Vec2::ZERO; MAX_CASCADES];
    let mut sizes = Vec4::ZERO;
    let mut lambda_min = Vec4::ZERO;
    for c in 0..s.cascades {
        let size = spectrum.cascades.size(c);
        phase[c] = origin_phase(frame.origin_cell, size);
        sizes[c] = size as f32;
        let nyquist = size as f32 / (RESOLUTION / 2) as f32;
        let (_, hi) = spectrum.cascades.band(c);
        let band = if hi.is_finite() && hi > 0.0 { (std::f64::consts::TAU / hi) as f32 } else { 0.0 };
        lambda_min[c] = band.max(nyquist);
    }
    let ocean = surface.is_none();
    let level = surface.map_or(frame.level, |w| w.level);
    let (swell, chop) = surface.map_or((1.0, 1.0), |w| (w.swell, w.chop));
    let bounds = surface.and_then(|w| w.bounds);
    let shore_field = s.shore.field.as_ref().filter(|_| ocean);
    let st = shore_field.map_or_else(ShoreSettings::default, |f| f.settings);
    let shore2 = Vec4::new(st.range, st.swell_ramp, st.chop_ramp, st.chop_floor);
    // Shore waves only on the ocean with a shore field, and only while on (`--off shorewaves`).
    let sw = s.shore_waves.filter(|w| shore_field.is_some() && (w.amplitude > 0.0 || w.swash > 0.0));
    let shore = shore_field.map_or(Vec4::ZERO, |f| {
        let corner = render_xz(f.origin - DVec2::splat(f.texel * 0.5), frame.origin_cell);
        let extent = Vec2::new((f.width as f64 * f.texel) as f32, (f.height as f64 * f.texel) as f32);
        corner.extend(1.0 / extent.x).extend(1.0 / extent.y)
    });
    let map = s.regions.map.as_ref().filter(|_| ocean && !s.regions.looks.is_empty());
    let regions = map.map_or(Vec4::ZERO, |m| render_xz(m.origin, frame.origin_cell).extend((1.0 / m.cell) as f32).extend(1.0));
    let mut looks = [Vec4::ZERO; MAX_LOOKS * 3];
    for (i, l) in s.regions.looks.iter().take(MAX_LOOKS).enumerate() {
        looks[i * 3..i * 3 + 3].copy_from_slice(&l.table());
        looks[i * 3].w *= f32::from(u8::from(s.whitecaps));
    }
    let shape = sw.map_or([Vec4::ZERO; 3], |w| surf_shape_slots(&w.surf));
    let c = s.caustics.with_look(look.caustics);
    // Swash shore patches (`SHORE`, S3a): the typical wavenumber k of each cascade, as Swash's
    // `ocean_tiles[c].w = sqrt(from * to)` (`WindWaves.ts:115`): the geometric mean of our band's edges.
    let mut chop_k = Vec4::ZERO;
    for k in 0..s.cascades {
        let (lo, hi) = spectrum.cascades.band(k);
        let sz = f64::from(spectrum.cascades.size(k));
        let lo = if lo > 0.0 && lo.is_finite() { lo } else { std::f64::consts::TAU / sz };
        let hi = if hi.is_finite() && hi > 0.0 { hi } else { std::f64::consts::TAU / f64::from(lambda_min[k]) };
        chop_k[k] = (lo * hi).sqrt() as f32;
    }
    // The water level map's uniform for the ocean (M4; bounded bodies and mesh bodies keep it off), and for a mesh
    // whose body is in the map its origins and shape for `map_owner` only (`map_shape.x` 0 keeps `map_sample` off).
    let map = if ocean { s.level_map.map(|f| uniform_for(f.layout, f.eye, f.origin_cell, f.sea_level)) } else { None };
    let owner_map = if ocean || in_map { s.level_map.map(|f| uniform_for(f.layout, f.eye, f.origin_cell, f.sea_level)) } else { None };
    // The clipmap draws the water level map's rivers and lakes (J5): a sloping water there takes the mirror
    // tolerance (`mirror_share`), the level surface keeps all of the SSPR (`mirror.x` 0).
    let map_on = map.is_some();
    // The shore window's frame and fade ride along on a sloping mesh (no foam cells): its look reads them.
    let join_mesh = slopes && surface.is_some();
    let window = s.foam_look.filter(|_| ocean || join_mesh);
    WaterParams {
        phase01: Vec4::new(phase[0].x, phase[0].y, phase[1].x, phase[1].y),
        phase23: Vec4::new(phase[2].x, phase[2].y, phase[3].x, phase[3].y),
        sizes,
        lambda_min,
        absorption: look.absorption.extend(0.0),
        scattering: look.scattering.extend(0.0),
        clip: Vec4::new(s.clip.base_spacing, (s.clip.quads.max(8) & !3) as f32, s.clip.rings.max(1) as f32, level),
        foam: Vec4::new(look.whitecaps * f32::from(u8::from(s.whitecaps)), look.contact_depth, look.refraction, look.roughness),
        misc: Vec4::new(s.cascades as f32, s.clip.skirt, s.clip.displacement_range, 1.0),
        waves: Vec4::new(swell, chop, f32::from(u8::from(bounds.is_some())), f32::from(u8::from(shore_field.is_some()))),
        bounds: bounds.map_or(Vec4::ZERO, |[lo, hi]| Vec4::new(lo.x, lo.y, hi.x, hi.y)),
        shore,
        shore2,
        misc2: Vec4::new((frame.time.rem_euclid(REPEAT_PERIOD)) as f32, 6.0, st.normal_floor, look.shore_foam),
        swash: sw.map_or(Vec4::ZERO, |w| Vec4::new(w.omega[0], w.omega[1], w.omega[2], s.prev_time.rem_euclid(REPEAT_PERIOD) as f32)),
        swash2: sw.map_or(Vec4::ZERO, |w| Vec4::new(w.amplitude, w.swash, w.beach_slope, w.band)),
        swash3: sw.map_or(Vec4::ZERO, |w| {
            let g = f64::from(sf_coords::GRID_CELL);
            let origin = |c: i32| (f64::from(c) * g).rem_euclid(sf_water::shore_waves::NOISE_PERIOD) as f32;
            Vec4::new(w.land_margin, w.variation, origin(frame.origin_cell.x), origin(frame.origin_cell.z))
        }),
        swash4: sw.map_or(Vec4::W, |w| Vec4::new(w.omega_from[0], w.omega_from[1], w.omega_from[2], w.mix)),
        shore3: {
            let g = f64::from(sf_coords::GRID_CELL);
            let origin = |c: i32| (f64::from(c) * g).rem_euclid(sf_water::shore_waves::NOISE_PERIOD) as f32;
            Vec4::new(st.foam_full_breaking, f32::from(u8::from(s.surf.enabled)), origin(frame.origin_cell.x), origin(frame.origin_cell.z))
        },
        surf: Vec4::new(s.surf.birth_start, s.surf.birth_full, s.surf.bore_decay_rad, s.surf.front_rad),
        surf2: Vec4::new(lace_cells(s.surf.lace_cell_m), s.surf.lace_fresh, s.surf.lace_aged, s.surf.feather),
        surf3: Vec4::new(s.surf.lace_variation, s.surf.albedo_fresh, s.surf.albedo_aged, s.surf.aged_tint),
        surf4: Vec4::new(s.surf.aged_opacity, s.surf.glow, s.surf.bump_m, s.surf.swash_residue_rad),
        surf5: Vec4::new(s.surf.contact_calm, s.surf.contact_line, s.surf.swash_spread, f32::from(s.show.0)),
        rain: s.rain[0],
        rain2: s.rain[1],
        flow: s.flow[0],
        flow2: s.flow[1],
        flow3: s.flow[2],
        flow4: s.flow[3],
        flow5: s.flow[4],
        flow6: s.flow[5],
        fall: s.fall[0],
        fall2: s.fall[1],
        below: s.below,
        caustics: c[0],
        caustics2: c[1],
        caustics3: c[2],
        caustics4: c[3],
        caustics5: c[4],
        caustics_depths: [c[5], c[6]],
        shape: shape[0],
        shape2: shape[1],
        shape3: shape[2],
        foam_look: s.foam[0],
        foam_look2: s.foam[1],
        foam_look3: s.foam[2],
        foam_look4: s.foam[3],
        foam_look5: s.foam[4],
        foam_look6: s.foam[5],
        foam_field: s.foam_field[0],
        foam_field2: s.foam_field[1],
        foam_field3: s.foam_field[2],
        foam_field4: s.foam_field[3],
        reactive: s.reactive[0],
        reactive2: s.reactive[1],
        regions,
        reflection: match s.reflection {
            // A level surface at the mirrored level reads all of the SSPR; any other decides it for each pixel (`mirror`).
            Some((plane, scale, distortion)) => Vec4::new(distortion, scale as f32, plane, 0.0),
            None => Vec4::ZERO,
        }
        .with_w(f32::from(u8::from(s.second_bounce))),
        mirror: Vec4::new(if slopes || (ocean && map_on) { s.slip.max(1e-4) } else { 0.0 }, if !slopes && s.reflection.is_some_and(|(plane, ..)| (level - plane).abs() >= 0.01) { s.slip.max(1e-4) } else { 0.0 }, 0.0, 0.0),
        looks,
        chop_k,
        shore_frame: window.map_or(Vec4::ZERO, |l| {
            let at = render_xz(DVec2::new(f64::from(l.at.x), f64::from(l.at.y)), frame.origin_cell);
            Vec4::new(at.x, at.y, l.size, if ocean { l.cells } else { 0.0 })
        }),
        shore_axes: window.map_or(Vec4::ZERO, |l| Vec4::new(l.ex.x, l.ex.y, l.ez.x, l.ez.y)),
        // The ocean's local swell (S3b): off on bounded bodies and falling sheets.
        local_swell: if surface.is_none() {
            s.local_swell.map_or_else(LocalSwellUniform::default, |l| local_swell_uniform(l, s.local_dt, s.outer_surf, frame.origin_cell))
        } else {
            LocalSwellUniform::default()
        },
        // The water level map (M4): the ocean draws it; bounded bodies keep map_shape.x 0 until J4 puts them in.
        map_origins: owner_map.map_or([Vec4::ZERO; MAX_LEVELS], |u| u.origins),
        map_shape: match (map, owner_map) {
            (Some(u), _) => u.shape,
            (None, Some(u)) => Vec4::new(0.0, u.shape.y, u.shape.z, u.shape.w),
            (None, None) => Vec4::ZERO,
        },
        foam_look7: window.map_or(Vec4::ZERO, |l| Vec4::new(if ocean { l.drift_mix } else { 0.0 }, l.fade, 0.0, 0.0)),
        // J5 amended: one owner per pixel from the map's mesh share (`water_common.wesl` `map_owner`).
        join: Vec4::new(
            f32::from(u8::from(!ocean && owner_map.is_some())),
            f32::from(u8::from(ocean && map_on && s.any_drawn)),
            owner_map.map_or(0.0, |u| u.shape.x),
            0.0,
        ),
        far_waves: s.far_waves,
        crest_light: s.crest_light,
        held_look: s.held_look.filter(|_| map_on).map_or([Vec4::ZERO; 3], |l| {
            let mut t = l.table();
            t[0].w *= f32::from(u8::from(s.whitecaps));
            t[2].w = 1.0;
            t
        }),
    }
}

/// The surf shape's uniform slots (SF-2, `WaterParams::shape..shape3`; `water_common.wesl`
/// `shore_trains` reads them, `sf_water::ShoreWaves::eval_on` is the CPU twin). Slot 0's x is the
/// break sharpness (≥ 1) when on, 0 when off; γ is the twin's in effect either way (the shader also
/// selects `SW_BREAKER` when off).
fn surf_shape_slots(s: &sf_water::SurfShape) -> [Vec4; 3] {
    let on = if s.enabled { s.break_sharpness.clamp(1.0, 32.0) } else { 0.0 };
    [
        Vec4::new(on, s.gamma(), s.steepen_start, s.bore_start),
        Vec4::new(s.bore_full, s.skew_steepen, s.skew_bore, s.bore_loop),
        Vec4::new(s.break_crest_min_m, s.gap_cells(), s.gap_share, s.gap_feather),
    ]
}

/// Whole lace cells per noise period for a lace cell of `cell_m` metres (SF-1: the cellular noise
/// tiles over `sf_water::shore_waves::NOISE_PERIOD`, so the floating origin's wrap never shows).
#[allow(clippy::cast_possible_truncation)]
fn lace_cells(cell_m: f32) -> f32 {
    let period = sf_water::shore_waves::NOISE_PERIOD as f32;
    (period / cell_m.max(0.05)).round().clamp(1.0, 16_384.0)
}

/// The shore waves of the sea state on the field's settings at transition weight `w` (W-GERSTNER,
/// W-WIND); the pair is recomputed only when the sea state or the settings change.
fn shore_waves_now(spectrum: &OceanSpectrum, settings: ShoreSettings, w: f32, cache: &mut Option<(OceanSpectrum, ShoreSettings, [ShoreWaves; 2])>) -> ShoreWaves {
    if !cache.as_ref().is_some_and(|(sp, st, _)| sp == spectrum && *st == settings) {
        let to = ShoreWaves::new(&spectrum.params, &spectrum.cascades, &settings);
        let from = spectrum.from_params().map_or(to, |p| ShoreWaves::new(&p, &spectrum.cascades, &settings));
        *cache = Some((spectrum.clone(), settings, [from, to]));
    }
    cache.as_ref().map_or_else(ShoreWaves::default, |(_, _, [from, to])| ShoreWaves::blend(from, to, w))
}

/// Adds the sloping rest bodies of the water level map (`water-seams.md` J5) to `sloping` for the SSPR mirror
/// plane. Each body's levels are relative to its world origin; both are shifted into render space under the
/// floating origin (`origin_cell * GRID_CELL` on each axis).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn add_rest_sloping(list: &mut Vec<Sloping>, rest: &RestBodies, origin_cell: IVec3) {
    let g = sf_coords::GRID_CELL;
    let shift = Vec3::new(origin_cell.x as f32 * g, origin_cell.y as f32 * g, origin_cell.z as f32 * g);
    // A body drawn by its own mesh counts through its shown tiles (the same `Arc`), never while they are hidden.
    for body in rest.bodies().iter().filter(|b| !b.drawn) {
        let Some(levels) = &body.levels else { continue };
        let at = levels.origin - shift;
        if let Some([lo, hi]) = levels.levels.bounds() {
            Sloping::add(list, &levels.levels, at, [lo + at, hi + at]);
        }
    }
}

/// The look of the map's held water nearest to `near` (world XZ): that of the tiles of its own mesh (`tiles`, found by the
/// shared levels), so a river has one look on both sides of the shore square's edge (BG-350). One at a time: rivers of
/// different looks in one square all take the nearest's.
fn held_look<'a>(rest: &RestBodies, tiles: impl Iterator<Item = (&'a Arc<WaterLevels>, WaterLook)> + Clone, near: Vec2) -> Option<WaterLook> {
    rest.bodies()
        .iter()
        .filter_map(|b| {
            let levels = b.levels.as_ref()?;
            let look = tiles.clone().find(|(l, _)| Arc::ptr_eq(l, &levels.levels))?.1;
            let [lo, hi] = levels.levels.bounds()?.map(|p| (p + levels.origin).xz());
            Some((near.distance(near.clamp(lo, hi)), look))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, look)| look)
}

/// A sloping water of which tiles show this frame.
struct Sloping {
    levels: Arc<WaterLevels>,
    at: Vec3,
    /// Round its tiles.
    lo: Vec3,
    hi: Vec3,
    /// Its own mirror plane; the middle of its box while the camera is under all of it.
    level: f32,
}

/// The sloping waters the mirror plane is made from, the nearest (a capacity: past the eighth its weight is nothing).
const MIRROR_WATERS: usize = 8; // tunables: const (capacity: as many planes as the sky visibility reads)

impl Sloping {
    fn add(list: &mut Vec<Self>, levels: &Arc<WaterLevels>, at: Vec3, [lo, hi]: [Vec3; 2]) {
        match list.iter_mut().find(|s| Arc::ptr_eq(&s.levels, levels)) {
            Some(s) => (s.lo, s.hi) = (s.lo.min(lo), s.hi.max(hi)),
            None => list.push(Self { levels: levels.clone(), at, lo, hi, level: 0.0 }),
        }
    }

    /// Their common plane for a camera, nearest first; gives each its own level too.
    fn plane(list: &mut Vec<Self>, camera: &GlobalTransform) -> Option<sf_water::MirrorPlane> {
        let (eye, forward) = (camera.translation(), Vec3::from(camera.forward()));
        list.sort_by(|a, b| eye.distance(eye.clamp(a.lo, a.hi)).total_cmp(&eye.distance(eye.clamp(b.lo, b.hi))));
        list.truncate(MIRROR_WATERS);
        let mut only = None;
        for s in list.iter_mut() {
            only = mirror_plane(eye, forward, &[(&*s.levels, s.at)]);
            s.level = only.map_or(f32::midpoint(s.lo.y, s.hi.y), |p| p.level);
        }
        if list.len() < 2 { only } else { mirror_plane(eye, forward, &list.iter().map(|s| (&*s.levels, s.at)).collect::<Vec<_>>()) }
    }
}

/// Material parameters, and the render world's per-frame state (FFT tier and amortisation).
#[allow(clippy::too_many_arguments, clippy::similar_names, clippy::type_complexity, clippy::too_many_lines, clippy::cast_precision_loss)]
fn drive(
    (frame, spectrum, look, clip, quality, asked_cascades): (Res<WaterFrame>, Res<OceanSpectrum>, Res<WaterLook>, Res<ClipmapSettings>, Res<WaterQuality>, Res<WaterCascades>),
    (shore, regions, reflections, surf, caustics): (Res<WaterShoreInput>, Res<WaterRegionsInput>, Res<WaterReflections>, Res<WaterSurfFoam>, Res<WaterCausticsSlots>),
    (cameras, gate_settings): (Query<(&GlobalTransform, Option<&WaterGate>, Option<&Frustum>), With<WaterCamera>>, Res<WaterGateSettings>),
    (rain_input, rain_settings, flow_settings, fall_settings, below, show, foam_settings, field_settings, field): (Res<WaterRain>, Res<WaterRainSettings>, Res<WaterFlowSettings>, Res<fall::WaterFallSettings>, Res<WaterBelow>, Res<WaterShow>, Res<foam::WaterFoamSettings>, Res<foam_field::FoamFieldSettings>, Res<foam_field::FoamField>),
    (images, caps, far, crests, join, reactive_settings, reactive): (Option<Res<WaterImages>>, Res<whitecaps::WhitecapSettings>, Res<far_waves::FarWaveSettings>, Res<crest_light::CrestLightSettings>, Res<sea_join::SeaJoinSettings>, Res<reactive::WaterReactiveSettings>, Res<reactive::ReactiveWater>),
    local_swell: Option<Res<WaterLocalSwell>>,
    foam_look: Option<Res<foam_swash::WaterFoamLook>>,
    level_map: Res<level_map::LevelMap>,
    rest: Option<Res<RestBodies>>,
    mut surfaces: Query<(&MeshMaterial3d<WaterMaterial>, Option<&WaterSurface>, Has<OceanSurface>, BodyMesh, &mut Visibility, &bevy_camera::visibility::InheritedVisibility)>,
    mut materials: ResMut<Assets<WaterMaterial>>,
    (mut state, wet_tiles): (ResMut<render::WaterRender>, Res<gate::WetTilesCache>),
    mut clock: Local<(u64, Option<f64>)>,
    (mut last_time, mut shore_waves, mut fft_clock): (Local<Option<f64>>, Local<Option<(OceanSpectrum, ShoreSettings, [ShoreWaves; 2])>>, Local<gate::FftClock>),
    mut height: ResMut<WaterWaveHeight>,
    mut planes: ResMut<RefractivePlanes>,
) {
    let Some(images) = images else { return };
    let cascades = asked_cascades.count(*quality, spectrum.cascades.len());
    // SSPR plane: the nearest shown body below the camera, a sloping water where it is seen best, blended between (`blended_level`).
    let mut sloping: Vec<Sloping> = Vec::new();
    let candidates: Vec<PlaneCandidate> = surfaces
        .iter()
        .filter_map(|(_, surface, ocean, mesh, _, inherited)| match WaterBody::of(surface, ocean, mesh) {
            WaterBody::Ocean => frame.enabled.then_some(PlaneCandidate { level: frame.level, bounds: None }),
            WaterBody::Surface(w) => inherited.get().then_some(PlaneCandidate { level: w.level, bounds: w.bounds }),
            WaterBody::Mesh(_, world) if let Some(levels) = mesh.0.and_then(|m| m.levels.as_ref()) => {
                if inherited.get() && let Some((_, at)) = mesh.1 {
                    Sloping::add(&mut sloping, levels, at.translation(), world);
                }
                None
            }
            WaterBody::Mesh(w, world) => inherited.get().then_some(PlaneCandidate { level: w.level, bounds: Some([Vec2::new(world[0].x, world[0].z), Vec2::new(world[1].x, world[1].z)]) }),
            WaterBody::Fall(..) | WaterBody::Pending => None,
        })
        .collect();
    // Rest bodies drawn by their own meshes (J5 amended, `WaterParams::join`): their meshes read the map's owner.
    let drawn: Vec<&RestBody> = rest.as_ref().map(|r| r.bodies().iter().filter(|b| b.drawn).collect()).unwrap_or_default();
    let any_drawn = !drawn.is_empty();
    let drawn_levels: Vec<Arc<WaterLevels>> = drawn.iter().filter_map(|b| b.levels.as_ref().map(|l| l.levels.clone())).collect();
    // Near the shore square, which the ocean draws, else near the camera.
    let held = rest.as_ref().filter(|_| flow_settings.join_look && level_map.frame.is_some()).and_then(|rest| {
        let g = sf_coords::GRID_CELL;
        let eye = || cameras.iter().next().map(|(c, ..)| c.translation().xz() + Vec2::new(frame.origin_cell.x as f32, frame.origin_cell.z as f32) * g);
        let near = foam_look.as_ref().map(|l| Vec2::new(l.at.x, l.at.y)).or_else(eye)?;
        let tiles = surfaces.iter().filter_map(|(_, _, _, mesh, ..)| mesh.0.and_then(|m| m.levels.as_ref().map(|l| (l, m.look))));
        held_look(rest, tiles, near)
    });
    // The water level map's sloping water (J5): its rest bodies' levels feed the mirror plane like shown
    // sloping meshes do, so a river or lake drawn through the map mirrors in `mirror_plane`.
    if level_map.frame.is_some()
        && let Some(rest) = rest
    {
        add_rest_sloping(&mut sloping, &rest, frame.origin_cell);
    }
    let view = cameras.iter().next().map(|(c, ..)| *c);
    let slope = view.and_then(|c| Sloping::plane(&mut sloping, &c));
    let sea = PlaneCandidate { level: frame.level, bounds: None };
    let plane = view.and_then(|c| {
        let eye = c.translation();
        let mut waters: Vec<(f32, f32)> = candidates.iter().filter(|b| **b != sea).filter_map(|b| Some((plane_distance(eye, b)?, b.level))).collect();
        waters.extend(slope.map(|s| (s.distance, s.level)));
        if candidates.contains(&sea) && frame.level < eye.y {
            // The sea counts where it shows, not under land or a river; with no other water it is the plane anyway.
            let distance = match shore.field.as_ref().filter(|_| !waters.is_empty()) {
                Some(field) => {
                    let shift = DVec2::new(f64::from(frame.origin_cell.x), f64::from(frame.origin_cell.z)) * f64::from(sf_coords::GRID_CELL);
                    sea_distance(eye, frame.level, shift, field, wet_tiles.tiles.as_ref(), &sloping.iter().map(|s| (&*s.levels, s.at)).collect::<Vec<_>>())
                }
                None => eye.y - frame.level,
            };
            waters.push((distance, frame.level));
        }
        blended_level(&waters, reflections.blend)
    });
    // The same shown bodies are the points the sky visibility gives the water (BG-279).
    let mut shown: Vec<RefractivePlane> = candidates.iter().map(|c| RefractivePlane { level: c.level, bounds: c.bounds }).collect();
    if let Some(c) = view.filter(|_| !sloping.is_empty()) {
        // Its readers take the first few: the nearest first. One plane for each sloping water.
        shown.extend(sloping.iter().map(|s| RefractivePlane { level: s.level, bounds: Some([Vec2::new(s.lo.x, s.lo.z), Vec2::new(s.hi.x, s.hi.z)]) }));
        let eye = c.translation();
        let far = |p: &RefractivePlane| { let at = Vec2::new(eye.x, eye.z); p.bounds.map_or(0.0, |[lo, hi]| at.distance(at.clamp(lo, hi))).hypot(p.level - eye.y) };
        shown.sort_by(|a, b| far(a).total_cmp(&far(b)));
    }
    planes.set_if_neq(RefractivePlanes(shown));
    // The shore waves follow the sea state, blended through a transition as the FFT is (W-WIND).
    let weight = spectrum.weight(frame.time);
    let sw = shore.field.as_ref().map(|f| shore_waves_now(&spectrum, f.settings, weight, &mut shore_waves));
    // The waterline drive's shore term (U4d): the trains' offshore amplitude, 0 with no field.
    let shore_amp = sw.map_or(0.0, |w| w.amplitude.max(0.0));
    let hs = height.hs;
    height.set_if_neq(WaterWaveHeight { hs, shore_amp });
    let prev_time = last_time.replace(frame.time).unwrap_or(frame.time);
    let reflection = plane.zip(sspr_scale(*quality, *reflections)).map(|(level, scale)| (level, scale, reflections.wave_distortion));
    let foam = foam::slots(&foam_settings);
    let shared = Shared {
        whitecaps: caps.on,
        outer_surf: join.outer_surf,
        far_waves: far_waves::slot(far.levels(images.resolution)),
        crest_light: crests.slots(hs, caps.threshold),
        reflection,
        slip: reflections.slip,
        second_bounce: reflections.second_bounce,
        show: *show,
        shore_waves: sw,
        prev_time,
        frame: &frame,
        spectrum: &spectrum,
        clip: &clip,
        shore: &shore,
        regions: &regions,
        surf: &surf.0,
        cascades,
        rain: rain::slots(frame.time, *rain_input, *rain_settings),
        flow: flow::slots(frame.time, &flow_settings),
        fall: fall::slots(frame.time, &fall_settings, foam[0].y),
        foam,
        foam_field: field.slots(foam_field::origin_of(&frame), &field_settings),
        reactive: reactive.slots(foam_field::origin_of(&frame), &reactive_settings),
        below: below.slot(),
        caustics: *caustics,
        local_swell: local_swell.as_ref().map(|l| &l.swell),
        local_dt: local_swell.as_ref().map_or(0.0, |l| l.dt),
        foam_look: foam_look.as_deref(),
        level_map: level_map.frame.as_ref(),
        drawn_levels,
        any_drawn,
        held_look: held,
    };
    let mut primary: Option<(u8, WaterParams)> = None;
    let (mut any, mut seen, mut sea_shown) = (false, false, false);
    // Sloping waters keep the passes on only where they are in view, or so near that the fine foam round the camera lies on them.
    let near = 0.5 * f32::from(u16::try_from(foam_field::FIELD_PX).unwrap_or(u16::MAX)) * field_settings.texel_m[0];
    let mut slopes_at: Vec<[Vec3; 2]> = Vec::new();
    let mut done: Vec<bevy_asset::AssetId<WaterMaterial>> = Vec::new();
    for (handle, surface, ocean, mesh, mut visibility, inherited) in &mut surfaces {
        let body = WaterBody::of(surface, ocean, mesh);
        if matches!(body, WaterBody::Pending) {
            continue;
        }
        let slopes = surface.is_none() && mesh.0.is_some_and(WaterMeshSurface::slopes);
        // A tile of a rest body the map holds and its own mesh draws (shared levels, `RestLevels`).
        let in_map = mesh.0.and_then(|m| m.levels.as_ref()).is_some_and(|l| shared.drawn_levels.iter().any(|d| Arc::ptr_eq(d, l)));
        let is_ocean = matches!(body, WaterBody::Ocean);
        if is_ocean {
            let want = if frame.enabled { Visibility::Inherited } else { Visibility::Hidden };
            if *visibility != want {
                *visibility = want;
            }
        }
        let shown = if is_ocean { frame.enabled } else { inherited.get() };
        if !shown {
            continue;
        }
        match &body {
            WaterBody::Mesh(_, world) | WaterBody::Fall(_, world) if slopes => slopes_at.push(*world),
            _ => (any, seen) = (true, true),
        }
        sea_shown |= is_ocean;
        // The passes' uniform: the ocean's, else the first clipmap body's, else a mesh body's (whose
        // flat params never place the velocity redraw's clipmap: `WaterRender::clipmap`).
        let rank = body.rank();
        // (One material for many tiles: once; the patches all share one material.)
        if slopes && done.contains(&handle.0.id()) && primary.is_some_and(|(r, _)| r <= rank) {
            continue;
        }
        done.push(handle.0.id());
        let p = match &body {
            WaterBody::Surface(w) | WaterBody::Mesh(w, _) => params(&shared, &w.look, Some(w), slopes, in_map),
            // Nothing mirrors in a falling sheet but the sky.
            WaterBody::Fall(w, _) => {
                let p = params(&shared, &w.look, Some(w), false, false);
                WaterParams { reflection: Vec4::W * p.reflection.w, ..p }
            }
            WaterBody::Ocean | WaterBody::Pending => params(&shared, &look, None, false, false),
        };
        if primary.is_none_or(|(r, _)| rank < r) {
            primary = Some((rank, p));
        }
        let stale = materials.get(&handle.0).is_some_and(|m| {
            let e = &m.extension;
            e.params != p
                || e.snapshot_color != images.snapshot_color
                || e.reflection != images.reflection
                || e.displacement != images.displacement
                || e.shore != images.shore
                || e.shore_bed != images.shore_bed
                || e.regions != images.regions
                || e.caustics != images.caustics
                || e.ripples != images.ripples
                || e.foam != images.foam
                || e.foam_field != images.foam_field
                || e.reactive != images.reactive
                || e.level_map_a != images.level_map_a
                || e.level_map_b != images.level_map_b
                || e.foam_look_foam != images.foam_look.foam
                || e.foam_look_drift != images.foam_look.drift
                || e.foam_look_slope != images.foam_look.slope
                || e.foam_look_rollers != images.foam_look.rollers
                || e.foam_swash_lace != images.foam_swash.lace
                || e.foam_swash_raft != images.foam_swash.raft
                || e.foam_swash_dome != images.foam_swash.dome
                || e.foam_swash_response != images.foam_swash.response
        });
        if stale && let Some(mut m) = materials.get_mut(&handle.0) {
            m.extension = WaterExt::new(&images, p).with_mesh(m.extension.mesh);
        }
    }
    if !slopes_at.is_empty() && !seen {
        for (c, _, frustum) in &cameras {
            let eye = c.translation();
            seen |= gate::sees(eye, frustum, clip.skirt, gate_settings.margin_m, &slopes_at);
            any |= seen || slopes_at.iter().any(|[lo, hi]| eye.distance(eye.clamp(*lo, *hi)) < near);
        }
    }
    // FFT tier: the cascades this frame. On High the two swell cascades (256 m, 64 m) alternate,
    // so three of four run each frame; the chop runs every frame. The visibility gate (CW-10a)
    // idles it while no camera sees water and runs every cascade on an idle tick and on re-entry.
    let any_open = cameras.iter().any(|(_, g, _)| g.is_none_or(WaterGate::in_frustum));
    let plan = fft_clock.plan(gate_settings.enabled, any_open, frame.time, gate_settings.idle_fft_s);
    let (count, k) = (u32::try_from(cascades).unwrap_or(0), clock.0);
    clock.0 += 1;
    let skip = if quality.amortised() && count >= 3 && !plan.full { u32::from(k % 2 == 0) } else { u32::MAX };
    #[allow(clippy::cast_possible_truncation)]
    let cycles_t = (frame.time.rem_euclid(REPEAT_PERIOD) / REPEAT_PERIOD) as f32;
    let n = images.resolution;
    let clipmap = primary.is_none_or(|(rank, _)| rank < WaterBody::MESH_RANK);
    let p = primary.map_or_else(|| params(&shared, &look, None, false, false), |(_, p)| p);
    let fold = if plan.run { caps.step(p.sizes, cascades, frame.time, clock.1) } else { None };
    if fold.is_some() {
        clock.1 = Some(frame.time);
    }
    #[allow(clippy::cast_possible_truncation)]
    let next = render::WaterRender {
        whitecaps: fold,
        active: any,
        seen,
        clipmap,
        fft_run: plan.run,
        fft_copy_before: plan.copy_before,
        fft: render::FftUniform {
            sizes: p.sizes,
            n: n as u32,
            log_n: n.trailing_zeros(),
            skip,
            count: count - u32::from(skip < count),
            cycles_t,
            choppiness: spectrum.params.choppiness,
            blend: weight,
        },
        mips: wave_mips(n),
        displacement_levels: far.levels(n),
        layers: count,
        params: p,
        sspr: reflection.map(|(level, scale, _)| render::SsprState { level, scale }),
        images: Some(render::ImageIds::new(&images)),
        reactive: reactive.frame.clone(),
        foam: field.frame.clone().map(|f| foam_field::FieldFrame { sea: sea_shown, ..f }),
        level_map: level_map.frame.clone(),
    };
    *state = next;
}

/// The snapshot and velocity passes read the camera's depth buffer: make it bindable (as Bevy's
/// atmosphere does for `render_sky`).
fn depth_usages(mut cameras: Query<&mut bevy_camera::Camera3d, With<WaterCamera>>) {
    let bit = TextureUsages::TEXTURE_BINDING.bits();
    for mut camera in &mut cameras {
        if camera.depth_texture_usages.0 & bit == 0 {
            camera.depth_texture_usages.0 |= bit;
        }
    }
}

/// How many frames the GPU FFT has run (0 while its pipelines compile).
#[must_use]
pub fn fft_frames() -> u64 {
    render::FFT_FRAMES.load(std::sync::atomic::Ordering::Relaxed)
}
