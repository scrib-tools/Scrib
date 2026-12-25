//! The shore solver in the render world (`shore-sim.md` "Architecture", "S1b design" decision 7). The main world plans
//! each frame in `sf_shore` (`plan_frame`: swell ramp, time step, drift clock, uniforms); extraction hands the plan
//! here; a `RenderGraph` system after `Begin` and before `Render` encodes it (not per view: `vendor/bevy_pbr`'s
//! `gpu_instance_batch::materialize` pattern). Pipelines come from `PipelineCache` with shader defs (decision 8); the
//! 32 B ledger is a `ShaderBuffer` asset read back through `bevy_render::gpu_readback` (`Readback::buffer`), and its
//! words 4 and 5 become [`ShoreMeasured`].

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bevy_app::{App, Plugin, Update};
use bevy_asset::{AssetApp, Assets, Handle, RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy_camera::{Camera, MainPassResolutionOverride};
use bevy_core_pipeline::core_3d::main_transparent_pass_3d;
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_light::{AmbientLight, GlobalAmbientLight};
use bevy_math::{DVec2, Mat4, Vec2, Vec3};
use bevy_render::camera::ExtractedCamera;
use bevy_render::gpu_readback::{Readback, ReadbackComplete};
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BlendComponent, BlendFactor, BlendOperation, BlendState, CachedComputePipelineId,
    CachedRenderPipelineId, ColorTargetState, ColorWrites, ComputePipelineDescriptor, Extent3d, FragmentState, Origin3d, PipelineCache,
    PrimitiveState, PrimitiveTopology, RenderPipelineDescriptor, TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo,
    TextureAspect, TextureFormat, VertexState,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue, ViewQuery};
use bevy_render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy_render::texture::GpuImage;
use bevy_render::view::{ExtractedView, ViewDepthStencilTexture, ViewTarget};
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy_shader::{Shader, ShaderDefVal, load_shader_library};
use bevy_time::Time;
use bevy_transform::components::GlobalTransform;
use log::{info, warn};
use sf_shore::splash::SprayBurst;
use sf_shore::window::{ShoreHost, ShoreWindow, WindowState};
use sf_shore::{
    FramePlan, PlanInput, RimTargets, ShoreFrame, ShorePlanner, ShoreSettings, ShoreSetup, ShoreSurface, Shift, StripFill, Swell, SwellParams,
    encode_readback_frame, readback_bytes, readback_mip, readback_row_bytes, readback_side, readback_total_bytes, swell_for,
    swell_from_sea,
};
use sf_terrain_bevy::{GroundWindow, GroundWindowFrame, TerrainHeightWindows, TerrainHeightsGpu};
use sf_render_order_bevy::{LightItem, SkyIrradiance, light_pairs, view_ambient};
use sf_water_bevy::foam_swash::{FoamLookHandles, WaterFoamLook, ensure_look_images};
use sf_water_bevy::{LocalSwell, OceanSpectrum, WaterLocalSwell};
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use std::collections::HashMap;

use crate::bed::{BedParams, BedPipelines, BedTextures, TerrainBindings, encode_fill_bed, fill_layout, finalize_layout, seed_layout, step_layout};
use crate::gpu::{
    SensePipelines, SolverGpu, SolverPipelines, SurfPipelines, continuity_layout, momentum_layout, prepare_layout, sense_layout, surf_compose_layout,
    surf_damp_layout, surf_faces_layout, surf_flow_reduce_layout, surf_foam_layout, surf_raft_layout, surf_reduce_layout, surf_spread_layout,
};
use crate::sand::{
    SandGpu, SandPipelines, sand_bake_layout, sand_evolve_layout, sand_fill_layout, sand_init_layout, sand_list_layout, sand_scan_layout, sand_seep_layout,
    sand_soak_layout,
};
use crate::window_work::{Built, Grid, Order, WindowWork};
use crate::spray::{
    SprayCamera, SprayComputePipelines, SprayDrawPipelines, SprayGpu, SprayInputs, SprayLandingPipelines, SprayLight, SprayTargets, SprayVeilPipelines,
    copy_layout, drop_layout, landing_layout, shade_layout, shadow_layout, sheet_layout, sim_args_layout, sim_layout, veil_make_layout, veil_shrink_layout,
};

/// The level's shore square: the host inserts this (built by [`sf_shore::ShoreSetup::from_level`]) and the shore
/// runs. `shore-sim.md` decisions 4 and 7: the square, depths, bed and solids come from the level.
#[derive(Resource, Clone, Debug)]
pub struct ShoreSquare(pub Arc<ShoreSetup>);

impl ShoreSquare {
    #[must_use]
    pub fn new(setup: ShoreSetup) -> Self {
        Self(Arc::new(setup))
    }
}

/// The shore square's rim targets (`water-seams.md` J2/J3), built by the host: what water owns the outside of the
/// square at its rim (kind 0 dry, 1 sea, 2 held water). The solver binds them in `continuity`; a new resource (a new
/// `Arc`) is uploaded to the running solver.
#[derive(Resource, Clone, Debug)]
pub struct ShoreRim(pub Arc<RimTargets>);

/// The held water (rivers and lakes) a moving window's rim takes in (`water-seams.md` J2, [`RimTargets::with_held`]),
/// set by the host from the same bodies the water level map holds: `at` gives a world point's held water (level
/// relative to the still sea, m; current in world (x, z), m/s), `cell_m` its own cell. Without it a moved window's
/// rim is its bed's sea or dry land only.
#[derive(Resource, Clone)]
pub struct ShoreHeldWater {
    pub cell_m: f32,
    pub at: Arc<dyn Fn(Vec2) -> Option<(f32, Vec2)> + Send + Sync>,
}

/// A moving window's rim targets on its grid at `frame`: the bed's sea or dry land, and the host's held water.
pub(crate) fn grid_rim(bed: &[f32], frame: &ShoreFrame, cells: u32, size: f32, settings: &ShoreSettings, held: Option<&ShoreHeldWater>) -> RimTargets {
    let rim = RimTargets::from_grid_bed(bed, cells, size, settings.rim, settings.join.river_rim);
    match held {
        // J5-look: the sea's share S over the square from the held rim, for the water level map.
        Some(h) => rim.with_held(frame, bed, h.cell_m, |p| (h.at)(p)).with_river_share(bed, settings.join.reach_widths),
        None => rim,
    }
}

/// The host of a moving shore window (`shore-sim.md` "The window", D3): the coast probe, the shore setup at engage
/// and the entering-strip fill of each move. Insert this instead of [`ShoreSquare`] for a window that follows the
/// eye near a coast; a [`ShoreSquare`] (a level's `shore` line) pins the window and takes precedence.
#[derive(Resource, Clone)]
pub struct ShoreCoast(pub Arc<dyn ShoreHost>);

impl ShoreCoast {
    /// A moving window hosted by `host` (for example [`sf_shore::LevelCoast`]).
    pub fn new(host: impl ShoreHost + 'static) -> Self {
        Self(Arc::new(host))
    }
}

/// The spray's bursts and counters in the main world (`shore-sim.md` S5): the host orders bursts with [`Self::burst`];
/// `counts` is the last readback (`SprayCounts`: next, rings, specks, current).
#[derive(Resource, Default)]
pub struct ShoreSpray {
    pub bursts: Vec<SprayBurst>,
    pub counts: [u32; 4],
    pub reads: u32,
}

impl ShoreSpray {
    /// Orders a burst (`Splashes.add`, `Spray.ts:220`); it is handed to the spray at the next frame.
    pub fn burst(&mut self, b: SprayBurst) {
        self.bursts.push(b);
    }
}

/// The light the spray draws with, in 10 klx (`SprayLight`, `Spray.ts:60-69`), in the shore's local frame. When the
/// host inserts this resource it overrides the lights read from Bevy's directional light and global ambient; without
/// it the plugin reads them and scales lux to 10 klx.
#[derive(Resource, Clone, Copy, Debug)]
pub struct ShoreSprayLight {
    pub sun: Vec3,
    pub illuminance: [f32; 3],
    pub ambient: [f32; 3],
    pub ground: Option<[f32; 3]>,
}

/// Main world → render world for the spray, once per frame.
#[derive(Clone, Debug)]
pub(crate) struct SprayFrameOut {
    pub(crate) dt: f32,
    pub(crate) time: f32,
    pub(crate) eye: [f32; 3],
    pub(crate) forward: [f32; 3],
    pub(crate) wind: [f32; 2],
    pub(crate) domain: f32,
    pub(crate) world_from_local: Mat4,
    pub(crate) light: SprayLightOut,
    pub(crate) bursts: Vec<SprayBurst>,
    pub(crate) counts: [u32; 4],
    /// `shore.spray.amount`.
    pub(crate) amount: f32,
    /// `shore.spray.min_px`.
    pub(crate) min_px: f32,
    /// `shore.spray.phase_rays`, used when the spray's GPU side is first built.
    pub(crate) phase_rays: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SprayLightOut {
    pub(crate) sun: Vec3,
    pub(crate) illuminance: [f32; 3],
    pub(crate) ambient: [f32; 3],
    pub(crate) ground: Option<[f32; 3]>,
}

/// The spray clock (seconds since the runtime started) for `SprayFrame.time`.
#[derive(Resource, Default)]
struct ShoreSprayClock {
    time: f32,
}

/// What the GPU booked for the time step: ledger words 4 (deepest water, m) and 5 (fastest deep flow, m/s), from
/// `Water.ts:221-236`; `reads` counts the completed readbacks.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShoreMeasured {
    pub measured: f32,
    pub fastest: f32,
    pub reads: u32,
}

/// The simulated surface read back from the GPU for the CPU water query (`shore-sim.md` S3c): the last coarse
/// `surface` mip as a CPU field in the square's local frame ([`ShoreSurface`]). `surface` is `None` before the first
/// readback, when the square is off, or right after the readback's texel budget changed; `reads` counts the completed
/// readbacks.
#[derive(Resource, Default, Clone)]
pub struct ShoreLevel {
    pub surface: Option<Arc<ShoreSurface>>,
    pub reads: u32,
}

/// The readback buffer the render world copies the coarse `surface` mip into (S3c).
#[derive(Clone, Debug)]
pub(crate) struct LevelReadbackOut {
    pub(crate) buffer: Handle<ShaderBuffer>,
    pub(crate) mip: u32,
    pub(crate) side: u32,
    pub(crate) row_bytes: u32,
}

/// The readback's GPU buffer, its main-world readback entity and its shape.
#[derive(Clone, Debug)]
struct LevelCore {
    buffer: Handle<ShaderBuffer>,
    entity: Entity,
    texels: u32,
    mip: u32,
    side: u32,
    row_bytes: u32,
}

/// The surf around the listener in eight sectors (`SurfSense.ts:12-57`), from the GPU readback: breaking, swash and
/// foam energies, and the distance-weighted mean distance of the breaking water in metres. Feeds the surf audio.
#[derive(Resource, Clone, Debug, PartialEq, Default)]
pub struct ShoreSectors {
    pub sectors: [sf_audio::surf::SurfSector; 8],
    pub reads: u32,
}

/// `SurfSense.collect` (`SurfSense.ts:48-57`): the 32 fixed-point words of the sum into eight sectors.
pub fn sectors_from_words(words: &[u32; 32], previous: &[sf_audio::surf::SurfSector; 8]) -> [sf_audio::surf::SurfSector; 8] {
    const ONE: f64 = 1_048_576.0;
    const FULL_BREAKING: f64 = 0.08;
    const FULL_SWASH: f64 = 4.0;
    const FULL_FOAM: f64 = 2.8;
    let mut out = *previous;
    for (i, s) in out.iter_mut().enumerate() {
        let b = f64::from(words[i * 4]) / ONE;
        s.breaking = b / FULL_BREAKING;
        s.swash = f64::from(words[i * 4 + 1]) / ONE / FULL_SWASH;
        s.foam = f64::from(words[i * 4 + 2]) / ONE / FULL_FOAM;
        if b > 1e-3 {
            s.distance = (f64::from(words[i * 4 + 3]) / ONE / b) * 16.0;
        }
    }
    out
}

/// Main world → render world, once per frame.
#[derive(Resource, Default)]
pub(crate) struct ShoreFrameOut {
    pub(crate) plan: Option<Arc<FramePlan>>,
    pub(crate) setup: Option<Arc<ShoreSetup>>,
    /// J3: the square's rim targets (`ShoreRim`), uploaded to the solver when they change.
    pub(crate) rim: Option<Arc<RimTargets>>,
    pub(crate) ledger: Handle<ShaderBuffer>,
    /// Warm-up frames (Swash `App.ts:71`): the pinned square's batch at start, or the moving window's
    /// `warmup_per_frame` spread.
    pub(crate) warmup: Option<Arc<Vec<FramePlan>>>,
    pub(crate) spray: Option<Arc<SprayFrameOut>>,
    pub(crate) spray_counts: Handle<ShaderBuffer>,
    /// `SurfSense`'s 128 B sum buffer (`SurfSense.ts:23-24`) and the listener in the shore's local frame.
    pub(crate) sense: Handle<ShaderBuffer>,
    pub(crate) sense_listener: Option<[f32; 2]>,
    /// `shore.sand`: the sand solver on (off = the water on the static bed, no seepage).
    pub(crate) sand: bool,
    /// S3c: the coarse `surface` mip to copy for the CPU water query (`None` without a runtime).
    pub(crate) level: Option<LevelReadbackOut>,
    /// D3: the map input's weight (0 during warm-up, ramps over `shore.window.fade_s`, 1 when live and pinned).
    pub(crate) weight: f32,
    /// D3: the grid's current frame (the moving window's; the pinned square's frame).
    pub(crate) grid_frame: Option<ShoreFrame>,
    /// D3: a grid move to apply on the GPU before this frame's step.
    pub(crate) shift: Option<Shift>,
    /// D3: the entering-strip fill of `shift`.
    pub(crate) strip: Option<Arc<StripFill>>,
    /// D3: counts moves and engagements; the audio `ShoreMap` rebuilds when it changes.
    pub(crate) grid_gen: u64,
    /// F1: the water material's look images (`sf_water_bevy::foam_swash::ensure_look_images`), copied from the solver.
    pub(crate) foam_look: Option<FoamLookHandles>,
}

/// What drives the square's rim this frame (`shore-sim.md` "Sea state at the rim"): Swash's fixed swell, or the open
/// sea's own spectrum (`shore.swell.from_sea`), its wind blended through a running weather transition as the FFT
/// blends its two sea states.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RimDrive {
    Fixed(Swell),
    Sea { sea: sf_shore::SpectrumParams, cascades: sf_shore::Cascades, breaking: f32 },
}

impl RimDrive {
    /// The drive for `settings` with the open sea `ocean` at water time `t` (Swash's swell without one).
    pub(crate) fn of(settings: &ShoreSettings, setup: &ShoreSetup, ocean: Option<&OceanSpectrum>, t: f64) -> Self {
        match ocean {
            Some(o) if settings.from_sea => {
                let mut sea = o.params;
                if let Some(from) = o.from_params() {
                    let w = o.weight(t);
                    sea.wind.speed = from.wind.speed + (sea.wind.speed - from.wind.speed) * w;
                    sea.wind.toward = from.wind.toward.lerp(sea.wind.toward, w).try_normalize().unwrap_or(sea.wind.toward);
                }
                Self::Sea { sea, cascades: o.cascades.clone(), breaking: settings.breaking }
            }
            _ => Self::Fixed(swell_for(settings, &setup.frame, setup.toward)),
        }
    }

    /// A planner for a new square, its components from this drive.
    pub(crate) fn planner(&self, settings: &ShoreSettings, setup: &ShoreSetup) -> ShorePlanner {
        let mut planner = ShorePlanner::new(swell_for(settings, &setup.frame, setup.toward), f64::from(setup.placement.shelf));
        if let Self::Sea { sea, cascades, .. } = self {
            planner.waves = swell_from_sea(settings, &setup.frame, sea, cascades, f64::from(setup.placement.shelf), f64::from(setup.placement.far));
        }
        planner
    }

    /// Hands a changed drive to a running planner: Swash's swell rebuilds, the sea's own keeps each component's phase.
    pub(crate) fn apply(&self, planner: &mut ShorePlanner, settings: &ShoreSettings, setup: &ShoreSetup) {
        match self {
            Self::Fixed(swell) => planner.set_swell(*swell),
            Self::Sea { sea, cascades, .. } => planner.follow_waves(swell_from_sea(
                settings,
                &setup.frame,
                sea,
                cascades,
                f64::from(setup.placement.shelf),
                f64::from(setup.placement.far),
            )),
        }
    }
}

#[derive(Resource)]
pub(crate) struct ShoreRuntime {
    pub(crate) square: Arc<ShoreSetup>,
    planner: ShorePlanner,
    drive: RimDrive,
    ledger: Handle<ShaderBuffer>,
    readback_entity: Entity,
    spray_counts: Handle<ShaderBuffer>,
    spray_readback: Entity,
    sense: Handle<ShaderBuffer>,
    sense_readback: Entity,
    level: LevelCore,
    /// D3: the grid's current frame (the moving window's grid; the setup's frame when pinned).
    pub(crate) grid_frame: ShoreFrame,
    /// D3: the grid's origin in anchored local metres (the swell's anchored frame).
    grid_origin: [f32; 2],
    /// D3: CPU twin of the bed at the current grid (the audio `ShoreMap` rebuilds from it).
    pub(crate) grid_bed: Arc<Vec<f32>>,
    /// The sound's shore map of `grid_bed`, built with it off the frame; `None` for a pinned square (built when first heard).
    pub(crate) heard: Option<sf_audio::surf::ShoreMap>,
    /// D3: bumping counter for moves and engagements.
    pub(crate) grid_gen: u64,
    /// Whether this runtime belongs to a pinned square (a level's `shore` line); a moving window never reuses it.
    pinned: bool,
    /// D3: the moving window's rim targets after a move, rebuilt from the shifted bed; `None` before the first move
    /// (the solver's default rim from the setup's bed) and for a pinned square (its host's `ShoreRim`).
    rim: Option<Arc<RimTargets>>,
    /// S3: the pinned square's warm-up seconds still to simulate (Swash `App.ts:71`), spread at
    /// `shore.window.warmup_per_frame` per frame once its solver has stepped; 0 for the moving window (its own clock).
    warm_left: f64,
}

impl ShoreRuntime {
    /// A runtime for the audio bridge's headless test (no GPU buffers; three spawned entities stand in for the readbacks).
    #[cfg(test)]
    pub(crate) fn for_test(square: Arc<ShoreSetup>, entities: [Entity; 3]) -> Self {
        let mut store = sf_tunables::Tunables::default();
        let settings = ShoreSettings::read(&mut store).expect("registers");
        let drive = RimDrive::Fixed(swell_for(&settings, &square.frame, square.toward));
        let grid_bed = Arc::new(square.bed.clone());
        let grid_frame = square.frame;
        Self {
            planner: drive.planner(&settings, &square),
            drive,
            square,
            ledger: Handle::default(),
            readback_entity: entities[0],
            spray_counts: Handle::default(),
            spray_readback: entities[1],
            sense: Handle::default(),
            sense_readback: entities[2],
            level: LevelCore { buffer: Handle::default(), entity: Entity::PLACEHOLDER, texels: 0, mip: 0, side: 0, row_bytes: 0 },
            grid_frame,
            grid_origin: [0.0, 0.0],
            grid_bed,
            heard: None,
            grid_gen: 1,
            pinned: true,
            rim: None,
            warm_left: 0.0,
        }
    }
}

/// The floating origin's offset in world metres (`WaterFrame::origin_cell` x `GRID_CELL`): render space + this =
/// world space, as `sf_water_bevy`'s level map follows the eye (S5). Zero without a water frame.
pub(crate) fn origin_offset(frame: Option<&sf_water_bevy::WaterFrame>) -> Vec3 {
    frame.map_or(Vec3::ZERO, |f| {
        let o = f.origin_cell.as_dvec3() * f64::from(sf_coords::GRID_CELL);
        #[allow(clippy::cast_possible_truncation)] // world metres of a level fit f32, as every shore frame does
        Vec3::new(o.x as f32, o.y as f32, o.z as f32)
    })
}

/// D3: the moving window's state machine while its host ([`ShoreCoast`]) is present.
#[derive(Resource, Default)]
pub(crate) struct ShoreWindowState {
    window: Option<ShoreWindow>,
    /// The window's CPU work under way, off the frame.
    pub(crate) work: WindowWork,
    /// Main-world grid moves since start, and the slowest one's CPU time (host strip fill, bed shift, rim rebuild,
    /// shore map), ms, off the frame unless `shore.window.background` is off: logged when a move beats it.
    pub(crate) moves: u32,
    pub(crate) slowest_move_ms: f32,
}

#[derive(Resource, Default)]
struct ShoreRenderFrame {
    plan: Option<Arc<FramePlan>>,
    setup: Option<Arc<ShoreSetup>>,
    /// J3: the square's rim targets, uploaded to the solver when they change.
    rim: Option<Arc<RimTargets>>,
    ledger: Handle<ShaderBuffer>,
    spray: Option<Arc<SprayFrameOut>>,
    spray_counts: Handle<ShaderBuffer>,
    sense: Handle<ShaderBuffer>,
    sense_listener: Option<[f32; 2]>,
    sand: bool,
    level: Option<LevelReadbackOut>,
    /// C2: the terrain's clipmap handles and height windows, for `fill_bed` from the terrain's base height.
    terrain: Option<TerrainHeightsGpu>,
    terrain_windows: Option<TerrainHeightWindows>,
    /// D3: the window's map weight, the grid's current frame and the move to apply before this frame's step.
    weight: f32,
    grid_frame: Option<ShoreFrame>,
    shift: Option<Shift>,
    strip: Option<Arc<StripFill>>,
    /// C3: the terrain's ground window textures (`sf_terrain_bevy::GroundWindow`), written by the publish pass;
    /// `None` without a terrain (the publish pass is skipped).
    ground_delta: Option<Handle<Image>>,
    ground_wet: Option<Handle<Image>>,
    /// F1: the water material's look images (the solver's foam, drift, slope and rollers are copied into them).
    foam_look: Option<FoamLookHandles>,
}

#[derive(Resource)]
struct ShoreShader(Handle<Shader>);

#[derive(Resource)]
struct ShoreSurfShader(Handle<Shader>);

/// B1: the flow mip reduction shader (`shore_surf_flow_reduce.wesl`).
#[derive(Resource)]
struct ShoreSurfFlowShader(Handle<Shader>);

#[derive(Resource)]
struct ShoreSenseShader(Handle<Shader>);

#[derive(Resource)]
struct ShoreGroundWindowShader(Handle<Shader>);

#[derive(Resource)]
struct ShoreSprayShaders {
    sim: Handle<Shader>,
    veil: Handle<Shader>,
    landing: Handle<Shader>,
    drops: Handle<Shader>,
    copy: Handle<Shader>,
}

#[derive(Resource)]
struct ShoreSandShaders {
    ground: Handle<Shader>,
    grid: Handle<Shader>,
}

/// C2: the `fill_bed` shaders (`shore_bed_*.wesl`).
#[derive(Resource)]
struct ShoreBedShaders {
    fill: Handle<Shader>,
    seed: Handle<Shader>,
    step: Handle<Shader>,
    finalize: Handle<Shader>,
}

/// D3: the window's copy-shift strip fill shaders (`shore_window_*.wesl`).
#[derive(Resource)]
struct ShoreWindowShaders {
    water: Handle<Shader>,
    clear: Handle<Shader>,
    sand: Handle<Shader>,
    bake: Handle<Shader>,
    ground: Handle<Shader>,
}

/// What the render world's solve has done for the current square, shared with the main world (S1, G1): the address
/// of the [`ShoreSetup`] whose solver has stepped, and of the one whose sand has been published to the ground window
/// (0: none). The window's outputs (the water level map, the foam look, the ground window) stay at weight 0 until
/// then, so a square that has not run yet never draws its blank textures.
#[derive(Resource, Clone, Default)]
pub(crate) struct ShoreProgress(Arc<ShoreProgressShared>);

#[derive(Default)]
pub(crate) struct ShoreProgressShared {
    stepped: AtomicUsize,
    ground: AtomicUsize,
}

impl ShoreProgress {
    fn key(setup: &Arc<ShoreSetup>) -> usize {
        Arc::as_ptr(setup) as usize
    }

    /// Whether the solver of `setup` has stepped at least once.
    pub(crate) fn stepped(&self, setup: &Arc<ShoreSetup>) -> bool {
        self.0.stepped.load(Ordering::Acquire) == Self::key(setup)
    }

    /// Whether the sand of `setup` has been published to the ground window at least once.
    pub(crate) fn ground(&self, setup: &Arc<ShoreSetup>) -> bool {
        self.0.ground.load(Ordering::Acquire) == Self::key(setup)
    }

    pub(crate) fn set_stepped(&self, setup: Option<&Arc<ShoreSetup>>) {
        self.0.stepped.store(setup.map_or(0, Self::key), Ordering::Release);
    }

    fn set_ground(&self, setup: Option<&Arc<ShoreSetup>>) {
        self.0.ground.store(setup.map_or(0, Self::key), Ordering::Release);
    }
}

#[derive(Resource, Default)]
#[allow(clippy::struct_excessive_bools)]
struct ShoreRenderGpu {
    solver: Option<SolverGpu>,
    /// The setup the current solver's textures were built for; a new or removed square frees them.
    solver_setup: Option<Arc<ShoreSetup>>,
    /// J3: the rim targets last uploaded to the solver.
    solver_rim: Option<Arc<RimTargets>>,
    /// Warm-up frames waiting to run before the first drawn frame (Swash `WARM_UP`, `App.ts:71`).
    warmup: Vec<FramePlan>,
    pipelines: Option<ShorePipelines>,
    /// The surf passes per (FRONT_BLOCK, RAFT_BLOCK) shader-def pair (decision 8: one pipeline per value).
    surf_pipelines: HashMap<(u32, u32), ShoreSurfPipelines>,
    /// The spray (Swash `render/spray/*`, S5): particle pool, landing map, phase table and veil.
    spray: Option<SprayGpu>,
    spray_pipes: Option<SprayPipeIds>,
    spray_landing: Option<SprayLandingIds>,
    spray_draw: HashMap<TextureFormat, SprayDrawIds>,
    sense_pipes: Option<SensePipeIds>,
    /// The sand solver (`shore_sim`, S4a): its textures, buffers and pipelines.
    sand: Option<SandGpu>,
    sand_pipes: Option<SandPipeIds>,
    /// The sand solver's reset (`SandNext.ts:146`) runs before its first step after creation or after `shore.sand`
    /// was off.
    sand_reset: bool,
    /// The solver views the water level map input reads (M3), built with the solver and shared through `extract`.
    map_views: Option<Arc<crate::level_map::ShoreMapViews>>,
    /// C2: the fill's sand-grid textures (`scene_height`, jump flood), created with the square.
    bed_tex: Option<BedTextures>,
    bed_pipes: Option<BedPipeIds>,
    /// `fill_bed` has not run for this solver yet (runs once the terrain's heights cover the window).
    bed_fill_pending: bool,
    /// D3: the window's strip fill pipelines, layouts and scratch twins (created with the solver).
    window_pipes: Option<WindowPipeIds>,
    strip_layouts: Option<crate::window::StripLayouts>,
    strip_scratch: Option<crate::window::ShiftScratch>,
    /// D3: a move whose pipelines were not ready yet; applied at the start of the next frame's solve.
    pending_shift: Option<(Shift, Arc<StripFill>)>,
    /// D3: the solve applied a grid move this frame (spray clears its landing map and eye memory).
    frame_moved: bool,
    /// C3: the ground window publish pass (`shore_ground_window.wesl`) and its raw bind group layout.
    ground_pipe: Option<CachedRenderPipelineId>,
    ground_layout: Option<wgpu::BindGroupLayout>,
    /// D3: count of applied grid moves (tests).
    #[cfg(test)]
    shift_count: u32,
    /// What the square's first step ran with: (sand on, surf passes on) (tests).
    #[cfg(test)]
    first_step: Option<(bool, bool)>,
    /// Warm-up frames the solve has encoded for the current square, and the most in one frame (tests, S3).
    #[cfg(test)]
    warmup_ran: (usize, usize),
    sand_was_on: bool,
    first_frame: bool,
    /// The current solver has stepped (S1: logged once when it starts and when it stops).
    stepped: bool,
    failed_feature: bool,
}

/// D3: the window strip fill pipelines' cached ids.
#[derive(Clone, Copy)]
struct WindowPipeIds {
    reset: CachedComputePipelineId,
    drift: CachedComputePipelineId,
    clear: CachedComputePipelineId,
    sand_init: CachedComputePipelineId,
    sand_bake: CachedComputePipelineId,
    sand_fill: CachedComputePipelineId,
}

#[derive(Clone, Copy)]
struct SandPipeIds {
    bake: CachedComputePipelineId,
    fill: CachedComputePipelineId,
    soak: CachedComputePipelineId,
    seep: CachedComputePipelineId,
    init: CachedComputePipelineId,
    scan: CachedComputePipelineId,
    list: CachedComputePipelineId,
    evolve: CachedComputePipelineId,
}

#[derive(Clone, Copy)]
struct BedPipeIds {
    fill_water: CachedComputePipelineId,
    fill_scene: CachedComputePipelineId,
    seed: CachedComputePipelineId,
    step: CachedComputePipelineId,
    finalize: CachedComputePipelineId,
}

#[derive(Clone, Copy)]
struct SensePipeIds {
    clear: CachedComputePipelineId,
    sense: CachedComputePipelineId,
}

#[derive(Clone, Copy)]
struct SprayPipeIds {
    begin: CachedComputePipelineId,
    move_: CachedComputePipelineId,
    emit: CachedComputePipelineId,
    surf: CachedComputePipelineId,
    finish: CachedComputePipelineId,
    veil_make: CachedComputePipelineId,
    veil_shrink: CachedComputePipelineId,
}

#[derive(Clone, Copy)]
struct SprayLandingIds {
    ring: CachedRenderPipelineId,
    speck: CachedRenderPipelineId,
}

#[derive(Clone, Copy)]
struct SprayDrawIds {
    copy: CachedRenderPipelineId,
    drop: CachedRenderPipelineId,
    sheet: CachedRenderPipelineId,
    shade: CachedRenderPipelineId,
    shadow: CachedRenderPipelineId,
}

#[derive(Clone, Copy)]
struct ShorePipelines {
    prepare: CachedComputePipelineId,
    momentum: CachedComputePipelineId,
    continuity: CachedComputePipelineId,
}

#[derive(Clone, Copy)]
struct ShoreSurfPipelines {
    damp: CachedComputePipelineId,
    compose: CachedComputePipelineId,
    spread: CachedComputePipelineId,
    faces: CachedComputePipelineId,
    foam: CachedComputePipelineId,
    raft: CachedComputePipelineId,
    reduce: CachedComputePipelineId,
    /// B1: the flow mip reduction.
    reduce_flow: CachedComputePipelineId,
}

/// Adds the shore solver: tunables, the shaders and embedded assets, the main-world planner, and the render world's
/// pipelines and pass. The host adds it only when a level has a shore (`shore-sim.md` "S1b design").
pub struct ShorePlugin;

impl Plugin for ShorePlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "shaders/shore_common.wesl");
        load_shader_library!(app, "shaders/shore_sea.wesl");
        load_shader_library!(app, "shaders/shore_noise.wesl");
        load_shader_library!(app, "shaders/shore_foam_drift.wesl");
        load_shader_library!(app, "shaders/shore_spray_common.wesl");
        load_shader_library!(app, "shaders/shore_spray_light.wesl");
        load_shader_library!(app, "shaders/shore_spray_landing_sample.wesl");
        load_shader_library!(app, "shaders/shore_sand_common.wesl");
        embedded_asset!(app, "shaders/shore_water.wesl");
        embedded_asset!(app, "shaders/shore_surf.wesl");
        embedded_asset!(app, "shaders/shore_surf_flow_reduce.wesl");
        embedded_asset!(app, "shaders/shore_spray_sim.wesl");
        embedded_asset!(app, "shaders/shore_spray_drops.wesl");
        embedded_asset!(app, "shaders/shore_spray_copy.wesl");
        embedded_asset!(app, "shaders/shore_spray_landing.wesl");
        embedded_asset!(app, "shaders/shore_spray_veil.wesl");
        embedded_asset!(app, "shaders/shore_sense.wesl");
        embedded_asset!(app, "shaders/shore_sand_ground.wesl");
        embedded_asset!(app, "shaders/shore_sand_grid.wesl");
        embedded_asset!(app, "shaders/shore_level_map.wesl");
        embedded_asset!(app, "shaders/shore_bed_fill.wesl");
        embedded_asset!(app, "shaders/shore_bed_seed.wesl");
        embedded_asset!(app, "shaders/shore_bed_step.wesl");
        embedded_asset!(app, "shaders/shore_bed_finalize.wesl");
        embedded_asset!(app, "shaders/shore_window_water.wesl");
        embedded_asset!(app, "shaders/shore_window_clear.wesl");
        embedded_asset!(app, "shaders/shore_window_sand.wesl");
        embedded_asset!(app, "shaders/shore_window_bake.wesl");
        embedded_asset!(app, "shaders/shore_window_ground.wesl");
        embedded_asset!(app, "shaders/shore_ground_window.wesl");
        app.register_tunables(sf_shore::TUNABLES);
        app.init_asset::<ShaderBuffer>()
            .init_resource::<ShoreMeasured>()
            .init_resource::<ShoreSpray>()
            .init_resource::<ShoreSprayClock>()
            .init_resource::<ShoreSectors>()
            .init_resource::<ShoreLevel>()
            .init_resource::<ShoreFrameOut>()
            .init_resource::<ShoreWindowState>()
            .init_resource::<ShoreProgress>()
            .add_observer(on_ledger)
            .add_observer(on_spray_counts)
            .add_observer(on_sense)
            .add_observer(on_level)
            .add_systems(Update, (drive_shore, drive_spray.after(drive_shore), crate::audio::drive_shore_audio.after(drive_spray)));
        let shader = load_embedded_asset!(app, "shaders/shore_water.wesl");
        let surf_shader = load_embedded_asset!(app, "shaders/shore_surf.wesl");
        let surf_flow_shader = load_embedded_asset!(app, "shaders/shore_surf_flow_reduce.wesl");
        let sense_shader = load_embedded_asset!(app, "shaders/shore_sense.wesl");
        let spray_shaders = ShoreSprayShaders {
            sim: load_embedded_asset!(app, "shaders/shore_spray_sim.wesl"),
            veil: load_embedded_asset!(app, "shaders/shore_spray_veil.wesl"),
            landing: load_embedded_asset!(app, "shaders/shore_spray_landing.wesl"),
            drops: load_embedded_asset!(app, "shaders/shore_spray_drops.wesl"),
            copy: load_embedded_asset!(app, "shaders/shore_spray_copy.wesl"),
        };
        let sand_shaders = ShoreSandShaders {
            ground: load_embedded_asset!(app, "shaders/shore_sand_ground.wesl"),
            grid: load_embedded_asset!(app, "shaders/shore_sand_grid.wesl"),
        };
        let level_map_shader = load_embedded_asset!(app, "shaders/shore_level_map.wesl");
        let bed_shaders = ShoreBedShaders {
            fill: load_embedded_asset!(app, "shaders/shore_bed_fill.wesl"),
            seed: load_embedded_asset!(app, "shaders/shore_bed_seed.wesl"),
            step: load_embedded_asset!(app, "shaders/shore_bed_step.wesl"),
            finalize: load_embedded_asset!(app, "shaders/shore_bed_finalize.wesl"),
        };
        let window_shaders = ShoreWindowShaders {
            water: load_embedded_asset!(app, "shaders/shore_window_water.wesl"),
            clear: load_embedded_asset!(app, "shaders/shore_window_clear.wesl"),
            sand: load_embedded_asset!(app, "shaders/shore_window_sand.wesl"),
            bake: load_embedded_asset!(app, "shaders/shore_window_bake.wesl"),
            ground: load_embedded_asset!(app, "shaders/shore_window_ground.wesl"),
        };
        let ground_window_shader = load_embedded_asset!(app, "shaders/shore_ground_window.wesl");
        let progress = app.world().resource::<ShoreProgress>().clone();
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .insert_resource(progress)
            .insert_resource(ShoreShader(shader))
            .insert_resource(ShoreSurfShader(surf_shader))
            .insert_resource(ShoreSurfFlowShader(surf_flow_shader))
            .insert_resource(ShoreSenseShader(sense_shader))
            .insert_resource(ShoreGroundWindowShader(ground_window_shader))
            .insert_resource(spray_shaders)
            .insert_resource(sand_shaders)
            .insert_resource(bed_shaders)
            .insert_resource(window_shaders)
            .init_resource::<ShoreRenderFrame>()
            .init_resource::<ShoreRenderGpu>()
            .add_systems(ExtractSchedule, extract)
            .add_systems(Render, (queue_pipelines, queue_spray).in_set(RenderSystems::Queue))
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups))
            .add_systems(RenderGraph, solve.after(RenderGraphSystems::Begin).before(RenderGraphSystems::Render))
            .add_systems(RenderGraph, spray_step.after(solve).before(RenderGraphSystems::Render))
            .add_systems(Core3d, spray_draw.after(main_transparent_pass_3d).before(Core3dSystems::EarlyPostProcess));
        crate::level_map::register(app, level_map_shader);
    }
}

/// A fresh readback buffer and entity for the coarse `surface` mip at `texels` per side (S3c).
fn make_level_readback(commands: &mut Commands, assets: &mut Assets<ShaderBuffer>, setup: &ShoreSetup, texels: u32) -> LevelCore {
    let mip = readback_mip(setup.cells, texels);
    let side = readback_side(setup.cells, mip);
    let row_bytes = readback_row_bytes(side);
    let buffer = assets.add(ShaderBuffer::with_size(readback_total_bytes(side), RenderAssetUsages::default()));
    let entity = commands.spawn(Readback::buffer(buffer.clone())).id();
    LevelCore { buffer, entity, texels, mip, side, row_bytes }
}

/// Clears the per-frame outputs when no shore is running.
fn clear_frame_out(out: &mut ShoreFrameOut) {
    out.plan = None;
    out.setup = None;
    out.rim = None;
    out.ledger = Handle::default();
    out.spray_counts = Handle::default();
    out.sense = Handle::default();
    out.sense_listener = None;
    out.level = None;
    out.warmup = None;
    out.spray = None;
    out.sand = false;
    out.foam_look = None;
    out.weight = 0.0;
    out.grid_frame = None;
    out.shift = None;
    out.strip = None;
    out.grid_gen = 0;
}

/// C3/C4: publishes the ground window's frame (world XZ; the terrain converts to render space), fade and sand env
/// (sea level, film time) to `sf_terrain_bevy::GroundWindow`; `None` or fade 0 draws no layer 3.
fn set_ground_window(ground: &mut Option<ResMut<GroundWindow>>, frame: Option<ShoreFrame>, fade: f32, sea_level: f32, time: f32) {
    let Some(g) = ground.as_deref_mut() else { return };
    g.frame = frame.map(|f| GroundWindowFrame { at: f.at, size: f.size, ex: f.ex, ez: f.ez });
    g.fade = fade.clamp(0.0, 1.0);
    g.sea_level = sea_level;
    g.time = time;
}

/// Frees a runtime's readback entities and removes its resource.
fn despawn_runtime(commands: &mut Commands, old: &ShoreRuntime) {
    commands.entity(old.readback_entity).despawn();
    commands.entity(old.spray_readback).despawn();
    commands.entity(old.sense_readback).despawn();
    commands.entity(old.level.entity).despawn();
    commands.remove_resource::<ShoreRuntime>();
}

/// The open sea [`drive_shore`] reads: the water's clock and origin, the spectrum, how the square's swell joins it.
type SeaParams<'w> = (Option<Res<'w, sf_water_bevy::WaterFrame>>, Option<Res<'w, OceanSpectrum>>, Option<Res<'w, sf_water_bevy::sea_join::SeaJoinSettings>>);

/// `drive_shore`'s foam look images and the solver's progress (one tuple: Bevy's system parameter limit).
type LookParams<'w> = (Option<ResMut<'w, sf_water_bevy::WaterImages>>, Option<ResMut<'w, Assets<Image>>>, Option<Res<'w, ShoreProgress>>);

/// Owns the main-world runtime: creates it when [`ShoreSquare`] (a pinned level shore) or a moving window hosted by
/// [`ShoreCoast`] engages, rebuilds it when the square is replaced, follows the eye by grid moves and frees it when
/// the window releases or the square is removed. Plans each frame while it runs.
#[allow(clippy::too_many_arguments, clippy::too_many_lines, clippy::cast_possible_truncation)]
pub(crate) fn drive_shore(
    mut commands: Commands,
    square: Option<Res<ShoreSquare>>,
    coast: Option<Res<ShoreCoast>>,
    (rim, held): (Option<Res<ShoreRim>>, Option<Res<ShoreHeldWater>>),
    mut window_state: ResMut<ShoreWindowState>,
    cameras: Query<(&GlobalTransform, &Camera), sf_view_bevy::GameView>,
    runtime: Option<ResMut<ShoreRuntime>>,
    mut tunables: ResMut<Tunables>,
    mut assets: ResMut<Assets<ShaderBuffer>>,
    time: Res<Time>,
    measured: Res<ShoreMeasured>,
    mut level: ResMut<ShoreLevel>,
    mut out: ResMut<ShoreFrameOut>,
    ground_window: Option<ResMut<GroundWindow>>,
    (mut water_images, mut image_assets, progress): LookParams<'_>,
    (water_frame, ocean, join): SeaParams<'_>,
) {
    let even = join.is_some_and(|j| j.even);
    let water_time = water_frame.as_deref().map_or(0.0, |f| f.time);
    // S5: the camera's render-space position plus the floating origin is the world position every frame uses.
    let origin_w = origin_offset(water_frame.as_deref());
    // S1, G1: the window's looks show once the render world has stepped its solver (and published its sand).
    let stepped = |setup: &Arc<ShoreSetup>| progress.as_ref().is_some_and(|p| p.stepped(setup));
    let ground_ready = |setup: &Arc<ShoreSetup>| progress.as_ref().is_some_and(|p| p.ground(setup));
    // C3: layer 3's window frame and fade; cleared before the early returns below, set by the running path.
    let mut ground_window = ground_window;
    out.warmup = None;
    out.shift = None;
    out.strip = None;
    out.foam_look = None;
    if square.is_none() && coast.is_none() {
        if let Some(old) = runtime {
            despawn_runtime(&mut commands, &old);
        }
        level.surface = None;
        clear_frame_out(&mut out);
        set_ground_window(&mut ground_window, None, 0.0, 0.0, time.elapsed_secs());
        commands.remove_resource::<WaterLocalSwell>();
        commands.remove_resource::<WaterFoamLook>();
        return;
    }
    if square.is_some() {
        window_state.window = None;
        window_state.work.drop_it();
    }
    let Ok(settings) = ShoreSettings::read(&mut tunables.0) else {
        set_ground_window(&mut ground_window, None, 0.0, 0.0, time.elapsed_secs());
        return;
    };
    let mut owned: Option<ShoreRuntime> = None;
    let mut runtime = runtime;
    let mut local_swell_out: Option<WaterLocalSwell> = None;
    let mut foam_look_out: Option<WaterFoamLook> = None;
    if let Some(square) = square {
        // The pinned square (a level's `shore` line): fixed frame, live at once, Swash's batch warm-up behind the
        // loading screen. Unchanged since S1b apart from the D3 output fields.
        let same = runtime.as_ref().is_some_and(|rt| Arc::ptr_eq(&rt.square, &square.0));
        {
            let rt: &mut ShoreRuntime = if same {
                runtime.as_mut().expect("same checked")
            } else {
                if let Some(old) = runtime.take() {
                    despawn_runtime(&mut commands, &old);
                }
                let setup = square.0.clone();
                let drive = RimDrive::of(&settings, &setup, ocean.as_deref(), water_time);
                let planner = drive.planner(&settings, &setup);
                let ledger = assets.add(ShaderBuffer::with_size(32, RenderAssetUsages::default()));
                let readback_entity = commands.spawn(Readback::buffer(ledger.clone())).id();
                let spray_counts = assets.add(ShaderBuffer::with_size(16, RenderAssetUsages::default()));
                let spray_readback = commands.spawn(Readback::buffer(spray_counts.clone())).id();
                let sense = assets.add(ShaderBuffer::with_size(128, RenderAssetUsages::default()));
                let sense_readback = commands.spawn(Readback::buffer(sense.clone())).id();
                let level_core = make_level_readback(&mut commands, &mut assets, &setup, settings.readback_texels);
                level.surface = None;
                let grid_bed = Arc::new(setup.bed.clone());
                let grid_frame = setup.frame;
                owned = Some(ShoreRuntime {
                    square: setup,
                    planner,
                    drive,
                    ledger,
                    readback_entity,
                    spray_counts,
                    spray_readback,
                    sense,
                    sense_readback,
                    level: level_core,
                    grid_frame,
                    grid_origin: [0.0, 0.0],
                    grid_bed,
                    heard: None,
                    grid_gen: 1,
                    pinned: true,
                    rim: None,
                    // Swash `App.ts:71`: warm-up seconds simulated before the square shows (S3).
                    warm_left: f64::from(settings.warmup),
                });
                owned.as_mut().expect("just set")
            };
            // `shore.readback_texels` resizes the readback buffer when it changes (the old surface is dropped until the
            // new one arrives).
            if rt.level.texels != settings.readback_texels {
                commands.entity(rt.level.entity).despawn();
                assets.remove(rt.level.buffer.id());
                rt.level = make_level_readback(&mut commands, &mut assets, &rt.square, settings.readback_texels);
                level.surface = None;
            }
            let drive = RimDrive::of(&settings, &rt.square, ocean.as_deref(), water_time);
            if drive != rt.drive {
                drive.apply(&mut rt.planner, &settings, &rt.square);
                rt.drive = drive;
            }
            rt.planner.measured = f64::from(measured.measured);
            rt.planner.fastest = f64::from(measured.fastest);
            let setup = rt.square.clone();
            // S3: Swash simulates `shore.warmup` seconds behind its loading screen (`App.ts:71`); here they run in
            // `shore.window.warmup_per_frame` chunks (Swash's 2 s `World.advance` chunks, `App.ts:211,224`) once the
            // square's solver has stepped (its pipelines are compiled, so each frame's GPU work stays one chunk), while
            // the map shows the open sea (weight 0). The render world runs each chunk the frame it is extracted.
            let warming = rt.warm_left > 0.0;
            if warming && stepped(&setup) {
                let chunk = rt.warm_left.min(f64::from(settings.window.warmup_per_frame.max(1.0 / 60.0)));
                // tunables: const (Swash `World.advance` steps at 1/60 s, `App.ts:224`)
                let n = ((chunk * 60.0).round() as u32).clamp(1, 360);
                let dt = chunk / f64::from(n);
                let plans: Vec<FramePlan> = (0..n)
                    .map(|_| {
                        rt.planner.plan(&PlanInput {
                            frame_dt: dt,
                            shape: setup.shape(),
                            sea_level: 0.0,
                            cells: setup.cells,
                            dx: setup.dx,
                            grid_origin: [0.0, 0.0],
                            settings: &settings,
                        })
                    })
                    .collect();
                out.warmup = Some(Arc::new(plans));
                rt.warm_left -= chunk;
                if rt.warm_left <= 1e-9 {
                    rt.warm_left = 0.0;
                    info!("shore: warm-up done ({:.1} s simulated)", settings.warmup);
                }
            }
            // Hold time, the swell ramp and the drift clock until the first ledger readback lands (Swash starts its
            // 6 s ramp once the solver runs; `World.ts:35`, `App.ts:71`) and while the warm-up runs.
            let frame_dt = if measured.reads > 0 && !warming { time.delta_secs_f64() } else { 0.0 };
            let plan = rt.planner.plan(&PlanInput {
                frame_dt,
                shape: setup.shape(),
                sea_level: 0.0,
                cells: setup.cells,
                dx: setup.dx,
                grid_origin: [0.0, 0.0],
                settings: &settings,
            });
            // S3b: the swell around the square, in the world's frame, for the ocean material and the CPU water query
            // (`sf_water::local_swell::sea_at`). The phases are the last substep's; the step is the frame's own
            // (capped), which the motion vectors turn back to the previous frame.
            let pack = plan.swells.last().copied().unwrap_or_else(|| {
                let state = rt.planner.waves.pack(rt.planner.time, rt.planner.swell_gain);
                SwellParams::new(&state, setup.shape())
            });
            let dt = frame_dt.min(f64::from(settings.frame_dt_max)).max(0.0) as f32;
            local_swell_out = Some(WaterLocalSwell {
                swell: LocalSwell {
                    at: setup.frame.at,
                    ex: setup.frame.ex,
                    ez: setup.frame.ez,
                    domain: pack.world[0],
                    shelf: pack.world[1],
                    far: pack.world[2],
                    reach: pack.world[3],
                    wave: pack.wave,
                    amp: pack.amp,
                    heading: pack.heading,
                    even,
                },
                dt,
            });
            out.plan = Some(Arc::new(plan));
            out.setup = Some(setup.clone());
            out.rim = rim.as_ref().map(|r| r.0.clone());
            out.ledger = rt.ledger.clone();
            out.spray_counts = rt.spray_counts.clone();
            out.sense = rt.sense.clone();
            out.level =
                Some(LevelReadbackOut { buffer: rt.level.buffer.clone(), mip: rt.level.mip, side: rt.level.side, row_bytes: rt.level.row_bytes });
            out.sand = settings.sand.enabled;
            // S3: the open sea until the warm-up has run (the chunk extracted this frame runs before the map reads).
            out.weight = if warming && rt.warm_left > 0.0 { 0.0 } else { 1.0 };
            out.grid_frame = Some(setup.frame);
            out.grid_gen = rt.grid_gen;
            let drift_mix = out.plan.as_ref().map_or(0.0, |p| p.drift.mix);
            if let (Some(wi), Some(assets)) = (water_images.as_deref_mut(), image_assets.as_deref_mut()) {
                let blocks = setup.cells.div_ceil(if setup.cells >= 1536 { 8 } else { 4 });
                out.foam_look = Some(ensure_look_images(setup.cells, blocks, assets, wi));
            }
            foam_look_out = Some(WaterFoamLook {
                at: setup.frame.at,
                ex: setup.frame.ex,
                ez: setup.frame.ez,
                size: setup.frame.size,
                cells: setup.cells as f32,
                // The map's weight (0 during the warm-up, as the map input's fade): the J5 join cuts the rivers'
                // meshes where the map draws them.
                fade: if stepped(&setup) { out.weight } else { 0.0 },
                drift_mix,
            });
            set_ground_window(
                &mut ground_window,
                Some(setup.frame),
                if settings.sand.enabled && ground_ready(&setup) { 1.0 } else { 0.0 },
                setup.sea_level,
                time.elapsed_secs(),
            );
        }
    } else if let Some(coast) = coast {
        // The moving window (D3): engages near a coast, warms up with weight 0 spread over frames, fades in, follows
        // the eye by whole shift quanta and fades out and frees itself away from the coast.
        let host: &dyn ShoreHost = coast.0.as_ref();
        // A pinned square's runtime (the level switched to following) is never reused by the moving window.
        if runtime.as_ref().is_some_and(|rt| rt.pinned)
            && let Some(old) = runtime.take()
        {
            despawn_runtime(&mut commands, &old);
            level.surface = None;
        }
        let eye = cameras.iter().find(|(_, c)| c.is_active).map(|(t, _)| {
            let p = t.translation() + origin_w;
            Vec2::new(p.x, p.z)
        });
        let want = ShoreWindow::new(&settings, settings.cells);
        // A size, cell count or warm-up change rebuilds the window, engaged or not (`shore.cells` is live): the
        // runtime goes with it and the window engages again at the new size.
        let stale = window_state.window.as_ref().is_some_and(|w| {
            w.cells() != want.cells() || (w.size() - want.size()).abs() > 1e-6 || (w.warmup_total() - want.warmup_total()).abs() > 1e-6
        });
        if stale && let Some(old) = runtime.take() {
            despawn_runtime(&mut commands, &old);
            level.surface = None;
        }
        if stale || window_state.window.is_none() {
            window_state.window = Some(want);
            window_state.work.drop_it();
        }
        let ws = &mut *window_state;
        let (win, work, move_log) = (ws.window.as_mut().expect("set above"), &mut ws.work, (&mut ws.moves, &mut ws.slowest_move_ms));
        let before_warm = win.warmup_done();
        // S3: no warm-up seconds before the solver steps (its pipelines compile), so none pile up for one frame.
        // Nor while the engaged grid's setup is still being built.
        win.hold_warmup((runtime.is_none() && work.busy()) || (progress.is_some() && runtime.as_ref().is_some_and(|rt| !stepped(&rt.square))));
        if let Some(eye) = eye {
            let dt = time.delta_secs().max(0.0);
            win.update(eye, dt, host.coast());
        }
        let Some(wframe) = win.frame() else {
            work.drop_it();
            if let Some(old) = runtime {
                despawn_runtime(&mut commands, &old);
            }
            level.surface = None;
            clear_frame_out(&mut out);
            set_ground_window(&mut ground_window, None, 0.0, 0.0, time.elapsed_secs());
            commands.remove_resource::<WaterLocalSwell>();
            commands.remove_resource::<WaterFoamLook>();
            return;
        };
        let (size, dx, cells) = (win.size(), win.dx(), win.cells());
        let mut grid_frame = wframe.shore_frame(size, dx);
        let order = |frame, from| Order { host: Arc::clone(&coast.0), frame, cells, settings, held: held.as_deref().cloned(), from };
        let mut done = work.take(&coast.0);
        if runtime.is_none() {
            if done.is_none() && !work.busy() {
                done = work.start(order(grid_frame, None));
            }
            let Some(Grid { bed, rim, heard, what: Built::Engaged(setup), .. }) = done.take() else {
                clear_frame_out(&mut out);
                set_ground_window(&mut ground_window, None, 0.0, 0.0, time.elapsed_secs());
                commands.remove_resource::<WaterLocalSwell>();
                commands.remove_resource::<WaterFoamLook>();
                return;
            };
            let drive = RimDrive::of(&settings, &setup, ocean.as_deref(), water_time);
            let planner = drive.planner(&settings, &setup);
            let ledger = assets.add(ShaderBuffer::with_size(32, RenderAssetUsages::default()));
            let readback_entity = commands.spawn(Readback::buffer(ledger.clone())).id();
            let spray_counts = assets.add(ShaderBuffer::with_size(16, RenderAssetUsages::default()));
            let spray_readback = commands.spawn(Readback::buffer(spray_counts.clone())).id();
            let sense = assets.add(ShaderBuffer::with_size(128, RenderAssetUsages::default()));
            let sense_readback = commands.spawn(Readback::buffer(sense.clone())).id();
            let level_core = make_level_readback(&mut commands, &mut assets, &setup, settings.readback_texels);
            level.surface = None;
            owned = Some(ShoreRuntime {
                square: setup,
                planner,
                drive,
                ledger,
                readback_entity,
                spray_counts,
                spray_readback,
                sense,
                sense_readback,
                level: level_core,
                grid_frame,
                grid_origin: [0.0, 0.0],
                grid_bed: bed,
                heard: Some(heard),
                grid_gen: 1,
                pinned: false,
                rim,
                warm_left: 0.0,
            });
            out.warmup = None;
        }
        let rt: &mut ShoreRuntime = if let Some(r) = runtime.as_mut() { r } else { owned.as_mut().expect("built above") };
        if rt.level.texels != settings.readback_texels {
            commands.entity(rt.level.entity).despawn();
            assets.remove(rt.level.buffer.id());
            rt.level = make_level_readback(&mut commands, &mut assets, &rt.square, settings.readback_texels);
            level.surface = None;
        }
        let drive = RimDrive::of(&settings, &rt.square, ocean.as_deref(), water_time);
        if drive != rt.drive {
            drive.apply(&mut rt.planner, &settings, &rt.square);
            rt.drive = drive;
        }
        rt.planner.measured = f64::from(measured.measured);
        rt.planner.fastest = f64::from(measured.fastest);
        let setup = rt.square.clone();
        // A grid move: the eye passed `shore.window.recentre_m` from the grid centre. Its work runs off the frame; the grid moves
        // when it is done, by what the eye asked for when it began.
        if done.is_none()
            && !work.busy()
            && measured.reads > 0
            && let Some(mv) = eye.and_then(|eye| win.plan_move(eye))
        {
            let to = sf_shore::WindowFrame { grid_origin: wframe.grid_origin + mv, ..wframe };
            done = work.start(order(to.shore_frame(size, dx), Some((Arc::clone(&rt.grid_bed), mv))));
        }
        let mut moved: Option<(Shift, Arc<StripFill>)> = None;
        if let Some(Grid { frame, bed, rim, heard, what: Built::Moved(mv, strip), ms }) = done {
            win.shift(mv);
            grid_frame = frame;
            rt.grid_gen += 1;
            rt.planner.sand_wake = true;
            (rt.grid_bed, rt.rim, rt.heard) = (bed, rim, Some(heard));
            moved = Some((Shift::new(mv.x, mv.y), strip));
            *move_log.0 += 1;
            if ms > *move_log.1 {
                *move_log.1 = ms;
                let at = if settings.window.background { "off the frame" } else { "in the frame" };
                info!("shore: window move {} ({}, {} cells) took {ms:.1} ms on the CPU {at} (strip fill, bed, rim, shore map), the slowest so far", move_log.0, mv.x, mv.y);
            }
        }
        let frame_now = win.frame().expect("engaged");
        rt.grid_frame = grid_frame;
        rt.grid_origin = [frame_now.grid_origin.x as f32 * dx, frame_now.grid_origin.y as f32 * dx];
        let origin = rt.grid_origin;
        let eye_present = eye.is_some();
        let warm_chunk = if eye_present {
            let total = win.warmup_total();
            (win.warmup_done().min(total) - before_warm.min(total)).max(0.0)
        } else {
            0.0
        };
        let warming = warm_chunk > 0.0 || win.state() == WindowState::WarmingUp;
        let shape = setup.shape();
        if warm_chunk > 0.0 {
            // Swash `World.advance(2)` in `App.ts:223` spread over frames: `warmup_per_frame` sim seconds at ~1/60 s.
            let n = ((warm_chunk * 60.0).round() as u32).clamp(1, 360);
            let dt = f64::from(warm_chunk) / f64::from(n);
            let mut plans = Vec::with_capacity(n as usize);
            for _ in 0..n {
                plans.push(rt.planner.plan(&PlanInput {
                    frame_dt: dt,
                    shape,
                    sea_level: 0.0,
                    cells: setup.cells,
                    dx: setup.dx,
                    grid_origin: origin,
                    settings: &settings,
                }));
            }
            out.warmup = Some(Arc::new(plans));
        }
        let frame_dt = if measured.reads > 0 && !warming { time.delta_secs_f64() } else { 0.0 };
        let plan = rt.planner.plan(&PlanInput {
            frame_dt,
            shape,
            sea_level: 0.0,
            cells: setup.cells,
            dx: setup.dx,
            grid_origin: origin,
            settings: &settings,
        });
        // S3b: the swell stays in the anchored frame (the anchor is the setup's frame); a move never shifts the waves.
        let pack = plan.swells.last().copied().unwrap_or_else(|| {
            let state = rt.planner.waves.pack(rt.planner.time, rt.planner.swell_gain);
            SwellParams::new(&state, shape)
        });
        let dt = frame_dt.min(f64::from(settings.frame_dt_max)).max(0.0) as f32;
        local_swell_out = Some(WaterLocalSwell {
            swell: LocalSwell {
                at: setup.frame.at,
                ex: setup.frame.ex,
                ez: setup.frame.ez,
                domain: pack.world[0],
                shelf: pack.world[1],
                far: pack.world[2],
                reach: pack.world[3],
                wave: pack.wave,
                amp: pack.amp,
                heading: pack.heading,
                even,
            },
            dt,
        });
        out.plan = Some(Arc::new(plan));
        out.setup = Some(setup.clone());
        out.rim.clone_from(&rt.rim);
        out.ledger = rt.ledger.clone();
        out.spray_counts = rt.spray_counts.clone();
        out.sense = rt.sense.clone();
        out.level = Some(LevelReadbackOut { buffer: rt.level.buffer.clone(), mip: rt.level.mip, side: rt.level.side, row_bytes: rt.level.row_bytes });
        out.sand = settings.sand.enabled;
        out.weight = win.weight();
        out.grid_frame = Some(grid_frame);
        out.grid_gen = rt.grid_gen;
        let drift_mix = out.plan.as_ref().map_or(0.0, |p| p.drift.mix);
        {
            let cells = win.cells();
            if let (Some(wi), Some(assets)) = (water_images.as_deref_mut(), image_assets.as_deref_mut()) {
                let blocks = cells.div_ceil(if cells >= 1536 { 8 } else { 4 });
                out.foam_look = Some(ensure_look_images(cells, blocks, assets, wi));
            }
            foam_look_out = Some(WaterFoamLook {
                at: grid_frame.at,
                ex: grid_frame.ex,
                ez: grid_frame.ez,
                size: grid_frame.size,
                cells: cells as f32,
                fade: if stepped(&setup) { win.weight() } else { 0.0 },
                drift_mix,
            });
        }
        set_ground_window(
            &mut ground_window,
            Some(grid_frame),
            win.weight() * if settings.sand.enabled && ground_ready(&setup) { 1.0 } else { 0.0 },
            setup.sea_level,
            time.elapsed_secs(),
        );
        if let Some((shift, strip)) = moved {
            out.shift = Some(shift);
            out.strip = Some(strip);
        }
    }
    if let Some(rt) = owned {
        commands.insert_resource(rt);
    }
    if let Some(local_swell) = local_swell_out {
        commands.insert_resource(local_swell);
    }
    if let Some(foam_look) = foam_look_out {
        commands.insert_resource(foam_look);
    } else {
        commands.remove_resource::<WaterFoamLook>();
    }
}

/// Ledger words 4 and 5 of our readback entity become [`ShoreMeasured`] (`Water.ts:221-236`); a non-finite word
/// reads as 0, as Swash's ledger guard does.
fn on_ledger(read: On<ReadbackComplete>, runtime: Option<Res<ShoreRuntime>>, mut measured: ResMut<ShoreMeasured>) {
    let Some(rt) = runtime else { return };
    if read.entity != rt.readback_entity || read.data.len() < 32 {
        return;
    }
    let word = |k: usize| u32::from_le_bytes([read.data[k * 4], read.data[k * 4 + 1], read.data[k * 4 + 2], read.data[k * 4 + 3]]);
    let finite = |bits: u32| {
        let v = f32::from_bits(bits);
        if v.is_finite() { v } else { 0.0 }
    };
    measured.measured = finite(word(4));
    measured.fastest = finite(word(5));
    measured.reads = measured.reads.saturating_add(1);
}

/// The spray's counters readback (`SprayCounts`: next, rings, specks, current) becomes [`ShoreSpray::counts`].
fn on_spray_counts(read: On<ReadbackComplete>, runtime: Option<Res<ShoreRuntime>>, mut spray: ResMut<ShoreSpray>) {
    let Some(rt) = runtime else { return };
    if read.entity != rt.spray_readback || read.data.len() < 16 {
        return;
    }
    let word = |k: usize| u32::from_le_bytes([read.data[k * 4], read.data[k * 4 + 1], read.data[k * 4 + 2], read.data[k * 4 + 3]]);
    spray.counts = [word(0), word(1), word(2), word(3)];
    spray.reads = spray.reads.saturating_add(1);
}

/// `SurfSense`'s 32 fixed-point words become [`ShoreSectors`] (`SurfSense.ts:48-57`).
fn on_sense(read: On<ReadbackComplete>, runtime: Option<Res<ShoreRuntime>>, mut sectors: ResMut<ShoreSectors>) {
    let Some(rt) = runtime else { return };
    if read.entity != rt.sense_readback || read.data.len() < 128 {
        return;
    }
    let mut words = [0u32; 32];
    for (k, w) in words.iter_mut().enumerate() {
        *w = u32::from_le_bytes([read.data[k * 4], read.data[k * 4 + 1], read.data[k * 4 + 2], read.data[k * 4 + 3]]);
    }
    sectors.sectors = sectors_from_words(&words, &sectors.sectors);
    sectors.reads = sectors.reads.saturating_add(1);
}

/// The coarse `surface` and `flow` mips' readback becomes [`ShoreLevel`] (S3c, B1): decoded into a [`ShoreSurface`]
/// in the frame the buffer itself carries (so a move between copy and arrival never mismatches the data), with the
/// window's fade (`ShoreFrameOut::weight`, the map's weight) for the query's blend across the window's edge (J6).
/// A short or invalid buffer is ignored; the previous surface stays until a full one arrives.
fn on_level(read: On<ReadbackComplete>, runtime: Option<Res<ShoreRuntime>>, frame_out: Option<Res<ShoreFrameOut>>, mut level: ResMut<ShoreLevel>) {
    let Some(rt) = runtime else { return };
    if read.entity != rt.level.entity {
        return;
    }
    let Some(mut surface) = ShoreSurface::from_readback(rt.square.sea_level, rt.level.mip, rt.square.cells, &read.data) else {
        return;
    };
    surface.fade = frame_out.as_ref().map_or(1.0, |f| f.weight);
    level.surface = Some(Arc::new(surface));
    level.reads = level.reads.saturating_add(1);
}

/// The spray's one light in 10 klx (Swash's unit), in world space: the strongest directional light that is above the
/// horizon, less what the atmosphere keeps ([`LightTransmittance`](sf_render_order_bevy::LightTransmittance)), and the
/// sky's light on level ground. `ambient` is a radiance (cd/m², [`view_ambient`]) and Swash's an illuminance, hence π;
/// `sky_fill` is the sky's share of the level light, as every other spray takes it (`light_of`).
pub(crate) fn spray_light(lights: &[(Vec3, Vec3)], ambient: Vec3, sky_fill: f32) -> SprayLightOut {
    let up = |toward: Vec3| (toward.y / 0.02).clamp(0.0, 1.0);
    let strongest = lights.iter().map(|&(l, toward)| (l * up(toward), toward)).max_by(|a, b| a.0.element_sum().total_cmp(&b.0.element_sum()));
    let (sun, toward) = strongest.unwrap_or((Vec3::ZERO, Vec3::Y));
    let level: Vec3 = lights.iter().map(|&(l, toward)| l * toward.y.max(0.0)).sum();
    let sky = ambient * std::f32::consts::PI + level * sky_fill.max(0.0);
    SprayLightOut { sun: toward, illuminance: (sun / SPRAY_LUX).to_array(), ambient: (sky / SPRAY_LUX).to_array(), ground: None }
}

/// Lux in one unit of Swash's light, 10 klx.
const SPRAY_LUX: f32 = 10_000.0; // tunables: const (unit: Swash counts light in 10 klx)

/// The spray's per-frame inputs from the main world (`SprayInputs` of `Spray.ts:29-36`): the first active camera's
/// eye and forward in the shore's local frame, the wind tunables in that frame, the light in 10 klx, and the bursts
/// queued on [`ShoreSpray`]. Runs after [`drive_shore`]; no camera, no spray frame.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn drive_spray(
    runtime: Option<Res<ShoreRuntime>>,
    mut spray: ResMut<ShoreSpray>,
    mut clock: ResMut<ShoreSprayClock>,
    cameras: Query<(&GlobalTransform, &Camera, Option<&AmbientLight>), sf_view_bevy::GameView>,
    lights: Query<LightItem>,
    (ambient, sky, medium): (Option<Res<GlobalAmbientLight>>, Option<Res<SkyIrradiance>>, Option<Res<sf_water_bevy::WaterMediumSettings>>),
    light_override: Option<Res<ShoreSprayLight>>,
    mut tunables: ResMut<Tunables>,
    time: Res<Time>,
    mut out: ResMut<ShoreFrameOut>,
    water_frame: Option<Res<sf_water_bevy::WaterFrame>>,
) {
    let Some(rt) = runtime else {
        out.spray = None;
        out.sense_listener = None;
        return;
    };
    let Ok(settings) = ShoreSettings::read(&mut tunables.0) else { return };
    let Some((transform, _, own_ambient)) = cameras.iter().find(|(_, c, _)| c.is_active) else {
        out.spray = None;
        out.sense_listener = None;
        return;
    };
    let frame = &rt.grid_frame;
    // S5: the eye in world space (render space + the floating origin); the draw's matrix goes back to render space.
    let origin_w = origin_offset(water_frame.as_deref());
    let eye_w = transform.translation() + origin_w;
    let eye_d = Vec2::new(eye_w.x - frame.at.x, eye_w.z - frame.at.y);
    let eye = [eye_d.dot(frame.ex), eye_w.y, eye_d.dot(frame.ez)];
    out.sense_listener = Some([eye[0], eye[2]]);
    let fwd_w = transform.rotation() * Vec3::NEG_Z;
    let fwd_d = Vec2::new(fwd_w.x, fwd_w.z);
    let fl = fwd_d.dot(frame.ex);
    let fz = fwd_d.dot(frame.ez);
    let forward = [fl, fwd_w.y, fz];
    let angle = settings.wind_angle.to_radians();
    let wind = [settings.wind * angle.cos(), settings.wind * angle.sin()];
    let local_from_world_dir = |d: Vec3| -> Vec3 { Vec3::new(d.x * frame.ex.x + d.z * frame.ex.y, d.y, d.x * frame.ez.x + d.z * frame.ez.y) };
    let world_from_local = Mat4::from_cols(
        bevy_math::Vec4::new(frame.ex.x, 0.0, frame.ex.y, 0.0),
        bevy_math::Vec4::new(0.0, 1.0, 0.0, 0.0),
        bevy_math::Vec4::new(frame.ez.x, 0.0, frame.ez.y, 0.0),
        bevy_math::Vec4::new(frame.at.x - origin_w.x, -origin_w.y, frame.at.y - origin_w.z, 1.0),
    );
    let light = if let Some(l) = light_override.as_deref() {
        SprayLightOut { sun: local_from_world_dir(l.sun).normalize_or_zero(), illuminance: l.illuminance, ambient: l.ambient, ground: l.ground }
    } else {
        let sky_fill = medium.map_or_else(|| sf_water_bevy::WaterMediumSettings::default().sky_fill, |m| m.sky_fill);
        let (ambient, sky_fill) = SkyIrradiance::or_share(sky.as_deref(), view_ambient(own_ambient, ambient.as_deref()), sky_fill);
        let light = spray_light(&light_pairs(lights.iter()), ambient, sky_fill);
        SprayLightOut { sun: local_from_world_dir(light.sun).normalize_or_zero(), ..light }
    };
    let dt = time.delta_secs();
    clock.time += dt;
    let bursts = std::mem::take(&mut spray.bursts);
    out.spray = Some(Arc::new(SprayFrameOut {
        dt,
        time: clock.time,
        eye,
        forward,
        wind,
        domain: frame.size,
        world_from_local,
        light,
        bursts,
        counts: spray.counts,
        amount: settings.look.spray_amount,
        min_px: settings.look.spray_min_px,
        phase_rays: settings.look.spray_phase_rays,
    }));
}

fn extract(
    main: Extract<Res<ShoreFrameOut>>,
    terrain: Extract<Option<Res<TerrainHeightsGpu>>>,
    terrain_windows: Extract<Option<Res<TerrainHeightWindows>>>,
    ground_window: Extract<Option<Res<GroundWindow>>>,
    mut out: ResMut<ShoreRenderFrame>,
    mut gpu: ResMut<ShoreRenderGpu>,
    map: Res<crate::level_map::ShoreLevelMapState>,
) {
    out.plan.clone_from(&main.plan);
    out.setup.clone_from(&main.setup);
    out.rim.clone_from(&main.rim);
    out.ledger = main.ledger.clone();
    out.spray.clone_from(&main.spray);
    out.spray_counts = main.spray_counts.clone();
    out.sense = main.sense.clone();
    out.sense_listener = main.sense_listener;
    out.sand = main.sand;
    out.level.clone_from(&main.level);
    out.terrain.clone_from(&terrain.as_deref().cloned());
    out.terrain_windows.clone_from(&terrain_windows.as_deref().cloned());
    out.weight = main.weight;
    out.grid_frame = main.grid_frame;
    out.shift = main.shift;
    out.strip.clone_from(&main.strip);
    // C3: the terrain's ground window textures; none without a terrain (`GroundWindow` is its resource).
    out.ground_delta = ground_window.as_ref().map(|g| g.delta.clone());
    out.ground_wet = ground_window.as_ref().map(|g| g.wet.clone());
    out.foam_look.clone_from(&main.foam_look);
    if let Some(w) = &main.warmup {
        gpu.warmup.extend(w.iter().cloned());
    }
    if main.setup.is_none() {
        gpu.warmup.clear();
    }
    // M3: the water level map input's window and the solver views it reads (the views the solver has as of last
    // frame's prepare; the foam pass writes the other side than the one `foam_read_index` names now). D3: the window
    // is the grid's current frame and its weight is the fade. S1: weight 0 until this square's solver has stepped (its
    // textures hold no water before), so the map never shows a blank square.
    let stepped = gpu.stepped && matches!((gpu.solver_setup.as_ref(), out.setup.as_ref()), (Some(a), Some(b)) if Arc::ptr_eq(a, b));
    {
        let mut shared = map.0.lock().expect("shore level map state");
        shared.window = out.setup.as_ref().filter(|_| out.plan.is_some()).map(|s| {
            let grid = out.grid_frame.unwrap_or(s.frame);
            crate::level_map::ShoreMapWindow {
                at: grid.at,
                ex: grid.ex,
                ez: grid.ez,
                domain: grid.size,
                sea_level: s.sea_level,
                fade: if stepped { out.weight } else { 0.0 },
            }
        });
        shared.views.clone_from(&gpu.map_views);
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn queue_pipelines(
    shader: Option<Res<ShoreShader>>,
    surf_shader: Option<Res<ShoreSurfShader>>,
    surf_flow_shader: Option<Res<ShoreSurfFlowShader>>,
    sense_shader: Option<Res<ShoreSenseShader>>,
    ground_shader: Option<Res<ShoreGroundWindowShader>>,
    sand_shaders: Option<Res<ShoreSandShaders>>,
    bed_shaders: Option<Res<ShoreBedShaders>>,
    window_shaders: Option<Res<ShoreWindowShaders>>,
    frame: Option<Res<ShoreRenderFrame>>,
    cache: Option<Res<PipelineCache>>,
    device: Option<Res<RenderDevice>>,
    mut gpu: ResMut<ShoreRenderGpu>,
) {
    if gpu.failed_feature {
        return;
    }
    let (Some(cache), Some(device)) = (cache, device) else { return };
    if !device.features().contains(wgpu::Features::FLOAT32_FILTERABLE) {
        gpu.failed_feature = true;
        warn!("shore: this device lacks FLOAT32_FILTERABLE; the simulated shore stays off (shore-sim.md decision 7)");
        return;
    }
    if gpu.pipelines.is_none()
        && let Some(shader) = shader
    {
        let describe = |label: &'static str, entry: &'static str, layout: BindGroupLayoutDescriptor, zero_init: bool| ComputePipelineDescriptor {
            label: Some(label.into()),
            layout: vec![layout],
            shader: shader.0.clone(),
            shader_defs: vec!["SHORE_SOLVER".into()],
            entry_point: Some(entry.into()),
            zero_initialize_workgroup_memory: zero_init,
            ..ComputePipelineDescriptor::default()
        };
        gpu.pipelines = Some(ShorePipelines {
            prepare: cache.queue_compute_pipeline(describe("shore_prepare", "prepare", prepare_layout(), true)),
            momentum: cache.queue_compute_pipeline(describe("shore_momentum", "momentum", momentum_layout(), false)),
            continuity: cache.queue_compute_pipeline(describe("shore_continuity", "continuity", continuity_layout(), false)),
        });
        gpu.first_frame = true;
    }
    if gpu.sense_pipes.is_none()
        && let Some(shader) = sense_shader
    {
        let describe = |label: &'static str, entry: &'static str| ComputePipelineDescriptor {
            label: Some(label.into()),
            layout: vec![sense_layout()],
            shader: shader.0.clone(),
            shader_defs: vec![],
            entry_point: Some(entry.into()),
            zero_initialize_workgroup_memory: false,
            ..ComputePipelineDescriptor::default()
        };
        gpu.sense_pipes = Some(SensePipeIds {
            clear: cache.queue_compute_pipeline(describe("shore_sense_clear", "clear")),
            sense: cache.queue_compute_pipeline(describe("shore_sense", "sense")),
        });
    }
    // The sand solver (S4a): ground (bake, fill, soak, seep) and grid (init, scan, list, evolve).
    if gpu.sand_pipes.is_none()
        && let Some(shaders) = sand_shaders
    {
        let describe = |label: &'static str, entry: &'static str, layout: BindGroupLayoutDescriptor, shader: &Handle<Shader>, zero_init: bool| {
            ComputePipelineDescriptor {
                label: Some(label.into()),
                layout: vec![layout],
                shader: shader.clone(),
                shader_defs: vec![],
                entry_point: Some(entry.into()),
                zero_initialize_workgroup_memory: zero_init,
                ..ComputePipelineDescriptor::default()
            }
        };
        gpu.sand_pipes = Some(SandPipeIds {
            bake: cache.queue_compute_pipeline(describe("shore_sand_bake", "bake", sand_bake_layout(), &shaders.ground, false)),
            fill: cache.queue_compute_pipeline(describe("shore_sand_fill", "fill", sand_fill_layout(), &shaders.ground, false)),
            soak: cache.queue_compute_pipeline(describe("shore_sand_soak", "soak", sand_soak_layout(), &shaders.ground, false)),
            seep: cache.queue_compute_pipeline(describe("shore_sand_seep", "seep", sand_seep_layout(), &shaders.ground, false)),
            init: cache.queue_compute_pipeline(describe("shore_sand_init", "init", sand_init_layout(), &shaders.grid, false)),
            scan: cache.queue_compute_pipeline(describe("shore_sand_scan", "scan", sand_scan_layout(), &shaders.grid, false)),
            list: cache.queue_compute_pipeline(describe("shore_sand_list", "list", sand_list_layout(), &shaders.grid, false)),
            evolve: cache.queue_compute_pipeline(describe("shore_sand_evolve", "evolve", sand_evolve_layout(), &shaders.grid, true)),
        });
    }
    // The bed and sand scene fill from the terrain (C2): only with a terrain to read (`frame.terrain`), since its
    // shader library (`sf_terrain_bevy::shaders::base_height`, `common`) is registered by `TerrainPlugin`.
    if gpu.bed_pipes.is_none()
        && let Some(shaders) = bed_shaders
        && frame.as_ref().is_some_and(|f| f.terrain.is_some())
    {
        queue_bed_pipelines(&cache, &shaders, &mut gpu);
    }
    // D3: the window's copy-shift strip fills (`shore_window_*.wesl`).
    if gpu.window_pipes.is_none()
        && let Some(shaders) = window_shaders
    {
        let describe = |label: &'static str, entry: &'static str, layout: BindGroupLayoutDescriptor, shader: &Handle<Shader>, defs: Vec<ShaderDefVal>| {
            ComputePipelineDescriptor {
                label: Some(label.into()),
                layout: vec![layout],
                shader: shader.clone(),
                shader_defs: defs,
                entry_point: Some(entry.into()),
                zero_initialize_workgroup_memory: false,
                ..ComputePipelineDescriptor::default()
            }
        };
        gpu.window_pipes = Some(WindowPipeIds {
            reset: cache.queue_compute_pipeline(describe(
                "shore_window_reset",
                "reset_rect",
                crate::window::reset_layout(),
                &shaders.water,
                vec!["SHORE_SOLVER".into()],
            )),
            drift: cache.queue_compute_pipeline(describe(
                "shore_window_drift",
                "reset_drift_rect",
                crate::window::drift_layout(),
                &shaders.water,
                vec!["SHORE_SOLVER".into()],
            )),
            clear: cache.queue_compute_pipeline(describe("shore_window_clear", "clear", crate::window::clear_layout(), &shaders.clear, vec![])),
            sand_init: cache.queue_compute_pipeline(describe(
                "shore_window_sand",
                "init_rect",
                crate::window::sand_init_layout(),
                &shaders.sand,
                vec![],
            )),
            sand_bake: cache.queue_compute_pipeline(describe(
                "shore_window_bake",
                "bake_rect",
                crate::window::sand_bake_layout(),
                &shaders.bake,
                vec![],
            )),
            sand_fill: cache.queue_compute_pipeline(describe(
                "shore_window_ground",
                "fill_rect",
                crate::window::sand_fill_layout(),
                &shaders.ground,
                vec![],
            )),
        });
    }
    // C3: the ground window publish pass (`shore_ground_window.wesl`): sand height minus bed and the sand state into
    // the terrain's layer 3 textures (`Rg32Float` and `Rgba16Float` render attachments).
    if gpu.ground_pipe.is_none()
        && let Some(shader) = ground_shader
    {
        let target = |format, write_mask| ColorTargetState { format, blend: None, write_mask };
        gpu.ground_pipe = Some(cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("shore_ground_publish".into()),
            layout: vec![crate::ground_window::publish_layout()],
            vertex: VertexState { shader: shader.0.clone(), entry_point: Some("publish_vs".into()), buffers: vec![], ..Default::default() },
            fragment: Some(FragmentState {
                shader: shader.0.clone(),
                entry_point: Some("publish_fs".into()),
                targets: vec![
                    Some(target(TextureFormat::Rg32Float, ColorWrites::RED | ColorWrites::GREEN)),
                    Some(target(TextureFormat::Rgba16Float, ColorWrites::ALL)),
                ],
                ..Default::default()
            }),
            primitive: PrimitiveState { topology: PrimitiveTopology::TriangleList, cull_mode: None, ..PrimitiveState::default() },
            ..RenderPipelineDescriptor::default()
        }));
    }
    // The surf passes, per (FRONT_BLOCK, RAFT_BLOCK) pair as shader defs.
    if let (Some(surf_shader), Some(surf_flow_shader), Some(setup)) = (surf_shader, surf_flow_shader, frame.as_ref().and_then(|f| f.setup.as_ref())) {
        let front_block = if setup.cells >= 1536 { 8 } else { 4 };
        let raft_block = ((0.375 / setup.dx).round() as u32).max(2);
        let key = (front_block, raft_block);
        if let std::collections::hash_map::Entry::Vacant(slot) = gpu.surf_pipelines.entry(key) {
            let describe = |label: &'static str, entry: &'static str, layout: BindGroupLayoutDescriptor, zero_init: bool| ComputePipelineDescriptor {
                label: Some(label.into()),
                layout: vec![layout],
                shader: surf_shader.0.clone(),
                shader_defs: vec![
                    ShaderDefVal::UInt("FRONT_BLOCK".into(), front_block),
                    ShaderDefVal::UInt("RAFT_BLOCK".into(), raft_block),
                ],
                entry_point: Some(entry.into()),
                zero_initialize_workgroup_memory: zero_init,
                ..ComputePipelineDescriptor::default()
            };
            slot.insert(ShoreSurfPipelines {
                damp: cache.queue_compute_pipeline(describe("shore_damp", "damp", surf_damp_layout(), false)),
                compose: cache.queue_compute_pipeline(describe("shore_compose", "compose", surf_compose_layout(), true)),
                spread: cache.queue_compute_pipeline(describe("shore_spread", "spread", surf_spread_layout(), true)),
                faces: cache.queue_compute_pipeline(describe("shore_faces", "faces", surf_faces_layout(), true)),
                foam: cache.queue_compute_pipeline(describe("shore_foam", "foam", surf_foam_layout(), false)),
                raft: cache.queue_compute_pipeline(describe("shore_raft", "raft", surf_raft_layout(), true)),
                reduce: cache.queue_compute_pipeline(describe("shore_reduce", "reduce", surf_reduce_layout(), false)),
                reduce_flow: cache.queue_compute_pipeline(ComputePipelineDescriptor {
                    label: Some("shore_flow_reduce".into()),
                    layout: vec![surf_flow_reduce_layout()],
                    shader: surf_flow_shader.0.clone(),
                    shader_defs: vec![],
                    entry_point: Some("reduce_flow".into()),
                    zero_initialize_workgroup_memory: false,
                    ..ComputePipelineDescriptor::default()
                }),
            });
        }
    }
}

/// Queues the C2 `fill_bed` pipelines (`shore_bed_fill/seed/step/finalize`): the terrain's `base_height` in its
/// group-0 form (`TERRAIN_BLEND`, `MATERIAL_BIND_GROUP` 0).
fn queue_bed_pipelines(cache: &PipelineCache, shaders: &ShoreBedShaders, gpu: &mut ShoreRenderGpu) {
    let describe = |label: &'static str, entry: &'static str, layout: BindGroupLayoutDescriptor, shader: &Handle<Shader>| ComputePipelineDescriptor {
        label: Some(label.into()),
        layout: vec![layout],
        shader: shader.clone(),
        shader_defs: vec!["TERRAIN_BLEND".into(), ShaderDefVal::UInt("MATERIAL_BIND_GROUP".into(), 0)],
        entry_point: Some(entry.into()),
        zero_initialize_workgroup_memory: false,
        ..ComputePipelineDescriptor::default()
    };
    gpu.bed_pipes = Some(BedPipeIds {
        fill_water: cache.queue_compute_pipeline(describe("shore_bed_fill_water", "fill_water", fill_layout(), &shaders.fill)),
        fill_scene: cache.queue_compute_pipeline(describe("shore_bed_fill_scene", "fill_scene", fill_layout(), &shaders.fill)),
        seed: cache.queue_compute_pipeline(describe("shore_bed_seed", "jfa_seed", seed_layout(), &shaders.seed)),
        step: cache.queue_compute_pipeline(describe("shore_bed_step", "jfa_step", step_layout(), &shaders.step)),
        finalize: cache.queue_compute_pipeline(describe("shore_bed_finalize", "jfa_finalize", finalize_layout(), &shaders.finalize)),
    });
}

#[allow(clippy::too_many_lines)]
fn prepare(frame: Res<ShoreRenderFrame>, device: Res<RenderDevice>, queue: Res<RenderQueue>, mut gpu: ResMut<ShoreRenderGpu>, progress: Res<ShoreProgress>) {
    if gpu.failed_feature {
        return;
    }
    let gpu = &mut *gpu;
    let same_setup = match (frame.setup.as_ref(), gpu.solver_setup.as_ref()) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if !same_setup {
        // A replaced or removed square: drop the old textures before building the next solver.
        if gpu.stepped {
            info!("shore: the solver stopped (its square was {})", if frame.setup.is_some() { "replaced" } else { "removed" });
        }
        gpu.stepped = false;
        #[cfg(test)]
        {
            gpu.first_step = None;
            gpu.warmup_ran = (0, 0);
        }
        progress.set_stepped(None);
        progress.set_ground(None);
        gpu.solver = None;
        gpu.solver_setup = None;
        gpu.solver_rim = None;
        gpu.map_views = None;
        gpu.sand = None;
        gpu.spray = None;
        gpu.bed_tex = None;
        gpu.strip_layouts = None;
        gpu.strip_scratch = None;
        gpu.pending_shift = None;
        gpu.warmup.clear();
        gpu.bed_fill_pending = true;
        gpu.first_frame = true;
    }
    let Some(setup) = frame.setup.as_ref() else { return };
    if gpu.solver.is_none() {
        let dev = device.wgpu_device();
        gpu.solver = Some(SolverGpu::new(dev, &queue, setup));
        gpu.solver_setup = Some(setup.clone());
        gpu.strip_layouts = Some(crate::window::StripLayouts::new(dev));
        gpu.bed_fill_pending = true;
        gpu.first_frame = true;
        // M3: views for the water level map input (`surface` with all its mips, `flow`, both foam sides).
        let solver = gpu.solver.as_ref().expect("just set");
        let view = |t: &wgpu::Texture| Arc::new(t.create_view(&wgpu::TextureViewDescriptor::default()));
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shore.mapLinear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        gpu.map_views = Some(Arc::new(crate::level_map::ShoreMapViews {
            surface: view(&solver.surface),
            flow: view(&solver.flow),
            foam: [view(&solver.foam[0]), view(&solver.foam[1])],
            foam_side: Arc::new(dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shore.mapFoamSide"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })),
            sampler: Arc::new(sampler),
            rim: view(&solver.rim_targets),
            river_share: view(&solver.river_share),
        }));
    }
    if gpu.sand.is_none() {
        gpu.sand = Some(SandGpu::new(device.wgpu_device(), &queue, setup));
        gpu.sand_reset = true;
        gpu.bed_tex = Some(BedTextures::new(device.wgpu_device(), setup.sand_cells));
        gpu.bed_fill_pending = true;
    }
    if gpu.spray.is_none() {
        let rays = frame.spray.as_ref().map_or(sf_shore::tunables::SPRAY_PHASE_RAYS.default_value(), |o| o.phase_rays);
        gpu.spray = Some(SprayGpu::new(device.wgpu_device(), &queue, rays as usize));
    }
    if gpu.ground_layout.is_none() {
        gpu.ground_layout = Some(crate::ground_window::prepare_layout(device.wgpu_device()));
    }
    if gpu.strip_scratch.is_none() {
        let dev = device.wgpu_device();
        if let Some(solver) = gpu.solver.as_ref() {
            gpu.strip_scratch = Some(crate::window::ShiftScratch::new(dev, solver, gpu.sand.as_ref()));
        }
    }
    if let (Some(solver), Some(plan)) = (gpu.solver.as_ref(), frame.plan.as_ref()) {
        solver.upload(&queue, plan);
    }
    // J3: upload the square's rim targets when they change (and the default sea/dry rim when they are removed).
    if let Some(solver) = gpu.solver.as_ref() {
        match frame.rim.as_ref() {
            Some(rim) => {
                if gpu.solver_rim.as_ref().is_none_or(|old| !Arc::ptr_eq(old, rim)) {
                    solver.upload_rim(&queue, rim);
                    gpu.solver_rim = Some(rim.clone());
                }
            }
            None => {
                if gpu.solver_rim.take().is_some() {
                    solver.reset_rim(&queue, &setup.bed);
                }
            }
        }
    }
    if let (Some(solver), Some(listener)) = (gpu.solver.as_ref(), frame.sense_listener) {
        solver.upload_sense(&queue, listener, setup.frame.size);
    }
}

/// Records a strip upload on `encoder` (D3): the rows padded to wgpu's copy alignment in a staging buffer, copied
/// into `texture` at `rect`'s corner. A `queue.write_texture` lands before every command of the next submit, so
/// before the copy-shift recorded ahead of it on the same encoder, and the shift carried the strip into kept cells.
fn stage_write(device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture, rect: [u32; 4], bytes: &[u8], row_bytes: u32) {
    use wgpu::util::DeviceExt as _;
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    if w == 0 || h == 0 || bytes.len() < (row_bytes * h) as usize {
        return;
    }
    let padded = row_bytes.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let mut data = vec![0u8; (padded * h) as usize];
    for (row, chunk) in bytes.chunks_exact(row_bytes as usize).take(h as usize).enumerate() {
        data[row * padded as usize..][..row_bytes as usize].copy_from_slice(chunk);
    }
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("shore.strip.stage"), contents: &data, usage: wgpu::BufferUsages::COPY_SRC });
    encoder.copy_buffer_to_texture(
        TexelCopyBufferInfo { buffer: &buffer, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) } },
        TexelCopyTextureInfo { texture, mip_level: 0, origin: Origin3d { x: rect[0], y: rect[1], z: 0 }, aspect: TextureAspect::All },
        Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}

/// Fills the entering strips of a window move (D3) inside `encode_shift`: the bed and sand scene from the terrain
/// (`fill_bed`) when an active terrain covers the new grid, else from the CPU strip fill; the solids and the sand
/// body maps always from the CPU strip fill (the level's objects).
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn apply_strip_fill(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    strip: &StripFill,
    grid_frame: &ShoreFrame,
    setup: &ShoreSetup,
    frame: &ShoreRenderFrame,
    buffers: &RenderAssets<GpuShaderBuffer>,
    images: &RenderAssets<GpuImage>,
    cache: &PipelineCache,
    bed_pipe_ids: Option<BedPipeIds>,
    solver: &SolverGpu,
    sand: Option<&SandGpu>,
    bed_tex: Option<&BedTextures>,
) {
    let cells = setup.cells;
    let sand_cells = setup.sand_cells;
    let mut gpu_filled = false;
    let active = frame.terrain.as_ref().zip(frame.terrain_windows.as_ref().filter(|w| w.active));
    if let (Some((terrain, windows)), Some(ids), Some(bed_tex), Some(sand)) = (active, bed_pipe_ids, bed_tex, sand) {
        let half = grid_frame.size * 0.5;
        let corner = |sx: f32, sz: f32| {
            let p = grid_frame.at + grid_frame.ex * (sx * half) + grid_frame.ez * (sz * half);
            DVec2::new(f64::from(p.x), f64::from(p.y))
        };
        let corners = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0)];
        let lo = corners.iter().copied().fold(corners[0], DVec2::min);
        let hi = corners.iter().copied().fold(corners[0], DVec2::max);
        let bed_pipes = windows.covers_rect(lo, hi).then(|| {
            Some(BedPipelines {
                fill_water: cache.get_compute_pipeline(ids.fill_water)?,
                fill_scene: cache.get_compute_pipeline(ids.fill_scene)?,
                seed: cache.get_compute_pipeline(ids.seed)?,
                step: cache.get_compute_pipeline(ids.step)?,
                finalize: cache.get_compute_pipeline(ids.finalize)?,
            })
        });
        let params_buf = buffers.get(&terrain.params);
        let heights = images.get(&terrain.heights);
        let layer_ids = images.get(&terrain.layer_ids);
        let layer_weights = images.get(&terrain.layer_weights);
        let albedo = images.get(&terrain.albedo_height);
        if let (Some(Some(bed_pipes)), Some(params_buf), Some(heights), Some(layer_ids), Some(layer_weights), Some(albedo)) =
            (bed_pipes, params_buf, heights, layer_ids, layer_weights, albedo)
        {
            let origin = windows.origin.to_f64();
            #[allow(clippy::cast_possible_truncation)]
            let render_at = [(f64::from(grid_frame.at.x) - origin.x) as f32, (f64::from(grid_frame.at.y) - origin.z) as f32];
            let water = BedParams::new(grid_frame, setup.sea_level, render_at, [0, 0, cells, cells], cells);
            let scene = BedParams::new(grid_frame, setup.sea_level, render_at, [0, 0, sand_cells, sand_cells], sand_cells);
            let bindings = TerrainBindings {
                params: &params_buf.buffer,
                heights: &heights.texture_view,
                layer_ids: &layer_ids.texture_view,
                layer_weights: &layer_weights.texture_view,
                albedo_height: &albedo.texture_view,
                layer_sampler: &albedo.sampler,
            };
            let water_rects: Vec<[u32; 4]> = strip.bed.iter().map(|(r, _)| *r).collect();
            let scene_rects: Vec<[u32; 4]> = strip.scene.iter().map(|(r, _)| *r).collect();
            encode_fill_bed(
                device,
                queue,
                encoder,
                &bed_pipes,
                bed_tex,
                &water,
                &water_rects,
                &scene,
                &scene_rects,
                &bindings,
                &solver.sand_view,
                &sand.scene_view,
            );
            gpu_filled = true;
        }
    }
    if !gpu_filled {
        for (rect, vals) in &strip.bed {
            let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
            if vals.len() as u32 != w * h {
                continue; // a host fill without a value per cell leaves the strip as the copy left it
            }
            let bytes: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
            stage_write(device, encoder, &solver.sand_height, *rect, &bytes, w * 4);
        }
        if let Some(sand) = sand {
            for (rect, vals) in &strip.scene {
                let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
                if vals.len() as u32 != w * h {
                    continue;
                }
                let mut bytes = Vec::with_capacity(vals.len() * 16);
                for pair in vals {
                    for v in [pair[0], pair[1], 0.0, 0.0] {
                        bytes.extend_from_slice(&v.to_le_bytes());
                    }
                }
                stage_write(device, encoder, &sand.scene, *rect, &bytes, w * 16);
            }
        }
    }
    for (rect, vals) in &strip.solids {
        let w = rect[2] - rect[0];
        let bytes: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
        stage_write(device, encoder, &solver.solids, *rect, &bytes, w * 8);
    }
    if let Some(sand) = sand {
        let empty = sf_shore::solids::f16_bits(sf_shore::sand::EMPTY_BODY);
        for (rect, vals) in &strip.under {
            let w = rect[2] - rect[0];
            let mut bytes = Vec::with_capacity(vals.len() * 4);
            for &v in vals {
                bytes.extend_from_slice(&v.to_le_bytes());
                bytes.extend_from_slice(&empty.to_le_bytes());
            }
            stage_write(device, encoder, &sand.under, *rect, &bytes, w * 4);
        }
        for (rect, vals) in &strip.fixed {
            let w = rect[2] - rect[0];
            let bytes: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
            stage_write(device, encoder, &sand.fixed, *rect, &bytes, w * 2);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn solve(
    frame: Res<ShoreRenderFrame>,
    mut gpu: ResMut<ShoreRenderGpu>,
    cache: Res<PipelineCache>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    progress: Res<ShoreProgress>,
    mut ctx: RenderContext,
) {
    let (Some(plan), Some(pipes), Some(setup)) = (frame.plan.as_ref(), gpu.pipelines, frame.setup.as_ref()) else { return };
    let (Some(prepare_p), Some(momentum_p), Some(continuity_p)) =
        (cache.get_compute_pipeline(pipes.prepare), cache.get_compute_pipeline(pipes.momentum), cache.get_compute_pipeline(pipes.continuity))
    else {
        return;
    };
    let Some(ledger) = buffers.get(&frame.ledger) else { return };
    let grid_frame = frame.grid_frame.unwrap_or(setup.frame);
    // C2: `fill_bed` from the terrain's base height once its clipmap heights cover the window; without an active
    // terrain (a greybox level) the CPU twin uploaded into the textures stays. S1: until the terrain's finest heights
    // cover the window (a camera far from a pinned square never brings them), the solver runs on the host's CPU bed
    // uploaded with its textures (`ShoreSetup::bed`, the same height function as the terrain to 1 mm, C2's test) and
    // the fill replaces it once when the heights arrive: the bed is world data and never waits for the renderer's
    // residency around the eye.
    let mut bed_from = "the terrain";
    // A frame with a grid move defers the whole-grid fill one frame: filled before the copy-shift, the shift would
    // move the freshly filled bed by the move again (the frame's strips are filled from the terrain inside the move).
    let move_this_frame = gpu.pending_shift.is_some() || frame.shift.is_some();
    if gpu.bed_fill_pending && !move_this_frame {
        let active = frame.terrain.as_ref().filter(|_| frame.terrain_windows.as_ref().is_some_and(|w| w.active));
        if active.is_none() {
            gpu.bed_fill_pending = false;
            bed_from = "the host's heights (no terrain)";
        }
        // Whether the terrain's finest heights cover the window's bounding box.
        let covered = active.is_some() && {
            let windows = frame.terrain_windows.as_ref().expect("active terrain windows");
            let half = grid_frame.size * 0.5;
            let corner = |sx: f32, sz: f32| {
                let p = grid_frame.at + grid_frame.ex * (sx * half) + grid_frame.ez * (sz * half);
                DVec2::new(f64::from(p.x), f64::from(p.y))
            };
            let corners = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0)];
            let lo = corners.iter().copied().fold(corners[0], DVec2::min);
            let hi = corners.iter().copied().fold(corners[0], DVec2::max);
            windows.covers_rect(lo, hi)
        };
        if active.is_some() && !covered {
            bed_from = "the host's heights (the terrain's are not resident over the square yet)";
        }
        if let Some(terrain) = active.filter(|_| covered) {
            let windows = frame.terrain_windows.as_ref().expect("active terrain windows");
            let ids = gpu.bed_pipes;
            let bed_pipes = ids.and_then(|ids| {
                Some(BedPipelines {
                    fill_water: cache.get_compute_pipeline(ids.fill_water)?,
                    fill_scene: cache.get_compute_pipeline(ids.fill_scene)?,
                    seed: cache.get_compute_pipeline(ids.seed)?,
                    step: cache.get_compute_pipeline(ids.step)?,
                    finalize: cache.get_compute_pipeline(ids.finalize)?,
                })
            });
            let params_buf = buffers.get(&terrain.params);
            let heights = images.get(&terrain.heights);
            let layer_ids = images.get(&terrain.layer_ids);
            let layer_weights = images.get(&terrain.layer_weights);
            let albedo = images.get(&terrain.albedo_height);
            let (Some(bed_pipes), Some(params_buf), Some(heights), Some(layer_ids), Some(layer_weights), Some(albedo)) =
                (bed_pipes, params_buf, heights, layer_ids, layer_weights, albedo)
            else {
                return;
            };
            let (Some(solver), Some(sand), Some(bed_tex)) = (gpu.solver.as_ref(), gpu.sand.as_ref(), gpu.bed_tex.as_ref()) else {
                return;
            };
            let origin = windows.origin.to_f64();
            #[allow(clippy::cast_possible_truncation)]
            let render_at = [(f64::from(grid_frame.at.x) - origin.x) as f32, (f64::from(grid_frame.at.y) - origin.z) as f32];
            let water = BedParams::new(&grid_frame, setup.sea_level, render_at, [0, 0, setup.cells, setup.cells], setup.cells);
            let scene = BedParams::new(&grid_frame, setup.sea_level, render_at, [0, 0, setup.sand_cells, setup.sand_cells], setup.sand_cells);
            let bindings = TerrainBindings {
                params: &params_buf.buffer,
                heights: &heights.texture_view,
                layer_ids: &layer_ids.texture_view,
                layer_weights: &layer_weights.texture_view,
                albedo_height: &albedo.texture_view,
                layer_sampler: &albedo.sampler,
            };
            let mut encoder = device.wgpu_device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("shore.bed") });
            encode_fill_bed(
                device.wgpu_device(),
                &queue,
                &mut encoder,
                &bed_pipes,
                bed_tex,
                &water,
                &[[0, 0, setup.cells, setup.cells]],
                &scene,
                &[[0, 0, setup.sand_cells, setup.sand_cells]],
                &bindings,
                &solver.sand_view,
                &sand.scene_view,
            );
            queue.submit([encoder.finish()]);
            gpu.bed_fill_pending = false;
            if gpu.stepped {
                info!("shore: the bed was refilled from the terrain's heights (they now cover the square)");
            }
        }
    }
    let surf = gpu.solver.as_ref().and_then(|s| gpu.surf_pipelines.get(&(s.front_block, s.raft_block)).copied()).and_then(|s| {
        Some(SurfPipelines {
            damp: cache.get_compute_pipeline(s.damp)?,
            compose: cache.get_compute_pipeline(s.compose)?,
            spread: cache.get_compute_pipeline(s.spread)?,
            faces: cache.get_compute_pipeline(s.faces)?,
            foam: cache.get_compute_pipeline(s.foam)?,
            raft: cache.get_compute_pipeline(s.raft)?,
            reduce: cache.get_compute_pipeline(s.reduce)?,
            reduce_flow: cache.get_compute_pipeline(s.reduce_flow)?,
        })
    });
    let sand_ids = gpu.sand_pipes;
    let sand_pipes = sand_ids.and_then(|s| {
        Some(SandPipelines {
            bake: cache.get_compute_pipeline(s.bake)?,
            fill: cache.get_compute_pipeline(s.fill)?,
            soak: cache.get_compute_pipeline(s.soak)?,
            seep: cache.get_compute_pipeline(s.seep)?,
            init: cache.get_compute_pipeline(s.init)?,
            scan: cache.get_compute_pipeline(s.scan)?,
            list: cache.get_compute_pipeline(s.list)?,
            evolve: cache.get_compute_pipeline(s.evolve)?,
        })
    });
    let sense_ids = gpu.sense_pipes;
    let sand_on = frame.sand && sand_pipes.is_some();
    // Warm-up frames and the square's first step (Swash `WARM_UP`, `App.ts:71`; `World.advance` steps water, surf and
    // sand together): hold them until the pipelines they need are compiled, so no warm-up frame is left out and a
    // square never starts on the water alone. Without the first-step hold, a square with no warm-up stepped while the
    // sand and surf pipelines still compiled: the owner's run 2026-12-20 logged "sand off" at the start, and the sand
    // then reset under water already running.
    let warmup_waiting = !gpu.warmup.is_empty();
    if (warmup_waiting || !gpu.stepped) && (surf.is_none() || (frame.sand && sand_pipes.is_none())) {
        return;
    }
    let warmup = std::mem::take(&mut gpu.warmup);
    #[cfg(test)]
    {
        gpu.warmup_ran = (gpu.warmup_ran.0 + warmup.len(), gpu.warmup_ran.1.max(warmup.len()));
    }
    let first = gpu.first_frame && warmup.is_empty();
    gpu.first_frame = false;
    if sand_on && !gpu.sand_was_on {
        gpu.sand_reset = true;
    }
    gpu.sand_was_on = sand_on;
    // D3: a window move waits for the window's strip pipelines; the main world emits it once.
    if gpu.pending_shift.is_none()
        && let (Some(shift), Some(strip)) = (frame.shift, frame.strip.as_ref())
    {
        gpu.pending_shift = Some((shift, strip.clone()));
    }
    let moving = gpu.pending_shift.is_some();
    if moving && gpu.window_pipes.is_none() {
        return;
    }
    let bed_pipe_ids = gpu.bed_pipes;
    let ground_pipe = gpu.ground_pipe;
    let mut sand_reset = gpu.sand_reset;
    let ShoreRenderGpu {
        solver: solver_slot,
        sand: sand_slot,
        bed_tex: bed_tex_slot,
        strip_layouts: layouts_slot,
        strip_scratch: scratch_slot,
        pending_shift: pending_slot,
        window_pipes: window_pipes_slot,
        frame_moved: moved_slot,
        ground_layout: ground_layout_slot,
        map_views: views_slot,
        #[cfg(test)]
        shift_count: shift_count_slot,
        ..
    } = &mut *gpu;
    *moved_slot = false;
    let Some(solver) = solver_slot.as_mut() else { return };
    let mut sand = sand_slot.as_mut().filter(|_| sand_on);
    // The grid's place in the world for the sand's ground patterns (`SandParams::world`), before the reset, a move's
    // strip init and the step read it: this frame's grid frame, the one a move lands on.
    if let Some(s) = sand.as_deref_mut() {
        s.world = crate::sand::sand_world(&grid_frame);
    }
    // The sand's reset before anything this frame reads its height: the water's `prepare` takes the sand height as
    // its bed, so a reset encoded after the water (where the step goes) let a water reset on the same frame read the
    // zero-filled texture, a bed at 0 m and no water over the shelf. Its own submit, ahead of the frame's encoder (a
    // grid move included, which then carries the reset state), so the step's `queue.write_buffer` of the shared sand
    // parameters cannot replace the reset's before it runs.
    if sand_reset && let (Some(s), Some(ids)) = (sand.as_deref_mut(), &sand_pipes) {
        let mut encoder = device.wgpu_device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("shore.sand.reset") });
        s.encode_reset(device.wgpu_device(), &queue, &mut encoder, ids);
        queue.submit([encoder.finish()]);
        sand_reset = false;
    }
    let pipelines = SolverPipelines { prepare: prepare_p, momentum: momentum_p, continuity: continuity_p };
    let target: &wgpu::Buffer = &ledger.buffer;
    // D3: apply a grid move before this frame's step: copy-shift, strip fill (bed from the terrain or the CPU strip
    // fill, solids and body maps from the CPU, staged on the same encoder), then the water/sand/block strip kernels.
    // Its own encoder, submitted at once: the warm-up below submits its frames at once too, and they must run on the
    // moved grid (their plans carry the new grid origin); the frame's step on the graph's encoder runs last.
    if let Some((shift, strip)) = pending_slot.take() {
        let ids = *window_pipes_slot;
        let get = |id: CachedComputePipelineId| cache.get_compute_pipeline(id);
        let Some(ids) = ids else { return };
        let (Some(reset), Some(drift), Some(clear), Some(sand_init), Some(sand_bake), Some(sand_fill)) =
            (get(ids.reset), get(ids.drift), get(ids.clear), get(ids.sand_init), get(ids.sand_bake), get(ids.sand_fill))
        else {
            *pending_slot = Some((shift, strip));
            return;
        };
        let (Some(layouts), Some(scratch)) = (layouts_slot.as_ref(), scratch_slot.as_mut()) else {
            *pending_slot = Some((shift, strip));
            return;
        };
        let sand_pipes_strip = sand.as_ref().map(|_| crate::window::SandStripPipelines { init: sand_init, bake: sand_bake, fill: sand_fill });
        let strip_pipes = crate::window::StripPipelines { reset, reset_drift: drift, clear, sand: sand_pipes_strip };
        let params = *plan.params.last().expect("a plan has a substep");
        let swell = *plan.swells.last().expect("a plan has a substep");
        let mut hook = |enc: &mut wgpu::CommandEncoder, s: &SolverGpu, sd: Option<&SandGpu>, bt: Option<&BedTextures>| {
            apply_strip_fill(
                device.wgpu_device(),
                &queue,
                enc,
                &strip,
                &grid_frame,
                setup,
                &frame,
                &buffers,
                &images,
                &cache,
                bed_pipe_ids,
                s,
                sd,
                bt,
            );
        };
        let mut shift_encoder = device.wgpu_device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("shore.shift") });
        crate::window::encode_shift(
            device.wgpu_device(),
            &queue,
            &mut shift_encoder,
            solver,
            sand.as_deref_mut(),
            bed_tex_slot.as_ref(),
            layouts,
            &strip_pipes,
            scratch,
            &params,
            &swell,
            shift,
            Some(&mut hook),
        );
        queue.submit([shift_encoder.finish()]);
        *moved_slot = true;
        #[cfg(test)]
        {
            *shift_count_slot += 1;
        }
    }
    // Warm-up frames: each its own encoder, as `World.advance` does.
    if !warmup.is_empty() {
        for p in &warmup {
            solver.upload(&queue, p);
            let mut encoder = device.wgpu_device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("shore.warmup") });
            match sand.as_deref() {
                Some(s) => solver.encode(device.wgpu_device(), &mut encoder, &pipelines, target, p, Some(s.height_view()), Some(s.seepage_view())),
                None => solver.encode(device.wgpu_device(), &mut encoder, &pipelines, target, p, None, None),
            }
            if let Some(sp) = &surf {
                match sand.as_deref() {
                    Some(s) => solver.encode_surf(device.wgpu_device(), &mut encoder, sp, Some(s.height_view())),
                    None => solver.encode_surf(device.wgpu_device(), &mut encoder, sp, None),
                }
            }
            if let (Some(s), Some(ids)) = (sand.as_deref_mut(), &sand_pipes) {
                s.encode_step(
                    device.wgpu_device(),
                    &queue,
                    &mut encoder,
                    ids,
                    &p.sand,
                    &solver.state_views[solver.state_read_index()],
                    &solver.flow_view,
                    &solver.solids_view,
                );
            }
            queue.submit([encoder.finish()]);
        }
    }
    // The first frame the textures run, force a reset so frames before the pipelines existed lose nothing (`Water.ts:159`,
    // decision 7).
    let patched;
    let plan = if first {
        let mut p = plan.as_ref().clone();
        for q in &mut p.params {
            q.reset = 1;
            q.drift_reset = 3;
        }
        patched = p;
        &patched
    } else {
        plan.as_ref()
    };
    // Upload last: warm-up frames above reuse the same dynamic uniform slots.
    solver.upload(&queue, plan);
    match sand.as_deref() {
        Some(s) => solver.encode(device.wgpu_device(), ctx.command_encoder(), &pipelines, target, plan, Some(s.height_view()), Some(s.seepage_view())),
        None => solver.encode(device.wgpu_device(), ctx.command_encoder(), &pipelines, target, plan, None, None),
    }
    if let Some(sp) = &surf {
        match sand.as_deref() {
            Some(s) => solver.encode_surf(device.wgpu_device(), ctx.command_encoder(), sp, Some(s.height_view())),
            None => solver.encode_surf(device.wgpu_device(), ctx.command_encoder(), sp, None),
        }
    }
    // F1: publish this frame's simulation look inputs (foam, drift, slope, rollers) into the water material's images.
    if let Some(look) = &frame.foam_look
        && let (Some(f), Some(d), Some(sl), Some(r)) = (
            images.get(&look.foam),
            images.get(&look.drift),
            images.get(&look.slope),
            images.get(&look.rollers),
        )
    {
        let (n, b) = (solver.cells, solver.blocks);
        if f.texture_descriptor.size.width == n
            && d.texture_descriptor.size.width == n
            && sl.texture_descriptor.size.width == n
            && r.texture_descriptor.size.width == b
        {
            let encoder = ctx.command_encoder();
            let mut copy = |from: &wgpu::Texture, mip: u32, to: &wgpu::Texture, side: u32| {
                encoder.copy_texture_to_texture(
                    TexelCopyTextureInfo { texture: from, mip_level: mip, origin: Origin3d::ZERO, aspect: TextureAspect::All },
                    TexelCopyTextureInfo { texture: to, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All },
                    Extent3d { width: side, height: side, depth_or_array_layers: 1 },
                );
            };
            copy(&solver.foam[solver.foam_read_index()], 0, &f.texture, n);
            copy(&solver.drift[solver.drift_read_index()], 0, &d.texture, n);
            copy(&solver.slope, 0, &sl.texture, n);
            copy(&solver.rollers[solver.roller_read_index()], 0, &r.texture, b);
        }
    }
    // S3c: the coarse surface mip for the CPU water query, after the surf passes wrote its mips.
    if let Some(level) = &frame.level {
        copy_level_readback(ctx.command_encoder(), &queue, solver, level, &grid_frame, &buffers);
    }
    // The sand step after the water and surf passes (`World.ts:37-41`), then SurfSense (`App.ts:677`).
    if let (Some(s), Some(ids)) = (sand.as_deref_mut(), &sand_pipes) {
        s.encode_step(
            device.wgpu_device(),
            &queue,
            ctx.command_encoder(),
            ids,
            &plan.sand,
            &solver.state_views[solver.state_read_index()],
            &solver.flow_view,
            &solver.solids_view,
        );
    }
    // C3: publish the sand's height change and wetness into the terrain's ground window textures (layer 3), after
    // the sand step; skipped with no terrain frames or while the publish pipeline compiles.
    let mut ground_published = false;
    if let (Some(s), true, Some(pipe), Some(layout)) = (sand.as_deref(), sand_on, ground_pipe, ground_layout_slot.as_ref())
        && let Some(pipeline) = cache.get_render_pipeline(pipe)
        && let (Some(delta_handle), Some(wet_handle)) = (frame.ground_delta.as_ref(), frame.ground_wet.as_ref())
        && let Some(delta) = images.get(delta_handle)
        && let Some(wet) = images.get(wet_handle)
    {
        ground_published = true;
        crate::ground_window::encode_publish(
            device.wgpu_device(),
            ctx.command_encoder(),
            pipeline,
            layout,
            s,
            &solver.surface_levels[0],
            &delta.texture_view,
            &wet.texture_view,
        );
    }
    if let (Some(ids), Some(sum)) = (sense_ids, buffers.get(&frame.sense))
        && let (Some(clear), Some(sense)) = (cache.get_compute_pipeline(ids.clear), cache.get_compute_pipeline(ids.sense))
    {
        let sum: &wgpu::Buffer = &sum.buffer;
        solver.encode_sense(device.wgpu_device(), ctx.command_encoder(), &SensePipelines { clear, sense }, sum);
    }
    // M3: the foam side the water level map reads: the one this frame's last surf pass (or move) left finished. The
    // map pass runs after this system on the GPU; the write lands before the frame's graph commands.
    if let Some(views) = views_slot.as_ref() {
        #[allow(clippy::cast_possible_truncation)] // 0 or 1
        let side = [solver.foam_read_index() as u32, 0, 0, 0];
        let bytes: Vec<u8> = side.iter().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_buffer(&views.foam_side, 0, &bytes);
    }
    gpu.sand_reset = sand_reset;
    // S1, G1: the square has stepped (and its sand reached the ground window): its looks may show from the next frame.
    if !gpu.stepped {
        gpu.stepped = true;
        #[cfg(test)]
        {
            gpu.first_step = Some((sand_on, surf.is_some()));
        }
        info!(
            "shore: the solver started: {} m square at ({:.1}, {:.1}), {}² water cells, sand {}, bed from {bed_from}",
            setup.frame.size,
            setup.frame.at.x,
            setup.frame.at.y,
            setup.cells,
            if sand_on { "on" } else { "off" },
        );
    }
    progress.set_stepped(Some(setup));
    if ground_published {
        progress.set_ground(Some(setup));
    }
}

/// Copies the readback mip of the solver's `surface` (`rg32float`) and `flow` (`rgba16float`) into its buffer
/// (padded rows; S3c, B1) and writes the grid's window frame into the buffer's trailer, so a readback carries its own
/// frame across a move.
fn copy_level_readback(
    encoder: &mut wgpu::CommandEncoder,
    queue: &RenderQueue,
    solver: &SolverGpu,
    level: &LevelReadbackOut,
    grid_frame: &ShoreFrame,
    buffers: &RenderAssets<GpuShaderBuffer>,
) {
    let Some(dst) = buffers.get(&level.buffer) else { return };
    let extent = Extent3d { width: level.side, height: level.side, depth_or_array_layers: 1 };
    let mut copy = |texture: &wgpu::Texture, offset: u64| {
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo { texture, mip_level: level.mip, origin: Origin3d::ZERO, aspect: TextureAspect::All },
            TexelCopyBufferInfo {
                buffer: &dst.buffer,
                layout: TexelCopyBufferLayout { offset, bytes_per_row: Some(level.row_bytes), rows_per_image: Some(level.side) },
            },
            extent,
        );
    };
    copy(&solver.surface, 0);
    let single = readback_bytes(level.side);
    copy(&solver.flow, single);
    queue.write_buffer(&dst.buffer, single * 2, &encode_readback_frame(grid_frame));
}

/// `RenderPipelineDescriptor` for one of the spray's raw passes.
fn spray_render_desc(label: &'static str, layout: BindGroupLayoutDescriptor, shader: Handle<Shader>, vs: &'static str, fs: &'static str, topology: PrimitiveTopology, target: ColorTargetState) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some(label.into()),
        layout: vec![layout],
        vertex: VertexState { shader: shader.clone(), entry_point: Some(vs.into()), buffers: vec![], ..Default::default() },
        fragment: Some(FragmentState { shader, entry_point: Some(fs.into()), targets: vec![Some(target)], ..Default::default() }),
        primitive: PrimitiveState { topology, ..PrimitiveState::default() },
        ..RenderPipelineDescriptor::default()
    }
}

fn premul_blend() -> BlendState {
    BlendState {
        color: BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::OneMinusSrcAlpha, operation: BlendOperation::Add },
        alpha: BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add },
    }
}

fn multiply_blend() -> BlendState {
    BlendState {
        color: BlendComponent { src_factor: BlendFactor::Dst, dst_factor: BlendFactor::Zero, operation: BlendOperation::Add },
        alpha: BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add },
    }
}

/// Queues the spray's pipelines (`Spray.ts:297-324`): the five sim compute pipelines and the two veil bakes, the two
/// landing marks, and the draw pipelines (copy, drops, sheets, shade, shadow) per colour target format.
fn queue_spray(shaders: Option<Res<ShoreSprayShaders>>, cache: Option<Res<PipelineCache>>, device: Option<Res<RenderDevice>>, views: Query<&ViewTarget>, mut gpu: ResMut<ShoreRenderGpu>) {
    if gpu.failed_feature {
        return;
    }
    let (Some(shaders), Some(cache), Some(device)) = (shaders, cache, device) else { return };
    if !device.features().contains(wgpu::Features::FLOAT32_FILTERABLE) {
        return;
    }
    if gpu.spray_pipes.is_none() {
        let comp = |label: &'static str, shader: &Handle<Shader>, entry: &'static str, layout: BindGroupLayoutDescriptor, zero: bool| ComputePipelineDescriptor {
            label: Some(label.into()),
            layout: vec![layout],
            shader: shader.clone(),
            shader_defs: vec![],
            entry_point: Some(entry.into()),
            zero_initialize_workgroup_memory: zero,
            ..ComputePipelineDescriptor::default()
        };
        gpu.spray_pipes = Some(SprayPipeIds {
            begin: cache.queue_compute_pipeline(comp("spray_begin", &shaders.sim, "spray_begin", sim_args_layout(), false)),
            move_: cache.queue_compute_pipeline(comp("spray_move", &shaders.sim, "spray_move", sim_layout(), false)),
            emit: cache.queue_compute_pipeline(comp("spray_emit", &shaders.sim, "spray_emit", sim_layout(), false)),
            surf: cache.queue_compute_pipeline(comp("spray_surf", &shaders.sim, "spray_surf", sim_layout(), false)),
            finish: cache.queue_compute_pipeline(comp("spray_finish", &shaders.sim, "spray_finish", sim_args_layout(), false)),
            veil_make: cache.queue_compute_pipeline(comp("spray_veil_make", &shaders.veil, "veil_make", veil_make_layout(), false)),
            veil_shrink: cache.queue_compute_pipeline(comp("spray_veil_shrink", &shaders.veil, "veil_shrink", veil_shrink_layout(), false)),
        });
    }
    let mark_target = ColorTargetState {
        format: TextureFormat::Rgba16Float,
        blend: Some(BlendState {
            color: BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Add },
            alpha: BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Max },
        }),
        write_mask: ColorWrites::ALL,
    };
    if gpu.spray_landing.is_none() {
        gpu.spray_landing = Some(SprayLandingIds {
            ring: cache.queue_render_pipeline(spray_render_desc("spray_ring", landing_layout(), shaders.landing.clone(), "spray_ring_vs", "spray_ring_fs", PrimitiveTopology::TriangleStrip, mark_target.clone())),
            speck: cache.queue_render_pipeline(spray_render_desc("spray_speck", landing_layout(), shaders.landing.clone(), "spray_speck_vs", "spray_speck_fs", PrimitiveTopology::TriangleStrip, mark_target)),
        });
    }
    for format in views.iter().map(ViewTarget::main_texture_format).chain(std::iter::once(TextureFormat::Rgba16Float)) {
        if gpu.spray_draw.contains_key(&format) {
            continue;
        }
        let premul = ColorTargetState { format, blend: Some(premul_blend()), write_mask: ColorWrites::ALL };
        let shade_target = ColorTargetState {
            format: TextureFormat::R8Unorm,
            blend: Some(multiply_blend()),
            write_mask: ColorWrites::RED,
        };
        let shadow_target = ColorTargetState {
            format,
            blend: Some(multiply_blend()),
            write_mask: ColorWrites::RED | ColorWrites::GREEN | ColorWrites::BLUE,
        };
        let copy_target = ColorTargetState { format: TextureFormat::Rgba16Float, blend: None, write_mask: ColorWrites::ALL };
        let ids = SprayDrawIds {
            copy: cache.queue_render_pipeline(spray_render_desc("spray_copy", copy_layout(), shaders.copy.clone(), "spray_copy_vs", "spray_copy_fs", PrimitiveTopology::TriangleList, copy_target)),
            drop: cache.queue_render_pipeline(spray_render_desc("spray_drop", drop_layout(), shaders.drops.clone(), "spray_drop_vs", "spray_drop_fs", PrimitiveTopology::TriangleStrip, premul.clone())),
            sheet: cache.queue_render_pipeline(spray_render_desc("spray_sheet", sheet_layout(), shaders.drops.clone(), "spray_sheet_vs", "spray_sheet_fs", PrimitiveTopology::TriangleList, premul)),
            shade: cache.queue_render_pipeline(spray_render_desc("spray_shade", shade_layout(), shaders.drops.clone(), "spray_shade_vs", "spray_shade_fs", PrimitiveTopology::TriangleStrip, shade_target)),
            shadow: cache.queue_render_pipeline(spray_render_desc("spray_shadow", shadow_layout(), shaders.drops.clone(), "spray_shadow_vs", "spray_shadow_fs", PrimitiveTopology::TriangleList, shadow_target)),
        };
        gpu.spray_draw.insert(format, ids);
    }
}

/// The spray's sim and landing pass (`Spray.ts:257-334`), after [`solve`] (it reads the solver and surf textures of
/// this frame). Bakes the veil on the first frame the pipelines are ready.
#[allow(clippy::too_many_arguments)]
fn spray_step(
    frame: Res<ShoreRenderFrame>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut gpu: ResMut<ShoreRenderGpu>,
    mut ctx: RenderContext,
) {
    let (Some(out), Some(pipes)) = (frame.spray.as_ref(), gpu.spray_pipes) else { return };
    let (Some(begin), Some(move_), Some(emit), Some(surf), Some(finish), Some(veil_make), Some(veil_shrink)) = (
        cache.get_compute_pipeline(pipes.begin),
        cache.get_compute_pipeline(pipes.move_),
        cache.get_compute_pipeline(pipes.emit),
        cache.get_compute_pipeline(pipes.surf),
        cache.get_compute_pipeline(pipes.finish),
        cache.get_compute_pipeline(pipes.veil_make),
        cache.get_compute_pipeline(pipes.veil_shrink),
    ) else {
        return;
    };
    let ShoreRenderGpu { solver, spray, spray_landing, sand, frame_moved, .. } = &mut *gpu;
    let (Some(spray), Some(solver)) = (spray.as_mut(), solver.as_ref()) else { return };
    // D3: a window move changed the spray's local frame; clear the landing map and the eye memory.
    if *frame_moved {
        spray.reset_after_move(ctx.command_encoder());
    }
    let (sand_height, sand_state): (&wgpu::TextureView, Option<&wgpu::TextureView>) = match (sand.as_ref(), frame.sand) {
        (Some(s), true) => (s.height_view(), Some(s.state_view())),
        _ => (&solver.sand_view, None),
    };
    let Some(landing) = spray_landing.as_ref() else { return };
    let (Some(ring), Some(speck)) = (cache.get_render_pipeline(landing.ring), cache.get_render_pipeline(landing.speck)) else { return };
    spray.surf_gain = out.amount;
    spray.min_px = out.min_px;
    spray.note_counts(out.counts[0], out.counts[1], out.counts[2], out.counts[3], out.time);
    for b in &out.bursts {
        spray.splashes.add(b.clone());
    }
    let encoder = ctx.command_encoder();
    let device = device.wgpu_device();
    spray.encode_veil(device, encoder, &SprayVeilPipelines { make: veil_make, shrink: veil_shrink });
    let rr = solver.roller_read_index();
    let inputs = SprayInputs {
        dt: out.dt,
        time: out.time,
        eye: out.eye,
        forward: out.forward,
        wind: out.wind,
        domain: out.domain,
        surface: &solver.surface_levels[0],
        flow: &solver.flow_view,
        slope: &solver.slope_view,
        rollers: &solver.roller_views[rr],
        solids: &solver.solids_view,
        sand_height,
        sand_state,
    };
    let compute = SprayComputePipelines { begin, move_, emit, surf, finish };
    let landing_pipes = SprayLandingPipelines { ring, speck };
    let rb: Option<&wgpu::Buffer> = buffers.get(&frame.spray_counts).map(|g| {
        let b: &wgpu::Buffer = &g.buffer;
        b
    });
    spray.encode_sim(device, &queue, encoder, &compute, &landing_pipes, &inputs, rb);
}

/// The spray's draw pass (`Spray.ts:339-418`), after the main transparent pass and before `EarlyPostProcess` (TAA,
/// DLSS): onto the finished water image while it is still HDR. Depth comes from the view's depth attachment for both
/// `depthScene` and `depthWater` (no opaque snapshot yet; "Where we differ").
#[allow(clippy::too_many_arguments)]
fn spray_draw(
    view: ViewQuery<(&ViewTarget, &ViewDepthStencilTexture, &ExtractedView, &ExtractedCamera, Option<&MainPassResolutionOverride>)>,
    frame: Res<ShoreRenderFrame>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut gpu: ResMut<ShoreRenderGpu>,
    mut ctx: RenderContext,
) {
    let (target, depth, extracted, camera, resolution) = view.into_inner();
    if camera.viewport.is_some() {
        return;
    }
    let Some(out) = frame.spray.as_ref() else { return };
    let format = target.main_texture_format();
    let ShoreRenderGpu { spray, solver, spray_draw, sand, .. } = &mut *gpu;
    let (Some(spray), Some(solver)) = (spray.as_mut(), solver.as_ref()) else { return };
    let sand_view: &wgpu::TextureView = match (sand.as_ref(), frame.sand) {
        (Some(s), true) => s.height_view(),
        _ => &solver.sand_view,
    };
    let Some(ids) = spray_draw.get(&format).copied() else { return };
    let (Some(copy), Some(drop), Some(sheet), Some(shade), Some(shadow)) = (
        cache.get_render_pipeline(ids.copy),
        cache.get_render_pipeline(ids.drop),
        cache.get_render_pipeline(ids.sheet),
        cache.get_render_pipeline(ids.shade),
        cache.get_render_pipeline(ids.shadow),
    ) else {
        return;
    };
    let Some(depth_view) = depth.attachment.depth_stencil_views().depth_only_view() else { return };
    // An upscaler (DLSS) draws the main pass into the corner of a full-size target: the spray goes there too.
    let size = sf_water_bevy::main_pass_extent(None, resolution, camera.physical_target_size.unwrap_or(bevy_math::UVec2::ONE));
    let view_proj = extracted.clip_from_world.unwrap_or_else(|| extracted.clip_from_view * extracted.world_from_view.to_matrix().inverse());
    let cam = SprayCamera { view_proj, position: extracted.world_from_view.translation(), world_from_local: out.world_from_local };
    // The target holds exposed light, Swash's shader writes 10 klx: its lights are handed over exposed.
    let exposed = |l: [f32; 3]| l.map(|c| c * SPRAY_LUX * camera.exposure);
    let light = SprayLight { sun: out.light.sun, illuminance: exposed(out.light.illuminance), ambient: exposed(out.light.ambient), ground: out.light.ground.map(exposed) };
    let targets = SprayTargets {
        color_view: target.main_texture_view(),
        color_format: format,
        width: size.x,
        height: size.y,
        depth_scene_view: depth_view,
        depth_water_view: depth_view,
        scene_offset: [0, 0],
        surface_view: &solver.surface_levels[0],
        sand_view,
    };
    let pipes = SprayDrawPipelines { copy, drop, sheet, shade, shadow };
    spray.encode_draw(device.wgpu_device(), &queue, ctx.command_encoder(), &targets, &cam, &light, &pipes);
}

/// A test's view of the filled bed and sand scene map (C2, `bed_tests.rs`).
#[cfg(test)]
pub(crate) struct BedReadback {
    pub cells: u32,
    /// The solver's bed texture (`r32float`), row-major.
    pub bed: Vec<f32>,
    pub sand_cells: u32,
    /// The sand-grid heights the jump flood reads (`r32float`), row-major.
    pub scene_height: Vec<f32>,
    /// The sand scene map (`rgba32float`: height, signed shore distance), row-major.
    pub scene: Vec<[f32; 4]>,
}

/// Whether `fill_bed` has still to run for this square.
#[cfg(test)]
pub(crate) fn test_bed_pending(render_world: &World) -> bool {
    render_world.get_resource::<ShoreRenderGpu>().is_some_and(|g| g.bed_fill_pending)
}

/// Whether the render world holds the solver's GPU textures (D3: freed on release).
#[cfg(test)]
pub(crate) fn test_solver_alive(render_world: &World) -> bool {
    render_world.get_resource::<ShoreRenderGpu>().is_some_and(|g| g.solver.is_some())
}

/// Warm-up frames the solve encoded for the current square: (total, most in one frame).
#[cfg(test)]
pub(crate) fn test_warmup_ran(render_world: &World) -> (usize, usize) {
    render_world.get_resource::<ShoreRenderGpu>().map_or((0, 0), |g| g.warmup_ran)
}

/// What the current square's first step ran with: (sand on, surf passes on); `None` before it.
#[cfg(test)]
pub(crate) fn test_first_step(render_world: &World) -> Option<(bool, bool)> {
    render_world.get_resource::<ShoreRenderGpu>().and_then(|g| g.first_step)
}

/// Grid moves the render world has applied (D3).
#[cfg(test)]
pub(crate) fn test_shift_count(render_world: &World) -> u32 {
    render_world.get_resource::<ShoreRenderGpu>().map_or(0, |g| g.shift_count)
}

/// The moving window as a test sees it: (state, warm-up seconds done, main-world moves, slowest move's CPU ms).
#[cfg(test)]
pub(crate) fn test_window(world: &World) -> Option<(WindowState, f32, u32, f32)> {
    let ws = world.get_resource::<ShoreWindowState>()?;
    let win = ws.window.as_ref()?;
    Some((win.state(), win.warmup_done(), ws.moves, ws.slowest_move_ms))
}

/// The moving window's rim targets after a move (rebuilt from the CPU bed), `None` before the first move.
#[cfg(test)]
pub(crate) fn test_rim(world: &World) -> Option<Arc<RimTargets>> {
    world.get_resource::<ShoreRuntime>()?.rim.clone()
}

/// Reads the solver's bed, the fill's sand-grid heights and the sand scene map back to the CPU.
#[cfg(test)]
pub(crate) fn test_read_bed(render_world: &mut World) -> Option<BedReadback> {
    let (cells, sand_cells) = {
        let gpu = render_world.get_resource::<ShoreRenderGpu>()?;
        (gpu.solver.as_ref()?.cells, gpu.sand.as_ref()?.cells)
    };
    let copy = |device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, width: u32, height: u32, bpp: u32| -> Vec<u8> {
        let row = width * bpp;
        let padded = row.div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shore.test.read"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("shore.test.read") });
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo { texture, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All },
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(height) },
            },
            Extent3d { width, height, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = buffer.slice(..).get_mapped_range().expect("mapped");
        let mut out = Vec::with_capacity((row * height) as usize);
        for row_index in 0..height as usize {
            let at = row_index * padded as usize;
            out.extend_from_slice(&mapped[at..at + row as usize]);
        }
        drop(mapped);
        buffer.unmap();
        out
    };
    let read = render_world.resource_scope(|world, gpu: Mut<ShoreRenderGpu>| {
        let device = world.resource::<RenderDevice>().wgpu_device();
        let queue: &RenderQueue = world.resource::<RenderQueue>();
        let solver = gpu.solver.as_ref()?;
        let sand = gpu.sand.as_ref()?;
        let bed_tex = gpu.bed_tex.as_ref()?;
        let bed = copy(device, queue, &solver.sand_height, cells, cells, 4);
        let scene_height = copy(device, queue, &bed_tex.scene_height, sand_cells, sand_cells, 4);
        let scene = copy(device, queue, &sand.scene, sand_cells, sand_cells, 16);
        Some((bed, scene_height, scene))
    })?;
    let f32s = |bytes: &[u8]| bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect::<Vec<f32>>();
    let bed = f32s(&read.0);
    let scene_height = f32s(&read.1);
    let scene = read.2.as_chunks::<16>().0.iter().map(|c| std::array::from_fn(|k| f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().expect("4 bytes")))).collect();
    Some(BedReadback { cells, bed, sand_cells, scene_height, scene })
}
