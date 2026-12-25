//! Bevy plugin for `sf_terrain`. Spec: `docs/specs/terrain.md`.
//!
//! - **Residency**: canonical tiles stream from the bake store
//!   ([`TerrainWorld`]) on the async compute pool, around the
//!   [`TerrainCamera`], and also feed the CPU [`TerrainHeightsMap`] (and the level-0 layer maps,
//!   [`TerrainLayersMap`]).
//! - **Clipmaps**: 10 × 512² `R32Float` heights (0.5 m … 256 m), 3 levels of
//!   splat layers (1–4 m) and 10 levels of macro albedo, updated
//!   toroidally in strips under a per-frame upload budget
//!   ([`TerrainSettings::upload_budget`]).
//! - **Geometry**: CDLOD ([`sf_terrain::cdlod`]) selects patches each
//!   frame; each patch is an entity sharing one grid mesh and one
//!   [`TerrainMaterial`], so Bevy batches them into indirect draws, culls
//!   them per view (main and shadow cascades) and draws them in the depth
//!   prepass. The vertex shader morphs and displaces.
//! - **Origin**: patch transforms are relative to [`TerrainOrigin`], the
//!   floating origin; hosts on `big_space` implement [`RenderOrigin`] for
//!   their origin resource and add [`TerrainOriginPlugin`].
//! - **GPU fill** (worldgen G2, `gpu_fill`): a provider with a GPU field
//!   ([`sf_terrain::GpuField`]) fills the height, normal and macro clipmaps
//!   on the GPU; no tile is needed to draw (CDLOD bounds are analytic,
//!   `TerrainTiles::block_bounds`) and CPU tiles are generated only for
//!   height queries near the camera and at coarse levels (the CPU twin,
//!   [`TwinSettings`]). [`TerrainSettings::gpu_fill`] off: the tile path.

pub mod blend;
mod canopy;
mod far_map;
pub mod ground_window;
mod gpu_fill;
mod material;
mod params;
pub mod sand_maps;
mod render;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{Assets, Handle, RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy_camera::primitives::Aabb;
use bevy_camera::{Camera, Projection};
use bevy_camera::visibility::{NoAutoAabb, VisibilitySystems};
use bevy_ecs::prelude::*;
use bevy_image::{CompressedImageFormatSupport, CompressedImageFormats, Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_math::{DVec2, Vec3};
use bevy_mesh::{Indices, Mesh, Mesh3d, MeshTag, PrimitiveTopology};
use bevy_pbr::{MaterialPlugin, MeshMaterial3d};
use bevy_render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use bevy_render::renderer::{RenderGraph, RenderGraphSystems};
use bevy_render::storage::ShaderBuffer;
use bevy_render::{ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy_shader::{Shader, load_shader_library};
use bevy_tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use bevy_transform::TransformSystems;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_coords::WorldPos;
use sf_terrain::LayerCap;
use sf_terrain::TerrainTiles;
use sf_terrain::cdlod::{self, CdlodSettings, MIN_LOD, NodeKey, SelectedNode};
use sf_terrain::clipmap::{self, CLIPMAP_SIZE, ClipWindow, SampleRect};
use sf_terrain::gpu_fill::{FillKind, FillRequest};
use sf_terrain::{
    BLOCKS, BlockBounds, LayerId, LayerMap, LayerTable, ResidentTile, TerrainHeights, TileCoord, global_coords,
};
use sf_tunables::{AnyDef, Category, Def, Effect, FeatureSwitch, Group, Lifetime, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{GateQuanta, GateSource, SelectGate, WorldspaceId};

pub use blend::{
    BlendSettings, TERRAIN_BLEND_BAND_M, TERRAIN_BLEND_ENABLED, TERRAIN_BLEND_FADE_START, TERRAIN_BLEND_MAX_DISTANCE_M,
    TERRAIN_BLEND_NOISE_CELL_M, TERRAIN_BLEND_NOISE_M, TERRAIN_BLEND_NORMAL_BAND_M, TERRAIN_BLEND_VIEW_BITS, TerrainBlendReceiver,
};
pub use canopy::{CANOPY_SLOTS, CanopyLayer};
pub use far_map::{FAR_MAP_SIZE, FAR_MAP_TEXEL, FAR_SHADOW_RECENTER_M, FAR_SHADOWS, FAR_SHADOWS_ENABLED, FarShadowMap, f16_bits};
pub use ground_window::{GROUND_WINDOW_TEXELS, GroundWindow, GroundWindowFrame, delta_image, sample_delta, wet_image};
pub use sand_maps::{SandMapHandles, SandMaps};
pub use gpu_fill::GpuFillCounters;
pub use material::TerrainMaterial;
use params::Params;
pub use params::{HEIGHT_LEVELS, LAYER_LEVELS, MACRO_LEVELS};
pub use render::{ClipmapWrites, TextureWrite};
pub use sf_terrain;

/// Default ground reflectance (Bevy scale, F0 = 0.16 x r²): 0.3, F0 0.0144, as the usual
/// default for legacy assets without PBR maps. Lower than a measured dielectric's 0.5 (F0 0.04)
/// because the ground has no normal or cavity maps for small-scale occlusion (UE lowers
/// Specular for that); Bevy's F0-based specular occlusion `saturate(16.5 x F0)` (0.24 here,
/// 0.66 at 0.5) then also damps the ambient and env-map lobes' grazing B term. Rough ground
/// (0.85-0.9) at N.V 0.1-0.2 under a flat ambient: the albedo-independent specular film drops
/// from ~25% of the pixel at 0.5 to ~7% at albedo 0.15 (12% at 0.08); RO-16 measurement test.
pub const DEFAULT_REFLECTANCE: f32 = 0.3;

pub use sf_terrain::DEFAULT_LAYER_BUDGET;

/// Tunables. Defaults follow terrain.md and the streaming budgets.
#[derive(Resource, Clone, Debug)]
#[allow(clippy::struct_excessive_bools)] // independent on/off switches (GPU fill, detail, ground window, sand look)
pub struct TerrainSettings {
    pub cdlod: CdlodSettings,
    /// GPU clipmap bytes per frame (terrain.md: ≤ 2 MiB/frame at 60 m/s).
    pub upload_budget: usize,
    /// Budget while nothing is resident yet (startup, teleport), as
    /// streaming's burst mode.
    pub burst_budget: usize,
    /// Tile loads in flight.
    pub max_loads: usize,
    /// Clipmap windows move in steps of this many samples.
    pub snap: i64,
    /// Distance where splatting hands over to the macro albedo, meters.
    pub splat_range: f32,
    /// Height-blend transition depth (Mishkinis), in height units.
    pub blend_depth: f32,
    /// Layer arrays to load (`None`: the largest baked).
    pub layer_array_size: Option<u32>,
    /// Top levels of the layer arrays left out at load (T6): the preset's texture cap
    /// (`max_edge`) and a memory budget for the three arrays. Default: no cap,
    /// [`DEFAULT_LAYER_BUDGET`].
    pub layer_cap: LayerCap,
    /// The ground's dielectric reflectance, Bevy's `StandardMaterial::reflectance` scale
    /// (F0 = 0.16 x r², so 0.5 is F0 0.04), applied before surface weather mixes wet areas
    /// toward water. Default [`DEFAULT_REFLECTANCE`]; games may override it, live too.
    pub reflectance: f32,
    /// How high another system raises the near terrain above its ground, meters (W6b: snow cover
    /// drawn as geometry by `sf_surface_bevy` through the patch "SW" bindings). The two finest
    /// CDLOD levels' bounds grow upward by it so culling stays conservative. Default 0.
    pub raise_m: f32,
    /// The raised cover's steepest slope, degrees (SW-6, [`TERRAIN_RAISE_REPOSE_DEG`]): the raise's
    /// tops are low-passed wide enough (`sf_surface::layer::raise_filter_m`) that the cover never
    /// stands steeper whatever the tops. Shader slot `P_RAISE`.
    pub raise_repose_deg: f32,
    /// The raise's narrowest filter width, meters (SW-6, [`TERRAIN_RAISE_FILTER_MIN_M`]).
    pub raise_filter_min_m: f32,
    /// How far from the camera the raised cover may stand (SW-5e), meters: the host sets it to where
    /// the cover's inputs stop being known whatever the camera's place (surface weather's shelter
    /// levels and the casters that fill them, `sf_surface::view::raise_reach_m`), so no texel's raise
    /// changes as the camera nears. The fade ends there or at its own sub-pixel end, whichever is
    /// nearer (`CdlodSettings::raise_fade_range`). Infinite (default): no limit.
    pub raise_reach_m: f32,
    /// CW-2 selection gate (`sf_world::select_gate`): CDLOD selection and the patch diff re-run only
    /// once the camera moved [`TERRAIN_SELECT_MOVE_M`] (3D) from where the last selection saw it, or a
    /// tile arrived or left, an edit, an origin shift, or a settings or debug change; the shader's morph
    /// zones move that much closer to stay crack-free ([`params::morph_zone`]). Selection is by distance
    /// only (no frustum, `sf_terrain::cdlod`), so turning never re-runs it. Kept per frame: load polls,
    /// requests and eviction, clipmap uploads and the shader parameters (camera, morph). Off by default
    /// until the owner's A/B.
    pub select_gate: GateQuanta,
    /// Fill the clipmaps on the GPU when the provider has a GPU field (`gpu_fill`, worldgen G2); off, every
    /// provider goes through CPU tiles (the G1 path, an A/B). Default on.
    pub gpu_fill: bool,
    /// Which CPU tiles a GPU-filled world generates for height queries.
    pub twin: TwinSettings,
    /// The layer arrays' anisotropic filtering clamp ([`TERRAIN_LAYER_ANISOTROPY`], 1 = none),
    /// read when the terrain world's GPU resources are made.
    pub layer_anisotropy: u32,
    /// Practical Real-Time Hex-Tiling anti-tiling (WG-X7a, Mikkelsen 2022, JCGT).
    pub hex_tiling: HexTilingSettings,
    /// Slope-driven triplanar cliff rock and crevice darkening (WG-X7b).
    pub cliff: CliffShadingSettings,
    /// Which height levels shade the terrain (WG-LOD).
    pub shade: ShadeSettings,
    /// Detail displacement on (the CDLOD detail levels, LOD < 0, add the layers' height channels,
    /// [`TERRAIN_DETAIL_ENABLED`]); off, every layer's amplitude is 0.
    pub detail_enabled: bool,
    /// Largest on-screen size of the triangles under the camera, pixels ([`TERRAIN_DETAIL_TRIANGLE_PX`]):
    /// picks each selection's finest LOD from the camera's clearance, viewport and field of view
    /// (`cdlod::finest_detail_lod`).
    pub detail_triangle_px: f32,
    /// The amplitude of a layer with neither a shading record value nor a baked one, meters
    /// ([`TERRAIN_DETAIL_DISPLACEMENT_M`]).
    pub detail_displacement_m: f32,
    /// Layer 3's ground window draws its delta into the terrain ([`TERRAIN_GROUND_WINDOW`]); off, the layer is flat.
    pub ground_window_enabled: bool,
    /// How sand layers look ([`TERRAIN_SAND_LOOK`], C4): Swash's sand everywhere, the layer texture with the waves'
    /// wetting and film inside the ground window, or the layer texture alone.
    pub sand_look: SandLook,
    /// The sand look reads the water standing on the sand from the ground window ([`TERRAIN_SAND_WATER_DEPTH`]).
    pub sand_water_depth: bool,
    /// Relaxation steps of the sand ripple bake, in all and of them the wind's ([`TERRAIN_SAND_RIPPLE_STEPS`],
    /// [`TERRAIN_SAND_WIND_STEPS`]): read when the sand maps are made.
    pub sand_ripple_steps: u32,
    pub sand_wind_steps: u32,
    /// Culling margin either way for the ground window's delta, meters ([`TERRAIN_GROUND_WINDOW_MARGIN_M`]).
    pub ground_window_margin_m: f32,
    /// Object-terrain blending (`blend.rs`).
    pub blend: BlendSettings,
}

/// Which height clipmap levels shade the terrain (WG-LOD), written to `P_SHADE` each frame: normals,
/// curvature and the cliff rock weight come from the finest level resident around the camera, not the
/// mesh LOD (`common.wesl` `shade_levels`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadeSettings {
    /// Decoupled from the mesh LOD ([`TERRAIN_SHADE_DECOUPLED`]); off, the old coupling (an A/B).
    pub decoupled: bool,
    /// Cross-fade into the next coarser level, texels ([`TERRAIN_SHADE_BLEND_TEXELS`]).
    pub blend_texels: f32,
    /// Curvature scale, meters ([`TERRAIN_CLIFF_CURVATURE_SCALE_M`]).
    pub curvature_scale_m: f32,
}

impl Default for ShadeSettings {
    fn default() -> Self {
        Self {
            decoupled: TERRAIN_SHADE_DECOUPLED.default_value(),
            blend_texels: TERRAIN_SHADE_BLEND_TEXELS.default_value(),
            curvature_scale_m: TERRAIN_CLIFF_CURVATURE_SCALE_M.default_value(),
        }
    }
}

/// Slope-driven cliff rock and curvature crevice shading parameters (WG-X7b), written to `P_CLIFF`.
#[derive(Clone, Debug, PartialEq)]
pub struct CliffShadingSettings {
    /// Enable automatic triplanar cliff rock on steep faces ([`TERRAIN_CLIFF_ENABLED`]).
    pub enabled: bool,
    /// Slope angle (degrees) where cliff rock starts breaking through ground layers ([`TERRAIN_CLIFF_SLOPE_START_DEG`]).
    pub slope_start_deg: f32,
    /// Slope angle (degrees) where cliff rock reaches full weight ([`TERRAIN_CLIFF_SLOPE_FULL_DEG`]).
    pub slope_full_deg: f32,
    /// Curvature-based crevice darkening strength (`0..1`, [`TERRAIN_CLIFF_CREVICE_STRENGTH`]).
    pub crevice_strength: f32,
    /// Host-supplied preference list of layer record names to use for cliff rock (first present in
    /// the loaded [`LayerTable`] wins; if empty or unmatched, falls back to the first `triplanar` layer).
    pub rock_layers: Vec<String>,
}

impl Default for CliffShadingSettings {
    fn default() -> Self {
        Self {
            enabled: TERRAIN_CLIFF_ENABLED.default_value(),
            slope_start_deg: TERRAIN_CLIFF_SLOPE_START_DEG.default_value(),
            slope_full_deg: TERRAIN_CLIFF_SLOPE_FULL_DEG.default_value(),
            crevice_strength: TERRAIN_CLIFF_CREVICE_STRENGTH.default_value(),
            rock_layers: Vec::new(),
        }
    }
}

/// Shader anti-tiling parameters (WG-X7a, Mikkelsen 2022, JCGT), written to `P_HEX` each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HexTilingSettings {
    /// Enable hex-tiling on terrain layers ([`TERRAIN_HEX_TILING`]); off falls back to raw periodic UVs.
    pub enabled: bool,
    /// Per-tile random rotation strength in `0..1` ([`TERRAIN_HEX_ROT_STRENGTH`]; 1 = full `±π`).
    pub rot_strength: f32,
    /// Power exponent sharpening hex barycentric blend weights ([`TERRAIN_HEX_CONTRAST`]).
    pub contrast: f32,
    /// Hex lattice cells per texture tile repeat ([`TERRAIN_HEX_SCALE`]).
    pub scale: f32,
    /// Hex-tiling on the side projections of triplanar layers and the cliff rock ([`TERRAIN_HEX_SIDES`]); off,
    /// they sample plain. A top projection follows its layer's anti-tiling ([`TerrainLayerShading`]).
    pub sides: bool,
}

impl Default for HexTilingSettings {
    fn default() -> Self {
        Self {
            enabled: TERRAIN_HEX_TILING.default_value(),
            rot_strength: TERRAIN_HEX_ROT_STRENGTH.default_value(),
            contrast: TERRAIN_HEX_CONTRAST.default_value(),
            scale: TERRAIN_HEX_SCALE.default_value(),
            sides: TERRAIN_HEX_SIDES.default_value(),
        }
    }
}

/// The CPU twin of a GPU-filled world (`gpu_fill`): tiles generated only for height queries (physics, camera,
/// AI, the far shadow), the finest levels near the camera and the coarse levels' whole windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwinSettings {
    /// Levels 0 .. this many get the tiles around the camera's ([`TERRAIN_TWIN_NEAR_LEVELS`]).
    pub near_levels: u8,
    /// ... this many tiles either side of the camera's ([`TERRAIN_TWIN_NEAR_RADIUS`]).
    pub near_radius: i32,
    /// Levels from this one up get every tile their height window covers ([`TERRAIN_TWIN_COARSE_LEVEL`]).
    pub coarse_level: u8,
    /// Twin tile loads in flight ([`TERRAIN_TWIN_LOADS`]).
    pub max_loads: usize,
}

impl Default for TwinSettings {
    fn default() -> Self {
        Self {
            near_levels: u8::try_from(TERRAIN_TWIN_NEAR_LEVELS.default_value()).unwrap_or(2),
            near_radius: i32::try_from(TERRAIN_TWIN_NEAR_RADIUS.default_value()).unwrap_or(1),
            coarse_level: u8::try_from(TERRAIN_TWIN_COARSE_LEVEL.default_value()).unwrap_or(5),
            max_loads: usize::try_from(TERRAIN_TWIN_LOADS.default_value()).unwrap_or(1),
        }
    }
}

/// `terrain.twin.near_levels`: [`TwinSettings::near_levels`]. Two levels (0.5 m and 1 m) carry the full detail
/// a walking or riding player and the physics around them touch; past them queries read the coarse levels.
pub const TERRAIN_TWIN_NEAR_LEVELS: Def<u32> = def!(count "terrain.twin.near_levels" = 2)
    .range(0, 10)
    .unit(Unit::Count)
    .help("GPU-filled terrain: CPU query tiles of the finest this many levels are generated around the camera")
    .source(Source::Guess);

/// `terrain.twin.near_radius`: [`TwinSettings::near_radius`]: 1 = the 3 x 3 tiles around the camera's (level 0:
/// at least 256 m of full detail around the player, level 1 512 m).
pub const TERRAIN_TWIN_NEAR_RADIUS: Def<u32> = def!(count "terrain.twin.near_radius" = 1)
    .range(0, 4)
    .unit(Unit::Count)
    .help("GPU-filled terrain: CPU query tiles this many tiles either side of the camera's, on the near levels")
    .source(Source::Guess);

/// `terrain.twin.coarse_level`: [`TwinSettings::coarse_level`]. Level 5 (16 m samples) keeps the octaves of
/// 32 m and up, so far queries are off by at most the finer octaves' share of the detail (a few metres).
pub const TERRAIN_TWIN_COARSE_LEVEL: Def<u32> = def!(count "terrain.twin.coarse_level" = 5)
    .range(0, 9)
    .unit(Unit::Count)
    .help("GPU-filled terrain: CPU query tiles of every level from this one up cover their whole clipmap window")
    .source(Source::Guess);

/// `terrain.twin.max_loads`: [`TwinSettings::max_loads`]. One at a time: each runs on the provider's own small
/// pool (`sf_worldgen` `twin_threads`), so the game's threads keep their cores.
pub const TERRAIN_TWIN_LOADS: Def<u32> = def!(count "terrain.twin.max_loads" = 1)
    .range(1, 16)
    .unit(Unit::Count)
    .help("GPU-filled terrain: CPU query tiles generated at once")
    .source(Source::Guess);

/// `terrain.select.move_m`: [`TerrainSettings::select_gate`] location quantum, also the morph slack.
/// Nobody measured it: 0.5 m is ~4 % of LOD -2's 12 m range and ~8 frames of a 4 m/s walk at 60 fps. A
/// selection reaching finer detail LODs keeps that share of their range (`CdlodSettings::gate_quantum`:
/// 0.125 m at LOD -4, a camera ~1.5-3 m over the ground).
pub const TERRAIN_SELECT_MOVE_M: Def<f32> = def!(float "terrain.select.move_m" = 0.5)
    .range(0.0, 4.0)
    .unit(Unit::Meters)
    .help("Terrain re-selects its CDLOD patches once the camera moved this far; the morph zones move this much closer")
    .source(Source::Guess)
    .group(Group::ViewDistance);

/// `terrain.raise.repose_deg`: [`TerrainSettings::raise_repose_deg`]. Settled snow's angle of repose
/// is 30-35 deg (DEM studies), fresh powder ~25 (`superfargoth/docs/research/deep-snow-2026-11-16.md`
/// section 4 S2); 30 is the conservative end for the accumulated cover. Steeper reads sharper edges
/// (a narrower filter), flatter softer ones.
pub const TERRAIN_RAISE_REPOSE_DEG: Def<f32> = def!(float "terrain.raise.repose_deg" = 30.0)
    .range(10.0, 60.0)
    .unit(Unit::Degrees)
    .help("Raised snow and ash never stand steeper than this at their edges (the tops are low-passed to fit)")
    .source(Source::Industry("snow angle of repose 30-35 deg, DEM (research deep-snow-2026-11-16 S2)"));

/// `terrain.raise.filter_min_m`: [`TerrainSettings::raise_filter_min_m`], the floor under the repose
/// bound's width (which is ~4.3 m for 0.45 m of snow at 30 deg); 0.5 m was SW-5c's fixed prefilter.
pub const TERRAIN_RAISE_FILTER_MIN_M: Def<f32> = def!(float "terrain.raise.filter_min_m" = 0.5)
    .range(0.25, 64.0)
    .unit(Unit::Meters)
    .help("The raised cover's tops are low-passed at least this wide (the repose angle may need wider)")
    .source(Source::Guess);

/// `terrain.hex_tiling`: [`HexTilingSettings::enabled`] (WG-X7a). Mikkelsen 2022 Practical Real-Time
/// Hex-Tiling in `surface.wesl`, live A/B toggle.
pub const TERRAIN_HEX_TILING: Def<bool> = def!(bool "terrain.hex_tiling" = true)
    .help("Terrain layer anti-tiling via Mikkelsen 2022 hex-tiling (off: raw periodic UVs)")
    .source(Source::Industry("Mikkelsen 2022, Practical Real-Time Hex-Tiling, JCGT"))
    .lifetime(Lifetime::Live);

/// `terrain.hex_tiling.sides`: [`HexTilingSettings::sides`]. Unity's terrain layers choose their sampling per
/// layer (Hex 9 samples, Simple 3; research `terrain-relief-industry-2026-12-14.md`); this switch is the side
/// projections' share of that choice.
pub const TERRAIN_HEX_SIDES: Def<bool> = def!(bool "terrain.hex_tiling.sides" = true)
    .help("Hex-tiling also on the side projections of steep triplanar ground and cliff rock (off: one plain tap per side; the top projection keeps its layer's anti-tiling)")
    .source(Source::Industry("Unity terrain layers: anti-tiling chosen per layer (Hex / Rotation / Procedural / Simple)"))
    .lifetime(Lifetime::Live);

/// `terrain.hex_tiling.rot_strength`: [`HexTilingSettings::rot_strength`].
pub const TERRAIN_HEX_ROT_STRENGTH: Def<f32> = def!(float "terrain.hex_tiling.rot_strength" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Hex-tiling per-cell random rotation strength (0 = offset only, 1 = full +-pi rotation)")
    .source(Source::Industry("Mikkelsen 2022, Practical Real-Time Hex-Tiling, JCGT"))
    .lifetime(Lifetime::Live);

/// `terrain.detail.enabled`: [`TerrainSettings::detail_enabled`] (terrain.md "Detail displacement"). Live A/B.
pub const TERRAIN_DETAIL_ENABLED: Def<bool> = def!(bool "terrain.detail.enabled" = false)
    .help("Ground relief: the CDLOD detail levels (0.25 m down to 1.6 cm, within ~24 m) displace by the layers' height channels (off: flat ground, every amplitude 0, and no levels finer than cdlod::DETAIL_FULL_LOD, the cost before relief)")
    .source(Source::Owner("2026-12-15: optional, off by default until the owner benchmarks it; technique: Frostbite relief as geometry at a constant screen-space triangle width (owner 2026-12-14, no terrain POM)"))
    .scope(Scope::Player)
    .lifetime(Lifetime::Live);

/// The player's switch on [`TERRAIN_DETAIL_ENABLED`]. The app registers it with the tunable's binding.
pub const TERRAIN_RELIEF: FeatureSwitch = FeatureSwitch::new(&TERRAIN_DETAIL_ENABLED)
    .label("Ground relief")
    .category(Category::Effects)
    .effect(Effect::Skips)
    .at(file!(), line!());

/// `terrain.detail.displacement_m`: [`TerrainSettings::detail_displacement_m`]. A layer's own amplitude (its
/// `sf.terrain.layer_shading` record, else the adapter's baked one) wins over it.
pub const TERRAIN_DETAIL_DISPLACEMENT_M: Def<f32> = def!(float "terrain.detail.displacement_m" = 0.05)
    .range(0.0, 0.5)
    .unit(Unit::Meters)
    .help("Detail displacement amplitude of a ground layer without its own value, meters (the layer's height channel around its mean times this)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.detail.triangle_px`: [`TerrainSettings::detail_triangle_px`] (terrain.md "Detail displacement"). The
/// terrain's detail LODs reach down to `cdlod::MIN_LOD` (1.6 cm); this picks how far a selection goes from the
/// camera's clearance. CDLOD's bands already hold `focal / 96 .. focal / 48` px triangles (10.7-21 px at 1440p,
/// 70 deg): a target under that draws every level its range reaches (the default), one above it stops early
/// and leaves larger triangles under the camera (cheaper). Finer bands need a larger `lod0_range` or patch.
pub const TERRAIN_DETAIL_TRIANGLE_PX: Def<f32> = def!(float "terrain.detail.triangle_px" = 8.0)
    .range(2.0, 64.0)
    .unit(Unit::Pixels)
    .help("Ground relief: largest on-screen size of the ground triangles under the camera, pixels (smaller = finer ground mesh near the feet, down to 1.6 cm; CDLOD bands stay ~11-21 px at 1440p)")
    .source(Source::Industry("NVIDIA GDC 2010 Tessellation Performance: triangles under 8 pixels are not efficient; NVIDIA PN-patches 2011: ~4 px edges, constant screen-space size"))
    .lifetime(Lifetime::Live);

/// `terrain.ground_window.enabled`: [`TerrainSettings::ground_window_enabled`] (layer 3, `shore-sim.md` C3). Live:
/// off draws the base ground only (the sand sim's height change is not drawn).
pub const TERRAIN_GROUND_WINDOW: Def<bool> = def!(bool "terrain.ground_window.enabled" = true)
    .help("Ground window (layer 3): the shore's sand height change and wetness displace the terrain and shade it (off: the base ground only)")
    .source(Source::Owner("2026-12-19: sand is terrain layer 3 (shore-sim.md decision 10)"))
    .lifetime(Lifetime::Live);

/// `terrain.ground_window.margin_m`: [`TerrainSettings::ground_window_margin_m`]. How far either way the sand's
/// height change lifts or lowers the drawn ground in the window, for CDLOD node bounding boxes. Swash's sand moves
/// the bed a few centimetres on waves; 0.25 m bounds that until G5/G6 with their collider.
pub const TERRAIN_GROUND_WINDOW_MARGIN_M: Def<f32> = def!(float "terrain.ground_window.margin_m" = 0.25)
    .range(0.0, 4.0)
    .unit(Unit::Meters)
    .help("Culling margin either way for the ground window's height change (CDLOD node bounds grow by it)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.sand_look.style`: [`TerrainSettings::sand_look`] (`shore-sim.md` C4), one of [`SandLook`]'s names.
/// Live: the owner compares the arms on one beach.
pub const TERRAIN_SAND_LOOK: Def<&'static str> = def!(choice "terrain.sand_look.style" = "swash")
    .choices(&["swash", "texture", "off"])
    .help("How sand layers (layer surface type sand) look: swash = Swash's sand (grain, ripples, moisture, film) on every sand surface, the shore's simulated state inside its square, dry high up and damp near the sea outside; texture = the layer's own texture, with Swash's wet darkening, gloss and water film where the shore's square says so; off = the layer's own texture only")
    .source(Source::Owner("2026-12-20: one sand look everywhere, no edge at the shore square; swash the default, texture the other arm (shore-sim.md C4)"))
    .lifetime(Lifetime::Live);

/// `terrain.sand_look.water_depth`: [`TerrainSettings::sand_water_depth`] (BG-559). Live, for the comparison on one beach.
pub const TERRAIN_SAND_WATER_DEPTH: Def<bool> = def!(bool "terrain.sand_look.water_depth" = true)
    .help("Sand look: sand counts as under water by the waves' own depth inside the shore's square, and is washed smooth along the waterline (off: by the still sea's level, a lighter ground starts along the still waterline)")
    .source(Source::Reference("Swash 339d120 src/render/materials/sand.wgsl water_light, sand_fragment"))
    .lifetime(Lifetime::Live);

/// `terrain.sand_look.ripple_steps`: relaxation steps of the sand's ripple envelope bake, wind field then wave field.
/// The maps are made once a run, when the terrain first needs them; nothing of them is kept.
pub const TERRAIN_SAND_RIPPLE_STEPS: Def<u32> = def!(count "terrain.sand_look.ripple_steps" = 1300)
    .range(100, 4000)
    .unit(Unit::Count)
    .help("Relaxation steps of the sand ripples' baked envelope (wind field first, then the waves'): more = smoother ripples, a longer first load")
    .source(Source::Reference("Swash 3ff9796 src/sand/SandMaps.ts WAVE_STEPS"))
    .lifetime(Lifetime::Restart);

/// `terrain.sand_look.wind_steps`: of those, the steps that relax the wind's ripples before the waves' take over.
pub const TERRAIN_SAND_WIND_STEPS: Def<u32> = def!(count "terrain.sand_look.wind_steps" = 420)
    .range(0, 2000)
    .unit(Unit::Count)
    .help("Of the ripple bake's relaxation steps, those spent on the wind's ripples before the waves' (more = the wind's pattern reaches further into the waves')")
    .source(Source::Reference("Swash 3ff9796 src/sand/SandMaps.ts WIND_STEPS"))
    .lifetime(Lifetime::Restart);

/// The sand look of sand layers ([`TERRAIN_SAND_LOOK`], `P_GROUND_SAND.z`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SandLook {
    /// Swash's sand on every sand surface: the window's sand state inside it, Swash's dry far state outside.
    #[default]
    Swash,
    /// The layer's own texture; Swash's wetting (moisture darkening, gloss) and film only inside the window.
    Texture,
    /// The layer's own texture only.
    Off,
}

impl SandLook {
    /// The choice's value (`swash`, `texture`, `off`); an unknown name is the default.
    #[must_use]
    pub fn from_choice(name: &str) -> Self {
        match name {
            "texture" => Self::Texture,
            "off" => Self::Off,
            _ => Self::Swash,
        }
    }

    /// The shader's code in `P_GROUND_SAND.z`: 0 off, 1 swash, 2 texture.
    #[must_use]
    pub fn shader_code(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Swash => 1.0,
            Self::Texture => 2.0,
        }
    }

    /// Whether the sand maps are needed: `swash` on any terrain with a sand layer, window or not; `texture` (its film
    /// reads the noise map) only once a window is framed.
    #[must_use]
    pub fn needs_maps(self, window_framed: bool, sand_layers: bool) -> bool {
        match self {
            Self::Swash => sand_layers,
            Self::Texture => sand_layers && window_framed,
            Self::Off => false,
        }
    }
}

/// `terrain.layer_anisotropy`: [`TerrainSettings::layer_anisotropy`].
pub const TERRAIN_LAYER_ANISOTROPY: Def<u32> = def!("terrain.layer_anisotropy" = 16_u32)
    .range(1, 16)
    .unit(Unit::Count)
    .help("Terrain layer textures: anisotropic filtering samples at most (1 = trilinear only; sharper ground at grazing angles costs texture bandwidth). Applies when the terrain loads")
    .source(Source::Industry("16x, the hardware maximum, is the PC default of shipped engines (UE5 r.MaxAnisotropy 8 by default; wgpu clamps at 16)"))
    .lifetime(Lifetime::Restart);

/// `terrain.hex_tiling.contrast`: [`HexTilingSettings::contrast`]. Mikkelsen 2022 uses `g_exp = 7.0`.
pub const TERRAIN_HEX_CONTRAST: Def<f32> = def!(float "terrain.hex_tiling.contrast" = 7.0)
    .range(1.0, 16.0)
    .unit(Unit::Ratio)
    .help("Hex-tiling weight contrast exponent (higher keeps sharper seams and prunes more secondary taps)")
    .source(Source::Industry("Mikkelsen 2022, Practical Real-Time Hex-Tiling, JCGT: g_exp = 7"))
    .lifetime(Lifetime::Live);

/// `terrain.hex_tiling.scale`: [`HexTilingSettings::scale`].
pub const TERRAIN_HEX_SCALE: Def<f32> = def!(float "terrain.hex_tiling.scale" = 1.0)
    .range(0.25, 4.0)
    .unit(Unit::Ratio)
    .help("Hex-tiling cells per texture repeat (1 = one hex edge per layer tile)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.cliff.enabled`: [`CliffShadingSettings::enabled`] (WG-X7b).
pub const TERRAIN_CLIFF_ENABLED: Def<bool> = def!(bool "terrain.cliff.enabled" = true)
    .help("Slope-driven triplanar cliff rock on steep terrain faces (near height-blended + far macro)")
    .source(Source::Industry("slope-driven triplanar cliff rock (Horizon / RDR2 / UE5 standard)"))
    .lifetime(Lifetime::Live);

/// `terrain.cliff.slope_start_deg`: [`CliffShadingSettings::slope_start_deg`].
pub const TERRAIN_CLIFF_SLOPE_START_DEG: Def<f32> = def!(float "terrain.cliff.slope_start_deg" = 28.0)
    .range(5.0, 80.0)
    .unit(Unit::Degrees)
    .help("Slope angle where triplanar cliff rock begins breaking through soil/grass")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.cliff.slope_full_deg`: [`CliffShadingSettings::slope_full_deg`].
pub const TERRAIN_CLIFF_SLOPE_FULL_DEG: Def<f32> = def!(float "terrain.cliff.slope_full_deg" = 45.0)
    .range(10.0, 88.0)
    .unit(Unit::Degrees)
    .help("Slope angle where triplanar cliff rock reaches full strength")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.cliff.crevice_strength`: [`CliffShadingSettings::crevice_strength`].
pub const TERRAIN_CLIFF_CREVICE_STRENGTH: Def<f32> = def!(float "terrain.cliff.crevice_strength" = 0.45)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Curvature crevice darkening and convex cliff-lip contrast on terrain")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.shade.decoupled`: [`ShadeSettings::decoupled`] (WG-LOD).
pub const TERRAIN_SHADE_DECOUPLED: Def<bool> = def!(bool "terrain.shade.decoupled" = true)
    .help("Terrain normals, curvature and cliff rock from the finest resident height level (off: from the mesh LOD, the old coupling)")
    .source(Source::Industry("UE Landscape / Far Cry 5 (Moore, GDC 2018): shading from full-resolution height data, independent of mesh LOD"))
    .lifetime(Lifetime::Live);

/// `terrain.shade.blend_texels`: [`ShadeSettings::blend_texels`] (WG-LOD).
pub const TERRAIN_SHADE_BLEND_TEXELS: Def<f32> = def!(float "terrain.shade.blend_texels" = 48.0)
    .range(4.0, 96.0)
    .unit(Unit::Texels)
    .help("Width of the shading cross-fade into the next coarser height level, at the outer edge of each level's cover")
    .source(Source::Industry("Losasso & Hoppe 2004, Geometry Clipmaps: transition width n/10 (51 texels of a 512 window)"))
    .lifetime(Lifetime::Live);

/// `terrain.cliff.curvature_scale_m`: [`ShadeSettings::curvature_scale_m`] (WG-LOD).
pub const TERRAIN_CLIFF_CURVATURE_SCALE_M: Def<f32> = def!(float "terrain.cliff.curvature_scale_m" = 2.0)
    .range(0.5, 16.0)
    .unit(Unit::Meters)
    .help("World scale of the crevice / cliff-lip curvature (the same on every height level)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.cdlod.morph_start`: where each CDLOD LOD starts morphing into the next, as a fraction of its
/// range ([`CdlodSettings::with_morph_start`]); the morph ends at the range. Strugar's crack-free condition
/// bounds it from below ([`CdlodSettings::crack_free_morph_start`], measured by `measure_morph_start_floor`,
/// ledger worldgen 2026-11-22): 0.777 on level ground with 32-quad patches, `lod0_range` 48 m and the gate's
/// 0.5 m slack (the range's floor, 0.78); 0.82 on 30 deg slopes; 0.875 on 45 deg. The default stays 0.85
/// (Strugar's demo: 0.66 of the band = 0.83 of the range): lower trades a longer morph for T-junction
/// cracks on slopes; a longer crack-free morph needs a larger `lod0_range` or smaller patches.
pub const TERRAIN_MORPH_START: Def<f32> = def!(float "terrain.cdlod.morph_start" = 0.85)
    .range(0.78, 0.95)
    .unit(Unit::Ratio)
    .help("Where terrain geometry starts morphing to the next LOD, as a fraction of the LOD's range (lower = longer morph, cracks on slopes below ~0.85)")
    .source(Source::Industry("Strugar 2009, CDLOD: morph over the end of each range; crack-free floor measured 2026-11-22"))
    .lifetime(Lifetime::Live);

/// The bake's ground shape switch (`sf_terrain::ground_shapes`), registered with this crate's own.
pub const GROUND_SHAPE_TUNABLES: &[&dyn AnyDef] = sf_terrain::ground_shapes::TUNABLES;

/// This crate's tunables (live binding: tunables slice T2).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &TERRAIN_SHADE_DECOUPLED,
    &TERRAIN_SHADE_BLEND_TEXELS,
    &TERRAIN_CLIFF_CURVATURE_SCALE_M,
    &TERRAIN_MORPH_START,
    &TERRAIN_SELECT_MOVE_M,
    &FAR_SHADOW_RECENTER_M,
    &FAR_SHADOWS_ENABLED,
    &TERRAIN_RAISE_REPOSE_DEG,
    &TERRAIN_RAISE_FILTER_MIN_M,
    &TERRAIN_TWIN_NEAR_LEVELS,
    &TERRAIN_TWIN_NEAR_RADIUS,
    &TERRAIN_TWIN_COARSE_LEVEL,
    &TERRAIN_TWIN_LOADS,
    &TERRAIN_LAYER_ANISOTROPY,
    // Read by the bake (`LayerCap::at_least`).
    &sf_terrain::LAYERS_BAKE_FLOOR_PX,
    &TERRAIN_DETAIL_ENABLED,
    &TERRAIN_DETAIL_DISPLACEMENT_M,
    &TERRAIN_DETAIL_TRIANGLE_PX,
    &TERRAIN_GROUND_WINDOW,
    &TERRAIN_GROUND_WINDOW_MARGIN_M,
    &TERRAIN_SAND_LOOK,
    &TERRAIN_SAND_WATER_DEPTH,
    &TERRAIN_SAND_RIPPLE_STEPS,
    &TERRAIN_SAND_WIND_STEPS,
    &TERRAIN_HEX_TILING,
    &TERRAIN_HEX_SIDES,
    &TERRAIN_HEX_ROT_STRENGTH,
    &TERRAIN_HEX_CONTRAST,
    &TERRAIN_HEX_SCALE,
    &TERRAIN_CLIFF_ENABLED,
    &TERRAIN_CLIFF_SLOPE_START_DEG,
    &TERRAIN_CLIFF_SLOPE_FULL_DEG,
    &TERRAIN_CLIFF_CREVICE_STRENGTH,
    &TERRAIN_BLEND_ENABLED,
    &TERRAIN_BLEND_BAND_M,
    &TERRAIN_BLEND_NORMAL_BAND_M,
    &TERRAIN_BLEND_NOISE_M,
    &TERRAIN_BLEND_NOISE_CELL_M,
    &TERRAIN_BLEND_FADE_START,
    &TERRAIN_BLEND_MAX_DISTANCE_M,
];

/// Resolves the cliff rock layer index in `table` (preference list -> first `triplanar` layer -> none).
fn resolve_cliff_layer(table: &LayerTable, cliff: &CliffShadingSettings) -> Option<u32> {
    if !cliff.enabled {
        return None;
    }
    let limit = table.layers.len().min(params::MAX_LAYERS);
    for want in &cliff.rock_layers {
        if let Some(i) = table.layers[..limit].iter().position(|l| l.record.eq_ignore_ascii_case(want)) {
            return u32::try_from(i).ok();
        }
    }
    table.layers[..limit].iter().position(|l| l.triplanar).and_then(|i| u32::try_from(i).ok())
}

/// The `P_CLIFF` slot (WG-X7b): `(cos_start, cos_full, crevice_strength, rock_layer_id)`.
fn cliff_params(table: &LayerTable, settings: &TerrainSettings) -> [u32; 4] {
    let c = &settings.cliff;
    let start = c.slope_start_deg.clamp(1.0, 85.0);
    let full = c.slope_full_deg.clamp(start + 1.0, 89.0);
    let cos_start = start.to_radians().cos();
    let cos_full = full.to_radians().cos();
    let crev = c.crevice_strength.clamp(0.0, 1.0);
    let layer = resolve_cliff_layer(table, c).unwrap_or(u32::MAX);
    [cos_start.to_bits(), cos_full.to_bits(), crev.to_bits(), layer]
}

/// The `P_SHADE` slot (WG-LOD): decoupled (0/1), the cover (level texels every camera position keeps
/// resident around it: the half window less the snap, the curvature taps' reach at level 0 and the
/// central-difference margin), the blend width (texels, at most half the cover so it stays inside the
/// level's own octave) and the curvature scale (m).
#[allow(clippy::cast_precision_loss)]
fn shade_params(settings: &TerrainSettings) -> [f32; 4] {
    let s = settings.shade;
    let scale = s.curvature_scale_m.clamp(0.25, 16.0);
    let cover = ((CLIPMAP_SIZE / 2 - settings.snap) as f32 - (scale / 0.5).ceil() - 2.0).max(8.0);
    let blend = s.blend_texels.clamp(1.0, 0.5 * cover - 1.0);
    [f32::from(u8::from(s.decoupled)), cover, blend, scale]
}

/// The `P_HEX` slot (WG-X7a): enabled (0/1), rotation strength (0..1), contrast exponent, scale.
fn hex_params(settings: &TerrainSettings) -> [f32; 4] {
    let h = settings.hex_tiling;
    [
        if h.enabled { 1.0 } else { 0.0 },
        h.rot_strength.clamp(0.0, 1.0),
        h.contrast.clamp(1.0, 16.0),
        h.scale.clamp(0.25, 4.0),
    ]
}

/// The `P_HEX_SIDES` slot: hex-tiling on the side projections (0/1, then unused).
fn hex_sides_params(settings: &TerrainSettings) -> [u32; 4] {
    [u32::from(settings.hex_tiling.sides), 0, 0, 0]
}

/// Each layer of `table`'s shading ([`TerrainLayerShading`]), in slot order.
fn layer_shadings(table: &LayerTable, shading: &sf_terrain::LayerShadings) -> Vec<sf_terrain::LayerShading> {
    table.layers.iter().take(params::MAX_LAYERS).map(|l| shading.of(&l.record)).collect()
}

/// Whether any drawn layer of `table` has the sand surface look (`TerrainSurface.sand` in the shader).
fn has_sand_layer(table: &LayerTable, shading: &sf_terrain::LayerShadings) -> bool {
    layer_shadings(table, shading).iter().any(|l| l.surface == Some(sf_terrain::SurfaceLook::Sand))
}

/// A layer's detail displacement amplitude, meters: its shading record's value, else the adapter's baked
/// one when it declares any (above 0), else [`TerrainSettings::detail_displacement_m`]; 0 when
/// [`TerrainSettings::detail_enabled`] is off. Never negative.
pub fn layer_displacement_m(info: &sf_terrain::LayerInfo, shading: sf_terrain::LayerShading, settings: &TerrainSettings) -> f32 {
    if !settings.detail_enabled {
        return 0.0;
    }
    let baked = (info.displacement_m > 0.0).then_some(info.displacement_m);
    shading.displacement_m.or(baked).unwrap_or(settings.detail_displacement_m).max(0.0)
}

/// The largest amplitude over `table`'s layers: the margin the finest nodes' bounds grow by.
fn max_displacement_m(table: &LayerTable, shadings: &[sf_terrain::LayerShading], settings: &TerrainSettings) -> f32 {
    table
        .layers
        .iter()
        .take(params::MAX_LAYERS)
        .enumerate()
        .map(|(n, l)| layer_displacement_m(l, shadings.get(n).copied().unwrap_or_default(), settings))
        .fold(0.0f32, f32::max)
}

/// The `P_RAISE` slot (SW-6, SW-5e): tan of the repose angle, the filter's minimum width (m), the
/// raise fade's start and end (m; `CdlodSettings::raise_fade_range` at the reach limit).
fn raise_params(settings: &TerrainSettings) -> [f32; 4] {
    let (start, end) = settings.cdlod.raise_fade_range(settings.raise_reach_m);
    [settings.raise_repose_deg.to_radians().tan(), settings.raise_filter_min_m, start, end]
}

impl TerrainSettings {
    /// Layer 3's effective fade: `fade` clamped to 0..1 while the ground window is on, else 0
    /// (`terrain.ground_window.enabled`).
    #[must_use]
    pub fn ground_window_fade(&self, fade: f32) -> f32 {
        if self.ground_window_enabled { fade.clamp(0.0, 1.0) } else { 0.0 }
    }
}

/// Writes the `P_GROUND*` slots (`common.wesl` `ground_window_at`): the window frame in render space (world XZ
/// minus `origin`), current and last frame's, with the fade `TerrainSettings::ground_window_fade` allows.
fn set_ground_window(
    p: &mut Params,
    now: Option<(GroundWindowFrame, f32)>,
    prev: Option<(GroundWindowFrame, f32)>,
    origin: WorldPos,
    env: (f32, f32, Option<SandLook>, bool),
) {
    let slot = |frame: Option<(GroundWindowFrame, f32)>| -> ([f32; 4], [f32; 4]) {
        let Some((f, fade)) = frame else { return ([0.0; 4], [0.0; 4]) };
        let o = origin.to_f64();
        #[allow(clippy::cast_possible_truncation)]
        let at = [(f64::from(f.at.x) - o.x) as f32, (f64::from(f.at.y) - o.z) as f32, f.size, fade];
        (at, [f.ex.x, f.ex.y, f.ez.x, f.ez.y])
    };
    let (c, ca) = slot(now);
    let (pr, pa) = slot(prev);
    p.set_f(params::P_GROUND, c);
    p.set_f(params::P_GROUND_AXES, ca);
    p.set_f(params::P_GROUND_PREV, pr);
    p.set_f(params::P_GROUND_PREV_AXES, pa);
    // C4: the sand look's sea level, film time, arm (`SandLook::shader_code`, 0 = none) and water depth switch.
    p.set_f(params::P_GROUND_SAND, [env.0, env.1, env.2.map_or(0.0, SandLook::shader_code), f32::from(u8::from(env.3))]);
}

impl TerrainSettings {
    /// The terrain gate with its declared quantum, on or off.
    pub fn select_gate_quanta(enabled: bool) -> GateQuanta {
        GateQuanta { enabled, move_m: TERRAIN_SELECT_MOVE_M.default_value(), turn_deg: 0.0 }
    }

    /// The shader's morph slack for a selection whose finest drawn LOD is `finest`: the gate's quantum
    /// for it while the gate is on ([`CdlodSettings::gate_quantum`]).
    fn morph_slack(&self, finest: i8) -> f32 {
        if self.select_gate.enabled { self.cdlod.gate_quantum(self.select_gate.move_m, finest) } else { 0.0 }
    }
}

impl Default for TerrainSettings {
    fn default() -> Self {
        Self {
            cdlod: CdlodSettings::default().with_morph_start(TERRAIN_MORPH_START.default_value()),
            upload_budget: 2 << 20,
            burst_budget: 64 << 20,
            max_loads: 16,
            snap: 16,
            splat_range: 1000.0,
            blend_depth: 0.2,
            layer_array_size: None,
            layer_cap: LayerCap::preset(None),
            reflectance: DEFAULT_REFLECTANCE,
            raise_m: 0.0,
            raise_repose_deg: TERRAIN_RAISE_REPOSE_DEG.default_value(),
            raise_filter_min_m: TERRAIN_RAISE_FILTER_MIN_M.default_value(),
            raise_reach_m: f32::INFINITY,
            select_gate: Self::select_gate_quanta(sf_world::SELECT_GATE.default_value()),
            gpu_fill: true,
            twin: TwinSettings::default(),
            layer_anisotropy: TERRAIN_LAYER_ANISOTROPY.default_value(),
            hex_tiling: HexTilingSettings::default(),
            cliff: CliffShadingSettings::default(),
            shade: ShadeSettings::default(),
            detail_enabled: TERRAIN_DETAIL_ENABLED.default_value(),
            detail_displacement_m: TERRAIN_DETAIL_DISPLACEMENT_M.default_value(),
            detail_triangle_px: TERRAIN_DETAIL_TRIANGLE_PX.default_value(),
            ground_window_enabled: TERRAIN_GROUND_WINDOW.default_value(),
            sand_look: SandLook::from_choice(TERRAIN_SAND_LOOK.default_value()),
            sand_water_depth: TERRAIN_SAND_WATER_DEPTH.default_value(),
            sand_ripple_steps: TERRAIN_SAND_RIPPLE_STEPS.default_value(),
            sand_wind_steps: TERRAIN_SAND_WIND_STEPS.default_value(),
            ground_window_margin_m: TERRAIN_GROUND_WINDOW_MARGIN_M.default_value(),
            blend: BlendSettings::default(),
        }
    }
}

/// Debug views (terrain.md "Verification").
#[derive(Resource, Clone, Copy, Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct TerrainDebug {
    /// Color patches by LOD (fractional: morphing).
    pub lod_colors: bool,
    /// Overlay the triangle edges.
    pub wireframe: bool,
    /// Stop updating the selection (inspect it from elsewhere).
    pub freeze: bool,
    /// Spawn patches without frustum culling (to tell culling bugs from
    /// selection bugs).
    pub no_culling: bool,
    /// Turn off the terrain shadow past the shadow cascades (A/B; see
    /// `shaders/far_shadow.wesl`).
    pub no_far_shadows: bool,
    /// RO-16 veil diagnosis (scaffold: remove these three with the veil fix): no specular on the
    /// terrain (reflectance 0).
    pub no_specular: bool,
    /// RO-16: no indirect light on the terrain (env map, flat ambient, GI).
    pub no_indirect: bool,
    /// RO-16: the raw splat layer albedo (no macro tint or variation).
    pub raw_layers: bool,
    /// RO-16: no env-map specular on the terrain alone (diffuse and the other lobes stay).
    pub no_env_specular: bool,
    /// Numbers instead of a look, for GPU tests that read a pixel back: (splat share `near`, splat weight sum, sand
    /// layer share, sand look weight) as the colour, unlit (`terrain.wesl` `DEBUG_PROBE`).
    pub probe: bool,
    /// Numbers instead of a look, for GPU tests that read pixels back: the surface albedo (linear RGB, unlit, before
    /// weather) and, in alpha, the mip level its dominant splat layer reads (`terrain.wesl` `DEBUG_PROBE_ALBEDO`).
    pub probe_albedo: bool,
}

/// The view that drives selection, morphing and residency. One per app.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct TerrainCamera;

/// The worldspace whose terrain is shown: its tiles from the bake store
/// (`sf_terrain::bake::BakedTerrain`) or any other [`TerrainTiles`] provider.
#[derive(Resource, Clone)]
pub struct TerrainWorld {
    pub tiles: Arc<dyn TerrainTiles>,
}

impl TerrainWorld {
    pub fn new(tiles: Arc<dyn TerrainTiles>) -> Self {
        Self { tiles }
    }
}

/// The world position of render-space (0, 0, 0): the floating origin.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct TerrainOrigin(pub WorldPos);

/// The floating-origin glue: implement for the resource that holds the
/// origin (e.g. `sf_world_bevy`'s `WorldOrigin`: `WorldPos::new(cell, 0)`)
/// and add [`TerrainOriginPlugin`]. Without it, [`TerrainOrigin`] is a
/// fixed local origin the app may set.
pub trait RenderOrigin: Resource {
    fn render_origin(&self) -> WorldPos;
}

/// Copies an origin resource into [`TerrainOrigin`] every frame.
pub struct TerrainOriginPlugin<O: RenderOrigin>(std::marker::PhantomData<O>);

impl<O: RenderOrigin> Default for TerrainOriginPlugin<O> {
    fn default() -> Self {
        Self(std::marker::PhantomData)
    }
}

impl<O: RenderOrigin> Plugin for TerrainOriginPlugin<O> {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, sync_origin::<O>.in_set(TerrainSystems::Origin).before(TerrainSystems::Update));
    }
}

fn sync_origin<O: RenderOrigin>(source: Option<Res<O>>, mut origin: ResMut<TerrainOrigin>) {
    if let Some(source) = source {
        let o = source.render_origin();
        if origin.0 != o {
            origin.0 = o;
        }
    }
}

/// CPU height queries per worldspace (base + edits), filled from the tiles
/// the renderer streams. Physics, AI and foliage read these.
#[derive(Resource, Default)]
pub struct TerrainHeightsMap(pub HashMap<WorldspaceId, TerrainHeights>);

/// CPU reads of the active worldspace's resident level-0 layer maps ([`LayerMap`], 257² samples 1 m apart), per
/// tile: `Some` a resident map, `None` a tile known to have none (no terrain there, or the provider gives no map
/// for it); a tile not listed is not resident (yet). It mirrors what the renderer streams (the tile path's
/// level-0 tiles, a GPU-filled world's near layer maps) and is rewritten only when that set changes, so its
/// change detection is meaningful. A GPU-filled world whose provider has no layer maps lists nothing.
/// Groundcover (`sf_groundcover_bevy::TerrainGround`) reads it for its layer-weight channels.
#[derive(Resource, Default)]
pub struct TerrainLayersMap(pub HashMap<WorldspaceId, HashMap<TileCoord, Option<Arc<LayerMap>>>>);

impl TerrainLayersMap {
    /// Level-0 tile `c` of `ws`: `None` not resident, `Some(None)` resident without a map, `Some(Some(m))` its map.
    pub fn get(&self, ws: &WorldspaceId, c: TileCoord) -> Option<Option<&Arc<LayerMap>>> {
        self.0.get(ws)?.get(&c).map(Option::as_ref)
    }
}

/// Counters for `sf_diag` (the app forwards them).
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct TerrainStats {
    pub patches: usize,
    pub resident_tiles: usize,
    pub loads_in_flight: usize,
    /// Clipmap bytes uploaded this frame.
    pub upload_bytes: usize,
    /// CDLOD selection + entity diff, milliseconds.
    pub select_ms: f32,
    /// Whole terrain update, milliseconds.
    pub update_ms: f32,
    /// Height levels resident on the GPU.
    pub height_levels: u32,
    /// Layer (splat) levels resident on the GPU: none, and no layer texture draws anywhere.
    pub layer_levels: u32,
    /// The clipmaps fill on the GPU (`gpu_fill`); then the tiles above are the CPU twin's.
    pub gpu_fill: bool,
    /// GPU fill so far: pieces and texels dispatched, frames that dispatched (cumulative).
    pub gpu_pieces: u64,
    pub gpu_texels: u64,
    pub gpu_frames: u64,
}

/// How each terrain layer is shaded (`sf_terrain::LayerShadings`, records `sf.terrain.layer_shading`): the host
/// sets it from its content and again after a records reload; the shader reads it from the next frame. Empty: every
/// layer hex-tiled.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct TerrainLayerShading(pub sf_terrain::LayerShadings);

/// Fire after editing a worldspace's `HeightEdits`: GPU clipmap levels
/// covering the rect are rewritten.
#[derive(Message, Clone, Copy, Debug)]
pub struct TerrainEdited(pub sf_terrain::TerrainChanged);

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TerrainSystems {
    /// [`TerrainOrigin`] follows the app's own origin ([`TerrainOriginPlugin`]); before [`Self::Update`].
    Origin,
    Update,
}

/// Marks patch entities.
#[derive(Component, Clone, Copy, Debug)]
pub struct TerrainPatch(pub NodeKey);

#[derive(Default)]
pub struct TerrainPlugin {
    pub settings: TerrainSettings,
}

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "shaders/common.wesl");
        load_shader_library!(app, "shaders/base_height.wesl");
        load_shader_library!(app, "shaders/far_shadow.wesl");
        load_shader_library!(app, "shaders/surface.wesl");
        load_shader_library!(app, "shaders/blend.wesl");
        // C4: the Swash sand look (verbatim library + its glue) and the startup bake of its maps.
        load_shader_library!(app, "shaders/terrain_sand.wesl");
        load_shader_library!(app, "shaders/terrain_sand_far.wesl");
        load_shader_library!(app, "shaders/terrain_sand_fit.wesl");
        embedded_asset!(app, "shaders/terrain.wesl");
        embedded_asset!(app, "shaders/terrain_prepass.wesl");
        embedded_asset!(app, "shaders/sand_bake.wesl");
        let sand_bake_shader = load_embedded_asset!(app, "shaders/sand_bake.wesl");

        // FS-L3: off skips the far shadow map's bake and upload (`far_map::update_far_map`).
        let _ = app.add_tunable(&FAR_SHADOWS_ENABLED);
        // Read by the bake, from the same records; here so the console and the index show it.
        let _ = app.add_tunable(&sf_terrain::ground_shapes::GROUND_SHAPES);
        app.add_feature_switch(&FAR_SHADOWS);
        app.add_plugins(MaterialPlugin::<TerrainMaterial>::default())
            .insert_resource(self.settings.clone())
            .init_resource::<TerrainDebug>()
            .init_resource::<TerrainOrigin>()
            .init_resource::<TerrainHeightsMap>()
            .init_resource::<TerrainHeightWindows>()
            .init_resource::<GroundWindow>()
            .init_resource::<SandMaps>()
            .init_resource::<CanopyLayer>()
            .init_resource::<TerrainLayersMap>()
            .init_resource::<TerrainStats>()
            .init_resource::<TerrainLayerShading>()
            .init_resource::<ClipmapWrites>()
            .init_resource::<gpu_fill::GpuFillQueue>()
            .add_message::<TerrainEdited>()
            .configure_sets(
                PostUpdate,
                TerrainSystems::Update
                    .after(TransformSystems::Propagate)
                    .before(VisibilitySystems::VisibilityPropagate)
                    .before(VisibilitySystems::CalculateBounds),
            )
            .add_systems(bevy_app::Startup, far_map::setup_far_map)
            .add_systems(
                PostUpdate,
                // `update_far_map` runs before `update_terrain` so `FarShadowMap::params`
                // tracks any `TerrainOrigin` shift before `update_terrain` writes `P_FAR` (SH-11).
                (setup_terrain, attach_sand_maps, canopy::attach_canopy, far_map::update_far_map, update_terrain, sync_layers_map, blend::sync_source)
                    .chain()
                    .in_set(TerrainSystems::Update),
            );

        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<render::PendingWrites>()
                .init_resource::<gpu_fill::GpuFillRender>()
                .init_resource::<sand_maps::SandBakeRender>()
                .insert_resource(sand_maps::SandBakeShader(sand_bake_shader))
                .add_systems(ExtractSchedule, (render::extract_writes, gpu_fill::extract, sand_maps::extract, blend::extract_view))
                .add_systems(
                    Render,
                    (render::write_clipmaps, gpu_fill::prepare, sand_maps::prepare).in_set(RenderSystems::PrepareResources),
                )
                // Before any view renders (the camera driver runs in `Render`).
                .add_systems(RenderGraph, (gpu_fill::run, sand_maps::run).in_set(RenderGraphSystems::Begin));
        }
    }
}

/// C4: makes the sand look's maps when the look's arm needs them (`SandLook::needs_maps`: `swash` on a terrain with
/// a sand layer, `texture` once a ground window is framed) and gives them to the terrain materials; the render world
/// then bakes them once. The look waits for that bake (`update_terrain`: `P_GROUND_SAND.z` stays 0 until
/// `SandMaps::ready`). A terrain without sand layers never allocates them.
fn attach_sand_maps(
    ground_window: Res<GroundWindow>,
    settings: Res<TerrainSettings>,
    (state, shading): (Option<Res<TerrainState>>, Res<TerrainLayerShading>),
    mut sand_maps: ResMut<SandMaps>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
) {
    if sand_maps.created || settings.sand_look == SandLook::Off {
        return;
    }
    let sand_layers = state.is_some_and(|st| has_sand_layer(&st.table, &shading.0));
    if !settings.sand_look.needs_maps(ground_window.frame.is_some(), sand_layers) {
        return;
    }
    sand_maps.ripple_steps = settings.sand_ripple_steps;
    sand_maps.wind_steps = settings.sand_wind_steps;
    let maps = sand_maps.ensure(&mut images);
    for (_, m) in materials.iter_mut() {
        m.sand_grain_color = maps.grain_color.clone();
        m.sand_grain_shape = maps.grain_shape.clone();
        m.sand_detail_color = maps.detail_color.clone();
        m.sand_detail_shape = maps.detail_shape.clone();
        m.sand_noise = maps.noise.clone();
        m.sand_ripple = maps.ripple.clone();
    }
}

/// A GPU-filled world's state (`gpu_fill`): analytic bounds per tile instead of resident tiles, and whether the
/// render world can fill yet.
struct GpuMode {
    bounds: HashMap<TileCoord, Arc<BlockBounds>>,
    ready: Arc<AtomicBool>,
    counters: Arc<GpuFillCounters>,
    /// The near layer levels' layer maps (`TerrainTiles::layer_map`), when the provider has them
    /// (`TerrainTiles::has_layer_maps`): heights stay on the GPU, layers still come from the CPU.
    layers: Option<HashMap<TileCoord, LayerSlot>>,
}

/// A GPU-filled world's layer map: loading, resident, or none for that tile (the fill slot).
enum LayerSlot {
    Loading(Task<Option<LayerMap>>),
    Ready(Arc<LayerMap>),
    Absent,
}

/// A resident tile.
struct Loaded {
    resident: Arc<ResidentTile>,
    /// Shared with [`TerrainLayersMap`] (level 0).
    layers: Option<Arc<LayerMap>>,
    macro_rgba: Option<Vec<[u8; 4]>>,
}

enum Slot {
    Loading(Task<Option<Loaded>>),
    Ready(Arc<Loaded>),
    Absent,
}

/// The active terrain's clipmap resources (`shaders/common.wesl` `P_*`, the height, layer and albedo arrays), for
/// passes outside the terrain material (`shaders/base_height.wesl`, `blend.rs`). Absent without a terrain.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct TerrainHeightsGpu {
    pub heights: Handle<Image>,
    pub params: Handle<ShaderBuffer>,
    pub layer_ids: Handle<Image>,
    pub layer_weights: Handle<Image>,
    pub albedo_height: Handle<Image>,
}

/// The resident height clipmap windows (level sample coordinates) and whether `update_terrain` is running here (a
/// [`TerrainCamera`] drives them), for passes outside the terrain material that read the base height
/// (`shaders/base_height.wesl`): whether the heights cover a world rectangle yet (`fill_bed`, `shore-sim.md` C2).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct TerrainHeightWindows {
    /// `update_terrain` ran this frame with a camera.
    pub active: bool,
    /// The floating origin the clipmap parameters were written for (`TerrainOrigin`): world = render + this.
    pub origin: WorldPos,
    /// Per height level: its uploaded window, or `None` while absent.
    pub windows: [Option<ClipWindow>; HEIGHT_LEVELS],
}

impl TerrainHeightWindows {
    /// Whether the level-0 height clipmap (0.5 m samples, the bicubic `base_height` reads) is resident and covers the
    /// world XZ rectangle `lo..hi` with the margin `height_bicubic` requires (`in_window(level, i0, 1, 2)`). `false`
    /// while inactive or before level 0 is uploaded (coarser levels are a coarse approximation, not the drawn surface).
    #[must_use]
    pub fn covers_rect(&self, lo: DVec2, hi: DVec2) -> bool {
        if !self.active {
            return false;
        }
        let Some(window) = self.windows[0] else { return false };
        let global = |x: f64, z: f64| DVec2::new((x + 128.0) * 2.0, (z + 128.0) * 2.0);
        for (x, z) in [(lo.x, lo.y), (hi.x, lo.y), (lo.x, hi.y), (hi.x, hi.y)] {
            let c = global(x, z);
            #[allow(clippy::cast_precision_loss)]
            let rel = c.floor() - DVec2::new(window.min[0] as f64, window.min[1] as f64);
            #[allow(clippy::cast_precision_loss)]
            let (lo_margin, hi_margin) = (1.0, (CLIPMAP_SIZE - 2) as f64);
            if rel.x < lo_margin || rel.y < lo_margin || rel.x >= hi_margin || rel.y >= hi_margin {
                return false;
            }
        }
        true
    }
}

/// GPU-side state of the active terrain.
#[derive(Resource)]
struct TerrainState {
    ws: WorldspaceId,
    /// Where tiles come from (the bake store or a generator).
    src: Arc<dyn TerrainTiles>,
    material: Handle<TerrainMaterial>,
    /// What `material` holds: the ground's resources, read by the objects that blend into it (`blend.rs`).
    ground: TerrainMaterial,
    params: Handle<ShaderBuffer>,
    heights: Handle<Image>,
    normals: Handle<Image>,
    layer_ids: Handle<Image>,
    layer_weights: Handle<Image>,
    macro_image: Handle<Image>,
    patch: Handle<Mesh>,
    quadrant: Handle<Mesh>,
    table: LayerTable,
    slots: HashMap<LayerId, u8>,
    tiles: HashMap<TileCoord, Slot>,
    height_windows: [Option<ClipWindow>; HEIGHT_LEVELS],
    layer_windows: [Option<ClipWindow>; LAYER_LEVELS],
    macro_windows: [Option<ClipWindow>; MACRO_LEVELS],
    /// Patch entities and the height bounds their `Aabb` was built from.
    nodes: HashMap<NodeKey, (Entity, (f32, f32))>,
    origin: Option<WorldPos>,
    /// Frames left in which clipmap uploads wait after an origin shift.
    shift_settle: u8,
    fill: f32,
    fill_slot: u8,
    fill_rgba: [u8; 4],
    /// Highest height of any tile loaded so far (world meters): the far
    /// shadow's march stops once its ray is above it.
    max_height: f32,
    /// Bumped by everything besides the camera that changes the CDLOD selection or its patches: a
    /// tile's slot changed (loaded, absent, evicted), an edit, a settings or debug change.
    select_rev: u64,
    /// The GPU fill of a provider with a GPU field (`None`: the tile path).
    gpu: Option<GpuMode>,
    /// The selection gate (CW-2), keyed on (`select_rev`, origin, the pixel target's finest LOD).
    gate: SelectGate<(u64, WorldPos, i8)>,
    /// The finest LOD the current selection draws: its gate quantum and morph slack scale with it.
    finest_lod: i8,
    /// C3: last frame's ground window frame and fade, for the motion vectors (`P_GROUND_PREV`).
    ground_prev: Option<(GroundWindowFrame, f32)>,
    /// The far forest's lift the patches' bounds hold.
    canopy: canopy::CanopyReach,
}

/// The active state's level-0 layer entries ([`TerrainLayersMap`]): a GPU-filled world's near layer maps, else
/// the tile path's level-0 tiles; loading ones are skipped.
fn level0_layers(state: &TerrainState) -> impl Iterator<Item = (TileCoord, Option<&Arc<LayerMap>>)> {
    let gpu = state.gpu.as_ref().map(|g| {
        g.layers.iter().flatten().filter(|(c, _)| c.level == 0).filter_map(|(c, s)| match s {
            LayerSlot::Loading(_) => None,
            LayerSlot::Ready(m) => Some((*c, Some(m))),
            LayerSlot::Absent => Some((*c, None)),
        })
    });
    let tiles = state.gpu.is_none().then(|| {
        state.tiles.iter().filter(|(c, _)| c.level == 0).filter_map(|(c, s)| match s {
            Slot::Loading(_) => None,
            Slot::Ready(t) => Some((*c, t.layers.as_ref())),
            Slot::Absent => Some((*c, None)),
        })
    });
    gpu.into_iter().flatten().chain(tiles.into_iter().flatten())
}

/// Whether [`TerrainLayersMap`] holds exactly the active state's level-0 layer entries (the same maps).
fn layers_in_sync(state: &TerrainState, map: &TerrainLayersMap) -> bool {
    let Some(have) = map.0.get(&state.ws) else { return false };
    let mut n = 0;
    let same = level0_layers(state).all(|(c, m)| {
        n += 1;
        match (have.get(&c), m) {
            (Some(Some(a)), Some(b)) => Arc::ptr_eq(a, b),
            (Some(None), None) => true,
            _ => false,
        }
    });
    same && n == have.len() && map.0.len() == 1
}

/// After `update_terrain`: mirror the resident level-0 layer maps into [`TerrainLayersMap`], writing it only when
/// they changed (a cheap pointer comparison otherwise). Only the active worldspace is listed.
fn sync_layers_map(state: Option<Res<TerrainState>>, mut map: ResMut<TerrainLayersMap>) {
    let Some(state) = state else {
        if !map.0.is_empty() {
            map.0.clear();
        }
        return;
    };
    if layers_in_sync(&state, &map) {
        return;
    }
    let tiles = level0_layers(&state).map(|(c, m)| (c, m.cloned())).collect();
    map.0.clear();
    map.0.insert(state.ws.clone(), tiles);
}

/// The 33² (or 17²) grid patch: integer grid coordinates in POSITION,
/// quads split along the canonical diagonal, counter-clockwise from +Y.
fn patch_mesh(quads: u32) -> Mesh {
    let n = quads + 1;
    let mut positions = Vec::with_capacity((n * n) as usize);
    for j in 0..n {
        for i in 0..n {
            #[allow(clippy::cast_precision_loss)]
            positions.push([i as f32, 0.0, j as f32]);
        }
    }
    let v = |i: u32, j: u32| u16::try_from(j * n + i).expect("small patch");
    let mut indices = Vec::with_capacity((quads * quads * 6) as usize);
    for j in 0..quads {
        for i in 0..quads {
            indices.extend_from_slice(&[v(i, j), v(i + 1, j + 1), v(i + 1, j)]);
            indices.extend_from_slice(&[v(i, j), v(i, j + 1), v(i + 1, j + 1)]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_indices(Indices::U16(indices))
}

fn array_view(image: &mut Image) {
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..TextureViewDescriptor::default()
    });
}

/// An uninitialized clipmap array, written in strips from the render world.
fn clipmap_image(layers: usize, format: TextureFormat, filtered: bool) -> Image {
    let size = u32::try_from(CLIPMAP_SIZE).expect("small");
    let extent = Extent3d { width: size, height: size, depth_or_array_layers: u32::try_from(layers).expect("small") };
    let mut image = Image::new_uninit(extent, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
    array_view(&mut image);
    let filter = if filtered { ImageFilterMode::Linear } else { ImageFilterMode::Nearest };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: filter,
        min_filter: filter,
        ..ImageSamplerDescriptor::default()
    });
    image
}

/// GPU formats of the three layer arrays, [`sf_terrain::LayerArrays`] order (T6): albedo +
/// height BC7 sRGB, normal X/Y BC5, AO + roughness BC5.
pub const LAYER_ARRAY_FORMATS: [TextureFormat; 3] =
    [TextureFormat::Bc7RgbaUnormSrgb, TextureFormat::Bc5RgUnorm, TextureFormat::Bc5RgUnorm];

/// The three layer array images of baked data (formats [`LAYER_ARRAY_FORMATS`]).
fn layer_images(size: u32, mips: u32, layers: usize, data: [Vec<u8>; 3], anisotropy: u32) -> [Image; 3] {
    let mut data = data.into_iter();
    LAYER_ARRAY_FORMATS.map(|f| layer_array(size, mips, layers, f, data.next().expect("three arrays"), anisotropy))
}

/// The load line: `terrain layers: N x S², X MiB (L levels)`.
fn layer_arrays_line(a: &sf_terrain::LayerArrays) -> String {
    #[allow(clippy::cast_precision_loss)]
    let mib = a.gpu_bytes() as f64 / f64::from(1u32 << 20);
    format!("terrain layers: {} x {}², {mib:.1} MiB ({} levels)", a.table.layers.len(), a.size, a.mips)
}

/// What to say when the bake made the arrays `a` smaller than a load of the largest it can make would keep under `cap`: the
/// texture preset was raised after it. `None` when a new bake would change nothing.
fn unbaked_layers_line(a: &sf_terrain::LayerArrays, cap: &LayerCap) -> Option<String> {
    let wanted = cap.edge(&a.table, sf_terrain::LAYER_ARRAY_MAX_EDGE);
    (wanted > a.size).then(|| {
        format!("terrain layers: baked at {0}², this texture preset takes {wanted}²; a bake with this preset makes the ground sharper", a.size)
    })
}

/// A layer texture array with its mip chain (bake layout: layer-major).
fn layer_array(size: u32, mips: u32, layers: usize, format: TextureFormat, data: Vec<u8>, anisotropy: u32) -> Image {
    let extent =
        Extent3d { width: size, height: size, depth_or_array_layers: u32::try_from(layers.max(1)).expect("small") };
    let mut image = Image::new_uninit(extent, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.mip_level_count = mips;
    image.data = Some(data);
    array_view(&mut image);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        // tunables: const (format: wgpu's anisotropy range is 1..=16)
        anisotropy_clamp: u16::try_from(anisotropy.clamp(1, 16)).unwrap_or(16),
        ..ImageSamplerDescriptor::default()
    });
    image
}

/// Creates the GPU resources when a [`TerrainWorld`] appears or changes.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn setup_terrain(
    mut commands: Commands,
    world: Option<Res<TerrainWorld>>,
    state: Option<ResMut<TerrainState>>,
    settings: Res<TerrainSettings>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    far_map: Option<Res<FarShadowMap>>,
    compressed: Option<Res<CompressedImageFormatSupport>>,
    mut shaders: ResMut<Assets<Shader>>,
    mut heights_map: ResMut<TerrainHeightsMap>,
    mut ground_window: ResMut<GroundWindow>,
    sand_maps: Res<SandMaps>,
    mut field_rev: Local<u64>,
) {
    // The old state's patches and the query tiles it put in `TerrainHeightsMap` (edits stay).
    let mut retire = |commands: &mut Commands, state: &TerrainState| {
        for (e, _) in state.nodes.values() {
            commands.entity(*e).despawn();
        }
        if let Some(heights) = heights_map.0.get_mut(&state.ws) {
            for c in state.tiles.keys() {
                heights.remove(*c);
            }
        }
    };
    let Some(world) = world else {
        if let Some(state) = state {
            retire(&mut commands, &state);
            commands.remove_resource::<TerrainState>();
            commands.remove_resource::<TerrainHeightsGpu>();
            commands.remove_resource::<gpu_fill::GpuFillMain>();
        }
        // No terrain draws the ground window: drop its textures and frame.
        ground_window.clear();
        ground_window.delta = Handle::default();
        ground_window.wet = Handle::default();
        return;
    };
    if !world.is_changed() && state.is_some() {
        return;
    }
    if let Some(state) = state {
        retire(&mut commands, &state);
    }
    let tiles = world.tiles.clone();
    // Headless runs have no device (nothing uploads); a device without BC can't take the arrays.
    let bc = compressed.is_none_or(|c| c.0.contains(CompressedImageFormats::BC));
    let (table, [albedo, normal, ao_roughness]) = match tiles.layers_capped(settings.layer_array_size, &settings.layer_cap) {
        Some(Ok(a)) if bc => {
            log::info!("{}", layer_arrays_line(&a));
            // Arrays asked for by size are what was asked for.
            if let Some(line) = unbaked_layers_line(&a, &settings.layer_cap).filter(|_| settings.layer_array_size.is_none()) {
                log::info!("{line}");
            }
            let images = layer_images(a.size, a.mips, a.table.layers.len(), [a.albedo_height, a.normal, a.ao_roughness], settings.layer_anisotropy);
            (a.table, images)
        }
        other => {
            match other {
                Some(Err(e)) => log::error!("terrain layer arrays: {e}"),
                Some(Ok(_)) => log::error!(
                    "terrain layer arrays need BC texture compression (TEXTURE_COMPRESSION_BC), which this GPU lacks:                      drawing flat default layers"
                ),
                None => {}
            }
            let one = |c: [u8; 4], f| layer_array(1, 1, 1, f, c.to_vec(), settings.layer_anisotropy);
            let [a, n, r] = sf_terrain::bake::LAYER_DEFAULTS;
            (
                default_layer_table(a, tiles.fill_height()),
                [
                    one(a, TextureFormat::Rgba8UnormSrgb),
                    one(n, TextureFormat::Rgba8Unorm),
                    one(r, TextureFormat::Rgba8Unorm),
                ],
            )
        }
    };
    if table.layers.len() > params::MAX_LAYERS {
        log::error!("terrain: {} layers, only {} are drawn", table.layers.len(), params::MAX_LAYERS);
    }
    let slots = table.layers.iter().enumerate().filter_map(|(n, l)| u8::try_from(n).ok().map(|s| (l.id, s))).collect();
    let heights = images.add(clipmap_image(HEIGHT_LEVELS, TextureFormat::R32Float, false));
    let normals = images.add(clipmap_image(HEIGHT_LEVELS, TextureFormat::Rg8Snorm, true));
    let layer_ids = images.add(clipmap_image(LAYER_LEVELS, TextureFormat::Rgba8Uint, false));
    let layer_weights = images.add(clipmap_image(LAYER_LEVELS, TextureFormat::Rgba8Unorm, false));
    let macro_image = images.add(clipmap_image(MACRO_LEVELS, TextureFormat::Rgba8UnormSrgb, true));
    let params = buffers.add(ShaderBuffer::new(Params::default().0, RenderAssetUsages::default()));
    // C3: the ground window's textures (layer 3), written by a writer (the shore's sand solver) and bound by the
    // material; zero and unframed until one does.
    let ground_delta = images.add(delta_image());
    let ground_wet = images.add(wet_image());
    ground_window.delta = ground_delta.clone();
    ground_window.wet = ground_wet.clone();
    // C4: the sand look's baked maps, once a shore's ground window exists (`attach_sand_maps`; ~100 MiB with mips
    // and a bake): until then the material binds Bevy's fallback image, which the look never reads (it draws only
    // inside the window).
    let maps = if sand_maps.created { sand_maps.handles.clone() } else { SandMapHandles::default() };
    let ground = TerrainMaterial {
        params: params.clone(),
        heights: heights.clone(),
        normals: normals.clone(),
        layer_ids: layer_ids.clone(),
        layer_weights: layer_weights.clone(),
        macro_albedo: macro_image.clone(),
        albedo_height: images.add(albedo),
        normal: images.add(normal),
        ao_roughness: images.add(ao_roughness),
        far_map: far_map.map(|m| m.image.clone()).unwrap_or_default(),
        ground_delta,
        ground_wet,
        sand_grain_color: maps.grain_color,
        sand_grain_shape: maps.grain_shape,
        sand_detail_color: maps.detail_color,
        sand_detail_shape: maps.detail_shape,
        sand_noise: maps.noise,
        sand_ripple: maps.ripple,
        // `attach_canopy`, next in the chain.
        canopy: false,
        canopy_cover: None,
        canopy_crowns: None,
    };
    let material = materials.add(ground.clone());
    // What the bake used where there is no source, for tiles that don't exist.
    let fill = table.fill_height;
    let fill_slot = table.fill_layer.and_then(|id| table.slice_of(id)).map_or(0, |s| u8::try_from(s).unwrap_or(0));
    let fill_rgba =
        table.fill_layer.and_then(|id| table.layers.iter().find(|l| l.id == id)).map_or([70, 70, 70, 255], |l| {
            let c = l.mean_albedo.map(sf_terrain::bake::linear_to_srgb);
            [c[0], c[1], c[2], 255]
        });
    // The GPU fill when the provider has a field (and it isn't switched off).
    let field = if settings.gpu_fill { tiles.gpu_field() } else { None };
    let gpu = field.map(|field| {
        *field_rev += 1;
        let source = sf_terrain::gpu_fill::compose(&field.wgsl);
        let shader = shaders.add(Shader::from_wgsl(source, format!("sf_terrain_bevy/gpu_fill/{}.wgsl", *field_rev)));
        let ready = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(GpuFillCounters::default());
        #[allow(clippy::cast_precision_loss)]
        let mib = (field.data.len() * 4) as f64 / f64::from(1u32 << 20);
        log::info!("terrain: clipmaps fill on the GPU from {} ({mib:.1} MiB of field data)", field.label);
        commands.insert_resource(gpu_fill::GpuFillMain {
            shader,
            data: field.data.clone(),
            rev: *field_rev,
            heights: heights.id(),
            normals: normals.id(),
            macro_image: macro_image.id(),
            ready: ready.clone(),
            counters: counters.clone(),
        });
        GpuMode { bounds: HashMap::new(), ready, counters, layers: tiles.has_layer_maps().then(HashMap::new) }
    });
    if gpu.is_none() {
        commands.remove_resource::<gpu_fill::GpuFillMain>();
    }
    commands.insert_resource(TerrainHeightsGpu {
        heights: heights.clone(),
        params: params.clone(),
        layer_ids: ground.layer_ids.clone(),
        layer_weights: ground.layer_weights.clone(),
        albedo_height: ground.albedo_height.clone(),
    });
    commands.insert_resource(TerrainState {
        ws: tiles.worldspace().clone(),
        src: tiles.clone(),
        material,
        ground,
        params,
        heights,
        normals,
        layer_ids,
        layer_weights,
        macro_image,
        patch: meshes.add(patch_mesh(cdlod::PATCH_QUADS)),
        quadrant: meshes.add(patch_mesh(cdlod::PATCH_QUADS / 2)),
        table,
        slots,
        tiles: HashMap::new(),
        height_windows: [None; HEIGHT_LEVELS],
        layer_windows: [None; LAYER_LEVELS],
        macro_windows: [None; MACRO_LEVELS],
        nodes: HashMap::new(),
        origin: None,
        shift_settle: 0,
        fill,
        fill_slot,
        fill_rgba,
        max_height: fill,
        select_rev: 0,
        gpu,
        gate: SelectGate::default(),
        finest_lod: MIN_LOD,
        ground_prev: None,
        canopy: canopy::CanopyReach::default(),
    });
}

/// Without layer arrays: one flat default layer (the 1×1 `albedo` slice) whose mean is its own
/// colour, so the shader's tint (macro / layer mean) gives back the macro albedo near the camera
/// as well as far (an empty table left the mean at 0 and the tint at its ×4 clamp).
fn default_layer_table(albedo: [u8; 4], fill_height: f32) -> LayerTable {
    let lin = |c: u8| {
        let s = f32::from(c) / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let id = sf_terrain::layer_id("sf.terrain.default");
    let height = f32::from(albedo[3]) / 255.0;
    LayerTable {
        layers: vec![sf_terrain::LayerInfo {
            record: "sf.terrain.default".to_owned(),
            id,
            tiling_m: 4.0,
            triplanar: false,
            displacement_m: 0.0,
            mean_albedo: [lin(albedo[0]), lin(albedo[1]), lin(albedo[2])],
            mean_height: height,
            p90_height: height,
            source_edge: 1,
        }],
        fill_layer: Some(id),
        fill_height,
    }
}

fn level_u8(l: usize) -> u8 {
    u8::try_from(l).expect("small level")
}

/// Tiles at `level` overlapping a window (plus `margin` samples) whose
/// lattice has `per` samples per tile.
fn window_tiles(w: ClipWindow, level: u8, per: i64, margin: i64, out: &mut HashSet<TileCoord>) {
    let lo = |a: usize| (w.min[a] - margin).div_euclid(per);
    let hi = |a: usize| (w.min[a] + CLIPMAP_SIZE - 1 + margin).div_euclid(per);
    for z in lo(1)..=hi(1) {
        for x in lo(0)..=hi(0) {
            if let (Ok(x), Ok(z)) = (i32::try_from(x), i32::try_from(z)) {
                out.insert(TileCoord::new(level, x, z));
            }
        }
    }
}

/// What each clipmap kind needs: (heights, layers, macro) windows' tiles.
struct Wanted {
    heights: [ClipWindow; HEIGHT_LEVELS],
    layers: [ClipWindow; LAYER_LEVELS],
    macros: [ClipWindow; MACRO_LEVELS],
}

impl Wanted {
    fn new(cam: DVec2, snap: i64) -> Self {
        let s = |shift: usize| u32::try_from(shift).expect("small");
        Self {
            heights: std::array::from_fn(|l| ClipWindow::centered(cam, s(l), snap)),
            layers: std::array::from_fn(|l| ClipWindow::centered(cam, s(l + 1), snap)),
            macros: std::array::from_fn(|l| ClipWindow::centered(cam, s(l + 1), snap)),
        }
    }

    fn tiles(&self, margin: i64) -> HashSet<TileCoord> {
        let mut out = HashSet::new();
        let per_h = i64::try_from(sf_terrain::TILE_QUADS).expect("small");
        let per_l = per_h / 2;
        for (l, w) in self.heights.iter().enumerate() {
            window_tiles(*w, level_u8(l), per_h, margin, &mut out);
        }
        for (l, w) in self.layers.iter().enumerate() {
            window_tiles(*w, level_u8(l), per_l, margin, &mut out);
        }
        for (l, w) in self.macros.iter().enumerate() {
            window_tiles(*w, level_u8(l), per_l, margin, &mut out);
        }
        out
    }
}

fn load_tile(tiles: Arc<dyn TerrainTiles>, c: TileCoord, wants_layers: bool, wants_macro: bool) -> Option<Loaded> {
    let product = match tiles.tile(c)? {
        Ok(p) => p,
        Err(e) => {
            log::error!("terrain tile {c:?}: {e}");
            return None;
        }
    };
    let macro_rgba = if wants_macro { tiles.macro_albedo(c).and_then(Result::ok).map(|m| m.rgba) } else { None };
    let tile = product.height_tile();
    // A provider whose products carry no layers may give them alone (a generator, `TerrainTiles::layer_map`).
    let layers = match product.layers {
        Some(l) if wants_layers => Some(l),
        None if wants_layers => load_layer_map(tiles.as_ref(), c),
        _ => None,
    };
    Some(Loaded {
        resident: Arc::new(ResidentTile { tile, bounds: product.bounds }),
        layers: layers.map(Arc::new),
        macro_rgba,
    })
}

/// Tile `c`'s layer map alone (`TerrainTiles::layer_map`); errors are logged.
fn load_layer_map(tiles: &dyn TerrainTiles, c: TileCoord) -> Option<LayerMap> {
    match tiles.layer_map(c)? {
        Ok(m) => Some(m),
        Err(e) => {
            log::error!("terrain layer map {c:?}: {e}");
            None
        }
    }
}

/// The tiles a GPU-filled world loads layer maps for: every tile its near layer windows read, plus `margin`
/// samples (hysteresis, as the tile path's).
fn gpu_layer_tiles(wanted: &Wanted, margin: i64) -> HashSet<TileCoord> {
    let mut out = HashSet::new();
    let per_l = i64::try_from(sf_terrain::TILE_QUADS).expect("small") / 2;
    for (l, w) in wanted.layers.iter().enumerate() {
        window_tiles(*w, level_u8(l), per_l, margin, &mut out);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Height,
    Layer,
    Macro,
}

/// Queues the strips a window move exposes (CPU texture writes, or GPU fill pieces). Returns the bytes queued.
#[allow(clippy::too_many_lines)]
#[allow(clippy::too_many_arguments)]
fn upload_level(
    state: &TerrainState,
    edits: Option<&sf_terrain::HeightEdits>,
    kind: Kind,
    level: usize,
    old: Option<ClipWindow>,
    new: ClipWindow,
    writes: &mut Vec<TextureWrite>,
    gpu_queue: &mut Vec<FillRequest>,
) -> usize {
    let lv = level_u8(level);
    let ready = |c: TileCoord| match state.tiles.get(&c) {
        Some(Slot::Ready(t)) => Some(t.clone()),
        _ => None,
    };
    let mut bytes = 0;
    for rect in clipmap::exposed(old, new) {
        for (piece, texel) in clipmap::toroidal_pieces(rect) {
            let n = piece.count();
            let size = [u32::try_from(piece.size[0]).expect("small"), u32::try_from(piece.size[1]).expect("small")];
            let layer = u32::try_from(level).expect("small");
            // A GPU-filled world: the render world evaluates the piece (heights + normals, or macro); the budget
            // counts the bytes it writes.
            let gpu_kind = match kind {
                Kind::Height => Some((FillKind::Heights, 6)),
                Kind::Macro => Some((FillKind::Macro, 4)),
                Kind::Layer => None,
            };
            if let (Some(_), Some((fill, per))) = (&state.gpu, gpu_kind) {
                gpu_queue.push(FillRequest { kind: fill, level: lv, rect: piece, texel });
                bytes += n * per;
                continue;
            }
            match kind {
                Kind::Height => {
                    // One sample of margin: normals difference their neighbors.
                    let grown = SampleRect {
                        min: [piece.min[0] - 1, piece.min[1] - 1],
                        size: [piece.size[0] + 2, piece.size[1] + 2],
                    };
                    let held: HashMap<TileCoord, Arc<Loaded>> =
                        tiles_of(grown, lv, 512).filter_map(|c| ready(c).map(|t| (c, t))).collect();
                    let tile = |c: TileCoord| held.get(&c).map(|t| &t.resident.tile);
                    let mut out = vec![0.0f32; n];
                    clipmap::fill_heights(lv, piece, &tile, edits, state.fill, &mut out);
                    let data: Vec<u8> = out.iter().flat_map(|v| v.to_le_bytes()).collect();
                    let mut normals = vec![[0i8; 2]; n];
                    clipmap::fill_normals(lv, piece, &tile, edits, state.fill, &mut normals);
                    let normals: Vec<u8> = normals.iter().flat_map(|v| v.map(i8::cast_unsigned)).collect();
                    bytes += data.len() + normals.len();
                    writes.push(TextureWrite {
                        image: state.heights.id(),
                        layer,
                        origin: texel,
                        size,
                        bytes_per_texel: 4,
                        data,
                    });
                    writes.push(TextureWrite {
                        image: state.normals.id(),
                        layer,
                        origin: texel,
                        size,
                        bytes_per_texel: 2,
                        data: normals,
                    });
                }
                Kind::Layer => {
                    let held: HashMap<TileCoord, Arc<Loaded>> =
                        tiles_of(piece, lv, 256).filter_map(|c| ready(c).map(|t| (c, t))).collect();
                    // A GPU-filled world's layer maps live apart from its twin's height tiles.
                    let gpu_layers = state.gpu.as_ref().and_then(|g| g.layers.as_ref());
                    let tile = |c: TileCoord| match gpu_layers {
                        Some(maps) => match maps.get(&c) {
                            Some(LayerSlot::Ready(m)) => Some(m.as_ref()),
                            _ => None,
                        },
                        None => held.get(&c).and_then(|t| t.layers.as_deref()),
                    };
                    let slot_of = |id: LayerId| state.slots.get(&id).copied().unwrap_or(0);
                    let mut ids = vec![[0u8; 4]; n];
                    let mut weights = vec![[0u8; 4]; n];
                    clipmap::fill_layers(lv, piece, &tile, &slot_of, state.fill_slot, &mut ids, &mut weights);
                    let ids: Vec<u8> = ids.concat();
                    let weights: Vec<u8> = weights.concat();
                    bytes += ids.len() + weights.len();
                    writes.push(TextureWrite {
                        image: state.layer_ids.id(),
                        layer,
                        origin: texel,
                        size,
                        bytes_per_texel: 4,
                        data: ids,
                    });
                    writes.push(TextureWrite {
                        image: state.layer_weights.id(),
                        layer,
                        origin: texel,
                        size,
                        bytes_per_texel: 4,
                        data: weights,
                    });
                }
                Kind::Macro => {
                    let held: HashMap<TileCoord, Arc<Loaded>> =
                        tiles_of(piece, lv, 256).filter_map(|c| ready(c).map(|t| (c, t))).collect();
                    let tile = |c: TileCoord| held.get(&c).and_then(|t| t.macro_rgba.as_deref());
                    let mut out = vec![[0u8; 4]; n];
                    clipmap::fill_rgba(lv, piece, &tile, state.fill_rgba, &mut out);
                    let data: Vec<u8> = out.concat();
                    bytes += data.len();
                    writes.push(TextureWrite {
                        image: state.macro_image.id(),
                        layer,
                        origin: texel,
                        size,
                        bytes_per_texel: 4,
                        data,
                    });
                }
            }
        }
    }
    bytes
}

fn tiles_of(rect: SampleRect, level: u8, per: i64) -> impl Iterator<Item = TileCoord> {
    let (x0, z0) = (rect.min[0].div_euclid(per), rect.min[1].div_euclid(per));
    let (x1, z1) = ((rect.min[0] + rect.size[0] - 1).div_euclid(per), (rect.min[1] + rect.size[1] - 1).div_euclid(per));
    (z0..=z1).flat_map(move |z| {
        (x0..=x1).filter_map(move |x| Some(TileCoord::new(level, i32::try_from(x).ok()?, i32::try_from(z).ok()?)))
    })
}

/// Whether every tile a window of `kind` reads is loaded (or known absent).
fn window_ready(state: &TerrainState, kind: Kind, w: ClipWindow, level: usize, per: i64, margin: i64) -> bool {
    let mut needed = HashSet::new();
    window_tiles(w, level_u8(level), per, margin, &mut needed);
    match &state.gpu {
        // A GPU-filled world reads no height tile; its layers wait for their maps when the provider has them
        // (else they fill with the default slot).
        Some(g) => match (&g.layers, kind) {
            (Some(maps), Kind::Layer) => {
                needed.iter().all(|c| matches!(maps.get(c), Some(LayerSlot::Ready(_) | LayerSlot::Absent)))
            }
            _ => true,
        },
        None => needed.iter().all(|c| matches!(state.tiles.get(c), Some(Slot::Ready(_) | Slot::Absent))),
    }
}

/// Conservative node bounds from the finest resident level (bounds are
/// merged up the pyramid in the bake).
#[allow(clippy::many_single_char_names)]
fn node_bounds(state: &TerrainState, lod: i8, x: i64, z: i64) -> (f32, f32) {
    let blocks = i64::try_from(BLOCKS).expect("small");
    let lookup = |k: u8, bx: i64, bz: i64| -> Option<(f32, f32)> {
        let c =
            TileCoord::new(k, i32::try_from(bx.div_euclid(blocks)).ok()?, i32::try_from(bz.div_euclid(blocks)).ok()?);
        let block = |b: &BlockBounds| -> Option<(f32, f32)> {
            Some(b.get(usize::try_from(bx.rem_euclid(blocks)).ok()?, usize::try_from(bz.rem_euclid(blocks)).ok()?))
        };
        // A GPU-filled world: the provider's analytic bounds.
        if let Some(gpu) = &state.gpu {
            return block(gpu.bounds.get(&c)?);
        }
        match state.tiles.get(&c)? {
            Slot::Ready(t) => {
                let b: &BlockBounds = &t.resident.bounds;
                Some(b.get(usize::try_from(bx.rem_euclid(blocks)).ok()?, usize::try_from(bz.rem_euclid(blocks)).ok()?))
            }
            Slot::Absent => Some((state.fill, state.fill)),
            Slot::Loading(_) => None,
        }
    };
    let first = u8::try_from(lod.max(0)).expect("non-negative");
    for k in first..=level_u8(HEIGHT_LEVELS - 1) {
        let level_k = i8::try_from(k).expect("small");
        let found = if level_k == lod {
            let mut acc: Option<(f32, f32)> = None;
            for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let Some(b) = lookup(k, x * 2 + dx, z * 2 + dz) else {
                    acc = None;
                    break;
                };
                acc = Some(acc.map_or(b, |a| (a.0.min(b.0), a.1.max(b.1))));
            }
            acc
        } else {
            let shift = u32::try_from(i32::from(level_k) - i32::from(lod) - 1).expect("k > lod");
            lookup(k, x >> shift, z >> shift)
        };
        if let Some(b) = found {
            return b;
        }
    }
    (state.fill, state.fill)
}

/// Frames (the shift's and the next) in which clipmap uploads wait after an
/// origin shift.
const SHIFT_SETTLE_FRAMES: u8 = 2;

/// Height margins (below, above) a CDLOD node's bounds grow by, meters: the layer detail
/// displacement either way on the two finest levels (LOD < 0), the raise
/// ([`TerrainSettings::raise_m`], W6b) and the ground window's layer 3 delta
/// ([`TerrainSettings::ground_window_margin_m`], C3) either way on the levels they displace (SW-5c: LOD <=
/// [`cdlod::RAISE_MAX_LOD`], whose range holds the raise's distance fade's end); 5 cm of rounding slack
/// everywhere.
fn node_margins(lod: i8, detail_m: f32, raise_m: f32, ground_m: f32) -> (f32, f32) {
    const SLACK_M: f32 = 0.05;
    let detail = if lod < 0 { detail_m } else { 0.0 };
    let ground = if lod <= cdlod::RAISE_MAX_LOD { ground_m.max(0.0) } else { 0.0 };
    let raise = if lod <= cdlod::RAISE_MAX_LOD { raise_m.max(0.0) } else { 0.0 };
    (detail + ground + SLACK_M, detail + raise + ground + SLACK_M)
}

/// The view's focal length in physical pixels (`cdlod::focal_px`): its viewport height over the vertical field
/// of view. 0 (unknown: no camera, an orthographic view): the selection reaches `cdlod::MIN_LOD`.
fn view_focal_px(camera: Option<&Camera>, projection: Option<&Projection>) -> f32 {
    let (Some(camera), Some(Projection::Perspective(p))) = (camera, projection) else { return 0.0 };
    #[allow(clippy::cast_precision_loss)]
    camera.physical_viewport_size().map_or(0.0, |size| cdlod::focal_px(size.y as f32, p.fov))
}

/// The `P_DETAIL` slot: splat range, height-blend depth, ground reflectance (clamped to
/// Bevy's 0..1), max terrain height.
fn detail_params(settings: &TerrainSettings, max_height: f32) -> [f32; 4] {
    [settings.splat_range, settings.blend_depth, settings.reflectance.clamp(0.0, 1.0), max_height]
}

/// The terrain camera's place, and its viewport and projection for the pixel target (both optional).
type TerrainView = (&'static GlobalTransform, Option<&'static Camera>, Option<&'static Projection>);

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn update_terrain(
    mut commands: Commands,
    state: Option<ResMut<TerrainState>>,
    settings: Res<TerrainSettings>,
    debug: Res<TerrainDebug>,
    origin: Res<TerrainOrigin>,
    far_map: Option<Res<FarShadowMap>>,
    mut heights_map: ResMut<TerrainHeightsMap>,
    mut height_windows_out: ResMut<TerrainHeightWindows>,
    mut terrain_stats: ResMut<TerrainStats>,
    mut writes: ResMut<ClipmapWrites>,
    mut gpu_queue: ResMut<gpu_fill::GpuFillQueue>,
    ground_window: Option<Res<GroundWindow>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut edited: MessageReader<TerrainEdited>,
    camera: Query<TerrainView, With<TerrainCamera>>,
    (shading, mut shadings, sand_maps, canopy): (
        Res<TerrainLayerShading>,
        Local<Vec<sf_terrain::LayerShading>>,
        Res<SandMaps>,
        Res<CanopyLayer>,
    ),
) {
    let Some(mut state) = state else {
        if height_windows_out.active {
            *height_windows_out = TerrainHeightWindows::default();
        }
        return;
    };
    // A new terrain (its own layer table) or new shading records: each layer's shading, once.
    if state.is_added() || shading.is_changed() {
        *shadings = layer_shadings(&state.table, &shading.0);
    }
    let Some((cam, cam_view, projection)) = camera.iter().next() else {
        if height_windows_out.active || height_windows_out.windows.iter().any(Option::is_some) {
            *height_windows_out = TerrainHeightWindows::default();
        }
        return;
    };
    let started = Instant::now();
    let state = &mut *state;
    // Selection inputs besides the camera (CW-2 gate key).
    let mut tiles_changed = settings.is_changed() || debug.is_changed() || shading.is_changed();
    // Not `canopy.is_changed()`: its slots change every frame, the bounds only with the lift.
    let canopy_reach = canopy.reach();
    tiles_changed |= state.canopy != canopy_reach;
    state.canopy = canopy_reach;
    let cam_render = cam.translation();
    let cam_world = origin.0.offset(cam_render);
    let cam_g = global_coords(cam_world);
    let origin_g = global_coords(origin.0);
    let origin_moved = state.origin != Some(origin.0);
    state.shift_settle = if origin_moved { SHIFT_SETTLE_FRAMES } else { state.shift_settle.saturating_sub(1) };

    // A GPU-filled world: the tiles are the CPU twin's (queries only), they don't change the selection.
    let gpu = state.gpu.is_some();
    // 1. Finished loads.
    let heights = heights_map.0.entry(state.ws.clone()).or_default();
    let mut in_flight = 0;
    for (c, slot) in &mut state.tiles {
        if let Slot::Loading(task) = slot {
            match block_on(poll_once(task)) {
                Some(Some(t)) => {
                    let top = t.resident.bounds.max.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                    state.max_height = state.max_height.max(top);
                    heights.insert(t.resident.clone());
                    *slot = Slot::Ready(Arc::new(t));
                    tiles_changed |= !gpu;
                }
                Some(None) => {
                    *slot = Slot::Absent;
                    tiles_changed |= !gpu;
                }
                None => in_flight += 1,
            }
        }
        let _ = c;
    }

    // 2. Requests (coarse levels first, so far terrain is never missing) and eviction. A GPU-filled world asks
    // only for its twin's tiles, the nearest first within a level.
    let wanted = Wanted::new(cam_g, settings.snap);
    let keep = if gpu { twin_tiles(cam_g, &wanted, &settings.twin) } else { wanted.tiles(128) };
    let mut requests: Vec<TileCoord> = keep.iter().copied().filter(|c| !state.tiles.contains_key(c)).collect();
    if gpu {
        // The camera's own level-0 tile first (the ground clamp and physics under the player read it), then the
        // cheap coarse levels, then the rest nearest first.
        let home = |c: &TileCoord| !(c.level == 0 && tile_distance2(*c, cam_g) <= 2 * 256 * 256);
        requests.sort_by_key(|c| (home(c), std::cmp::Reverse(c.level), tile_distance2(*c, cam_g)));
    } else {
        requests.sort_by_key(|c| (std::cmp::Reverse(c.level), c.z, c.x));
    }
    let max_loads = if gpu { settings.twin.max_loads } else { settings.max_loads };
    let pool = AsyncComputeTaskPool::get();
    for c in requests {
        if !state.src.has_tile(c) {
            state.tiles.insert(c, Slot::Absent);
            tiles_changed |= !gpu;
            continue;
        }
        if in_flight >= max_loads {
            break;
        }
        let src = state.src.clone();
        let wants_layers = !gpu && usize::from(c.level) < LAYER_LEVELS;
        state.tiles.insert(c, Slot::Loading(pool.spawn(async move { load_tile(src, c, wants_layers, !gpu) })));
        in_flight += 1;
    }
    let evict: Vec<TileCoord> = state
        .tiles
        .iter()
        .filter(|(c, s)| !keep.contains(c) && !matches!(s, Slot::Loading(_)))
        .map(|(c, _)| *c)
        .collect();
    tiles_changed |= !gpu && !evict.is_empty();
    for c in evict {
        state.tiles.remove(&c);
        heights.remove(c);
    }

    // 2b. A GPU-filled world's analytic bounds for every tile its windows cover (cheap: the provider's min/max
    // pyramid, no sample evaluated); new bounds change the selection.
    if let Some(g) = &mut state.gpu {
        let covered = wanted.tiles(0);
        g.bounds.retain(|c, _| covered.contains(c));
        for c in covered {
            if g.bounds.contains_key(&c) {
                continue;
            }
            let b = state.src.block_bounds(c).unwrap_or_else(|| BlockBounds {
                min: vec![state.fill; BLOCKS * BLOCKS],
                max: vec![state.fill; BLOCKS * BLOCKS],
            });
            let top = b.max.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            state.max_height = state.max_height.max(top);
            g.bounds.insert(c, Arc::new(b));
            tiles_changed = true;
        }
    }

    // 2c. A GPU-filled world's near layer maps (the provider's `layer_map`): finished loads, then requests for the
    // layer windows' tiles (coarse levels first, the nearest first), eviction outside them.
    if let Some(maps) = state.gpu.as_mut().and_then(|g| g.layers.as_mut()) {
        let mut loading = 0;
        for slot in maps.values_mut() {
            if let LayerSlot::Loading(task) = slot {
                match block_on(poll_once(task)) {
                    Some(Some(m)) => *slot = LayerSlot::Ready(Arc::new(m)),
                    Some(None) => *slot = LayerSlot::Absent,
                    None => loading += 1,
                }
            }
        }
        let keep = gpu_layer_tiles(&wanted, 128);
        maps.retain(|c, s| keep.contains(c) || matches!(s, LayerSlot::Loading(_)));
        let mut requests: Vec<TileCoord> = keep.iter().copied().filter(|c| !maps.contains_key(c)).collect();
        requests.sort_by_key(|c| (std::cmp::Reverse(c.level), tile_distance2(*c, cam_g)));
        for c in requests {
            if loading >= settings.max_loads {
                break;
            }
            let src = state.src.clone();
            maps.insert(c, LayerSlot::Loading(pool.spawn(async move { load_layer_map(src.as_ref(), c) })));
            loading += 1;
        }
        in_flight += loading;
    }

    // 3. Edits invalidate the clipmap levels they touch.
    for TerrainEdited(_) in edited.read() {
        state.height_windows = [None; HEIGHT_LEVELS];
        tiles_changed = true;
    }

    // 4. Clipmap uploads, one whole level move at a time, under the budget.
    let nothing_resident = state.height_windows.iter().all(Option::is_none);
    // Uploads wait out the frames around an origin shift (streaming.md,
    // "Spikes"): the render world is busy re-collecting every instance.
    let budget = if state.gpu.as_ref().is_some_and(|g| !g.ready.load(Ordering::Relaxed)) {
        // The GPU fill's pipelines are still compiling: nothing would write the windows yet.
        0
    } else if nothing_resident {
        settings.burst_budget
    } else if state.shift_settle > 0 {
        0
    } else {
        settings.upload_budget
    };
    let mut used = 0;
    let edits = Some(heights.edits());
    let per_h = i64::try_from(sf_terrain::TILE_QUADS).expect("small");
    for level in (0..HEIGHT_LEVELS).rev() {
        for kind in [Kind::Height, Kind::Macro, Kind::Layer] {
            if used >= budget {
                break;
            }
            let (old, new, per) = match kind {
                Kind::Height => (state.height_windows[level], wanted.heights[level], per_h),
                Kind::Macro => (state.macro_windows[level], wanted.macros[level], per_h / 2),
                Kind::Layer if level < LAYER_LEVELS => (state.layer_windows[level], wanted.layers[level], per_h / 2),
                Kind::Layer => continue,
            };
            if old == Some(new) || !window_ready(state, kind, new, level, per, i64::from(kind == Kind::Height)) {
                continue;
            }
            used += upload_level(state, edits, kind, level, old, new, &mut writes.0, &mut gpu_queue.0);
            match kind {
                Kind::Height => state.height_windows[level] = Some(new),
                Kind::Macro => state.macro_windows[level] = Some(new),
                Kind::Layer => state.layer_windows[level] = Some(new),
            }
        }
    }

    // 5. CDLOD selection and the patch entities.
    let select_start = Instant::now();
    if tiles_changed {
        state.select_rev += 1;
    }
    // An origin shift re-expresses the live patches in place (new transform
    // and bounds on the same entities) rather than respawning them: no entity
    // churn in the shift frame, which already rewrites every transform
    // (streaming.md, "Spikes"). A frozen selection still starts over.
    state.origin = Some(origin.0);
    if origin_moved && debug.freeze {
        for (_, (e, _)) in state.nodes.drain() {
            commands.entity(e).despawn();
        }
    }
    // The finest LOD this view needs (`terrain.detail.triangle_px`, constant screen-space triangle size): from
    // the camera's clearance over the highest ground of its LOD 0 node (detail included), the viewport and FOV.
    let displacement = max_displacement_m(&state.table, &shadings, &settings);
    let min_lod = {
        let node0 = NodeKey::node_samples(0);
        #[allow(clippy::cast_possible_truncation)]
        let (nx, nz) = ((cam_g.x / node0).floor() as i64, (cam_g.y / node0).floor() as i64);
        let top = node_bounds(state, 0, nx, nz).1 + node_margins(-1, displacement, settings.raise_m, settings.ground_window_margin_m).1;
        #[allow(clippy::cast_possible_truncation)]
        let clearance = (cam_world.to_f64().y - f64::from(top)) as f32;
        if settings.detail_enabled {
            cdlod::finest_detail_lod(clearance, view_focal_px(cam_view, projection), settings.detail_triangle_px)
        } else {
            // Relief off: the levels it added are not drawn either (the pre-relief floor).
            cdlod::DETAIL_FULL_LOD
        }
    };
    let cdlod_settings = CdlodSettings { min_lod, ..settings.cdlod };
    // The selection gate (CW-2, `TerrainSettings::select_gate`): skipped while the camera stays within the
    // quantum of the last selection (scaled to its finest LOD) and nothing in its key changed; the patches
    // stay as they are.
    let quanta = GateQuanta { move_m: settings.morph_slack(state.finest_lod), ..settings.select_gate };
    let select = !debug.freeze
        && state.gate.check(&quanta, &[GateSource { pos: cam_world.to_f64(), dir: None }], (state.select_rev, origin.0, min_lod));
    if select {
        let mut selected: Vec<SelectedNode> = Vec::with_capacity(1024);
        let camera3 = bevy_math::DVec3::new(cam_g.x, cam_world.to_f64().y, cam_g.y);
        let bounds = |lod: i8, x: i64, z: i64| node_bounds(state, lod, x, z);
        cdlod::select(camera3, &cdlod_settings, &bounds, &mut selected);
        state.finest_lod = selected.iter().map(|n| n.key.lod).min().unwrap_or(min_lod);
        let oy = origin.0.to_f64().y;
        let mut live: HashSet<NodeKey> = HashSet::with_capacity(selected.len());
        for node in &selected {
            live.insert(node.key);
            let key = node.key;
            let (margin_below, margin_above) = node_margins(key.lod, displacement, settings.raise_m, settings.ground_window_margin_m);
            // The raise is in the key so a changed raise rebuilds the bounds.
            let lift = canopy_reach.margin_m(&cdlod_settings, key.lod, node.max_height - node.min_height);
            let b = (node.min_height - margin_below, node.max_height + margin_above + lift);
            let existing = state.nodes.get(&key).copied();
            if !origin_moved && existing.is_some_and(|(_, old)| old == b) {
                continue;
            }
            let g = key.first_sample();
            let spacing = NodeKey::spacing(key.lod);
            #[allow(clippy::cast_possible_truncation)]
            let translation = Vec3::new(((g.x - origin_g.x) * 0.5) as f32, 0.0, ((g.y - origin_g.y) * 0.5) as f32);
            let transform = Transform::from_translation(translation).with_scale(Vec3::new(spacing, 1.0, spacing));
            #[allow(clippy::cast_possible_truncation)]
            let (lo, hi) = ((f64::from(b.0) - oy) as f32, (f64::from(b.1) - oy) as f32);
            #[allow(clippy::cast_precision_loss)]
            let quads = key.quads() as f32;
            let aabb = Aabb::from_min_max(Vec3::new(0.0, lo, 0.0), Vec3::new(quads, hi.max(lo + 0.01), quads));
            if let Some((e, _)) = existing {
                // Bounds were coarser (or a fill guess) when it spawned, or
                // the origin moved. Replacing components keeps the archetype.
                commands.entity(e).insert((aabb, transform, GlobalTransform::from(transform)));
                state.nodes.insert(key, (e, b));
                continue;
            }
            let mesh = if key.quadrant.is_some() { state.quadrant.clone() } else { state.patch.clone() };
            let tag = u32::try_from(i32::from(key.lod) - i32::from(MIN_LOD)).expect("lod >= MIN_LOD");
            let e = commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(state.material.clone()),
                    transform,
                    GlobalTransform::from(transform),
                    aabb,
                    NoAutoAabb,
                    MeshTag::new(tag),
                    TerrainPatch(key),
                ))
                .id();
            if debug.no_culling {
                commands.entity(e).insert(bevy_camera::visibility::NoFrustumCulling);
            }
            state.nodes.insert(key, (e, b));
        }
        state.nodes.retain(|k, (e, _)| {
            let keep = live.contains(k);
            if !keep {
                commands.entity(*e).despawn();
            }
            keep
        });
    }
    let select_ms = select_start.elapsed().as_secs_f32() * 1e3;

    // 6. Shader parameters.
    let mut p = Params::default();
    let oi = [origin_g.x.floor(), origin_g.y.floor()];
    #[allow(clippy::cast_possible_truncation)]
    let oi_i = oi.map(|v| v as i64);
    let o_abs = origin.0.to_f64();
    #[allow(clippy::cast_possible_truncation)]
    {
        p.set_f(params::P_CAMERA, [cam_render.x, cam_render.y, cam_render.z, o_abs.y as f32]);
        let low = |v: i64| i32::try_from(v.rem_euclid(1024)).expect("small");
        p.0[params::P_ORIGIN] = [
            ((origin_g.x - oi[0]) as f32).to_bits(),
            ((origin_g.y - oi[1]) as f32).to_bits(),
            low(oi_i[0]).cast_unsigned(),
            low(oi_i[1]).cast_unsigned(),
        ];
        let debug_bits =
            (u32::from(debug.lod_colors) * params::DEBUG_LOD) | (u32::from(debug.wireframe) * params::DEBUG_WIREFRAME)
                | (u32::from(debug.no_far_shadows || far_map.as_ref().is_some_and(|m| !m.enabled)) * params::DEBUG_NO_FAR_SHADOWS)
                | (u32::from(debug.no_specular) * params::DEBUG_NO_SPECULAR)
                | (u32::from(debug.no_indirect) * params::DEBUG_NO_INDIRECT)
                | (u32::from(debug.raw_layers) * params::DEBUG_RAW_LAYERS)
                | (u32::from(debug.no_env_specular) * params::DEBUG_NO_ENV_SPECULAR)
                | (u32::from(debug.probe) * params::DEBUG_PROBE)
                | (u32::from(debug.probe_albedo) * params::DEBUG_PROBE_ALBEDO);
        p.0[params::P_MISC] = [
            (o_abs.x.rem_euclid(1024.0) as f32).to_bits(),
            (o_abs.z.rem_euclid(1024.0) as f32).to_bits(),
            state.fill.to_bits(),
            debug_bits,
        ];
    }
    let mask =
        |w: &[Option<ClipWindow>]| w.iter().enumerate().fold(0u32, |m, (l, w)| m | (u32::from(w.is_some()) << l));
    p.0[params::P_VALID] = [
        mask(&state.height_windows),
        mask(&state.layer_windows),
        mask(&state.macro_windows),
        u32::try_from(state.table.layers.len().min(params::MAX_LAYERS)).expect("small"),
    ];
    p.set_morph(&settings.cdlod, settings.morph_slack(state.finest_lod));
    let level_slot = |w: Option<ClipWindow>, shift: u32| -> [i32; 4] {
        let o = [oi_i[0] >> shift, oi_i[1] >> shift];
        let base = |a: usize| i32::try_from(o[a].rem_euclid(CLIPMAP_SIZE)).expect("small");
        let rel = |a: usize| w.map_or(0, |w| i32::try_from(w.min[a] - o[a]).unwrap_or(0));
        [base(0), base(1), rel(0), rel(1)]
    };
    for l in 0..HEIGHT_LEVELS {
        let s = u32::try_from(l).expect("small");
        p.set_i(params::P_HEIGHT + l, level_slot(state.height_windows[l], s));
        p.set_i(params::P_MACRO + l, level_slot(state.macro_windows[l], s + 1));
    }
    for l in 0..LAYER_LEVELS {
        p.set_i(params::P_LAYER + l, level_slot(state.layer_windows[l], u32::try_from(l).expect("small") + 1));
    }
    p.set_f(params::P_DETAIL, detail_params(&settings, state.max_height));
    p.set_f(params::P_RAISE, raise_params(&settings));
    p.set_f(params::P_HEX, hex_params(&settings));
    p.0[params::P_CLIFF] = cliff_params(&state.table, &settings);
    p.set_f(params::P_SHADE, shade_params(&settings));
    p.0[params::P_HEX_SIDES] = hex_sides_params(&settings);
    p.set_f(params::P_BLEND, blend::blend_params(&settings));
    p.set_f(params::P_BLEND_EDGE, blend::blend_edge_params(&settings));
    // C3: the ground window (layer 3), current and last frame (motion vectors).
    let gw_now = ground_window.as_ref().and_then(|g| {
        let frame = g.frame?;
        let fade = settings.ground_window_fade(g.fade);
        (fade > 0.0).then_some((frame, fade))
    });
    let gw_prev = if settings.ground_window_enabled { state.ground_prev } else { None };
    let gw_env = ground_window.as_ref().map_or((0.0, 0.0), |g| (g.sea_level, g.time));
    // The look draws once its maps are baked (`attach_sand_maps`).
    let sand_look = (settings.sand_look != SandLook::Off && sand_maps.created && sand_maps.ready.load(Ordering::Relaxed))
        .then_some(settings.sand_look);
    set_ground_window(&mut p, gw_now, gw_prev, origin.0, (gw_env.0, gw_env.1, sand_look, settings.sand_water_depth));
    state.ground_prev = gw_now;
    for (n, l) in state.table.layers.iter().take(params::MAX_LAYERS).enumerate() {
        let shading = shadings.get(n).copied().unwrap_or_default();
        p.set_layer(n, l, shading, layer_displacement_m(l, shading, &settings));
    }
    if canopy.is_on() {
        for (n, slot) in canopy.slots.iter().enumerate() {
            p.set_f(params::P_CANOPY + n, *slot);
        }
    }
    if let Some(far) = &far_map {
        p.set_f(params::P_FAR, far.params.to_array());
    }
    if let Some(mut buffer) = buffers.get_mut(&state.params)
        && let Some(slots) = buffer.cast_slice_mut::<[u32; 4]>()
    {
        slots.copy_from_slice(p.as_slice());
    }

    let windows_now = TerrainHeightWindows { active: true, origin: origin.0, windows: state.height_windows };
    if *height_windows_out != windows_now {
        *height_windows_out = windows_now;
    }

    *terrain_stats = TerrainStats {
        patches: state.nodes.len(),
        resident_tiles: state.tiles.values().filter(|s| matches!(s, Slot::Ready(_))).count(),
        loads_in_flight: in_flight,
        upload_bytes: used,
        select_ms,
        update_ms: started.elapsed().as_secs_f32() * 1e3,
        height_levels: mask(&state.height_windows).count_ones(),
        layer_levels: mask(&state.layer_windows).count_ones(),
        gpu_fill: state.gpu.is_some(),
        gpu_pieces: state.gpu.as_ref().map_or(0, |g| g.counters.pieces.load(Ordering::Relaxed)),
        gpu_texels: state.gpu.as_ref().map_or(0, |g| g.counters.texels.load(Ordering::Relaxed)),
        gpu_frames: state.gpu.as_ref().map_or(0, |g| g.counters.frames.load(Ordering::Relaxed)),
    };
}

/// The CPU twin's tiles of a GPU-filled world ([`TwinSettings`]): the finest levels' tiles around the camera's
/// (`cam`, level-0 global sample coordinates) and every tile of the coarse levels' height windows.
fn twin_tiles(cam: DVec2, wanted: &Wanted, twin: &TwinSettings) -> HashSet<TileCoord> {
    let mut out = HashSet::new();
    let per = i64::try_from(sf_terrain::TILE_QUADS).expect("small");
    for level in 0..twin.near_levels.min(level_u8(HEIGHT_LEVELS)) {
        let size = f64::from(512u32 << level);
        #[allow(clippy::cast_possible_truncation)]
        let (tx, tz) = ((cam.x / size).floor() as i32, (cam.y / size).floor() as i32);
        for dz in -twin.near_radius..=twin.near_radius {
            for dx in -twin.near_radius..=twin.near_radius {
                out.insert(TileCoord::new(level, tx + dx, tz + dz));
            }
        }
    }
    for level in usize::from(twin.coarse_level)..HEIGHT_LEVELS {
        window_tiles(wanted.heights[level], level_u8(level), per, 0, &mut out);
    }
    out
}

/// Squared distance (level-0 samples²) from `cam` to tile `c`'s centre.
fn tile_distance2(c: TileCoord, cam: DVec2) -> i64 {
    let size = i64::from(512u32 << c.level);
    let (x0, z0) = c.first_sample();
    #[allow(clippy::cast_possible_truncation)]
    let (dx, dz) = (x0 + size / 2 - cam.x as i64, z0 + size / 2 - cam.y as i64);
    dx.saturating_mul(dx).saturating_add(dz.saturating_mul(dz))
}

#[cfg(test)]
#[path = "tests_gpu.rs"]
mod tests_gpu;
#[cfg(test)]
mod tests_blend_gpu;
#[cfg(test)]
mod ground_window_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_mesh::VertexAttributeValues;

    /// T6: the layer arrays upload as BC7 sRGB + 2 x BC5 `2d_array` images with the baked
    /// size, levels and layers, and the load line names them.
    #[test]
    fn layer_arrays_upload_block_compressed() {
        let (size, mips, layers) = (16, 5, 3);
        let len = 3 * sf_terrain::LayerArrays::slice_len(size, mips);
        let images = layer_images(size, mips, layers, [vec![0; len], vec![0; len], vec![0; len]], 16);
        // `terrain.layer_anisotropy` reaches every array's sampler (16 = the old fixed value).
        let four = layer_images(size, mips, layers, [vec![0; len], vec![0; len], vec![0; len]], 4);
        for (image, clamp) in images.iter().map(|i| (i, 16)).chain(four.iter().map(|i| (i, 4))) {
            let ImageSampler::Descriptor(d) = &image.sampler else { panic!("descriptor sampler") };
            assert_eq!(d.anisotropy_clamp, clamp);
        }
        let formats: Vec<TextureFormat> = images.iter().map(|i| i.texture_descriptor.format).collect();
        assert_eq!(formats, [TextureFormat::Bc7RgbaUnormSrgb, TextureFormat::Bc5RgUnorm, TextureFormat::Bc5RgUnorm]);
        for image in &images {
            let d = &image.texture_descriptor;
            assert_eq!((d.size.width, d.size.height, d.size.depth_or_array_layers, d.mip_level_count), (16, 16, 3, 5));
            assert_eq!(image.data.as_ref().map(Vec::len), Some(len));
            let view = image.texture_view_descriptor.as_ref().and_then(|v| v.dimension);
            assert_eq!(view, Some(TextureViewDimension::D2Array));
        }
        let arrays = sf_terrain::LayerArrays {
            table: LayerTable { layers: Vec::new(), ..LayerTable::default() },
            size: 1024,
            mips: 11,
            albedo_height: vec![0; 1 << 20],
            normal: vec![0; 1 << 20],
            ao_roughness: vec![0; 1 << 20],
        };
        assert_eq!(layer_arrays_line(&arrays), "terrain layers: 0 x 1024², 3.0 MiB (11 levels)");
    }

    /// A load that would keep more than the bake made says so once a new bake would help, and only then.
    #[test]
    fn a_preset_above_the_bakes_says_that_a_bake_sharpens_the_ground() {
        let arrays = |layers: usize, source_edge: u32, size: u32| {
            let mut table = default_layer_table([128, 128, 128, 255], 0.0);
            table.layers[0].source_edge = source_edge;
            table.layers = vec![table.layers[0].clone(); layers];
            sf_terrain::LayerArrays { table, size, mips: size.trailing_zeros() + 1, albedo_height: Vec::new(), normal: Vec::new(), ao_roughness: Vec::new() }
        };
        let line = |a, preset| unbaked_layers_line(&a, &LayerCap::preset(preset));
        for preset in [Some(2048), None] {
            let said = line(arrays(8, 2048, 1024), preset).expect("fewer texels than the preset takes");
            assert!(said.contains("baked at 1024²") && said.contains("takes 2048²"), "{said}");
            assert_eq!(line(arrays(142, 2048, 1024), preset), None, "the budget leaves no more");
            assert_eq!(line(arrays(8, 256, 256), preset), None, "the sources hold no more");
        }
        assert_eq!(line(arrays(8, 2048, 1024), Some(512)), None, "a lower preset");
    }

    /// W6b/SW-5c: the raised cover grows the bounds of the levels it displaces (LOD <=
    /// `RAISE_MAX_LOD`), upward only; the detail displacement only the two finest.
    #[test]
    fn node_bounds_grow_by_the_raise_on_the_displaced_levels() {
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
        assert!(near(node_margins(-2, 0.1, 0.45, 0.0), (0.15, 0.6)));
        assert!(near(node_margins(-1, 0.0, 0.45, 0.0), (0.05, 0.5)));
        assert!(near(node_margins(0, 0.1, 0.45, 0.0), (0.05, 0.5)));
        assert!(near(node_margins(1, 0.1, 0.45, 0.0), (0.05, 0.5)));
        assert!(near(node_margins(cdlod::RAISE_MAX_LOD, 0.1, 0.45, 0.0), (0.05, 0.5)));
        assert!(near(node_margins(cdlod::RAISE_MAX_LOD + 1, 0.1, 0.45, 0.0), (0.05, 0.05)));
        assert!(near(node_margins(-1, 0.0, -1.0, 0.0), (0.05, 0.05)));
        // C3: the ground window's layer 3 margin either way on the levels it displaces.
        assert!(near(node_margins(-2, 0.1, 0.45, 0.25), (0.4, 0.85)));
        assert!(near(node_margins(cdlod::RAISE_MAX_LOD + 1, 0.1, 0.45, 0.25), (0.05, 0.05)));
    }

    /// W6b/SW-5c/SW-6: the shader's raised-cover fade and displaced levels are its CPU twin's
    /// (`CdlodSettings::raise_weight` / `vertex_raise`); `terrain_raise` prefilters to the one
    /// filter width of the repose bound (`surface_raise_filter` from `P_RAISE` and the coarsest
    /// layer level's 4 m texel, `sf_surface::layer::raise_filter_m`'s `base_texel_m`), reads the
    /// layers' bilinear p90 (`layer_raise_top`, no camera distance) and the finest normal level,
    /// never the vertex's spacing or LOD; the fade ends inside the splat range.
    #[test]
    fn raise_constants_match_the_twin() {
        let wgsl = include_str!("shaders/common.wesl");
        // SW-5e: the fade's range comes from P_RAISE (zw), the CPU's `raise_fade_range`.
        assert!(wgsl.contains("return select(1.0 - smoothstep(r.z, r.w, d), 0.0, d >= r.w);"));
        assert!(wgsl.contains(&format!("const RAISE_MAX_LOD: i32 = {};", cdlod::RAISE_MAX_LOD)));
        assert!(wgsl.contains("if lod <= RAISE_MAX_LOD {\n        out.raise_w = raise_fade("));
        let body = wgsl.split("fn terrain_raise(").nth(1).unwrap().split("\n}\n").next().unwrap();
        assert!(body.contains("let r_params = pf(P_RAISE);"), "{body}");
        assert!(body.contains("surface_raise_filter(r_params.x, r_params.y, raise_top_texel_m())"), "{body}");
        assert!(body.contains("let top = layer_raise_top(t.position.xz);"), "{body}");
        assert!(body.contains("terrain_normal(t.position.xz, 0.0), top, filter_m)"), "{body}");
        assert!(!body.contains("t.lod") && !body.contains("spacing") && !body.contains("camera_position"), "{body}");
        assert!(body.contains("!surface_raise_on()"), "{body}");
        // The high point reads the coarsest layer level first, 4 m texels (0.5 m x 2^LAYER_LEVELS).
        let top = wgsl.split("fn layer_raise_top(").nth(1).unwrap().split("\n}\n").next().unwrap();
        assert!(top.contains("let l = LAYER_LEVELS - k;") && !top.contains("dist"), "{top}");
        assert!(wgsl.contains("return 0.5 * exp2(f32(LAYER_LEVELS));"));
        assert_eq!(1usize << LAYER_LEVELS, 8, "the 4 m texel sf_surface's raise_tests assume");
        // P_RAISE carries tan(repose) and the minimum width from the tunables' defaults.
        let p = raise_params(&TerrainSettings::default());
        assert!((p[0] - 30f32.to_radians().tan()).abs() < 1e-6, "{p:?}");
        assert_eq!(p[1].to_bits(), TERRAIN_RAISE_FILTER_MIN_M.default_value().to_bits());
        let unlimited = TerrainSettings::default().cdlod.raise_fade_range(f32::INFINITY);
        assert_eq!((p[2], p[3]), unlimited, "no reach limit: the sub-pixel fade");
        let limited = raise_params(&TerrainSettings { raise_reach_m: 300.0, ..TerrainSettings::default() });
        assert_eq!((limited[2], limited[3]), (200.0, 300.0));
        let s = TerrainSettings::default();
        assert!(cdlod::RAISE_FADE_END * s.cdlod.lod0_range <= 0.7 * s.splat_range);
    }

    /// The WGSL slot constants must match `params.rs`.
    #[test]
    fn shader_param_slots_match_rust() {
        let wgsl = include_str!("shaders/common.wesl");
        let slot = |name: &str| -> usize {
            // A slot of optional code is declared under its def: `@if(CANOPY) const ...`.
            let declares = |l: &&str| {
                let l = l.strip_prefix("@if(").and_then(|l| l.split_once(") ")).map_or(*l, |(_, rest)| rest);
                l.starts_with(&format!("const {name}: u32 = "))
            };
            let line = wgsl.lines().find(declares).expect(name);
            let value = line.split('=').nth(1).unwrap().trim();
            value.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
        };
        assert_eq!(slot("P_CAMERA"), params::P_CAMERA);
        assert_eq!(slot("P_ORIGIN"), params::P_ORIGIN);
        assert_eq!(slot("P_MISC"), params::P_MISC);
        assert_eq!(slot("P_VALID"), params::P_VALID);
        assert_eq!(slot("P_MORPH"), params::P_MORPH);
        assert_eq!(slot("P_HEIGHT"), params::P_HEIGHT);
        assert_eq!(slot("P_LAYER"), params::P_LAYER);
        assert_eq!(slot("P_MACRO"), params::P_MACRO);
        assert_eq!(slot("P_DETAIL"), params::P_DETAIL);
        assert_eq!(slot("P_LAYERS"), params::P_LAYERS);
        assert_eq!(slot("P_FAR"), params::P_FAR);
        assert_eq!(slot("P_RAISE"), params::P_RAISE);
        assert_eq!(slot("P_HEX"), params::P_HEX);
        assert_eq!(slot("P_CLIFF"), params::P_CLIFF);
        assert_eq!(slot("P_SHADE"), params::P_SHADE);
        assert_eq!(slot("P_HEX_SIDES"), params::P_HEX_SIDES);
        assert_eq!(slot("P_BLEND"), params::P_BLEND);
        assert_eq!(slot("P_BLEND_EDGE"), params::P_BLEND_EDGE);
        assert_eq!(slot("P_GROUND"), params::P_GROUND);
        assert_eq!(slot("P_GROUND_AXES"), params::P_GROUND_AXES);
        assert_eq!(slot("P_GROUND_PREV"), params::P_GROUND_PREV);
        assert_eq!(slot("P_GROUND_PREV_AXES"), params::P_GROUND_PREV_AXES);
        assert_eq!(slot("P_GROUND_SAND"), params::P_GROUND_SAND);
        assert_eq!(slot("P_CANOPY"), params::P_CANOPY);
        assert_eq!(params::P_CANOPY, params::P_GROUND_SAND + 1);
        assert_eq!(params::SLOTS, params::P_CANOPY + CANOPY_SLOTS);
        assert_eq!(slot("LAYER_TRIPLANAR"), usize::try_from(params::LAYER_TRIPLANAR).unwrap());
        assert_eq!(slot("LAYER_PLAIN"), usize::try_from(params::LAYER_PLAIN).unwrap());
        assert_eq!(slot("HEIGHT_LEVELS"), HEIGHT_LEVELS);
        assert_eq!(slot("LAYER_LEVELS"), LAYER_LEVELS);
        assert_eq!(params::P_MORPH + params::MORPH_LODS, params::P_HEIGHT);
        assert_eq!(params::P_MACRO + MACRO_LEVELS, params::P_DETAIL);
        for (name, bit) in [
            ("DEBUG_LOD", params::DEBUG_LOD),
            ("DEBUG_WIREFRAME", params::DEBUG_WIREFRAME),
            ("DEBUG_NO_FAR_SHADOWS", params::DEBUG_NO_FAR_SHADOWS),
            ("DEBUG_NO_SPECULAR", params::DEBUG_NO_SPECULAR),
            ("DEBUG_NO_INDIRECT", params::DEBUG_NO_INDIRECT),
            ("DEBUG_RAW_LAYERS", params::DEBUG_RAW_LAYERS),
            ("DEBUG_NO_ENV_SPECULAR", params::DEBUG_NO_ENV_SPECULAR),
            ("DEBUG_PROBE", params::DEBUG_PROBE),
        ] {
            assert_eq!(slot(name), usize::try_from(bit).unwrap(), "{name}");
        }
    }

    /// WG-X7a: `P_HEX` slot encoding and Mikkelsen hex-tiling math invariants (floating-origin
    /// 1024 m shift invariance, partition of unity across both simplex triangles, and inverse
    /// normal rotation sign matching the chain rule).
    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::float_cmp)]
    fn hex_tiling_params_and_math_invariants() {
        let mut s = TerrainSettings::default();
        assert_eq!(
            hex_params(&s),
            [
                1.0,
                TERRAIN_HEX_ROT_STRENGTH.default_value(),
                TERRAIN_HEX_CONTRAST.default_value(),
                TERRAIN_HEX_SCALE.default_value(),
            ]
        );
        s.hex_tiling.enabled = false;
        assert_eq!(hex_params(&s)[0], 0.0);

        // Mirror of `surface.wesl`'s `hex_grid` + `hex_wrap_vertex` + `hex_tap` local UV.
        let eval_hex = |wpos_xz: [f32; 2], tiling_m: f32, contrast: f32, scale: f32| {
            let repeats = (1024.0 / tiling_m.max(1e-3)).round().max(1.0);
            let pq = (repeats * scale).round().max(1.0) as i32;
            let pr = 2 * (0.5 * repeats * scale * 1.154_700_5_f32).round().max(1.0) as i32;
            let sx = pq as f32 / repeats;
            let sy = pr as f32 / repeats;
            let uv = [wpos_xz[0] / tiling_m, wpos_xz[1] / tiling_m];
            let skewed = [uv[0] * sx - 0.5 * uv[1] * sy, uv[1] * sy];
            let base = [skewed[0].floor() as i32, skewed[1].floor() as i32];
            let f = [skewed[0] - skewed[0].floor(), skewed[1] - skewed[1].floor()];
            let (verts, mut w) = if f[0] + f[1] <= 1.0 {
                ([base, [base[0] + 1, base[1]], [base[0], base[1] + 1]], [1.0 - f[0] - f[1], f[0], f[1]])
            } else {
                ([[base[0] + 1, base[1] + 1], [base[0] + 1, base[1]], [base[0], base[1] + 1]], [
                    f[0] + f[1] - 1.0,
                    1.0 - f[1],
                    1.0 - f[0],
                ])
            };
            let mut sum = 0.0f32;
            for wi in &mut w {
                *wi = wi.max(0.0).powf(contrast);
                sum += *wi;
            }
            for wi in &mut w {
                *wi /= sum.max(1e-6);
            }
            let mut sum2 = 0.0f32;
            for wi in &mut w {
                if *wi <= 0.002 {
                    *wi = 0.0;
                }
                sum2 += *wi;
            }
            for wi in &mut w {
                *wi /= sum2.max(1e-6);
            }
            let wrap = |v: [i32; 2]| -> [i32; 2] {
                let k = v[1].div_euclid(pr);
                let vy = v[1] - k * pr;
                let vx_s = v[0] + k * (pr >> 1);
                [vx_s.rem_euclid(pq), vy]
            };
            let taps: [([i32; 2], [f32; 2], f32); 3] = std::array::from_fn(|i| {
                let v = verts[i];
                let center = [(v[0] as f32 + 0.5 * v[1] as f32) / sx, v[1] as f32 / sy];
                (wrap(v), [uv[0] - center[0], uv[1] - center[1]], w[i])
            });
            taps
        };

        // 1. Floating-origin wrap invariance across quantized tiling sizes and both simplex halves.
        for raw_tiling in [3.0f32, 3.6576, 4.0, 7.3152] {
            let tiling = sf_terrain::bake::quantize_tiling(raw_tiling);
            for pt in [[12.34, 56.78], [101.9, 203.1], [0.1, 0.2], [511.7, 999.3]] {
                let base = eval_hex(pt, tiling, 7.0, 1.0);
                let w_sum: f32 = base.iter().map(|t| t.2).sum();
                assert!((w_sum - 1.0).abs() < 1e-5, "partition of unity failed: {w_sum}");
                for shift in [[1024.0, 0.0], [0.0, 1024.0], [-1024.0, 1024.0], [2048.0, -1024.0]] {
                    let shifted = eval_hex([pt[0] + shift[0], pt[1] + shift[1]], tiling, 7.0, 1.0);
                    for k in 0..3 {
                        assert_eq!(base[k].0, shifted[k].0, "wrapped id drifted on shift {shift:?}");
                        assert!((base[k].1[0] - shifted[k].1[0]).abs() < 1e-3, "duv.x drifted");
                        assert!((base[k].1[1] - shifted[k].1[1]).abs() < 1e-3, "duv.y drifted");
                        assert!((base[k].2 - shifted[k].2).abs() < 1e-4, "weight drifted");
                    }
                }
            }
        }

        // 2. Inverse tangent-space normal rotation matches chain-rule gradient of H(R(theta) * duv).
        let (gx, gy) = (0.37f32, -0.52f32); // linear slope H(u', v') = gx * u' + gy * v'
        let n_tex = [-gx, -gy]; // upward normal XY proportional to -grad(H)
        for deg in [0.0f32, 37.0, 90.0, 145.0, -112.0] {
            let theta = deg.to_radians();
            let (c, s) = (theta.cos(), theta.sin());
            // u' = c*u - s*v, v' = s*u + c*v  =>  dH/du = gx*c + gy*s, dH/dv = -gx*s + gy*c.
            let expected = [-(gx * c + gy * s), -(-gx * s + gy * c)];
            let rotated = [c * n_tex[0] + s * n_tex[1], -s * n_tex[0] + c * n_tex[1]];
            assert!((rotated[0] - expected[0]).abs() < 1e-6);
            assert!((rotated[1] - expected[1]).abs() < 1e-6);
        }

        // Verify the shader references `P_HEX` and `hex_grid` (`sample_projection`, which `layer_top` shares between the height and shading passes).
        let surface = include_str!("shaders/surface.wesl");
        assert!(surface.contains("pf(P_HEX)"));
        assert!(surface.contains("hex_grid("));
        assert!(surface.contains("hex_wrap_vertex("));
    }

    /// Anti-tiling per layer: a `none` record makes its layer's slot plain (by record name, case ignored), unlisted
    /// layers stay hex; `terrain.hex_tiling.sides` off clears `P_HEX_SIDES`.
    #[test]
    fn layer_shading_records_and_the_sides_switch_reach_the_slots() {
        let info = |name: &str| sf_terrain::LayerInfo {
            record: name.into(),
            id: sf_terrain::layer_id(name),
            tiling_m: 4.0,
            triplanar: true,
            displacement_m: 0.0,
            mean_albedo: [0.2; 3],
            mean_height: 0.5,
            p90_height: 0.6,
            source_edge: 4,
        };
        let table = LayerTable { layers: vec![info("Made_Up_Gravel"), info("made_up_moss")], ..LayerTable::default() };
        let plain = sf_terrain::LayerShading { anti_tiling: sf_terrain::AntiTiling::None, ..Default::default() };
        let shading = sf_terrain::LayerShadings::new([("made_up_gravel".to_owned(), plain)]);
        let shadings = layer_shadings(&table, &shading);
        let mut p = Params::default();
        for (n, l) in table.layers.iter().enumerate() {
            p.set_layer(n, l, shadings[n], layer_displacement_m(l, shadings[n], &TerrainSettings::default()));
        }
        assert_eq!(p.0[params::P_LAYERS][2], params::LAYER_TRIPLANAR | params::LAYER_PLAIN, "gravel: plain");
        assert_eq!(p.0[params::P_LAYERS + 2][2], params::LAYER_TRIPLANAR, "moss: no record, hex");
        let none = layer_shadings(&table, &sf_terrain::LayerShadings::default());
        assert!(none.iter().all(|s| s.anti_tiling == sf_terrain::AntiTiling::Hex), "no records: today's picture");

        let mut s = TerrainSettings::default();
        assert_eq!(hex_sides_params(&s)[0], 1, "default: sides hex-tiled (today's picture)");
        s.hex_tiling.sides = false;
        assert_eq!(hex_sides_params(&s)[0], 0);
        let surface = include_str!("shaders/surface.wesl");
        assert!(surface.contains("layer_hex_sides(id)") && surface.contains("layer_hex(id)"));
    }

    /// Detail displacement amplitude per layer: record value > baked value (above 0) > `terrain.detail.displacement_m`;
    /// `terrain.detail.enabled` off zeroes all; the slot the shader reads and the nodes' bounds margin follow it.
    #[test]
    #[allow(clippy::float_cmp)] // exact: the resolved value is copied, never computed
    fn layer_displacement_resolves_and_reaches_the_slot_and_the_bounds() {
        let info = |name: &str, baked: f32| sf_terrain::LayerInfo {
            record: name.into(),
            id: sf_terrain::layer_id(name),
            tiling_m: 4.0,
            triplanar: false,
            displacement_m: baked,
            mean_albedo: [0.2; 3],
            mean_height: 0.5,
            p90_height: 0.6,
            source_edge: 4,
        };
        let table = LayerTable { layers: vec![info("made_up_a", 0.0), info("made_up_b", 0.03), info("made_up_c", 0.0)], ..LayerTable::default() };
        let rec = sf_terrain::LayerShading { displacement_m: Some(0.07), ..Default::default() };
        let shading = sf_terrain::LayerShadings::new([("made_up_c".to_owned(), rec)]);
        let shadings = layer_shadings(&table, &shading);
        let mut s = TerrainSettings::default();
        assert!(!s.detail_enabled, "relief is opt-in (owner 2026-12-15)");
        assert_eq!(max_displacement_m(&table, &shadings, &s), 0.0, "off by default: flat");
        s.detail_enabled = true;
        let slot = |s: &TerrainSettings, n: usize| {
            let mut p = Params::default();
            let d = layer_displacement_m(&table.layers[n], shadings[n], s);
            p.set_layer(n, &table.layers[n], shadings[n], d);
            f32::from_bits(p.0[params::P_LAYERS + 2 * n][1])
        };
        assert_eq!(slot(&s, 0), TERRAIN_DETAIL_DISPLACEMENT_M.default_value(), "nothing declared: the tunable");
        assert_eq!(slot(&s, 1), 0.03, "baked");
        assert_eq!(slot(&s, 2), 0.07, "record wins");
        assert_eq!(max_displacement_m(&table, &shadings, &s), 0.07);
        assert!((node_margins(-2, max_displacement_m(&table, &shadings, &s), 0.0, 0.0).0 - 0.12).abs() < 1e-6);
        // An override of the tunable's value changes the unlisted layer and the margin (record layer still max).
        s.detail_displacement_m = 0.12;
        assert_eq!(slot(&s, 0), 0.12);
        assert_eq!(max_displacement_m(&table, &shadings, &s), 0.12, "bounds follow the live max");
        s.detail_enabled = false;
        assert_eq!((slot(&s, 0), slot(&s, 2), max_displacement_m(&table, &shadings, &s)), (0.0, 0.0, 0.0));
    }

    /// WG-X7b: `P_CLIFF` slot encoding, preference-list vs triplanar fallback, and monotonic cosine bounds.
    #[test]
    fn cliff_shading_params_and_layer_resolution() {
        let mk = |name: &str, triplanar: bool| sf_terrain::LayerInfo {
            record: name.into(),
            id: sf_terrain::layer_id(name),
            tiling_m: 4.0,
            triplanar,
            displacement_m: 0.0,
            mean_albedo: [0.2; 3],
            mean_height: 0.5,
            p90_height: 0.8,
            source_edge: 512,
        };
        let table = LayerTable {
            layers: vec![mk("grass", false), mk("tri_slate", true), mk("rm_rock_01", false)],
            fill_layer: None,
            fill_height: 0.0,
        };
        let mut s = TerrainSettings::default();
        // No preference list -> falls back to first triplanar layer (index 1).
        let p = cliff_params(&table, &s);
        assert_eq!(p[3], 1);
        let cos_start = f32::from_bits(p[0]);
        let cos_full = f32::from_bits(p[1]);
        assert!(cos_full < cos_start, "smoothstep requires low < high: {cos_full} < {cos_start}");

        // Preference list wins over triplanar fallback (case-insensitive).
        s.cliff.rock_layers = vec!["missing".into(), "RM_ROCK_01".into()];
        assert_eq!(cliff_params(&table, &s)[3], 2);

        // Disabled -> u32::MAX sentinel.
        s.cliff.enabled = false;
        assert_eq!(cliff_params(&table, &s)[3], u32::MAX);

        let surface = include_str!("shaders/surface.wesl");
        assert!(surface.contains("pf(P_CLIFF)"));
        assert!(surface.contains("sample_layer_triplanar("));
        assert!(surface.contains("terrain_curvature("));
    }

    /// Patches split quads along the canonical diagonal, counter-clockwise from +Y.
    #[test]
    fn patch_mesh_matches_the_canonical_triangulation() {
        let mesh = patch_mesh(cdlod::PATCH_QUADS);
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
        let Some(Indices::U16(idx)) = mesh.indices() else { panic!() };
        assert_eq!(p.len(), 33 * 33);
        assert_eq!(idx.len(), 32 * 32 * 6);
        for t in idx.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(p[usize::from(i)]));
            assert!((b - a).cross(c - a).y > 0.0, "clockwise triangle {t:?}");
        }
        // First quad: (0,0)-(1,1) is the shared edge.
        assert_eq!(&idx[..6], &[0, 34, 1, 0, 33, 34]);
    }
    /// The ground reflectance reaches the shader's `P_DETAIL.z` (clamped to Bevy's 0..1), and the
    /// terrain fragment sets it before surface weather mixes wet areas toward water, with the
    /// RO-16 `DEBUG_NO_SPECULAR` override after both.
    #[test]
    #[allow(clippy::float_cmp)] // exact copies, no arithmetic
    fn ground_reflectance_reaches_the_detail_slot_before_surface_weather() {
        let mut settings = TerrainSettings::default();
        assert_eq!(detail_params(&settings, 100.0)[2], DEFAULT_REFLECTANCE);
        settings.reflectance = 0.2;
        assert_eq!(detail_params(&settings, 100.0), [settings.splat_range, settings.blend_depth, 0.2, 100.0]);
        settings.reflectance = 3.0;
        assert_eq!(detail_params(&settings, 100.0)[2], 1.0);
        settings.reflectance = -1.0;
        assert_eq!(detail_params(&settings, 100.0)[2], 0.0);

        // LF line ends: a Windows checkout with `core.autocrlf` has CRLF.
        let common = include_str!("shaders/common.wesl").replace("\r\n", "\n");
        assert!(common.contains("fn base_reflectance() -> f32 {\n    return pf(P_DETAIL).z;"));
        let terrain = include_str!("shaders/terrain.wesl");
        let at = |s: &str| terrain.find(s).unwrap_or_else(|| panic!("{s}"));
        let set = at("pbr.material.reflectance = vec3<f32>(base_reflectance() * reflectance_scale);");
        let weather = at("apply_surface_weather(&pbr, si)");
        let off = at("if (debug & DEBUG_NO_SPECULAR) != 0u {");
        assert!(set < weather && weather < off, "order: reflectance {set}, weather {weather}, no-specular {off}");
    }

    /// Split-sum DFG terms (A, B) for GGX with height-correlated Smith (Bevy's DFG LUT and
    /// direct lighting), importance-sampled over the Hammersley set.
    #[allow(clippy::many_single_char_names)] // the paper's symbols
    fn dfg(perceptual_roughness: f32, n_dot_v: f32) -> (f64, f64) {
        const N: u32 = 4096;
        let a = f64::from(perceptual_roughness.max(0.089)).powi(2);
        let a2 = a * a;
        let nv = f64::from(n_dot_v);
        let v = [(1.0 - nv * nv).sqrt(), 0.0, nv];
        let (mut sum_a, mut sum_b) = (0.0, 0.0);
        for i in 0..N {
            let u = f64::from(i) / f64::from(N);
            let w = f64::from(i.reverse_bits()) / 4_294_967_296.0;
            let phi = std::f64::consts::TAU * u;
            let ct = ((1.0 - w) / (1.0 + (a2 - 1.0) * w)).sqrt();
            let st = (1.0 - ct * ct).sqrt();
            let h = [st * phi.cos(), st * phi.sin(), ct];
            let vh = v[0] * h[0] + v[2] * h[2];
            let nl = 2.0 * vh * h[2] - v[2];
            if nl <= 0.0 || vh <= 0.0 {
                continue;
            }
            let gv = nl * (nv * nv * (1.0 - a2) + a2).sqrt();
            let gl = nv * (nl * nl * (1.0 - a2) + a2).sqrt();
            let g = 0.5 / (gv + gl) * 4.0 * nl * vh / h[2];
            let fc = (1.0 - vh).powi(5);
            sum_a += (1.0 - fc) * g;
            sum_b += fc * g;
        }
        (sum_a / f64::from(N), sum_b / f64::from(N))
    }

    /// RO-16: how much of a night pixel under Bevy's flat ambient (`pbr_ambient.wesl`) is the
    /// albedo-independent specular film, per ground reflectance. Pixel = diffuse
    /// (albedo x A(1, N.V) + B(1, N.V)) + specular ((F0 x A + B) x saturate(16.5 x F0)), F0 =
    /// 0.16 x r²; the env map is black at night. Printed, never a limit (owner judges).
    #[test]
    #[ignore = "measurement: RO-16 flat-ambient specular film share per terrain reflectance"]
    fn measure_night_flat_ambient_specular_share() {
        let nvs = [0.1_f32, 0.15, 0.2, 0.5];
        for p in [0.85_f32, 0.9, 1.0] {
            let row: Vec<String> = nvs
                .iter()
                .map(|&nv| {
                    let (a, b) = dfg(p, nv);
                    format!("N.V {nv}: A {a:.3} B {b:.4}")
                })
                .collect();
            println!("roughness {p}: {}", row.join(" | "));
        }
        println!("spec share of the pixel, % (albedo 0.15 / 0.08), roughness 0.85 then 0.9, N.V 0.1 0.15 0.2 0.5");
        for r in [0.5_f64, 0.4, 0.35, 0.3, 0.25, 0.2, 0.15, 0.1, 0.0] {
            let f0 = 0.16 * r * r;
            let so = (16.5 * f0).clamp(0.0, 1.0);
            let mut cells = Vec::new();
            for p in [0.85_f32, 0.9] {
                for &nv in &nvs {
                    let (a, b) = dfg(p, nv);
                    let (a1, b1) = dfg(1.0, nv);
                    let spec = (f0 * a + b) * so;
                    let share = |albedo: f64| 100.0 * spec / (spec + albedo * a1 + b1);
                    cells.push(format!("{:4.1}/{:4.1}", share(0.15), share(0.08)));
                }
            }
            println!("r {r:.2} F0 {f0:.4} occl {so:.3} spec {:.4}@.15: {}", {
                let (a, b) = dfg(0.85, 0.15);
                (f0 * a + b) * so
            }, cells.join(" "));
        }
    }

    /// The CDLOD selection for a camera at `cam` (meters) over ground `h(x, z)` (meters), with node bounds
    /// from a 9 x 9 grid of `h` over each node (exact for planes).
    #[allow(clippy::cast_precision_loss)]
    fn select_over(cdlod: &CdlodSettings, cam: bevy_math::DVec3, h: &dyn Fn(f64, f64) -> f64) -> Vec<SelectedNode> {
        let bounds = |lod: i8, x: i64, z: i64| {
            let size = NodeKey::node_samples(lod) * 0.5;
            let (x0, z0) = (x as f64 * size, z as f64 * size);
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for j in 0..=8 {
                for i in 0..=8 {
                    let v = h(x0 + size * f64::from(i) / 8.0, z0 + size * f64::from(j) / 8.0);
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            #[allow(clippy::cast_possible_truncation)]
            (lo as f32, hi as f32)
        };
        let mut nodes = Vec::new();
        cdlod::select(bevy_math::DVec3::new(cam.x * 2.0, cam.y, cam.z * 2.0), cdlod, &bounds, &mut nodes);
        nodes
    }

    /// The worst crack of `nodes` seen from `cam` (meters) with the shader's morph (`common.wesl`
    /// `terrain_vertex`, morph zones moved `slack` closer) over ground `h`: wherever a patch borders a
    /// coarser one, max of (1 - its edge vertices' k, the coarser patch's k). 0 = crack-free (Strugar).
    fn worst_crack(
        cdlod: &CdlodSettings,
        nodes: &[SelectedNode],
        cam: bevy_math::DVec3,
        slack: f32,
        h: &dyn Fn(f64, f64) -> f64,
    ) -> f32 {
        use bevy_math::DVec3;
        let drawn: HashSet<NodeKey> = nodes.iter().map(|n| n.key).collect();
        // The LOD of the drawn patch over level-0 sample point `g`.
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let lod_at = |g: DVec2| -> Option<i8> {
            (cdlod.min_lod..=cdlod.max_lod).find(|&lod| {
                let size = NodeKey::node_samples(lod);
                let (x, z) = ((g.x / size).floor() as i64, (g.y / size).floor() as i64);
                let quad = u8::from(g.x / size - x as f64 >= 0.5) | (u8::from(g.y / size - z as f64 >= 0.5) << 1);
                drawn.contains(&NodeKey { lod, x, z, quadrant: None }) || drawn.contains(&NodeKey { lod, x, z, quadrant: Some(quad) })
            })
        };
        #[allow(clippy::cast_possible_truncation)]
        let morph = |lod: i8, g: DVec2| -> f32 {
            let (start, end) = params::morph_zone(cdlod, lod, slack);
            let (x, z) = (g.x * 0.5, g.y * 0.5);
            let d = (DVec3::new(x, h(x, z), z) - cam).length() as f32;
            ((d - start) / (end - start)).clamp(0.0, 1.0)
        };
        let mut worst = 0.0f32;
        for n in nodes {
            let k = n.key;
            let o = k.first_sample();
            let step = NodeKey::node_samples(k.lod) / f64::from(cdlod::PATCH_QUADS);
            let edge = f64::from(k.quads()) * step;
            for i in 0..=k.quads() {
                let t = f64::from(i) * step;
                for (g, out) in [
                    (DVec2::new(o.x + t, o.y), DVec2::new(0.0, -1.0)),
                    (DVec2::new(o.x + t, o.y + edge), DVec2::new(0.0, 1.0)),
                    (DVec2::new(o.x, o.y + t), DVec2::new(-1.0, 0.0)),
                    (DVec2::new(o.x + edge, o.y + t), DVec2::new(1.0, 0.0)),
                ] {
                    let Some(other) = lod_at(g + out * 0.01) else { continue };
                    if other > k.lod {
                        assert_eq!(other, k.lod + 1, "neighbors differ by one LOD");
                        worst = worst.max(1.0 - morph(k.lod, g)).max(morph(other, g));
                    }
                }
            }
        }
        worst
    }

    /// CW-2: a CDLOD selection kept while the camera moves less than the gate's quantum stays crack-free
    /// with the morph slack: wherever a patch borders a coarser one, its edge vertices have finished
    /// morphing (k = 1) and the coarser patch's haven't started (k = 0). Without the slack, the same
    /// staleness cracks; a fresh selection without it doesn't (the ungated baseline). Ground relief: at
    /// 2 m and 1 m the selection reaches LOD -4 and -5, with the quantum scaled to them.
    #[test]
    fn stale_selection_stays_crack_free_with_the_morph_slack() {
        for y in [2.0, 1.0] {
            stale_selection_check(y);
        }
    }

    fn stale_selection_check(y: f64) {
        use bevy_math::DVec3;
        let cdlod = TerrainSettings::default().cdlod;
        let c0 = DVec3::new(1000.3, y, 2000.7); // meters
        let flat = |_: f64, _: f64| 0.0;
        let nodes = select_over(&cdlod, c0, &flat);
        assert!(nodes.len() > 100);
        let finest = nodes.iter().map(|n| n.key.lod).min().expect("nodes");
        assert!(finest < cdlod::DETAIL_FULL_LOD, "{y} m: the detail levels below LOD -2 are drawn");
        let q = cdlod.gate_quantum(TERRAIN_SELECT_MOVE_M.default_value(), finest);
        assert!(worst_crack(&cdlod, &nodes, c0, 0.0, &flat) < 1e-3, "fresh selection, no slack");
        let stale: Vec<DVec3> = (0..16)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU / 16.0;
                DVec3::new(a.cos(), 0.0, a.sin())
            })
            .chain([DVec3::Y, DVec3::NEG_Y, DVec3::new(1.0, 1.0, 0.0).normalize()])
            .map(|dir| c0 + dir * f64::from(q) * 0.99)
            .collect();
        for cam in &stale {
            let w = worst_crack(&cdlod, &nodes, *cam, q, &flat);
            assert!(w < 1e-3, "camera {cam}: a crack of {w} with the slack");
        }
        let unslacked = stale.iter().map(|c| worst_crack(&cdlod, &nodes, *c, 0.0, &flat)).fold(0.0f32, f32::max);
        assert!(unslacked > 1e-2, "without the slack a stale selection cracks ({unslacked})");
    }

    /// Cameras for the morph-start checks: positions spread over a few LOD 3 nodes, 2 m and 40 m above
    /// the ground.
    #[allow(clippy::many_single_char_names)]
    fn morph_cameras(h: &dyn Fn(f64, f64) -> f64, n: u32) -> Vec<bevy_math::DVec3> {
        (0..n)
            .map(|i| {
                let (u, v) = ((f64::from(i) * 0.618_034).fract(), (f64::from(i) * 0.754_878 + 0.31).fract());
                let (x, z) = (1000.0 + u * 384.0, 2000.0 + v * 384.0);
                bevy_math::DVec3::new(x, h(x, z) + if i % 3 == 0 { 40.0 } else { 2.0 }, z)
            })
            .collect()
    }

    /// The worst crack over `cams` for ground `h`, each camera's selection also seen from 8 stale
    /// positions a gate quantum away (the CW-2 slack: `move_m` scaled to the selection's finest LOD).
    fn worst_over(cdlod: &CdlodSettings, cams: &[bevy_math::DVec3], move_m: f32, h: &dyn Fn(f64, f64) -> f64) -> f32 {
        use bevy_math::DVec3;
        let mut worst = 0.0f32;
        for c in cams {
            let nodes = select_over(cdlod, *c, h);
            let q = cdlod.gate_quantum(move_m, nodes.iter().map(|n| n.key.lod).min().unwrap_or(MIN_LOD));
            worst = worst.max(worst_crack(cdlod, &nodes, *c, q, h));
            for i in 0..8 {
                let a = f64::from(i) * std::f64::consts::TAU / 8.0;
                let dir = DVec3::new(a.cos(), if i % 2 == 0 { 0.5 } else { -0.5 }, a.sin()).normalize();
                worst = worst.max(worst_crack(cdlod, &nodes, *c + dir * f64::from(q) * 0.99, q, h));
            }
        }
        worst
    }

    /// WG-LOD: the default morph start (`terrain.cdlod.morph_start`) is crack-free on level ground and on
    /// 30 degree slopes, fresh and with the selection gate's stale slack; the declared floor is crack-free
    /// on level ground (Strugar's bound, `crack_free_morph_start`).
    #[allow(clippy::many_single_char_names)]
    #[test]
    fn default_morph_start_stays_crack_free_on_slopes() {
        let s = TerrainSettings::default();
        assert!((s.cdlod.morph_start() - TERRAIN_MORPH_START.default_value()).abs() < 1e-6);
        let q = TERRAIN_SELECT_MOVE_M.default_value();
        let (floor, _) = TERRAIN_MORPH_START.bounds().expect("declared range");
        assert!(floor >= s.cdlod.crack_free_morph_start(0.0, q), "floor {floor}");
        let flat = |_: f64, _: f64| 0.0;
        let at_floor = s.cdlod.with_morph_start(floor);
        assert!(worst_over(&at_floor, &morph_cameras(&flat, 9), q, &flat) < 1e-3, "the floor cracks on level ground");
        for slope_deg in [0.0f64, 30.0] {
            let a = slope_deg.to_radians().tan();
            let h = move |x: f64, z: f64| a * (0.8 * x + 0.6 * z);
            let w = worst_over(&s.cdlod, &morph_cameras(&h, 9), q, &h);
            assert!(w < 1e-3, "slope {slope_deg} deg: a crack of {w}");
        }
    }

    /// WG-LOD: the worst crack per morph start (morph start / range) and ground slope, for the default
    /// ranges (`lod0_range`) and the gate's slack: where `terrain.cdlod.morph_start`'s floor lies.
    #[allow(clippy::many_single_char_names)]
    #[test]
    #[ignore = "measurement: crack-free morph start floor per slope (WG-LOD)"]
    fn measure_morph_start_floor() {
        let q = TERRAIN_SELECT_MOVE_M.default_value();
        let cdlod = TerrainSettings::default().cdlod;
        println!("bound: flat {:.3}, 1 m/m relief {:.3}", cdlod.crack_free_morph_start(0.0, q), cdlod.crack_free_morph_start(1.0, q));
        for slope_deg in [0.0f64, 30.0, 45.0, 60.0] {
            let a = slope_deg.to_radians().tan();
            let h = move |x: f64, z: f64| a * (0.8 * x + 0.6 * z);
            let cams = morph_cameras(&h, 24);
            let mut row = Vec::new();
            for start in [0.62f32, 0.66, 0.70, 0.72, 0.74, 0.76, 0.78, 0.80, 0.82, 0.85] {
                let cdlod = cdlod.with_morph_start(start);
                row.push(format!("{start:.2}: {:.3}", worst_over(&cdlod, &cams, q, &h)));
            }
            println!("slope {slope_deg:2.0} deg | worst crack k per morph start | {}", row.join(" | "));
        }
    }

    /// CW-2: the terrain gate's key. A still camera skips, a quantum of travel, a tile change (`select_rev`)
    /// or an origin shift re-selects; off, it always selects.
    #[test]
    fn terrain_gate_keys_on_camera_tiles_and_origin() {
        let q = TerrainSettings::select_gate_quanta(true);
        let on_by_default = sf_world::SELECT_GATE.default_value();
        assert_eq!(TerrainSettings::default().select_gate.enabled, on_by_default, "the default follows the tunable");
        let off = TerrainSettings::select_gate_quanta(false);
        let off_settings = TerrainSettings { select_gate: off, ..TerrainSettings::default() };
        assert!(off_settings.morph_slack(MIN_LOD) == 0.0, "no slack while off");
        let mut gate = SelectGate::<(u64, WorldPos)>::default();
        let cam = |x: f64| [GateSource { pos: bevy_math::DVec3::new(x, 10.0, 0.0), dir: None }];
        let o = WorldPos::from_f64(bevy_math::DVec3::ZERO);
        assert!(gate.check(&q, &cam(0.0), (0, o)));
        assert!(!gate.check(&q, &cam(0.0), (0, o)), "still");
        assert!(!gate.check(&q, &cam(f64::from(q.move_m) * 0.9), (0, o)));
        assert!(gate.check(&q, &cam(f64::from(q.move_m) * 1.01), (0, o)), "moved a quantum");
        assert!(gate.check(&q, &cam(f64::from(q.move_m) * 1.01), (1, o)), "a tile changed");
        let shifted = WorldPos::from_f64(bevy_math::DVec3::new(256.0, 0.0, 0.0));
        assert!(gate.check(&q, &cam(f64::from(q.move_m) * 1.01), (1, shifted)), "origin shift");
        assert!(!gate.check(&q, &cam(f64::from(q.move_m) * 1.01), (1, shifted)));
        assert!(gate.check(&off, &cam(0.0), (1, shifted)) && gate.check(&off, &cam(0.0), (1, shifted)));
    }

    /// A provider with nothing: the layer-map mirror only reads the state's slots.
    struct NoTiles;

    impl TerrainTiles for NoTiles {
        fn worldspace(&self) -> &WorldspaceId {
            static WS: std::sync::OnceLock<WorldspaceId> = std::sync::OnceLock::new();
            WS.get_or_init(|| WorldspaceId::new("layers"))
        }
        fn has_tile(&self, _: TileCoord) -> bool {
            false
        }
        fn tile(&self, _: TileCoord) -> Option<Result<sf_terrain::TileProduct, String>> {
            None
        }
        fn macro_albedo(&self, _: TileCoord) -> Option<Result<sf_terrain::MacroProduct, String>> {
            None
        }
        fn layers_capped(&self, _: Option<u32>, _: &LayerCap) -> Option<Result<sf_terrain::LayerArrays, String>> {
            None
        }
    }

    pub(crate) fn bare_state(gpu: bool) -> TerrainState {
        TerrainState {
            ws: WorldspaceId::new("layers"),
            src: Arc::new(NoTiles),
            material: Handle::default(), ground: TerrainMaterial::default(),
            params: Handle::default(),
            heights: Handle::default(),
            normals: Handle::default(),
            layer_ids: Handle::default(),
            layer_weights: Handle::default(),
            macro_image: Handle::default(),
            patch: Handle::default(),
            quadrant: Handle::default(),
            table: default_layer_table([70, 70, 70, 255], 0.0),
            slots: HashMap::new(),
            tiles: HashMap::new(),
            height_windows: [None; HEIGHT_LEVELS],
            layer_windows: [None; LAYER_LEVELS],
            macro_windows: [None; MACRO_LEVELS],
            nodes: HashMap::new(),
            origin: None,
            shift_settle: 0,
            fill: 0.0,
            fill_slot: 0,
            fill_rgba: [70, 70, 70, 255],
            max_height: 0.0,
            select_rev: 0,
            gpu: gpu.then(|| GpuMode {
                bounds: HashMap::new(),
                ready: Arc::new(AtomicBool::new(true)),
                counters: Arc::new(GpuFillCounters::default()),
                layers: Some(HashMap::new()),
            }),
            gate: SelectGate::default(),
            finest_lod: MIN_LOD,
            ground_prev: None,
            canopy: canopy::CanopyReach::default(),
        }
    }

    fn one_layer_map(c: TileCoord, id: u32) -> Arc<LayerMap> {
        let n = sf_terrain::LAYER_SAMPLES * sf_terrain::LAYER_SAMPLES;
        Arc::new(LayerMap::from_samples(c, &vec![[(LayerId(id), 255), (LayerId(id), 0), (LayerId(id), 0), (LayerId(id), 0)]; n]).unwrap())
    }

    fn loaded(c: TileCoord, layers: Option<Arc<LayerMap>>) -> Slot {
        let resident = Arc::new(ResidentTile::new(sf_terrain::HeightTile::flat(c, 0.0)));
        Slot::Ready(Arc::new(Loaded { resident, layers, macro_rgba: None }))
    }

    /// Runs the mirror once and says whether it wrote `TerrainLayersMap`.
    fn sync(world: &mut World) -> bool {
        use bevy_ecs::system::RunSystemOnce;
        world.clear_trackers();
        world.run_system_once(sync_layers_map).unwrap();
        world.resource_ref::<TerrainLayersMap>().is_changed()
    }

    /// GC-2b1: `TerrainLayersMap` mirrors the tile path's resident level-0 layer maps (shared, not copied), lists
    /// known-absent tiles as `None`, skips coarser levels, writes only on a change, follows removals, and empties
    /// when the terrain goes.
    #[test]
    fn layers_map_tracks_level0_inserts_and_removals() {
        let ws = WorldspaceId::new("layers");
        let (a, b, coarse) = (TileCoord::new(0, 3, -2), TileCoord::new(0, 4, -2), TileCoord::new(1, 1, -1));
        let mut world = World::new();
        world.init_resource::<TerrainLayersMap>();
        let mut state = bare_state(false);
        let map_a = one_layer_map(a, 7);
        state.tiles.insert(a, loaded(a, Some(map_a.clone())));
        state.tiles.insert(b, Slot::Absent);
        state.tiles.insert(coarse, loaded(coarse, Some(one_layer_map(coarse, 1))));
        world.insert_resource(state);
        assert!(sync(&mut world), "first sync writes");
        {
            let m = world.resource::<TerrainLayersMap>();
            assert!(Arc::ptr_eq(m.get(&ws, a).unwrap().unwrap(), &map_a), "the renderer's own map");
            assert_eq!(m.get(&ws, b), Some(None), "known to have none");
            assert_eq!(m.get(&ws, coarse), None, "level 0 only");
            assert_eq!(m.0[&ws].len(), 2);
        }
        assert!(!sync(&mut world), "nothing changed: no write");
        world.resource_mut::<TerrainState>().tiles.remove(&a);
        assert!(sync(&mut world), "an eviction writes");
        assert_eq!(world.resource::<TerrainLayersMap>().get(&ws, a), None);
        let map_a2 = one_layer_map(a, 8);
        world.resource_mut::<TerrainState>().tiles.insert(a, loaded(a, Some(map_a2.clone())));
        assert!(sync(&mut world), "a reload writes");
        assert!(Arc::ptr_eq(world.resource::<TerrainLayersMap>().get(&ws, a).unwrap().unwrap(), &map_a2));
        world.remove_resource::<TerrainState>();
        assert!(sync(&mut world), "no terrain: emptied");
        assert!(world.resource::<TerrainLayersMap>().0.is_empty());
        assert!(!sync(&mut world));
    }

    /// GC-2b1: a GPU-filled world's near layer maps (not its twin's height tiles) feed `TerrainLayersMap`.
    #[test]
    fn layers_map_reads_gpu_worlds_layer_slots() {
        let ws = WorldspaceId::new("layers");
        let (a, b) = (TileCoord::new(0, 0, 0), TileCoord::new(0, 1, 0));
        let mut world = World::new();
        world.init_resource::<TerrainLayersMap>();
        let mut state = bare_state(true);
        // A twin height tile without layers: not a layer entry in a GPU-filled world.
        state.tiles.insert(b, loaded(b, None));
        let maps = state.gpu.as_mut().unwrap().layers.as_mut().unwrap();
        maps.insert(a, LayerSlot::Ready(one_layer_map(a, 2)));
        maps.insert(TileCoord::new(2, 0, 0), LayerSlot::Absent);
        world.insert_resource(state);
        assert!(sync(&mut world));
        let m = world.resource::<TerrainLayersMap>();
        assert_eq!(m.get(&ws, a).unwrap().unwrap().palette, vec![LayerId(2)]);
        assert_eq!((m.get(&ws, b), m.0[&ws].len()), (None, 1));
    }
}
