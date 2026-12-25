//! Water wiring (M6 W2; water-adapter.md "What replaces `SeaPlaneScaffold`"): the exterior's ocean
//! from `mw_water::MwWaterSource`, the CPU water query (`sf_water::WaterWorld`, stepped in
//! `FixedUpdate` before physics, bed = the resident terrain heights) and the GPU ocean
//! (`sf_water_bevy::WaterPlugin`) on the same seed, cascades and clock. `--water scaffold` keeps
//! the old flat sea (`SeaPlaneScaffold`) for A/B until WA-1 passes; `--water off` draws none.
//!
//! W3 (water-adapter.md "Openness and fetch on one sea plane", "Optics by region", "Interiors"):
//! the `water.shore` product baked at startup on a worker thread from the `LAND` wet mask (CPU
//! query and GPU waves calm toward shores and in enclosed water), the region optics map, interior
//! water as a `WaterSurface` pool at the cell's `WHGT`. The water has no fog of its own: the sky,
//! clouds and fog cover it after its draw (W-ORDER). The FFT tier follows `--quality`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bevy_app::{App, FixedUpdate, PostUpdate, Update};
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_log::{error, info};
use bevy_math::{Vec2, Vec3};
use bevy_time::{Fixed, Time, Virtual};
use bevy_transform::components::Transform;
use mw_water::{optics, optics_records, MwWaterSource, WaterIni};
use mw_world::ids;
use sf_records::RecordDb;
use sf_terrain_bevy::{TerrainHeightsMap, TerrainOrigin, TerrainSystems};
use sf_water::{BedHeights, Cascades, WaterQuery, OpticsMap, SeaWind, SeaWindSettings, ShoreField, ShoreSettings, ShoreWaves, WaterSource, WaterWorld, WaveTwin, WetMask, WindInput, WorldspaceWater};
use sf_water_bevy::{
    OceanSpectrum, OceanSurface, WaterCamera, WaterFrame, WaterLook, WaterPlugin, WaterQuality, WaterReflections, WaterRegionsInput, WaterShoreInput,
    WaterLightTransmittance, WaterMediums, WaterSurface, WaterSystems,
};
use sf_sky_bevy::sf_sky::{RenderPath, SkyLight};
use sf_sky_bevy::{ActiveRenderPath, CurrentSky, MoonLight, SunLight};
use sf_world::{Worldspace, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};
use tes3::esp::{Cell, GameSetting, GameSettingValue, Landscape};

use mw_game_core::exterior::ExteriorCamera;
/// The sea's wind input (W-WIND): the exterior copies the weather's `WindField` mean wind into it.
pub use sf_water_bevy::WaterWind;
/// The rain on the water (R1): the exterior feeds the weather's rain into it (0 indoors).
pub use sf_water_bevy::WaterRain;
/// The water crate's tunables (`water.gate.*`, CW-10a; `water.underwater`, `water.medium.*`, U1), for the app's tunables catalog.
pub use sf_water_bevy::TUNABLES as WATER_TUNABLES;
/// RF-6: the waterfalls' droplets and mist (`bind_falls`).
pub use sf_water_fx_bevy::TUNABLES as WATER_SPRAY_TUNABLES;
/// U5b2: the caustics pass's tunables (`bind_caustics`) and the plane depths and fades.
pub use sf_water_bevy::CAUSTICS_TUNABLES as WATER_CAUSTICS_TUNABLES;
pub use sf_water::caustics::TUNABLES as WATER_CAUSTICS_LOOK_TUNABLES;
/// U6b2: the shafts volume's tunables (`bind_shafts`: switch, slices, history) and its near, far
/// and strength (`sf_water::shafts`).
pub use sf_water_bevy::SHAFTS_TUNABLES as WATER_SHAFTS_TUNABLES;
pub use sf_water::shafts::TUNABLES as WATER_SHAFTS_LOOK_TUNABLES;
/// TUN-W: the water core's own list (lake/river mesh `water.lake.*`/`water.river.*`, shore
/// `water.surf*`/`water.shore.*`, breath), the lens' (`water.lens.*`) and the waterline's
/// (`water.waterline.*`), for the app's tunables catalog.
pub use sf_water::TUNABLES as WATER_CORE_TUNABLES;
pub use sf_water::lens::TUNABLES as WATER_LENS_LOOK_TUNABLES;
pub use sf_water::waterline::TUNABLES as WATERLINE_TUNABLES;
/// The water level map's layout (`water.level_map.*`, M1), read into `sf_water::LevelMapLayout`.
pub use sf_water::level_map::TUNABLES as WATER_LEVEL_MAP_TUNABLES;

/// TUN-W: every tunables list of the water and swim lane, keyed as the app's catalog keys it
/// (`mw_devtools_bevy::perf::tunables::CATALOG`); its tests check each def is catalogued and
/// registered by the water setup.
pub const LANE_TUNABLES: &[(&str, &[&dyn sf_tunables_bevy::sf_tunables::AnyDef])] = &[
    ("sf_water", WATER_CORE_TUNABLES),
    ("sf_water::lens", WATER_LENS_LOOK_TUNABLES),
    ("sf_water::waterline", WATERLINE_TUNABLES),
    ("sf_water::caustics", WATER_CAUSTICS_LOOK_TUNABLES),
    ("sf_water::shafts", WATER_SHAFTS_LOOK_TUNABLES),
    ("sf_water::level_map", WATER_LEVEL_MAP_TUNABLES),
    ("sf_water::joins", sf_water::joins::TUNABLES),
    ("sf_water::buoyancy", sf_water::buoyancy::TUNABLES),
    ("sf_water::swim", crate::swim::TUNABLES),
    ("sf_water::breath", crate::breath::TUNABLES),
    ("sf_water_bevy", WATER_TUNABLES),
    ("sf_water_fx_bevy", WATER_SPRAY_TUNABLES),
    ("sf_water_bevy::caustics", WATER_CAUSTICS_TUNABLES),
    ("sf_water_bevy::shafts", WATER_SHAFTS_TUNABLES),
    ("sf_buoyancy_bevy", crate::float::TUNABLES),
    ("mw_water::sea_state", SEA_STATE_TUNABLES),
    ("mw_water::optics", WATER_OPTICS_TUNABLES),
    ("mw_environment_bevy::worldgen_water", crate::worldgen_water::TUNABLES),
    ("sf_controller::swim", crate::swim::SPEED_TUNABLES),
    ("sf_action::swim", crate::swim::STROKE_TUNABLES),
    ("mw_environment_bevy::water_fx", crate::water_fx::TUNABLES),
];
/// The water surfaces' material: the exterior's catalog warm-up precaches it (pipeline-warmup.md W4b1).
pub use sf_water_bevy::WaterMaterial;

/// `--water`: which sea the exterior draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum WaterMode {
    /// The FFT ocean (W2).
    #[default]
    On,
    /// The flat `SeaPlaneScaffold` (A/B until WA-1 passes).
    Scaffold,
    /// No sea.
    Off,
}

static MODE: AtomicU8 = AtomicU8::new(0);
/// `--water-wind` in mm/s (0 = the default).
static WIND: AtomicU32 = AtomicU32::new(0);

/// Set from the command line before the exterior app is built.
pub fn set_mode(mode: WaterMode, wind: Option<f32>) {
    MODE.store(mode as u8, Ordering::Relaxed);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    WIND.store(wind.map_or(0, |w| (w.clamp(0.0, 60.0) * 1000.0) as u32), Ordering::Relaxed);
}

pub fn mode() -> WaterMode {
    match MODE.load(Ordering::Relaxed) {
        1 => WaterMode::Scaffold,
        2 => WaterMode::Off,
        _ => WaterMode::On,
    }
}

/// The sea's wind before the weather's first frame, and always with `--off seawind` (W-WIND): a steady
/// sea breeze, m/s, blowing toward the north-east.
const DEFAULT_WIND: f32 = 7.0;
/// One seed for the GPU ocean and the CPU twin (the twin is the GPU's cascade 0 by construction).
pub const SEED: u32 = 0x5EA0_0001;

/// The CPU water query and its clock.
#[derive(Resource)]
pub struct Water {
    pub world: WaterWorld,
    pub time: f64,
}

/// The folder of river files ([`WaterInputs::with_rivers`]).
pub const RIVERS_DIR: &str = "water";

/// What the water needs from the records, gathered while the `RecordDb` is at hand (main.rs).
#[derive(Default)]
pub struct WaterInputs {
    /// The exterior's wet mask at sea level (the shore bake's input).
    mask: Option<WetMask>,
    /// Optics record index by exterior cell (before the shore bake: each region's open-water record).
    regions: Option<OpticsMap>,
    /// The cell bounds and `REGN` names, for the shore bake's openness-aware optics map (WA-10).
    cells: Option<CellRegions>,
    /// A generated world's lakes and rivers (`worldgen_water`, GW-3).
    guide: Option<sf_worldgen::water::GuideWater>,
    /// The records' running waters (`sf.water.network`) the bake has solved, and the rivers they stand for.
    pub(crate) running: Vec<(crate::water_network::Waters, Vec<String>)>,
    /// The river files some of them stand for, by path: drawn after all where the running water is not there ([`add`]).
    stood_for: Vec<(String, sf_worldgen::water::GuideWater)>,
    /// The `fSwimHeightScale` game setting, when the records have it (`swim.enter_fraction`, FL-5c2).
    swim_height_scale: Option<f32>,
    /// `fHoldBreathTime` and `fSuffocationDamage`, when the records have them (`swim.breath.*`, SW-8).
    hold_breath: Option<f32>,
    suffocation: Option<f32>,
    /// Item record weights, for floating items' density (`float`, buoyancy BY-6).
    items: mw_physics::ItemRecords,
    /// The foam pictures of the files ([`foam_textures`]), as asset paths in name order.
    foam_files: Vec<String>,
    /// The sea when it is not the exterior's: a test level's own ([`Self::with_sea`]).
    sea: Option<SeaInput>,
}

/// A sea in another worldspace than the exterior (a synthetic level's `sea`): where, its rest level and its own wind.
#[derive(Clone, Debug, PartialEq)]
pub struct SeaInput {
    pub worldspace: WorldspaceId,
    /// World Y of the rest surface, metres.
    pub level: f32,
    /// The wind that raises its swell (`water.sea_wind_mps` starts at its speed, at the preset layer).
    pub wind: WindInput,
}

/// Where the sea is: the exterior's, or a level's ([`SeaInput`]). Read by the systems that drive the one sea.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct SeaPlace {
    pub worldspace: WorldspaceId,
    /// World Y of the rest surface, metres.
    pub level: f32,
}

/// The pictures the foam can be cut from (FO-1): every `.png` of [`sf_water_bevy::foam::FOAM_DIR`] in the files, a mod's
/// beside the game's, as asset paths in name order. One more file is one more choice of `water.foam.texture`.
#[must_use]
pub fn foam_textures(vfs: &sf_vfs::Vfs) -> Vec<String> {
    vfs.read_dir(sf_water_bevy::foam::FOAM_DIR)
        .into_iter()
        .filter_map(|entry| match entry {
            sf_vfs::DirEntry::File(path) if std::path::Path::new(path.as_str()).extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) => Some(path.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

/// The baked ground's shapes (`sf.terrain.ground_shape`) on the `LAND` heights, which know nothing of them: a bed cut
/// below the sea is sea.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub(crate) fn shape_lands(lands: &mut [((i32, i32), Vec<f32>)], ground: &sf_terrain_bevy::sf_terrain::GroundShapes) {
    use mw_world::convert::{CELL_UNITS, UNIT_METERS_F64};
    use mw_world::terrain::LAND_VERTS;
    if ground.is_empty() {
        return;
    }
    let (ws, verts) = (ids::exterior(), LAND_VERTS);
    let (cell_m, step) = (CELL_UNITS * UNIT_METERS_F64, CELL_UNITS * UNIT_METERS_F64 / (verts - 1) as f64);
    for ((cx, cy), heights) in lands {
        for (k, h) in heights.iter_mut().enumerate() {
            let (x, y) = (f64::from(*cx) * cell_m + (k % verts) as f64 * step, f64::from(*cy) * cell_m + (k / verts) as f64 * step);
            let m = (f64::from(*h) * UNIT_METERS_F64) as f32;
            let shaped = ground.height(&ws, x, y, m);
            if shaped.to_bits() != m.to_bits() {
                *h = (f64::from(shaped) / UNIT_METERS_F64) as f32;
            }
        }
    }
}

impl WaterInputs {
    /// The sea is `sea`'s, on the shore of `mask` (its ground; `None`: open sea everywhere), instead of the exterior's: the
    /// exterior's wet mask, regions and rivers are dropped (they are its own).
    #[must_use]
    pub fn with_sea(mut self, sea: SeaInput, mask: Option<WetMask>) -> Self {
        self.mask = mask;
        self.regions = None;
        self.cells = None;
        self.guide = None;
        self.stood_for.clear();
        self.sea = Some(sea);
        self
    }

    /// A generated world's lakes and rivers (a guide's `water.json`), spawned as mesh bodies (`worldgen_water`).
    #[must_use]
    pub fn with_guide_water(mut self, guide: Option<sf_worldgen::water::GuideWater>) -> Self {
        self.guide = guide;
        self
    }

    /// The rivers of an authored world (water-river-flow.md RF-V): every `.json` of the files' [`RIVERS_DIR`]
    /// (`sf_worldgen::water`'s format, a mod's files beside the game's), added to the guide's. A file that does not
    /// read is left out with an error.
    #[must_use]
    pub fn with_rivers(mut self, vfs: &sf_vfs::Vfs) -> Self {
        // The same files also carry the foam's pictures (`foam_textures`).
        self.foam_files = foam_textures(vfs);
        for entry in vfs.read_dir(RIVERS_DIR) {
            let sf_vfs::DirEntry::File(path) = entry else { continue };
            if !std::path::Path::new(path.as_str()).extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
                continue;
            }
            let read = vfs.read(&path).map_err(|e| e.to_string());
            match read.and_then(|bytes| sf_worldgen::water::GuideWater::from_reader(bytes.as_slice()).map_err(|e| e.to_string())) {
                Ok(file) => {
                    info!("rivers: {}: {} rivers, {:.2} km", path.as_str(), file.rivers.len(), file.river_length_m() / 1000.0);
                    if self.running.iter().any(|(_, rivers)| rivers.iter().any(|r| r.eq_ignore_ascii_case(path.as_str()))) {
                        self.stood_for.push((path.as_str().to_owned(), file));
                    } else {
                        self.guide.get_or_insert_default().add(file);
                    }
                }
                Err(e) => bevy_log::error!("rivers: {}: {e}; left out", path.as_str()),
            }
        }
        self
    }

    /// The records' running waters on the baked ground of `store`; before [`Self::with_rivers`]. One the bake has not solved,
    /// or solved for another ground or setting, is left out by [`add`], with the rivers it stands for drawn as before.
    #[must_use]
    pub fn with_running(mut self, db: &RecordDb, store: &sf_bake::Store, manifest: &sf_bake::Manifest) -> Self {
        use sf_water::network::world::{WorldWater, baked_ground, kept_in};
        for (id, water) in db.iter::<WorldWater>() {
            let folder = kept_in(store.root(), id.as_str());
            let worldspace = WorldspaceId::new(&water.worldspace);
            let told = id.clone();
            let ground = baked_ground(sf_terrain_bevy::sf_terrain::bake::BakedTerrain::new(store.clone(), manifest, worldspace.clone()), move |e| bevy_log::error!("water {told}: ground not read, {e}"));
            let job = water.job(ground.clone(), &sf_water::NetworkSettings::default());
            let told = id.clone();
            let solids = sf_water::solids::kept(store, manifest, &worldspace, move |e| bevy_log::error!("water {told}: what stands in it not read, {e}"));
            let waters = crate::water_network::Waters { id: id.clone(), worldspace, ground, solids: Some(solids), inflows: job.inflows, outlets: job.outlets, pools: job.pools, cell_m: water.cell_m, folder: Some(folder) };
            self.running.push((waters, water.replaces.clone()));
        }
        self
    }

    /// The wet mask from every `LAND` and the region map from the exterior cells (~0.1 s; nothing
    /// unless the FFT ocean is on).
    pub fn build(db: &RecordDb) -> Self {
        if mode() != WaterMode::On {
            return Self::default();
        }
        let t = Instant::now();
        let crate::breath::BreathGmsts { hold_s: hold_breath, damage_per_s: suffocation, swim_height_scale } = game_settings(db);
        let items = mw_physics::ItemRecords::new(db);
        let mut lands: Vec<((i32, i32), Vec<f32>)> = db.iter::<Landscape>().map(|(_, l)| (l.grid, mw_world::terrain::LandData::decode(l).heights)).collect();
        shape_lands(&mut lands, &sf_terrain_bevy::sf_terrain::GroundShapes::from_db(db));
        let regions: HashMap<(i32, i32), String> =
            db.iter::<Cell>().filter(|(_, c)| !c.is_interior()).filter_map(|(_, c)| Some((c.data.grid, c.region.clone()?))).collect();
        let Some(bounds) = mw_water::cell_bounds(lands.iter().map(|(g, _)| *g).chain(regions.keys().copied())) else {
            return Self { swim_height_scale, hold_breath, suffocation, items, ..Self::default() };
        };
        let mask = mw_water::wet_mask(bounds, lands.iter().map(|(g, h)| (*g, h.as_slice())));
        // No openness until the shore bake: swamp regions start with their open-water record.
        let map = mw_water::optics_map(bounds, |x, y| regions.get(&(x, y)).cloned(), |_, _| None, 0.0);
        info!("water: wet mask {}x{} ({} LAND cells), regions {}x{} in {:.2} s", mask.width, mask.height, lands.len(), map.width, map.height, t.elapsed().as_secs_f32());
        Self { mask: Some(mask), regions: Some(map), cells: Some((bounds, regions)), swim_height_scale, hold_breath, suffocation, items, ..Self::default() }
    }
}

/// The swimming and breath game settings `db` has.
fn game_settings(db: &RecordDb) -> crate::breath::BreathGmsts {
    let float = |name: &str| match db.get::<GameSetting>(&sf_records::RecordId::new(name)).map(|g| &g.value) {
        Some(GameSettingValue::Float(v)) => Some(*v),
        _ => None,
    };
    crate::breath::BreathGmsts { hold_s: float("fHoldBreathTime"), damage_per_s: float("fSuffocationDamage"), swim_height_scale: float("fSwimHeightScale") }
}

/// What a start with `db` writes to the `swim.*` tunables ([`add`]), in a store that has them, without an app.
pub fn set_game_settings(tunables: &mut sf_tunables_bevy::Tunables, db: &RecordDb) {
    let settings = game_settings(db);
    crate::swim::set_game_settings(tunables, settings.swim_height_scale);
    crate::breath::set_game_settings(tunables, settings);
}

/// The shore bake running on a worker thread (water-adapter.md: ~1 s, gate ≤ 10 s cold), with the
/// optics map re-derived from its openness (swamp only on enclosed water, WA-10 item 4).
#[derive(Resource)]
struct ShoreBake(Option<(JoinHandle<ShoreProduct>, Instant)>);

/// The shore bake's products: the field and the optics map from its openness.
type ShoreProduct = (ShoreField, Option<OpticsMap>);
/// Exterior cell bounds and `REGN` names by cell grid.
type CellRegions = ((i32, i32, i32, i32), HashMap<(i32, i32), String>);

/// Interior water levels (engine Y, metres) by worldspace (`HAS_WATER` + `WHGT`).
#[derive(Resource)]
struct Pools {
    levels: HashMap<WorldspaceId, f32>,
    look: WaterLook,
    /// The pool entity of the active interior.
    current: Option<(WorldspaceId, Entity)>,
}

/// The FFT tier: `water.quality` (the quality preset's level) bound live into `WaterQuality`, which
/// re-sizes the wave images when it changes, and `water.cascades` over its cascade count (BG-523).
/// Returns the start's tier (insert it with the plugin).
pub fn bind_quality(app: &mut App) -> WaterQuality {
    use crate::quality_tunables::{WATER_QUALITY, water_quality};
    use sf_tunables_bevy::TunablesAppExt;
    let id = app.add_tunable(&WATER_QUALITY).id();
    let tier = water_quality(app.world().resource::<sf_tunables_bevy::Tunables>().read(id));
    let _bound = app.add_tunable(&WATER_QUALITY).bind_resource(|q: &mut WaterQuality, v| *q = water_quality(v));
    let _cascades = app.add_tunable(&sf_water_bevy::WATER_CASCADES).bind_resource(|c: &mut sf_water_bevy::WaterCascades, v| c.0 = v);
    tier
}

/// The water chain's visibility gate (CW-10a, `sf_water_bevy::gate`): `water.gate.visible` (off by
/// default), its box margin and the idle FFT period, live both ways into `WaterGateSettings`.
pub(crate) fn bind_gate(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::{WaterGateSettings, WATER_GATE_IDLE_FFT_S, WATER_GATE_MARGIN_M, WATER_GATE_VISIBLE};
    let _on = app.add_tunable(&WATER_GATE_VISIBLE).bind_resource(|g: &mut WaterGateSettings, v| g.enabled = v);
    let _margin = app.add_tunable(&WATER_GATE_MARGIN_M).bind_resource(|g: &mut WaterGateSettings, v| g.margin_m = v);
    let _idle = app.add_tunable(&WATER_GATE_IDLE_FFT_S).bind_resource(|g: &mut WaterGateSettings, v| g.idle_fft_s = v);
}

/// How the water's screen passes run (`sf_water_bevy::WaterPassSettings`; cost switches, same
/// picture): `water.velocity.depth_test` and `water.targets.render_resolution`, live.
pub(crate) fn bind_passes(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::{WaterPassSettings as P, WATER_TARGETS_RENDER_RESOLUTION, WATER_VELOCITY_DEPTH_TEST};
    let _velocity = app.add_tunable(&WATER_VELOCITY_DEPTH_TEST).bind_resource(|p: &mut P, v| p.velocity_depth_test = v);
    let _targets = app.add_tunable(&WATER_TARGETS_RENDER_RESOLUTION).bind_resource(|p: &mut P, v| p.targets_render_resolution = v);
}

/// The water level map's layout (`sf_water::level_map::{LEVELS, TEXELS, FINEST_M}`, M1-M2): live into
/// `sf_water_bevy::LevelMapSettings`; the render world rebuilds the map's textures when it changes.
pub(crate) fn bind_level_map(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::level_map::{FINEST_M, LEVELS, TEXELS};
    use sf_water_bevy::LevelMapSettings as L;
    let _levels = app.add_tunable(&LEVELS).bind_resource(|s: &mut L, v| s.levels = v);
    let _texels = app.add_tunable(&TEXELS).bind_resource(|s: &mut L, v| s.texels = v);
    let _finest = app.add_tunable(&FINEST_M).bind_resource(|s: &mut L, v| s.finest_m = v);
}

/// The clipmap's shape (M4, `sf_water_bevy::{WATER_CLIPMAP_BASE_SPACING, WATER_CLIPMAP_RINGS}`):
/// read at start into `ClipmapSettings` (the mesh is built once from it, the shader reads it live).
pub(crate) fn bind_clipmap(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::{ClipmapSettings, WATER_CLIPMAP_BASE_SPACING, WATER_CLIPMAP_RINGS};
    let _base = app.add_tunable(&WATER_CLIPMAP_BASE_SPACING).bind_resource(|c: &mut ClipmapSettings, v| c.base_spacing = v);
    let _rings = app.add_tunable(&WATER_CLIPMAP_RINGS).bind_resource(|c: &mut ClipmapSettings, v| c.rings = v);
}

/// The camera medium (underwater U1, `sf_water_bevy::WaterMedium`): `water.underwater` (on by
/// default; off = always above) and its 1 cm hysteresis, live into `WaterMediumSettings`; the
/// underwater post's light falloff and sky fill (U3), live too.
pub(crate) fn bind_medium(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::waterline::{CREST_HS, FILM_STRENGTH, FILM_TINT, MARGIN_M, MENISCUS_PX, REFRACT_BAND_PX, REFRACT_PX, SOFT_BAND, SOFT_DARK, SOFT_SKY};
    use sf_water_bevy::{WaterMediumSettings, WATER_MEDIUM_HYSTERESIS_M, WATER_UNDERWATER, WATER_UNDERWATER_KD_SCALE, WATER_UNDERWATER_SKY_FILL};
    let _on = app.add_tunable(&WATER_UNDERWATER).bind_resource(|m: &mut WaterMediumSettings, v| m.enabled = v);
    app.add_feature_switch(&sf_water_bevy::UNDERWATER);
    let _band = app.add_tunable(&WATER_MEDIUM_HYSTERESIS_M).bind_resource(|m: &mut WaterMediumSettings, v| m.hysteresis_m = v);
    let _kd = app.add_tunable(&WATER_UNDERWATER_KD_SCALE).bind_resource(|m: &mut WaterMediumSettings, v| m.kd_scale = v);
    let _fill = app.add_tunable(&WATER_UNDERWATER_SKY_FILL).bind_resource(|m: &mut WaterMediumSettings, v| m.sky_fill = v);
    // U4a: the waterline on a split camera (live switch; `--off waterline` writes it off), its grid.
    let _line = app.add_tunable(&sf_water_bevy::WATER_WATERLINE).bind_resource(|m: &mut WaterMediumSettings, v| m.waterline = v);
    app.add_feature_switch(&sf_water_bevy::WATERLINE);
    // U2: the surface seen from below (live switch; `--off waterbelow` writes it off).
    let _below = app.add_tunable(&sf_water_bevy::WATER_BELOW).bind_resource(|m: &mut WaterMediumSettings, v| m.below = v);
    app.add_feature_switch(&sf_water_bevy::BELOW);
    // WT-3b: the water fog on translucents (live switch; off = they keep the air's fog under water).
    let _translucents = app.add_tunable(&sf_water_bevy::WATER_TRANSLUCENT_FOG).bind_resource(|m: &mut WaterMediumSettings, v| m.translucent_fog = v);
    app.add_feature_switch(&sf_water_bevy::TRANSLUCENT_FOG);
    let _grid = app.add_tunable(&sf_water::waterline::WATERLINE_GRID).bind_resource(|m: &mut WaterMediumSettings, v| m.waterline_grid = v);
    let _steps = app.add_tunable(&sf_water::waterline::WATERLINE_ITERATIONS).bind_resource(|m: &mut WaterMediumSettings, v| m.waterline_iterations = v);
    // U4c: the meniscus film and its refraction above the line (the water quality tier zeroes the
    // refraction below High in the render world).
    let _film_w = app.add_tunable(&MENISCUS_PX).bind_resource(|m: &mut WaterMediumSettings, v| m.meniscus_px = v);
    let _film_k = app.add_tunable(&FILM_STRENGTH).bind_resource(|m: &mut WaterMediumSettings, v| m.film_strength = v);
    let _film_tint = app.add_tunable(&FILM_TINT).bind_resource(|m: &mut WaterMediumSettings, v| m.film_tint = v);
    let _refract = app.add_tunable(&REFRACT_PX).bind_resource(|m: &mut WaterMediumSettings, v| m.refract_px = v);
    let _band = app.add_tunable(&REFRACT_BAND_PX).bind_resource(|m: &mut WaterMediumSettings, v| m.refract_band_px = v);
    // U4e: the soft line across the lens (live switch; off = the film above).
    let _soft = app.add_tunable(&sf_water_bevy::WATER_WATERLINE_SOFT).bind_resource(|m: &mut WaterMediumSettings, v| m.soft = v);
    app.add_feature_switch(&sf_water_bevy::WATERLINE_SOFT);
    let _soft_band = app.add_tunable(&SOFT_BAND).bind_resource(|m: &mut WaterMediumSettings, v| m.soft_band = v);
    let _soft_dark = app.add_tunable(&SOFT_DARK).bind_resource(|m: &mut WaterMediumSettings, v| m.soft_dark = v);
    let _soft_sky = app.add_tunable(&SOFT_SKY).bind_resource(|m: &mut WaterMediumSettings, v| m.soft_sky = v);
    // U4d: the drive band (the post runs wherever a wave may cross the lens).
    let _crest = app.add_tunable(&CREST_HS).bind_resource(|m: &mut WaterMediumSettings, v| m.crest_hs = v);
    let _margin = app.add_tunable(&MARGIN_M).bind_resource(|m: &mut WaterMediumSettings, v| m.margin_m = v);
    // W-LENS2: the lens droplets after surfacing.
    bind_lens(app);
    // U5b2: the caustics under the water.
    bind_caustics(app);
    // U6b2: the light shafts under the water.
    bind_shafts(app);
}

/// W-LENS2: the lens droplets after surfacing (live switch; `--off lensdrops` writes it off), the
/// wetness rule and the drops' look, live into `WaterLensSettings`.
fn bind_lens(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::lens::{BLUR, DENSITY, DURATION_S, FULL_AFTER_S, MIN_WET, REFRACT, TRAIL_SPEED};
    use sf_water_bevy::WaterLensSettings as L;
    let _on = app.add_tunable(&sf_water_bevy::WATER_LENS).bind_resource(|l: &mut L, v| l.lens.enabled = v);
    app.add_feature_switch(&sf_water_bevy::LENS);
    let _dry = app.add_tunable(&DURATION_S).bind_resource(|l: &mut L, v| l.lens.duration_s = v);
    let _full = app.add_tunable(&FULL_AFTER_S).bind_resource(|l: &mut L, v| l.lens.full_after_s = v);
    let _dip = app.add_tunable(&MIN_WET).bind_resource(|l: &mut L, v| l.lens.min_wet = v);
    let _cells = app.add_tunable(&DENSITY).bind_resource(|l: &mut L, v| l.density = v);
    let _refract = app.add_tunable(&REFRACT).bind_resource(|l: &mut L, v| l.refract = v);
    let _blur = app.add_tunable(&BLUR).bind_resource(|l: &mut L, v| l.blur = v);
    let _speed = app.add_tunable(&TRAIL_SPEED).bind_resource(|l: &mut L, v| l.trail_speed = v);
}

/// U5b2: the caustics raster (`sf_water_bevy::caustics`): `water.caustics` (live switch; `--off caustics`
/// writes it off), its planes, fold clamp and landing margin, and the plane depths and fades
/// (`sf_water::caustics`), live into `WaterCausticsSettings`. The tier comes from [`bind_quality`]'s
/// `WaterQuality`, which the pass reads in extract (Low: none; it caps the planes).
fn bind_caustics(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::caustics::{DEPTH_MAX_M, DEPTH_MIN_M, FADE_IN_M, FADE_START_M, MIP_BLEND_M, MIP_PLANE_M, VIEW_FADE_END_M, VIEW_FADE_START_M};
    use sf_water_bevy::{
        WaterCausticsSettings as C, WATER_CAUSTICS, WATER_CAUSTICS_LAND_ONCE, WATER_CAUSTICS_MARGIN_M, WATER_CAUSTICS_MAX_RATIO, WATER_CAUSTICS_PLANES, WATER_CAUSTICS_EVERY_PLANE,
        WATER_CAUSTICS_STRENGTH, WATER_CAUSTICS_DEPTH_MODE, WATER_CAUSTICS_MIP_DOWNSAMPLE,
    };
    let _on = app.add_tunable(&WATER_CAUSTICS).bind_resource(|c: &mut C, v| c.enabled = v);
    app.add_feature_switch(&sf_water_bevy::CAUSTICS);
    let _planes = app.add_tunable(&WATER_CAUSTICS_PLANES).bind_resource(|c: &mut C, v| c.planes = v);
    let _clamp = app.add_tunable(&WATER_CAUSTICS_MAX_RATIO).bind_resource(|c: &mut C, v| c.max_ratio = v);
    let _margin = app.add_tunable(&WATER_CAUSTICS_MARGIN_M).bind_resource(|c: &mut C, v| c.margin_m = v);
    let _strength = app.add_tunable(&WATER_CAUSTICS_STRENGTH).bind_resource(|c: &mut C, v| c.strength = v);
    let _land = app.add_tunable(&WATER_CAUSTICS_LAND_ONCE).bind_resource(|c: &mut C, v| c.land_once = v);
    let _every = app.add_tunable(&WATER_CAUSTICS_EVERY_PLANE).bind_resource(|c: &mut C, v| c.every_plane = v);
    app.add_feature_switch(&sf_water_bevy::CAUSTICS_EVERY_PLANE);
    let _mode = app.add_tunable(&WATER_CAUSTICS_DEPTH_MODE).bind_resource(|c: &mut C, v| c.depth_mode = sf_water_bevy::CausticsDepthMode::from_name(v));
    let _plane = app.add_tunable(&MIP_PLANE_M).bind_resource(|c: &mut C, v| c.look.mip_plane_m = v);
    let _blend = app.add_tunable(&MIP_BLEND_M).bind_resource(|c: &mut C, v| c.look.mip_blend_m = v);
    let _chain = app.add_tunable(&WATER_CAUSTICS_MIP_DOWNSAMPLE).bind_resource(|c: &mut C, v| c.mip_downsample = v);
    let _min = app.add_tunable(&DEPTH_MIN_M).bind_resource(|c: &mut C, v| c.look.depth_min_m = v);
    let _max = app.add_tunable(&DEPTH_MAX_M).bind_resource(|c: &mut C, v| c.look.depth_max_m = v);
    let _in = app.add_tunable(&FADE_IN_M).bind_resource(|c: &mut C, v| c.look.fade_in_m = v);
    let _out = app.add_tunable(&FADE_START_M).bind_resource(|c: &mut C, v| c.look.fade_start_m = v);
    let _near = app.add_tunable(&VIEW_FADE_START_M).bind_resource(|c: &mut C, v| c.look.view_fade_start_m = v);
    let _far = app.add_tunable(&VIEW_FADE_END_M).bind_resource(|c: &mut C, v| c.look.view_fade_end_m = v);
}

/// U6b2: the shafts volume (`sf_water_bevy::shafts`): `water.shafts` (live switch; `--off watershafts`
/// writes it off), its slices and history weight, and its near, far and strength (`sf_water::shafts`),
/// live into `WaterShaftsSettings`. The tier comes from [`bind_quality`]'s `WaterQuality`, which the
/// pass reads in extract (Low and Medium: none).
fn bind_shafts(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::shafts::{FAR_M, NEAR_M, STRENGTH};
    use sf_water_bevy::{WaterShaftsSettings as S, WATER_SHAFTS, WATER_SHAFTS_HISTORY, WATER_SHAFTS_SLICES};
    let _on = app.add_tunable(&WATER_SHAFTS).bind_resource(|s: &mut S, v| s.enabled = v);
    app.add_feature_switch(&sf_water_bevy::SHAFTS);
    let _slices = app.add_tunable(&WATER_SHAFTS_SLICES).bind_resource(|s: &mut S, v| s.slices = v);
    let _history = app.add_tunable(&WATER_SHAFTS_HISTORY).bind_resource(|s: &mut S, v| s.history = v);
    let _near = app.add_tunable(&NEAR_M).bind_resource(|s: &mut S, v| s.core.near_m = v);
    let _far = app.add_tunable(&FAR_M).bind_resource(|s: &mut S, v| s.core.far_m = v);
    let _strength = app.add_tunable(&STRENGTH).bind_resource(|s: &mut S, v| s.core.strength = v);
}

/// The shore product's tunables (TUN-W), registered so the console and `--set` reach them: the surf
/// shape (`water.surf.*`) and the shore foam band (`water.shore.foam_full_breaking`) are baked into the
/// shore field, so they are read here once (Restart); the breaker foam (`water.surf_foam.*`) is uploaded
/// every frame from [`sf_water_bevy::WaterSurfFoam`], so it is also bound live.
pub(crate) fn shore_tunables(app: &mut App, s: &mut ShoreSettings) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water::shore as sh;
    type F = sf_water_bevy::WaterSurfFoam;
    let mut read = |def: &sf_tunables_bevy::sf_tunables::Def<f32>| {
        let id = app.add_tunable(def).id();
        app.world().resource::<sf_tunables_bevy::Tunables>().read(id)
    };
    s.surf_shape.height_gain = read(&sh::SURF_HEIGHT_GAIN);
    s.surf_shape.break_crest_min_m = read(&sh::SURF_BREAK_CREST_MIN_M);
    s.surf_shape.break_sharpness = read(&sh::SURF_BREAK_SHARPNESS);
    s.surf_shape.gap_cell_m = read(&sh::SURF_GAP_CELL_M);
    s.foam_full_breaking = read(&sh::SHORE_FOAM_FULL_BREAKING);
    let f = &mut s.surf_foam;
    f.bore_decay_rad = read(&sh::SURF_FOAM_BORE_DECAY_RAD);
    f.front_rad = read(&sh::SURF_FOAM_FRONT_RAD);
    f.lace_cell_m = read(&sh::SURF_FOAM_LACE_CELL_M);
    f.lace_aged = read(&sh::SURF_FOAM_LACE_AGED);
    f.albedo_aged = read(&sh::SURF_FOAM_ALBEDO_AGED);
    f.aged_tint = read(&sh::SURF_FOAM_AGED_TINT);
    f.aged_opacity = read(&sh::SURF_FOAM_AGED_OPACITY);
    f.bump_m = read(&sh::SURF_FOAM_BUMP_M);
    f.swash_residue_rad = read(&sh::SURF_FOAM_SWASH_RESIDUE_RAD);
    f.swash_spread = read(&sh::SURF_FOAM_SWASH_SPREAD);
    let _decay = app.add_tunable(&sh::SURF_FOAM_BORE_DECAY_RAD).bind_resource(|r: &mut F, v| r.0.bore_decay_rad = v);
    let _front = app.add_tunable(&sh::SURF_FOAM_FRONT_RAD).bind_resource(|r: &mut F, v| r.0.front_rad = v);
    let _cell = app.add_tunable(&sh::SURF_FOAM_LACE_CELL_M).bind_resource(|r: &mut F, v| r.0.lace_cell_m = v);
    let _lace = app.add_tunable(&sh::SURF_FOAM_LACE_AGED).bind_resource(|r: &mut F, v| r.0.lace_aged = v);
    let _albedo = app.add_tunable(&sh::SURF_FOAM_ALBEDO_AGED).bind_resource(|r: &mut F, v| r.0.albedo_aged = v);
    let _tint = app.add_tunable(&sh::SURF_FOAM_AGED_TINT).bind_resource(|r: &mut F, v| r.0.aged_tint = v);
    let _opacity = app.add_tunable(&sh::SURF_FOAM_AGED_OPACITY).bind_resource(|r: &mut F, v| r.0.aged_opacity = v);
    let _bump = app.add_tunable(&sh::SURF_FOAM_BUMP_M).bind_resource(|r: &mut F, v| r.0.bump_m = v);
    let _residue = app.add_tunable(&sh::SURF_FOAM_SWASH_RESIDUE_RAD).bind_resource(|r: &mut F, v| r.0.swash_residue_rad = v);
    let _spread = app.add_tunable(&sh::SURF_FOAM_SWASH_SPREAD).bind_resource(|r: &mut F, v| r.0.swash_spread = v);
}

/// `water.swamp_enclosed_below` (WA-10), read once for the shore bake's optics map.
pub(crate) fn enclosed_below(app: &mut App) -> f32 {
    use sf_tunables_bevy::TunablesAppExt;
    let id = app.add_tunable(&mw_water::SWAMP_ENCLOSED_BELOW).id();
    app.world().resource::<sf_tunables_bevy::Tunables>().read(id)
}

/// Falling water (`sf_water_bevy::fall`): `water.falls` and `water.fall.*` live into `WaterFallSettings`.
fn bind_falls(app: &mut App) {
    use sf_water_fx_bevy::{WATER_FALL_MIST_HEIGHT, WATER_FALL_MIST_LIFE_S, WATER_FALL_MIST_OPACITY, WATER_FALL_SHADE_REACH_M, WATER_FALL_SHADE_STEPS, WATER_FALL_SPRAY, WATER_FALL_SPRAY_AMOUNT, WATER_FALL_SPRAY_CAP, WATER_FALL_SPRAY_REACH_M, WATER_FALL_SPRAY_SIZE, WaterSpraySettings as S};
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::fall_foot::{WaterFootSettings as T, WATER_FALL_FOAM, WATER_FALL_FOAM_WIDTH, WATER_FALL_NEAR, WATER_FALL_PLUNGE, WATER_FALL_PULSE_S};
    use sf_water_bevy::fall::{WATER_FALL_HOLES, WATER_FALL_RELIEF, WATER_FALL_STRAND_M, WATER_FALL_STREAK, WATER_FALL_WHITE, WATER_FALLS, WaterFallSettings as F};
    app.init_resource::<F>();
    let _shown = app.add_tunable(&WATER_FALLS).bind_resource(|f: &mut F, v| f.shown = v);
    let _white = app.add_tunable(&WATER_FALL_WHITE).bind_resource(|f: &mut F, v| f.white = v);
    let _holes = app.add_tunable(&WATER_FALL_HOLES).bind_resource(|f: &mut F, v| f.holes = v);
    let _strand = app.add_tunable(&WATER_FALL_STRAND_M).bind_resource(|f: &mut F, v| f.strand_m = v);
    let _streak = app.add_tunable(&WATER_FALL_STREAK).bind_resource(|f: &mut F, v| f.streak = v);
    let _relief = app.add_tunable(&WATER_FALL_RELIEF).bind_resource(|f: &mut F, v| f.relief = v);
    // Where it lands: foam and rings.
    app.init_resource::<T>();
    let _foam = app.add_tunable(&WATER_FALL_FOAM).bind_resource(|f: &mut T, v| f.foam = v);
    let _plunge = app.add_tunable(&WATER_FALL_PLUNGE).bind_resource(|f: &mut T, v| f.plunge = v);
    let _pulse = app.add_tunable(&WATER_FALL_PULSE_S).bind_resource(|f: &mut T, v| f.pulse_s = v);
    let _width = app.add_tunable(&WATER_FALL_FOAM_WIDTH).bind_resource(|f: &mut T, v| f.foam_width = v);
    let _near = app.add_tunable(&WATER_FALL_NEAR).bind_resource(|f: &mut T, v| f.near = usize::try_from(v).unwrap_or(0));
    // The droplets and the mist.
    app.init_resource::<S>();
    let _spray = app.add_tunable(&WATER_FALL_SPRAY).bind_resource(|f: &mut S, v| f.on = v);
    let _amount = app.add_tunable(&WATER_FALL_SPRAY_AMOUNT).bind_resource(|f: &mut S, v| f.amount = v);
    let _size = app.add_tunable(&WATER_FALL_SPRAY_SIZE).bind_resource(|f: &mut S, v| f.size = v);
    let _life = app.add_tunable(&WATER_FALL_MIST_LIFE_S).bind_resource(|f: &mut S, v| f.mist_life_s = v);
    let _height = app.add_tunable(&WATER_FALL_MIST_HEIGHT).bind_resource(|f: &mut S, v| f.mist_height = v);
    let _opacity = app.add_tunable(&WATER_FALL_MIST_OPACITY).bind_resource(|f: &mut S, v| f.mist_opacity = v);
    let _shade = app.add_tunable(&WATER_FALL_SHADE_REACH_M).bind_resource(|f: &mut S, v| f.shade_reach_m = v);
    let _steps = app.add_tunable(&WATER_FALL_SHADE_STEPS).bind_resource(|f: &mut S, v| f.shade_steps = v);
    let _reach = app.add_tunable(&WATER_FALL_SPRAY_REACH_M).bind_resource(|f: &mut S, v| f.reach_m = v);
    let _cap = app.add_tunable(&WATER_FALL_SPRAY_CAP).bind_resource(|f: &mut S, v| f.cap = v);
}

/// River flow shading (`sf_water_bevy::flow`): `water.flow.*` live both ways into `WaterFlowSettings` (the
/// advected normals and speed foam of meshes with a flow attribute, the generated world's rivers), and
/// `water.join.fade` (FL-4b: the ribbon thinning out at a join; 0 = the hard end).
pub(crate) fn bind_flow(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::{
        WaterFlowSettings as F, WATER_FLOW_ADVECT_SCALE, WATER_FLOW_CYCLE_S, WATER_FLOW_FOAM, WATER_FLOW_FOAM_FULL_MPS, WATER_FLOW_FOAM_START_MPS,
        WATER_FLOW_ANISOTROPY, WATER_FLOW_DIRECTIONS, WATER_FLOW_DRIFT_MPS, WATER_FLOW_FINE_RATIO, WATER_FLOW_NOISE_CELL_M, WATER_FLOW_NORMAL_GAIN, WATER_FLOW_PHASE_NOISE,
        WATER_FLOW_RIPPLES, WATER_FLOW_RIPPLE_FULL_MPS, WATER_FLOW_RIPPLE_SLOPE, WATER_FLOW_RIPPLE_TILE_M, WATER_FLOW_STREAK, WATER_JOIN_FADE, WATER_JOIN_LOOK,
    };
    let _cycle = app.add_tunable(&WATER_FLOW_CYCLE_S).bind_resource(|f: &mut F, v| f.cycle_s = v);
    let _advect = app.add_tunable(&WATER_FLOW_ADVECT_SCALE).bind_resource(|f: &mut F, v| f.advect_scale = v);
    let _noise = app.add_tunable(&WATER_FLOW_PHASE_NOISE).bind_resource(|f: &mut F, v| f.phase_noise = v);
    let _cell = app.add_tunable(&WATER_FLOW_NOISE_CELL_M).bind_resource(|f: &mut F, v| f.noise_cell_m = v);
    let _gain = app.add_tunable(&WATER_FLOW_NORMAL_GAIN).bind_resource(|f: &mut F, v| f.normal_gain = v);
    let _start = app.add_tunable(&WATER_FLOW_FOAM_START_MPS).bind_resource(|f: &mut F, v| f.foam_start_mps = v);
    let _full = app.add_tunable(&WATER_FLOW_FOAM_FULL_MPS).bind_resource(|f: &mut F, v| f.foam_full_mps = v);
    let _foam = app.add_tunable(&WATER_FLOW_FOAM).bind_resource(|f: &mut F, v| f.foam = v);
    let _join = app.add_tunable(&WATER_JOIN_FADE).bind_resource(|f: &mut F, v| f.join_fade = v);
    let _join_look = app.add_tunable(&WATER_JOIN_LOOK).bind_resource(|f: &mut F, v| f.join_look = v);
    // FL-2 + RF-3: the rivers' own ripples.
    let _own = app.add_tunable(&WATER_FLOW_RIPPLES).bind_resource(|f: &mut F, v| f.ripples = v);
    let _slope = app.add_tunable(&WATER_FLOW_RIPPLE_SLOPE).bind_resource(|f: &mut F, v| f.ripple_slope = v);
    let _tile = app.add_tunable(&WATER_FLOW_RIPPLE_TILE_M).bind_resource(|f: &mut F, v| f.ripple_tile_m = v);
    let _fine = app.add_tunable(&WATER_FLOW_FINE_RATIO).bind_resource(|f: &mut F, v| f.fine_ratio = v);
    let _streak = app.add_tunable(&WATER_FLOW_STREAK).bind_resource(|f: &mut F, v| f.streak = v);
    let _drift = app.add_tunable(&WATER_FLOW_DRIFT_MPS).bind_resource(|f: &mut F, v| f.drift_mps = v);
    let _aniso = app.add_tunable(&WATER_FLOW_ANISOTROPY).bind_resource(|f: &mut F, v| f.anisotropy = v);
    // RF-6b: the same ripples on a network's one mesh.
    let _directions = app.add_tunable(&WATER_FLOW_DIRECTIONS).bind_resource(|f: &mut F, v| f.directions = v);
    let _calm = app.add_tunable(&WATER_FLOW_RIPPLE_FULL_MPS).bind_resource(|f: &mut F, v| f.ripple_full_mps = v);
    bind_falls(app);
    bind_foam(app);
    bind_whitecaps(app);
    bind_reactive(app);
    // What a ripple that reflects downwards shows, on every water.
    let _slip = app.add_tunable(&sf_water_bevy::WATER_REFLECTION_SLIP).bind_resource(|r: &mut WaterReflections, v| r.slip = v);
    let _bounce = app.add_tunable(&sf_water_bevy::WATER_REFLECTION_SECOND_BOUNCE).bind_resource(|r: &mut WaterReflections, v| r.second_bounce = v);
    let _show = app.add_tunable(&sf_water_bevy::WATER_SHOW).bind_resource(|s: &mut sf_water_bevy::WaterShow, v| *s = sf_water_bevy::WaterShow::named(v));
}

/// The foam's look (FO-1, `sf_water_bevy::foam`): `water.foam.*` live both ways into `WaterFoamSettings`.
pub(crate) fn bind_foam(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::foam::{self as f, WaterFoamSettings as F};
    let _look = app.add_tunable(&f::WATER_FOAM_LOOK).bind_resource(|s: &mut F, v| s.look = v);
    let _texture = app.add_tunable(&f::WATER_FOAM_TEXTURE).bind_resource(|s: &mut F, v| v.clone_into(&mut s.texture));
    let _amount = app.add_tunable(&f::WATER_FOAM_AMOUNT).bind_resource(|s: &mut F, v| s.amount = v);
    let _tile = app.add_tunable(&f::WATER_FOAM_TILE_M).bind_resource(|s: &mut F, v| s.tile_m = v);
    let _patch = app.add_tunable(&f::WATER_FOAM_PATCH_M).bind_resource(|s: &mut F, v| s.patch_m = v);
    let _soft = app.add_tunable(&f::WATER_FOAM_SOFT_FRESH).bind_resource(|s: &mut F, v| s.soft_fresh = v);
    let _aged = app.add_tunable(&f::WATER_FOAM_SOFT_AGED).bind_resource(|s: &mut F, v| s.soft_aged = v);
    let _blur = app.add_tunable(&f::WATER_FOAM_BLUR_MIPS).bind_resource(|s: &mut F, v| s.blur_mips = v);
    let _relief = app.add_tunable(&f::WATER_FOAM_RELIEF_M).bind_resource(|s: &mut F, v| s.relief_m = v);
    let _albedo = app.add_tunable(&f::WATER_FOAM_ALBEDO).bind_resource(|s: &mut F, v| s.albedo = v);
    let _albedo_aged = app.add_tunable(&f::WATER_FOAM_ALBEDO_AGED).bind_resource(|s: &mut F, v| s.albedo_aged = v);
    let _tint = app.add_tunable(&f::WATER_FOAM_AGED_TINT).bind_resource(|s: &mut F, v| s.aged_tint = v);
    let _rough = app.add_tunable(&f::WATER_FOAM_ROUGHNESS).bind_resource(|s: &mut F, v| s.roughness = v);
    let _air = app.add_tunable(&f::WATER_FOAM_AIR).bind_resource(|s: &mut F, v| s.air = v);
    let _depth = app.add_tunable(&f::WATER_FOAM_AIR_DEPTH_M).bind_resource(|s: &mut F, v| s.air_depth_m = v);
    let _exponent = app.add_tunable(&f::WATER_FOAM_BLEND_EXPONENT).bind_resource(|s: &mut F, v| s.blend_exponent = v);
    let _grain = app.add_tunable(&f::WATER_FOAM_GRAIN).bind_resource(|s: &mut F, v| s.grain = v);
    let _style = app.add_tunable(&f::WATER_FOAM_STYLE).bind_resource(|s: &mut F, v| {
        s.rayengine = v == "rayengine";
        s.swash = v == "swash";
    });
    let _bubble = app.add_tunable(&f::WATER_FOAM_BUBBLE_M).bind_resource(|s: &mut F, v| s.bubble_m = v);
    let _color = app.add_tunable(&f::WATER_FOAM_COLOR).bind_resource(|s: &mut F, v| s.color = v);
    let _whitewater = app.add_tunable(&f::WATER_FOAM_WHITEWATER_M).bind_resource(|s: &mut F, v| s.whitewater_m = v);
    let _cover_rough = app.add_tunable(&f::WATER_FOAM_COVER_ROUGHNESS).bind_resource(|s: &mut F, v| s.cover_roughness = v);
    bind_foam_field(app);
}

/// The sea's whitecaps, the sharpness of its crests (`water.whitecaps*`, `water.choppiness`) and its waves far out
/// (`water.sea_far_waves`) and its long swell (`water.sea_long_swell`),
/// and how it meets a simulated shore (`water.sea_even_join`, `water.sea_outer_surf`), live into their settings.
fn bind_whitecaps(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::whitecaps::{self as w, WhitecapSettings as S};
    let _on = app.add_tunable(&w::WATER_WHITECAPS).bind_resource(|s: &mut S, v| s.on = v);
    let _threshold = app.add_tunable(&w::WATER_WHITECAPS_THRESHOLD).bind_resource(|s: &mut S, v| s.threshold = v);
    let _gain = app.add_tunable(&w::WATER_WHITECAPS_GAIN).bind_resource(|s: &mut S, v| s.gain = v);
    let _decay = app.add_tunable(&w::WATER_WHITECAPS_DECAY_S).bind_resource(|s: &mut S, v| s.decay_s = v);
    let _chop = app.add_tunable(&w::WATER_CHOPPINESS).bind_resource(|s: &mut S, v| s.choppiness = v);
    let _far = app.add_tunable(&sf_water_bevy::far_waves::WATER_SEA_FAR_WAVES).bind_resource(|s: &mut sf_water_bevy::far_waves::FarWaveSettings, v| s.on = v);
    let _long = app.add_tunable(&sf_water_bevy::long_swell::WATER_SEA_LONG_SWELL).bind_resource(|s: &mut sf_water_bevy::long_swell::LongSwellSettings, v| s.on = v);
    let _even = app.add_tunable(&sf_water_bevy::sea_join::WATER_SEA_EVEN_JOIN).bind_resource(|s: &mut sf_water_bevy::sea_join::SeaJoinSettings, v| s.even = v);
    let _surf = app.add_tunable(&sf_water_bevy::sea_join::WATER_SEA_OUTER_SURF).bind_resource(|s: &mut sf_water_bevy::sea_join::SeaJoinSettings, v| s.outer_surf = v);
}

/// Binds the reacting water's tunables (`water.reactive*`, RF-5).
fn bind_reactive(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::reactive::{self as r, WaterReactiveSettings as S};
    let _on = app.add_tunable(&r::WATER_REACTIVE).bind_resource(|s: &mut S, v| s.on = v);
    let _strength = app.add_tunable(&r::WATER_REACTIVE_STRENGTH).bind_resource(|s: &mut S, v| s.strength = v);
    let _lasts_s = app.add_tunable(&r::WATER_REACTIVE_LASTS_S).bind_resource(|s: &mut S, v| s.lasts_s = v);
    let _wave_m = app.add_tunable(&r::WATER_REACTIVE_WAVE_M).bind_resource(|s: &mut S, v| s.wave_m = v);
    let _splash = app.add_tunable(&r::WATER_REACTIVE_SPLASH).bind_resource(|s: &mut S, v| s.splash = v);
    let _max_height_m = app.add_tunable(&r::WATER_REACTIVE_MAX_HEIGHT_M).bind_resource(|s: &mut S, v| s.max_height_m = v);
    let _texel_m = app.add_tunable(&r::WATER_REACTIVE_TEXEL_M).bind_resource(|s: &mut S, v| s.texel_m = v);
    let _across = app.add_tunable(&r::WATER_REACTIVE_ACROSS).bind_resource(|s: &mut S, v| s.across = u32::try_from(v).unwrap_or(1));
    let _rim_m = app.add_tunable(&r::WATER_REACTIVE_RIM_M).bind_resource(|s: &mut S, v| s.rim_m = v);
    let _smooth = app.add_tunable(&r::WATER_REACTIVE_SMOOTH).bind_resource(|s: &mut S, v| s.smooth = v);
    let _bodies = app.add_tunable(&r::WATER_REACTIVE_BODIES).bind_resource(|s: &mut S, v| s.bodies = usize::try_from(v).unwrap_or(1));
    let _rest_mps = app.add_tunable(&r::WATER_REACTIVE_REST_MPS).bind_resource(|s: &mut S, v| s.rest_mps = v);
    let _settle_s = app.add_tunable(&r::WATER_REACTIVE_SETTLE_S).bind_resource(|s: &mut S, v| s.settle_s = v);
    let _max_ticks = app.add_tunable(&r::WATER_REACTIVE_MAX_TICKS).bind_resource(|s: &mut S, v| s.max_ticks = u32::try_from(v).unwrap_or(1));
    let _foam = app.add_tunable(&r::WATER_REACTIVE_FOAM).bind_resource(|s: &mut S, v| s.foam = v);
    let _foam_start_mps = app.add_tunable(&r::WATER_REACTIVE_FOAM_START_MPS).bind_resource(|s: &mut S, v| s.foam_start_mps = v);
    let _foam_full_mps = app.add_tunable(&r::WATER_REACTIVE_FOAM_FULL_MPS).bind_resource(|s: &mut S, v| s.foam_full_mps = v);
    let _clear_m = app.add_tunable(&r::WATER_REACTIVE_CLEAR_M).bind_resource(|s: &mut S, v| s.clear_m = v);
    let _held_lift = app.add_tunable(&r::WATER_REACTIVE_HELD_LIFT).bind_resource(|s: &mut S, v| s.held_lift = v);
}

/// The carried foam (FO-2, `sf_water_bevy::foam_field`) and the water's map it reads.
fn bind_foam_field(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::foam_field::{self as f, FoamFieldSettings as F};
    let _on = app.add_tunable(&f::WATER_FOAM_FIELD).bind_resource(|s: &mut F, v| s.on = v);
    let _near = app.add_tunable(&f::WATER_FOAM_TEXEL_M).bind_resource(|s: &mut F, v| s.texel_m[0] = v);
    let _far = app.add_tunable(&f::WATER_FOAM_FAR_TEXEL_M).bind_resource(|s: &mut F, v| s.texel_m[1] = v);
    let _every = app.add_tunable(&f::WATER_FOAM_FAR_EVERY_S).bind_resource(|s: &mut F, v| s.far_every_s = v);
    let _settled = app.add_tunable(&f::WATER_FOAM_SETTLED_S).bind_resource(|s: &mut F, v| s.rates.settled_s = v);
    let _fresh = app.add_tunable(&f::WATER_FOAM_FRESH_S).bind_resource(|s: &mut F, v| s.rates.fresh_s = v);
    let _crests = app.add_tunable(&f::WATER_FOAM_CRESTS).bind_resource(|s: &mut F, v| s.rates.crests = v);
    let _shore = app.add_tunable(&f::WATER_FOAM_SHORE).bind_resource(|s: &mut F, v| s.rates.shore = v);
    let _churn = app.add_tunable(&f::WATER_FOAM_CHURN).bind_resource(|s: &mut F, v| s.rates.agitation = v);
    let _start = app.add_tunable(&f::WATER_FOAM_CHURN_START_MPS).bind_resource(|s: &mut F, v| s.rates.agitation_start = v);
    let _full = app.add_tunable(&f::WATER_FOAM_CHURN_FULL_MPS).bind_resource(|s: &mut F, v| s.rates.agitation_full = v);
    let _wash = app.add_tunable(&f::WATER_FOAM_WASH_M).bind_resource(|s: &mut F, v| s.rates.wash_m = v);
    let _contact = app.add_tunable(&f::WATER_FOAM_CONTACT).bind_resource(|s: &mut F, v| s.rates.contact = v);
    let _still = app.add_tunable(&f::WATER_FOAM_CONTACT_STILL).bind_resource(|s: &mut F, v| s.rates.contact_still = v);
    let _rate = app.add_tunable(&f::WATER_FOAM_CONTACT_RATE).bind_resource(|s: &mut F, v| s.rates.contact_rate = v);
    let _cover = app.add_tunable(&f::WATER_FOAM_CONTACT_COVER).bind_resource(|s: &mut F, v| s.rates.contact_cover = v);
    let _slope = app.add_tunable(&f::WATER_FOAM_CONTACT_SLOPE).bind_resource(|s: &mut F, v| s.contact_slope = v);
    let _moves = app.add_tunable(&f::WATER_FOAM_CONTACT_FULL_MPS).bind_resource(|s: &mut F, v| s.rates.contact_full_mps = v);
    let _map = app.add_tunable(&sf_water_bevy::water_map::WATER_MAP_REFRESH_S).bind_resource(|s: &mut F, v| s.map_refresh_s = v);
}

/// `--off underwater` (U3): the camera's medium is still tracked, but the frame is drawn as above
/// the water (the A/B arm), `WaterMediumSettings::post` false. Follows the `Off` resource whenever it
/// changes (the command line, and a live A/B toggling it), so it needs no slot in [`add`]'s switches.
fn underwater_switch(off: Res<mw_game_core::perf::Off>, mut settings: ResMut<sf_water_bevy::WaterMediumSettings>) {
    let post = !off.has(mw_game_core::perf::Part::Underwater);
    if settings.post != post {
        settings.post = post;
    }
}

/// Each water camera's medium (above / split / under) from the CPU query of the active worldspace,
/// in the state of the last physics step; in a flooded interior its still pool (IP-1).
fn medium(water: Res<Water>, active: Res<ActiveWorldspace>, origin: Res<TerrainOrigin>, mut media: WaterMediums) {
    let ws = active.0.clone().unwrap_or_else(ids::exterior);
    media.update(origin.0.cell, |p| water.world.sample(&ws, p));
}

/// The records' running waters that are kept on disk, and the rivers of those that are not.
pub(crate) fn add_running(app: &mut App, inputs: &mut WaterInputs) {
    let runs = sf_tunables_bevy::TunablesAppExt::add_tunable(app, &sf_water::network::world::WORLD_WATERS).id();
    let runs = app.world().resource::<sf_tunables_bevy::Tunables>().read(runs);
    let (network_settings, _) = (crate::water_network::settings(app, None), crate::water_network::sheet_settings(app));
    let mut replaced = Vec::new();
    for (waters, rivers) in inputs.running.drain(..).filter(|_| runs) {
        if crate::water_network::is_kept(&waters, network_settings) {
            replaced.extend(rivers);
            crate::water_network::add(app, waters);
        } else {
            bevy_log::warn!("water {}: not solved yet, or out of date: the world keeps its own (run `bevyrrowind bake`)", waters.id);
        }
    }
    for (_, rivers) in inputs.stood_for.drain(..).filter(|(path, _)| !replaced.iter().any(|r| r.eq_ignore_ascii_case(path))) {
        inputs.guide.get_or_insert_default().add(rivers);
    }
}

/// `sspr`: local reflections on the water (W-SSPR; `--off waterssr` = the environment map only).
/// `shore_normals`: wind wavelets in the shading normal up to the shoreline (W-SHORE; `--off
/// shorenormals` = the normal flattens with the displacement, `ShoreSettings::normal_floor` 0).
/// `shore_waves`: analytic Gerstner waves and swash in the shore band (W-GERSTNER; `--off shorewaves`
/// = the FFT alone, fading to flat at the shore, `ShoreSettings::shore_waves` 0).
/// `sea_wind`: the sea follows the weather's wind (W-WIND, `sf_water::SeaWind`; `--off seawind` =
/// the fixed [`DEFAULT_WIND`]); `--water-wind` overrides both.
/// `shore_depth`: the shore waves shoal over the bed slope baked from `LAND` (W-GERSTNER-DEPTH;
/// `--off shoredepth` = the uniform 1:20 `ShoreSettings::beach_slope`, the mask's depths dropped).
/// `surf_foam`: the breaker foam (SF-1, `sf_water::SurfFoam`; `--off surffoam` = the WA-6 shore band and
/// the constant contact foam, `ShoreSettings::surf_foam.enabled` false).
/// `surf_skew`: the surf shape (SF-2, `sf_water::SurfShape`; `--off surfskew` = the symmetric,
/// physically capped crests, `ShoreSettings::surf_shape.enabled` false).
#[allow(clippy::too_many_lines)]
pub fn add(
    app: &mut App,
    mut inputs: WaterInputs,
    (sspr, shore_normals, shore_waves, sea_wind, shore_depth, surf_foam, surf_skew): (bool, bool, bool, bool, bool, bool, bool),
    worldspaces: &std::collections::BTreeMap<WorldspaceId, Worldspace>,
) {
    if mode() != WaterMode::On {
        return;
    }
    let fixed = match WIND.load(Ordering::Relaxed) {
        0 => None,
        #[allow(clippy::cast_precision_loss)]
        mm => Some(mm as f32 / 1000.0),
    };
    let exterior = ids::exterior();
    // The one sea: the exterior's at 0, or a level's own (`WaterInputs::with_sea`).
    let place = inputs.sea.as_ref().map_or_else(|| SeaPlace { worldspace: exterior.clone(), level: 0.0 }, |s| SeaPlace { worldspace: s.worldspace.clone(), level: s.level });
    let own_wind = inputs.sea.as_ref().map(|s| s.wind);
    let source = MwWaterSource;
    let toward = own_wind.map_or(Vec2::new(0.6, 0.8), |w| w.toward);
    let (params, mut bodies) = sea_parts(&place, WindInput { speed: fixed.or(own_wind.map(|w| w.speed)).unwrap_or(DEFAULT_WIND), toward });
    // W-WIND: the weather's 10 m wind drives the sea (the exterior copies `WindField` into
    // `WaterWind::weather`); the command-line wind pins it, else `water.sea_wind_mps` when above 0.
    let pinned = fixed.map(|_| params.wind);
    let sea = sea_wind.then(|| SeaWind::new(params.wind, SeaWindSettings::default()).with_fixed(pinned.or(own_wind.map(|_| params.wind))));
    bind_sea_wind(app, toward, pinned, own_wind.filter(|_| fixed.is_none()));
    let cascades = Cascades::default();
    // FL-5a: a generated world's lakes and rivers answer the query too (the meshes are `worldgen_water::add`'s).
    // FL-4b: the river joins are resolved once; the query and the mesh bake share the splines.
    let guide_settings = crate::worldgen_water::settings(app);
    add_running(app, &mut inputs);
    let resolved = inputs.guide.as_ref().filter(|_| guide_settings.on).map(|guide| {
        let resolved = crate::worldgen_water::resolved(guide, &guide_settings.flow, &guide_settings.joins);
        info!("{}", resolved.summary());
        bodies.extend(crate::worldgen_water::guide_bodies(guide, &resolved, guide_settings.ribbon_chunk));
        resolved
    });
    let mut water = WorldspaceWater::new(bodies);
    water.set_waves(Some(WaveTwin::new(&params, &cascades, SEED, 1, cascades.twin_resolution())));
    let mut world = WaterWorld::new();
    world.insert(place.worldspace.clone(), water);
    // Optics table in `mw_water::optics_index` order (sea, coastal, swamp, ash, north, interior).
    let records = optics_records(&WaterIni::default());
    let look_of = |id: &str| records.iter().find(|(r, _)| *r == id).map_or_else(WaterLook::default, |(_, o)| WaterLook::from_optics(o));
    let look = look_of(optics::SEA);
    let looks: Vec<WaterLook> = records.iter().map(|(_, o)| WaterLook::from_optics(o)).collect();
    let levels = add_interiors(&mut world, &source, worldspaces, &place.worldspace);
    let mut settings = mw_water::shore_settings();
    shore_tunables(app, &mut settings);
    if !shore_normals {
        settings.normal_floor = 0.0;
    }
    settings.surf_foam.enabled = surf_foam;
    settings.surf_shape.enabled = surf_skew;
    if !shore_waves {
        settings.shore_waves = 0.0;
    }
    // The CPU query lifts its surface with the same shore waves as the GPU (W-GERSTNER).
    let shore_pair = ShoreWaves::new(&params, &cascades, &settings);
    if let Some(ws) = world.get_mut(&place.worldspace) {
        ws.set_shore_waves(Some(shore_pair));
    }
    let spectrum = OceanSpectrum { params, cascades: cascades.clone(), seed: SEED, transition: None };
    let sea_sync = SeaSync { spectrum: spectrum.clone(), settings, shore: [shore_pair; 2] };
    let enclosed_below = enclosed_below(app);
    let cells = inputs.cells;
    // The shore and the rivers' beds (RF-1) read the same ground.
    let ground = inputs.mask.map(Arc::new);
    let bake = ground.clone().map(|mut mask| {
        if !shore_depth {
            Arc::make_mut(&mut mask).depth = None;
        }
        let handle = std::thread::Builder::new()
            .name("water-shore-bake".into())
            .spawn(move || {
                let field = ShoreField::bake(&mask, settings);
                // Swamp optics only where the water is enclosed (WA-10 item 4).
                let map = cells.map(|(bounds, regions)| {
                    let open = mw_water::cell_openness(&field);
                    mw_water::optics_map(bounds, |x, y| regions.get(&(x, y)).cloned(), |x, y| open.get(&(x, y)).copied(), enclosed_below)
                });
                (field, map)
            })
            .expect("spawn the shore bake thread");
        (handle, Instant::now())
    });
    crate::worldgen_water::add(app, inputs.guide.zip(resolved), look_of(crate::worldgen_water::LOOK), guide_settings, ground);
    let tier = bind_quality(app);
    bind_gate(app);
    bind_passes(app);
    bind_level_map(app);
    bind_clipmap(app);
    bind_medium(app);
    bind_flow(app);
    app.add_plugins((WaterPlugin, sf_water_fx_bevy::WaterFxPlugin))
        .insert_resource(spectrum)
        .insert_resource(WaterWind { weather: None, sea })
        .insert_resource(sea_sync)
        .insert_resource(look)
        .insert_resource(tier)
        .insert_resource(WaterReflections { sspr, ..WaterReflections::default() })
        .insert_resource(sf_water_bevy::WaterSurfFoam(settings.surf_foam)).insert_resource(sf_water_bevy::foam::WaterFoamFiles(inputs.foam_files))
        .insert_resource(WaterRegionsInput { map: inputs.regions.map(Arc::new), looks })
        .insert_resource(ShoreBake(bake))
        .insert_resource(Pools { levels, look: look_of(optics::INTERIOR), current: None })
        .insert_resource(Water { world, time: 0.0 })
        .insert_resource(place)
        .add_systems(FixedUpdate, step.before(sf_physics_bevy::PhysicsSystems::Step));
    crate::swim::add(app, inputs.swim_height_scale);
    crate::breath::add(app, crate::breath::BreathGmsts { hold_s: inputs.hold_breath, damage_per_s: inputs.suffocation, swim_height_scale: inputs.swim_height_scale });
    crate::float::add(app, inputs.items);
    app.add_systems(Update, (spawn_ocean, mark_camera, bed, shore_done, pools))
        .add_systems(PostUpdate, (sync, feed_cover).after(TerrainSystems::Update).before(WaterSystems::Drive))
        .add_systems(PostUpdate, medium.after(TerrainSystems::Update).in_set(WaterSystems::Medium))
        .add_systems(PostUpdate, underwater_switch.run_if(resource_exists_and_changed::<mw_game_core::perf::Off>).before(WaterSystems::Medium));
    crate::reactive_bodies::add(app);
    add_light_transmittance(app);
}

/// `water.sea_wind_mps` pins the sea's wind toward `toward` when above 0, else `pinned` (the command line's, or none: the
/// weather's). A level's own wind (`own`) is its starting point at the preset layer; the command line or the console wins.
pub(crate) fn bind_sea_wind(app: &mut App, toward: Vec2, pinned: Option<WindInput>, own: Option<WindInput>) {
    use sf_tunables_bevy::TunablesAppExt;
    let id = app
        .add_tunable(&sf_water::sea_wind::SEA_WIND_MPS)
        .bind_resource(move |w: &mut WaterWind, v| {
            if let Some(sea) = w.sea.as_mut() {
                sea.fixed = if v > 0.0 { Some(WindInput { speed: v, toward }) } else { pinned };
            }
        })
        .id();
    if let Some(own) = own {
        let _ = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>().0.write(id, own.speed, sf_tunables_bevy::SetBy::Preset);
    }
}

/// The sea's spectrum at `wind` and its body (the game's ocean at the place's level), as [`add`] makes them; tests build the
/// same sea.
#[must_use]
pub fn sea_parts(place: &SeaPlace, wind: WindInput) -> (sf_water::SpectrumParams, Vec<sf_water::WaterBody>) {
    let source = MwWaterSource;
    let mut params = source.ocean_spectrum(&place.worldspace);
    params.wind = wind;
    let mut ws = Worldspace::new(place.worldspace.as_str());
    ws.has_terrain = true;
    ws.sea_level = Some(place.level);
    let mut bodies = Vec::new();
    source.bodies(&place.worldspace, &ws, &mut bodies);
    (params, bodies)
}

/// The game's shore settings before the tunables (`mw_water::shore_settings`).
#[must_use]
pub fn shore_settings() -> ShoreSettings {
    mw_water::shore_settings()
}

/// U3-T (`water-underwater.md`): the sky's sun and moon carry the atmosphere's share
/// ([`WaterLightTransmittance`], required, 1 until the first write), and one system copies it from
/// the evaluated sky before the water reads the lights. At build: a requirement must be registered
/// before the first `SunLight` exists (`spawn_sky` is `Startup`); `try_` leaves an earlier one.
pub(crate) fn add_light_transmittance(app: &mut App) {
    let _ = app.try_register_required_components::<SunLight, WaterLightTransmittance>();
    let _ = app.try_register_required_components::<MoonLight, WaterLightTransmittance>();
    app.add_systems(PostUpdate, light_transmittance.before(WaterSystems::Medium));
}

/// The share of a sky light's `colour × illuminance` that reaches the water: on the raster path the
/// light is above the atmosphere (`sf_sky_bevy` `write_light`: colour `tint`, illuminance above it;
/// Bevy's PBR applies the transmittance per pixel), so the share is the transmittance without the
/// light's own tint (the moon's `transmittance` holds it, the sun's tint is 1); a channel with no
/// tint has no light, 0. Under a storm's deck the water keeps what the deck leaves (`SkyLight::deck_share`): its own
/// terms do not all read the cloud shadow. Off raster (Solari) the light is the ground light already: 1.
#[must_use]
pub(crate) fn sky_light_transmittance(light: &SkyLight, raster: bool) -> Vec3 {
    if !raster {
        return Vec3::ONE;
    }
    let lit = light.tint.cmpgt(Vec3::splat(TINT_EPSILON));
    Vec3::select(lit, light.transmittance / light.tint.max(Vec3::splat(TINT_EPSILON)), Vec3::ZERO) * light.deck_share
}

/// A tint channel at or under this has no light (a division guard, not a look).
const TINT_EPSILON: f32 = 1e-6;

type SunShare<'w, 's> = Query<'w, 's, &'static mut WaterLightTransmittance, (With<SunLight>, Without<MoonLight>)>;
type MoonShare<'w, 's> = Query<'w, 's, &'static mut WaterLightTransmittance, (With<MoonLight>, Without<SunLight>)>;

/// Writes each sky light's [`sky_light_transmittance`] when it changes (no sky: nothing).
fn light_transmittance(sky: Option<Res<CurrentSky>>, path: Option<Res<ActiveRenderPath>>, mut suns: SunShare, mut moons: MoonShare) {
    let Some(sky) = sky else { return };
    let raster = path.is_none_or(|p| p.0 == RenderPath::Raster);
    let sun = WaterLightTransmittance(sky_light_transmittance(&sky.0.sun, raster));
    let moon = WaterLightTransmittance(sky_light_transmittance(&sky.0.moon, raster));
    for mut share in &mut suns {
        share.set_if_neq(sun);
    }
    for mut share in &mut moons {
        share.set_if_neq(moon);
    }
}

/// IP-1: every interior with a water level (`HAS_WATER` + `WHGT`) answers the CPU query, one still
/// pool per worldspace as `source` makes it (water.md "Water bodies at any height": a `Bounds` pool,
/// no waves, no bed), so the medium, swimming and the floaters read it like the sea. Returns the
/// levels (world Y, metres) the drawn pools ([`pools`]) sit at.
pub fn add_interiors(
    world: &mut WaterWorld,
    source: &impl WaterSource,
    worldspaces: &std::collections::BTreeMap<WorldspaceId, Worldspace>,
    exterior: &WorldspaceId,
) -> HashMap<WorldspaceId, f32> {
    let mut levels = HashMap::new();
    for (id, ws) in worldspaces.iter().filter(|(id, ws)| !ws.has_terrain && *id != exterior) {
        let Some(level) = ws.sea_level else { continue };
        let mut bodies = Vec::new();
        source.bodies(id, ws, &mut bodies);
        if bodies.is_empty() {
            continue;
        }
        world.insert(id.clone(), WorldspaceWater::new(bodies));
        levels.insert(id.clone(), level);
    }
    levels
}

/// Tests (IP-2): the CPU water of one flooded interior `name` at `level` (world Y, m), as the game
/// builds it ([`add_interiors`] over the game's water source).
#[cfg(test)]
pub(crate) fn flooded_interior(name: &str, level: f32) -> (WorldspaceId, WaterWorld) {
    let id = WorldspaceId::new(name);
    let mut ws = Worldspace::new(name);
    ws.sea_level = Some(level);
    let mut world = WaterWorld::new();
    let levels = add_interiors(&mut world, &MwWaterSource, &[(id.clone(), ws)].into_iter().collect(), &ids::exterior());
    assert_eq!(levels.len(), 1, "the interior is flooded");
    (id, world)
}

/// Hands the finished shore bake to the GPU waves and the CPU query, and its openness-aware optics
/// map to the surface and the underwater post (both read `WaterRegionsInput`).
fn shore_done(place: Res<SeaPlace>, mut bake: ResMut<ShoreBake>, mut water: ResMut<Water>, mut shore: ResMut<WaterShoreInput>, mut regions: ResMut<WaterRegionsInput>) {
    if !bake.0.as_ref().is_some_and(|(h, _)| h.is_finished()) {
        return;
    }
    let Some((handle, started)) = bake.0.take() else { return };
    let Ok((field, map)) = handle.join() else {
        error!("water: the shore bake panicked; waves stay unattenuated");
        return;
    };
    if let Some(map) = map {
        let swamp = mw_water::optics_index(optics::SWAMP);
        #[allow(clippy::naive_bytecount)] // once per run, a few thousand cells
        let count = map.index.iter().filter(|&&i| i == swamp).count();
        info!("water: optics map from shore openness, {count} enclosed swamp cells");
        regions.map = Some(Arc::new(map));
    }
    let s = field.stats;
    info!(
        "water: shore field {}x{} at {:.2} m in {:.2} s ({} wet texels, {} components, {} open)",
        field.width,
        field.height,
        field.texel,
        started.elapsed().as_secs_f32(),
        s.wet_texels,
        s.components,
        s.open_components
    );
    if let Some([p10, p50, p90]) = field.bed_slope_percentiles(field.settings.swell_ramp) {
        info!("water: shore bed slope in the wave band p10 {p10:.3} p50 {p50:.3} p90 {p90:.3}");
    } else {
        info!("water: shore bed slope uniform {:.3} (no bathymetry)", field.settings.beach_slope);
    }
    let field = Arc::new(field);
    if let Some(ws) = water.world.get_mut(&place.worldspace) {
        ws.set_shore(Some(field.clone()));
    }
    shore.field = Some(field);
}

/// The active interior's water (water-adapter.md "Interiors"): a still pool at the cell's level in
/// the interior's render layers, replaced on every worldspace change. The level follows the
/// floating origin in [`sync`].
fn pools(mut commands: Commands, active: Res<ActiveWorldspace>, registry: Res<WorldspaceRegistry>, mut pools: ResMut<Pools>) {
    let want = active.0.as_ref().filter(|ws| pools.levels.contains_key(*ws));
    if pools.current.as_ref().map(|(ws, _)| ws) == want {
        return;
    }
    if let Some((_, e)) = pools.current.take() {
        commands.entity(e).despawn();
    }
    let Some(ws) = want.cloned() else { return };
    let Some(entry) = registry.get(&ws) else { return };
    let e = commands
        .spawn((WaterSurface::pool(pools.levels[&ws], pools.look), Transform::IDENTITY, Visibility::Visible, RenderLayers::layer(entry.layer)))
        .id();
    info!("water: interior pool in {} at {:.2} m", ws.as_str(), pools.levels[&ws]);
    pools.current = Some((ws, e));
}

/// The CPU query's copy of the GPU sea state (W-WIND): rebuilt when [`OceanSpectrum`] changes,
/// blended at the twin's own time like the GPU.
#[derive(Resource)]
pub(crate) struct SeaSync {
    spectrum: OceanSpectrum,
    settings: ShoreSettings,
    /// Shore waves of the transition's `from` and of the sea state.
    shore: [ShoreWaves; 2],
}

/// The query's state for this physics step (water.md "The water query": same 60 Hz step). The
/// twin and the shore waves follow the GPU's sea state and transition (W-WIND).
pub(crate) fn step(place: Res<SeaPlace>, time: Res<Time<Fixed>>, spectrum: Res<OceanSpectrum>, shore: Res<WaterShoreInput>, mut sync: ResMut<SeaSync>, mut water: ResMut<Water>) {
    let t = time.elapsed_secs_f64();
    let exterior = &place.worldspace;
    let settings = shore.field.as_ref().map_or(sync.settings, |f| f.settings);
    if sync.spectrum != *spectrum || sync.settings != settings {
        let s = &*spectrum;
        let from = s.from_params().unwrap_or(s.params);
        let to = ShoreWaves::new(&s.params, &s.cascades, &settings);
        sync.shore = [s.from_params().map_or(to, |p| ShoreWaves::new(&p, &s.cascades, &settings)), to];
        sync.spectrum = s.clone();
        sync.settings = settings;
        if let Some(ws) = water.world.get_mut(exterior) {
            ws.set_waves(Some(WaveTwin::blended(&from, &s.params, &s.cascades, s.seed, 1, s.cascades.twin_resolution())));
        }
    }
    let w = spectrum.weight(t);
    let [from, to] = sync.shore;
    if let Some(ws) = water.world.get_mut(exterior) {
        if let Some(twin) = ws.waves_mut() {
            twin.set_mix(w);
        }
        ws.set_shore_waves(Some(ShoreWaves::blend(&from, &to, w)));
    }
    water.time = t;
    water.world.step(t);
}

/// The ocean once the exterior's root exists; again for each new world ([`despawn_world`]).
fn spawn_ocean(mut commands: Commands, place: Res<SeaPlace>, registry: Res<WorldspaceRegistry>, oceans: Query<(), With<OceanSurface>>) {
    if !oceans.is_empty() {
        return;
    }
    let Some(entry) = registry.get(&place.worldspace) else { return };
    commands.spawn((OceanSurface, Transform::IDENTITY, Visibility::Visible, RenderLayers::layer(entry.layer)));
}

/// Leaving the world (menus.md "App phases", F2a): the ocean and the interior pool go (they are
/// free-standing, on the old registry's layers); the next world spawns its own.
pub fn despawn_world(world: &mut World) {
    let surfaces: Vec<Entity> =
        world.query_filtered::<Entity, Or<(With<OceanSurface>, With<WaterSurface>, With<crate::worldgen_water::GuideWaterBody>)>>().iter(world).collect();
    for e in surfaces {
        world.despawn(e);
    }
    if let Some(mut pools) = world.get_resource_mut::<Pools>() {
        pools.current = None;
    }
}

fn mark_camera(mut commands: Commands, cameras: Query<Entity, (With<ExteriorCamera>, Without<WaterCamera>)>) {
    for e in &cameras {
        commands.entity(e).insert(WaterCamera);
    }
}

/// Bed = the resident terrain heights (refreshed at most once a second while streaming).
fn bed(place: Res<SeaPlace>, heights: Option<Res<TerrainHeightsMap>>, mut water: ResMut<Water>, time: Res<Time>, mut last: Local<Option<Duration>>) {
    let Some(heights) = heights else { return };
    if !heights.is_changed() || last.is_some_and(|l| time.elapsed() < l + Duration::from_secs(1)) {
        return;
    }
    *last = Some(time.elapsed());
    let Some(h) = heights.0.get(&place.worldspace) else { return };
    let bed: Arc<dyn BedHeights> = Arc::new(h.clone());
    if let Some(ws) = water.world.get_mut(&place.worldspace) {
        ws.set_bed(Some(bed));
    }
}

/// Hands the water of the active worldspace to the GPU grids that lie on it (`sf_water_bevy::water_map`: carried foam, ripples)
/// whenever the place, its water or its ground changed; otherwise one comparison.
pub(crate) fn feed_cover(water: Res<Water>, active: Res<ActiveWorldspace>, mut input: ResMut<sf_water_bevy::water_map::WaterCoverInput>, mut last: Local<Option<WorldspaceId>>) {
    let id = active.0.clone().unwrap_or_else(ids::exterior);
    let now = water.world.get(&id);
    let moved = last.as_ref() != Some(&id);
    if !moved && input.cover.is_some() == now.is_some() && now.is_none_or(|w| w.revision() == input.revision) {
        return;
    }
    let place = input.place + u64::from(moved);
    *input = sf_water_bevy::water_map::WaterCoverInput { place, revision: now.map_or(0, WorldspaceWater::revision), cover: now.map(WorldspaceWater::cover) };
    *last = Some(id);
}

/// The GPU ocean's frame inputs: the same clock as the twin (virtual time; the fixed steps follow
/// it), the floating origin's cell (as `sync_origin` set it this frame, so the waves' phase moves
/// with the origin in the same frame), the sea level in render space, and the interior pool's
/// level in render space.
fn sync(
    place: Res<SeaPlace>,
    time: Res<Time<Virtual>>,
    origin: Res<TerrainOrigin>,
    active: Res<ActiveWorldspace>,
    pools: Res<Pools>,
    mut surfaces: Query<&mut WaterSurface>,
    mut frame: ResMut<WaterFrame>,
) {
    let cell = origin.0.cell;
    let at_sea = active.0.as_ref().is_none_or(|ws| *ws == place.worldspace);
    #[allow(clippy::cast_precision_loss)]
    let base = -(cell.y as f32) * sf_coords::GRID_CELL;
    let next = WaterFrame { enabled: at_sea, time: time.elapsed_secs_f64(), origin_cell: cell, level: base + place.level };
    if *frame != next {
        *frame = next;
    }
    if let Some((ws, e)) = &pools.current
        && let Ok(mut surface) = surfaces.get_mut(*e)
    {
        let level = pools.levels[ws] + base;
        if (surface.level - level).abs() > f32::EPSILON {
            surface.level = level;
        }
    }
}

/// The sea state tunables (`water.sea_fetch_m`, `water.sea_state_curve.p1..p6`; W-SEASTATE), for the
/// app's tunables catalog.
pub use mw_water::SEA_STATE_TUNABLES;
/// The optics map's tunables (`water.swamp_enclosed_below`, WA-10 item 4).
pub use mw_water::OPTICS_TUNABLES as WATER_OPTICS_TUNABLES;

/// The weather's sea state (W-SEASTATE, `mw_water::sea_state`): the exterior maps the weather's wind
/// through [`Self::sea_velocity`] into [`WaterWind::weather`], and `apply_fetch` keeps the
/// spectrum's fetch on [`Self::fetch`]. Bound live from the tunables ([`add_sea_state`]).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SeaState {
    /// Off (`--off seastate`): the weather's wind verbatim, on [`mw_water::CLASSIC_FETCH_M`].
    pub enabled: bool,
    /// `water.sea_state_curve.p1..p6`.
    pub curve: mw_water::SeaStateCurve,
    /// `water.sea_fetch_m`.
    pub fetch_m: f32,
}

impl SeaState {
    /// The sea's wind for the weather's mean 10 m wind velocity (direction kept).
    pub fn sea_velocity(&self, weather: Vec2) -> Vec2 {
        if self.enabled { self.curve.sea_velocity(weather) } else { weather }
    }

    /// The spectrum's fetch, m.
    pub fn fetch(&self) -> f32 {
        if self.enabled { self.fetch_m } else { mw_water::CLASSIC_FETCH_M }
    }

    /// The sea's wind fed from the weather (WA-10, [`mw_water::sea_state::weather_sea_wind`]): `None`
    /// until the weather is `valid`, then `direction` at the weather's `mid_speed`, through the curve.
    pub fn sea_input(&self, valid: bool, direction: Vec2, mid_speed: f32) -> Option<Vec2> {
        mw_water::sea_state::weather_sea_wind(valid, direction, mid_speed).map(|v| self.sea_velocity(v))
    }

    /// Expected Hs of a sea wind `sea_speed` (m/s) on [`Self::fetch`] with the tiles and the growth of `sea`, m (the sea state log line).
    pub fn expected_hs(&self, sea_speed: f32, sea: &OceanSpectrum) -> f32 {
        let wind = WindInput { speed: sea_speed, ..sea.params.wind };
        sf_water::SpectrumParams { wind, fetch: self.fetch(), ..sea.params }.expected_height(&sea.cascades)
    }
}

/// The weather's sea state (W-SEASTATE; `enabled` false = `--off seastate`): registers and binds the
/// curve points and the fetch live into [`SeaState`]. After [`add`] (nothing without the FFT ocean).
/// `--water-wind` still pins the sea (`SeaWind::fixed`), `--off seawind` still keeps the fixed
/// breeze; both on the fetch chosen here.
pub fn add_sea_state(app: &mut App, enabled: bool) {
    use mw_water::{SeaStateCurve, SEA_FETCH_M, SEA_STATE_POINTS};
    use sf_tunables_bevy::TunablesAppExt;
    if mode() != WaterMode::On {
        return;
    }
    app.insert_resource(SeaState { enabled, curve: SeaStateCurve::default(), fetch_m: SEA_FETCH_M.default_value() });
    let _fetch = app.add_tunable(&SEA_FETCH_M).bind_resource(|s: &mut SeaState, v| s.fetch_m = v);
    for (i, def) in SEA_STATE_POINTS.into_iter().enumerate() {
        let _point = app.add_tunable(def).bind_resource(move |s: &mut SeaState, v| s.curve.points[i] = v);
    }
    app.add_systems(PostUpdate, apply_fetch.after(TerrainSystems::Update).before(WaterSystems::Drive));
}

/// The spectrum's fetch follows [`SeaState::fetch`] (the start's value on the first frame, before the
/// first `h0` upload). A W-WIND transition blends the wind only (`SeaTransition` carries the `from`
/// wind, the fetch is shared), so a change waits for the running transition to finish and then
/// re-generates `h0` at once: a live edit of `water.sea_fetch_m` pops the sea (dev only; the weather
/// never changes the fetch). A blended fetch needs `SeaTransition` to carry the `from` fetch.
fn apply_fetch(state: Res<SeaState>, frame: Res<WaterFrame>, mut spectrum: ResMut<OceanSpectrum>) {
    let fetch = state.fetch();
    if spectrum.params.fetch.to_bits() == fetch.to_bits() || spectrum.weight(frame.time) < 1.0 {
        return;
    }
    spectrum.params.fetch = fetch;
}

/// Rain rings on the water (R1, `sf_water_bevy::WaterRain`): binds `water.rain_ripple.*` live into
/// `WaterRainSettings`. The exterior feeds [`WaterRain`] from the weather (the puddles' rain) while
/// `--off water_rain` is not given; unfed it stays 0 and the water shows no rings.
pub fn add_rain(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    use sf_water_bevy::{WaterRainSettings, WATER_RAIN_RIPPLE_FADE_FAR_M, WATER_RAIN_RIPPLE_FADE_NEAR_M, WATER_RAIN_RIPPLE_STRENGTH};
    if mode() != WaterMode::On {
        return;
    }
    let _strength = app.add_tunable(&WATER_RAIN_RIPPLE_STRENGTH).bind_resource(|r: &mut WaterRainSettings, v| r.strength = v);
    let _near = app.add_tunable(&WATER_RAIN_RIPPLE_FADE_NEAR_M).bind_resource(|r: &mut WaterRainSettings, v| r.fade_near_m = v);
    let _far = app.add_tunable(&WATER_RAIN_RIPPLE_FADE_FAR_M).bind_resource(|r: &mut WaterRainSettings, v| r.fade_far_m = v);
}

#[cfg(test)]
mod tests {
    use bevy_app::App;
    use sf_tunables_bevy::{FeatureSwitches, SetBy, SetTunable, Tunables, TunablesPlugin};

    /// FS-2b: the medium's bindings register the `water.underwater` switch; it follows a Console-layer set.
    #[test]
    fn underwater_switch_registered() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<sf_water_bevy::WaterMediumSettings>();
        super::bind_medium(&mut app);
        app.update();
        let running = |app: &App| {
            let switches = app.world().resource::<FeatureSwitches>();
            assert_eq!(switches.get("water.underwater"), Some(&sf_water_bevy::UNDERWATER), "registered");
            switches.running(&app.world().resource::<Tunables>().0, "water.underwater")
        };
        assert!(running(&app), "on by default");
        app.world_mut().write_message(SetTunable::new("water.underwater", "off", SetBy::Console));
        app.update();
        assert!(!running(&app));
        assert!(!app.world().resource::<sf_water_bevy::WaterMediumSettings>().enabled);
    }

    /// U4a: the waterline switch is registered beside the medium's and follows a set live (the
    /// dev panel's toggle), and the grid's tunables reach the settings.
    #[test]
    fn waterline_switch_registered_and_live() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<sf_water_bevy::WaterMediumSettings>();
        super::bind_medium(&mut app);
        app.update();
        let switches = app.world().resource::<FeatureSwitches>();
        assert_eq!(switches.get("water.waterline"), Some(&sf_water_bevy::WATERLINE), "registered");
        assert!(app.world().resource::<sf_water_bevy::WaterMediumSettings>().waterline, "on by default");
        for (name, value) in [("water.waterline", "off"), ("water.waterline.grid", "128"), ("water.waterline.iterations", "2")] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let s = *app.world().resource::<sf_water_bevy::WaterMediumSettings>();
        assert!(!s.waterline);
        assert_eq!((s.waterline_grid, s.waterline_iterations), (128, 2));
    }

    /// U4e: the soft line's switch is registered and on by default, and it and its values follow a set live;
    /// WA-11 reach: the waterline check's panel (`levels/waterline.kit.ron`) binds exactly these.
    #[test]
    #[allow(clippy::float_cmp)] // exact: parsed small decimals
    fn soft_waterline_and_its_kit_are_live() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<sf_water_bevy::WaterMediumSettings>();
        super::bind_medium(&mut app);
        app.update();
        let switches = app.world().resource::<FeatureSwitches>();
        assert_eq!(switches.get("water.waterline.soft"), Some(&sf_water_bevy::WATERLINE_SOFT), "registered");
        assert!(app.world().resource::<sf_water_bevy::WaterMediumSettings>().soft, "on by default");
        let set = [("water.waterline.soft", "off"), ("water.waterline.soft_band", "0.03"), ("water.waterline.soft_dark", "0.25"), ("water.waterline.soft_sky", "0.5")];
        let text = mw_base::GAME.text("levels/waterline.kit.ron");
        let bound: Vec<&str> = text.split("tunable: \"").skip(1).filter_map(|t| t.split('"').next()).collect();
        assert_eq!(bound, set.map(|(name, _)| name), "the panel's rows");
        for (name, value) in set {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let s = *app.world().resource::<sf_water_bevy::WaterMediumSettings>();
        assert_eq!((s.soft, s.soft_band, s.soft_dark, s.soft_sky), (false, 0.03, 0.25, 0.5));
    }

    /// FO-1: `water.foam.*` reach `WaterFoamSettings`, live both ways, the new look is on by default, and the texture name is text.
    #[test]
    #[allow(clippy::float_cmp)] // exact: parsed small decimals
    fn foam_tunables_bind_live() {
        use sf_water_bevy::foam::WaterFoamSettings;
        use sf_water_bevy::foam_field::{FoamFieldSettings, FoamRates};
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<WaterFoamSettings>().init_resource::<FoamFieldSettings>();
        super::bind_foam(&mut app);
        app.update();
        assert_eq!(*app.world().resource::<FoamFieldSettings>(), FoamFieldSettings::default(), "the field's defaults bound");
        assert!(app.world().resource::<FoamFieldSettings>().on, "carried foam is on by default");
        assert_eq!(*app.world().resource::<WaterFoamSettings>(), WaterFoamSettings::default(), "defaults bound");
        assert!(app.world().resource::<WaterFoamSettings>().look, "the new foam is on by default");
        for (name, value) in [
            ("water.foam.look", "off"),
            ("water.foam.texture", "02-ragged"),
            ("water.foam.amount", "1.5"),
            ("water.foam.tile_m", "6"),
            ("water.foam.patch_m", "2"),
            ("water.foam.soft_fresh", "0.1"),
            ("water.foam.soft_aged", "0.4"),
            ("water.foam.blur_mips", "3"),
            ("water.foam.relief_m", "0.05"),
            ("water.foam.albedo", "0.8"),
            ("water.foam.albedo_aged", "0.6"),
            ("water.foam.aged_tint", "0.5"),
            ("water.foam.roughness", "0.5"),
            ("water.foam.air", "0.35"),
            ("water.foam.air_depth_m", "0.3"),
            ("water.foam.blend_exponent", "4"),
            ("water.foam.grain", "0.3"),
            ("water.foam.style", "cut"),
            ("water.foam.bubble_m", "1.25"),
            ("water.foam.color", "0.5, 0.6, 0.7"),
            ("water.foam.whitewater_m", "0.5"),
            ("water.foam.cover_roughness", "0.6"),
            ("water.foam.field", "off"),
            ("water.foam.texel_m", "0.5"),
            ("water.foam.far_texel_m", "4"),
            ("water.foam.far_every_s", "0.1"),
            ("water.foam.settled_s", "9"),
            ("water.foam.fresh_s", "2"),
            ("water.foam.crests", "1"),
            ("water.foam.shore", "2"),
            ("water.foam.churn", "3"),
            ("water.foam.churn_start_mps", "0.5"),
            ("water.foam.churn_full_mps", "2.5"),
            ("water.foam.wash_m", "0.25"),
            ("water.foam.contact", "0.5"),
            ("water.foam.contact_full_mps", "3"),
            ("water.foam.contact_still", "0.4"),
            ("water.foam.contact_rate", "8"),
            ("water.foam.contact_slope", "2"),
            ("water.foam.contact_cover", "0.75"),
            ("water.map.refresh_s", "5"),
        ] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let s = app.world().resource::<WaterFoamSettings>().clone();
        assert_eq!((s.look, s.texture.as_str()), (false, "02-ragged"));
        assert_eq!((s.amount, s.tile_m, s.patch_m, s.soft_fresh, s.soft_aged, s.blur_mips, s.relief_m), (1.5, 6.0, 2.0, 0.1, 0.4, 3.0, 0.05));
        assert_eq!((s.albedo, s.albedo_aged, s.aged_tint, s.roughness, s.air, s.air_depth_m, s.blend_exponent, s.grain), (0.8, 0.6, 0.5, 0.5, 0.35, 0.3, 4.0, 0.3));
        // `cut` (the picture cut) is the default: RayEngine's foam failed the owner's look (WA-42).
        assert!(!WaterFoamSettings::default().rayengine, "the picture cut at launch");
        assert_eq!((s.rayengine, s.bubble_m, s.color, s.whitewater_m, s.cover_roughness), (false, 1.25, [0.5, 0.6, 0.7], 0.5, 0.6));
        let rates = FoamRates { settled_s: 9.0, fresh_s: 2.0, crests: 1.0, shore: 2.0, agitation: 3.0, agitation_start: 0.5, agitation_full: 2.5, wash_m: 0.25, contact: 0.5, contact_rate: 8.0, contact_still: 0.4, contact_full_mps: 3.0, contact_cover: 0.75 };
        let want = FoamFieldSettings { on: false, texel_m: [0.5, 4.0], far_every_s: 0.1, map_refresh_s: 5.0, rates, contact_slope: 2.0 };
        assert_eq!(*app.world().resource::<FoamFieldSettings>(), want);
    }

    /// BG-325: `water.whitecaps*` and `water.choppiness` reach `WhitecapSettings`, live both ways.
    #[test]
    fn whitecap_tunables_bind_live() {
        use sf_water_bevy::far_waves::FarWaveSettings;
        use sf_water_bevy::long_swell::LongSwellSettings;
        use sf_water_bevy::sea_join::SeaJoinSettings;
        use sf_water_bevy::whitecaps::WhitecapSettings;
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<WhitecapSettings>().init_resource::<FarWaveSettings>().init_resource::<LongSwellSettings>().init_resource::<SeaJoinSettings>();
        super::bind_whitecaps(&mut app);
        app.update();
        assert_eq!(*app.world().resource::<WhitecapSettings>(), WhitecapSettings::default(), "defaults bound");
        for (name, value) in [("water.whitecaps", "off"), ("water.whitecaps.threshold", "0.5"), ("water.whitecaps.gain", "8"), ("water.whitecaps.decay_s", "4"), ("water.choppiness", "1"), ("water.sea_far_waves", "off"), ("water.sea_long_swell", "off"), ("water.sea_even_join", "off"), ("water.sea_outer_surf", "0.5")] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        assert_eq!(*app.world().resource::<WhitecapSettings>(), WhitecapSettings { on: false, threshold: 0.5, gain: 8.0, decay_s: 4.0, choppiness: 1.0 });
        assert_eq!(*app.world().resource::<FarWaveSettings>(), FarWaveSettings { on: false });
        assert_eq!(*app.world().resource::<LongSwellSettings>(), LongSwellSettings { on: false });
        assert_eq!(*app.world().resource::<SeaJoinSettings>(), SeaJoinSettings { even: false, outer_surf: 0.5 });
    }

    /// RF-5: `water.reactive.*` reach `WaterReactiveSettings`, live; the reacting water is on by default.
    #[test]
    #[allow(clippy::float_cmp)] // exact: parsed small decimals
    fn reactive_tunables_bind_live() {
        use sf_water_bevy::reactive::WaterReactiveSettings;
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<WaterReactiveSettings>();
        super::bind_reactive(&mut app);
        app.update();
        assert_eq!(*app.world().resource::<WaterReactiveSettings>(), WaterReactiveSettings::default(), "defaults bound");
        assert!(app.world().resource::<WaterReactiveSettings>().on, "on by default");
        for (name, value) in [
            ("water.reactive", "off"),
            ("water.reactive.strength", "0.5"),
            ("water.reactive.lasts_s", "4"),
            ("water.reactive.wave_m", "3"),
            ("water.reactive.splash", "1.5"),
            ("water.reactive.max_height_m", "0.2"),
            ("water.reactive.texel_m", "0.25"),
            ("water.reactive.across", "128"),
            ("water.reactive.rim_m", "2"),
            ("water.reactive.smooth", "0.02"),
            ("water.reactive.bodies", "8"),
            ("water.reactive.rest_mps", "0.1"),
            ("water.reactive.settle_s", "0.7"),
            ("water.reactive.max_ticks", "2"),
            ("water.reactive.foam", "1"),
            ("water.reactive.foam_start_mps", "1.5"),
            ("water.reactive.foam_full_mps", "5"),
            ("water.reactive.clear_m", "3"),
            ("water.reactive.held_lift", "0.5"),
        ] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let s = *app.world().resource::<WaterReactiveSettings>();
        assert!(!s.on);
        assert_eq!((s.strength, s.lasts_s, s.wave_m, s.splash, s.max_height_m, s.texel_m, s.across), (0.5, 4.0, 3.0, 1.5, 0.2, 0.25, 128));
        assert_eq!((s.rim_m, s.smooth, s.bodies, s.rest_mps, s.settle_s, s.max_ticks), (2.0, 0.02, 8, 0.1, 0.7, 2));
        assert_eq!((s.foam, s.foam_start_mps, s.foam_full_mps, s.clear_m, s.held_lift), (1.0, 1.5, 5.0, 3.0, 0.5));
    }

    /// RF-6 step c: `water.fall.{foam,plunge,pulse_s,near}` reach `WaterFootSettings`, live.
    #[test]
    #[allow(clippy::float_cmp)] // exact: parsed small decimals
    fn fall_foot_tunables_bind_live() {
        use sf_water_bevy::fall_foot::WaterFootSettings;
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<sf_water_bevy::fall::WaterFallSettings>();
        super::bind_falls(&mut app);
        app.update();
        assert_eq!(*app.world().resource::<WaterFootSettings>(), WaterFootSettings::default(), "defaults bound");
        for (name, value) in [("water.fall.foam", "2.5"), ("water.fall.foam_width", "2"), ("water.fall.plunge", "1.5"), ("water.fall.pulse_s", "0.8"), ("water.fall.near", "3")] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let s = *app.world().resource::<WaterFootSettings>();
        assert_eq!((s.foam, s.foam_width, s.plunge, s.pulse_s, s.near), (2.5, 2.0, 1.5, 0.8, 3));
    }

    /// RF-6: `water.fall.spray*` and `water.fall.mist_*` reach `WaterSpraySettings`, live; spray is on by default.
    #[test]
    #[allow(clippy::float_cmp)] // exact: parsed small decimals
    fn fall_spray_tunables_bind_live() {
        use sf_water_fx_bevy::WaterSpraySettings;
        let mut app = App::new();
        app.add_plugins(TunablesPlugin);
        super::bind_falls(&mut app);
        app.update();
        let s = *app.world().resource::<WaterSpraySettings>();
        assert!(s == WaterSpraySettings::default() && s.on, "defaults bound: {s:?}");
        for (name, value) in [
            ("water.fall.spray", "off"),
            ("water.fall.spray.amount", "2.5"),
            ("water.fall.spray.size", "0.5"),
            ("water.fall.mist_life_s", "8"),
            ("water.fall.mist_height", "1.5"),
            ("water.fall.mist_opacity", "0.25"),
            ("water.fall.shade_reach_m", "90"),
            ("water.fall.shade_steps", "12"),
            ("water.fall.spray.reach_m", "60"),
            ("water.fall.spray.cap", "500"),
        ] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let s = *app.world().resource::<WaterSpraySettings>();
        assert_eq!(s, WaterSpraySettings { on: false, amount: 2.5, size: 0.5, mist_life_s: 8.0, mist_height: 1.5, mist_opacity: 0.25, shade_reach_m: 90.0, shade_steps: 12, reach_m: 60.0, cap: 500 });
    }

    /// FO-2: the active worldspace's water reaches the GPU grids once per change, another place under another number.
    #[test]
    fn the_water_under_the_camera_is_handed_over_when_it_changes() {
        use sf_water::{WaterWorld, WorldspaceWater};
        use sf_water_bevy::water_map::WaterCoverInput;
        let mut app = App::new();
        let mut world = WaterWorld::new();
        world.insert(super::ids::exterior(), WorldspaceWater::new(Vec::new()));
        app.insert_resource(super::Water { world, time: 0.0 }).insert_resource(super::ActiveWorldspace(None)).init_resource::<WaterCoverInput>();
        app.add_systems(bevy_app::Update, super::feed_cover);
        app.update();
        let first = app.world().resource::<WaterCoverInput>().clone();
        assert!(first.cover.is_some());
        app.world_mut().resource_mut::<super::Water>().world.get_mut(&super::ids::exterior()).unwrap().set_bed(None);
        app.update();
        let second = app.world().resource::<WaterCoverInput>().clone();
        assert!(second.revision != first.revision && second.place == first.place);
        app.world_mut().resource_mut::<super::ActiveWorldspace>().0 = Some(sf_world::WorldspaceId::new("dry house"));
        app.update();
        let house = app.world().resource::<WaterCoverInput>();
        assert!(house.cover.is_none() && house.place != first.place);
    }

    /// U2: the surface-from-below switch is registered beside the medium's, on by default, and
    /// follows a set live (the dev panel's toggle, WA-11).
    #[test]
    fn below_switch_registered_and_live() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<sf_water_bevy::WaterMediumSettings>();
        super::bind_medium(&mut app);
        app.update();
        let switches = app.world().resource::<FeatureSwitches>();
        assert_eq!(switches.get("water.below"), Some(&sf_water_bevy::BELOW), "registered");
        assert!(app.world().resource::<sf_water_bevy::WaterMediumSettings>().below, "on by default");
        app.world_mut().write_message(SetTunable::new("water.below", "off", SetBy::Console));
        app.update();
        assert!(!app.world().resource::<sf_water_bevy::WaterMediumSettings>().below);
    }

    /// WT-3b: the water-fog-on-translucents switch is registered beside the medium's, on by
    /// default, and follows a set live (the A/B arm of WA-24).
    #[test]
    fn translucent_fog_switch_registered_and_live() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<sf_water_bevy::WaterMediumSettings>();
        super::bind_medium(&mut app);
        app.update();
        let switches = app.world().resource::<FeatureSwitches>();
        assert_eq!(switches.get("water.translucent_fog.enabled"), Some(&sf_water_bevy::TRANSLUCENT_FOG), "registered");
        assert!(app.world().resource::<sf_water_bevy::WaterMediumSettings>().translucent_fog, "on by default");
        app.world_mut().write_message(SetTunable::new("water.translucent_fog.enabled", "off", SetBy::Console));
        app.update();
        assert!(!app.world().resource::<sf_water_bevy::WaterMediumSettings>().translucent_fog);
    }

    /// W-LENS2: the lens switch is registered, on by default, and it and the
    /// lens tunables follow a set live (the dev panel's toggle, WA-12).
    #[test]
    #[allow(clippy::float_cmp)] // exact: parsed small decimals
    fn lens_switch_and_tunables_live() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<sf_water_bevy::WaterLensSettings>();
        super::bind_lens(&mut app);
        app.update();
        let switches = app.world().resource::<FeatureSwitches>();
        assert_eq!(switches.get("water.lens"), Some(&sf_water_bevy::LENS), "registered");
        assert_eq!(*app.world().resource::<sf_water_bevy::WaterLensSettings>(), sf_water_bevy::WaterLensSettings::default());
        assert!(app.world().resource::<sf_water_bevy::WaterLensSettings>().lens.enabled, "on by default");
        for (name, value) in [("water.lens", "off"), ("water.lens.duration_s", "2"), ("water.lens.full_after_s", "0.5"), ("water.lens.min_wet", "0.25"), ("water.lens.density", "20"), ("water.lens.refract", "0.01"), ("water.lens.blur", "0.002"), ("water.lens.trail_speed", "0.5")] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let l = *app.world().resource::<sf_water_bevy::WaterLensSettings>();
        assert!(!l.lens.enabled);
        assert_eq!((l.lens.duration_s, l.lens.full_after_s, l.lens.min_wet), (2.0, 0.5, 0.25));
        assert_eq!((l.density, l.refract, l.blur, l.trail_speed), (20, 0.01, 0.002, 0.5));
    }

    /// The passes' cost switches (`water.velocity.depth_test`, `water.targets.render_resolution`): on
    /// by default, live both ways.
    #[test]
    fn pass_switches_live() {
        use sf_water_bevy::WaterPassSettings as P;
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<P>();
        super::bind_passes(&mut app);
        app.update();
        assert_eq!(*app.world().resource::<P>(), P { velocity_depth_test: true, targets_render_resolution: true }, "on by default");
        app.world_mut().write_message(SetTunable::new("water.velocity.depth_test", "off", SetBy::Console));
        app.world_mut().write_message(SetTunable::new("water.targets.render_resolution", "off", SetBy::Console));
        app.update();
        assert_eq!(*app.world().resource::<P>(), P { velocity_depth_test: false, targets_render_resolution: false }, "off live: the old passes");
    }

    /// U5b2: the caustics switch is registered, on by default, and it and every caustics tunable
    /// follow a set live; switched off, the pass's extracted frame is gone (`CausticsFrame::of` is
    /// what the render world's extract inserts or removes), and back on it returns.
    /// WA-26 reach: every tunable the caustics check's panel (`levels/caustics.kit.ron`, the `kit:` of scene
    /// `wa-caustics`) binds is registered by the water host, the depth mode's two arms among its choices.
    #[test]
    fn the_caustics_kit_binds_registered_tunables() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<sf_water_bevy::WaterCausticsSettings>();
        super::bind_caustics(&mut app);
        let text = mw_base::GAME.text("levels/caustics.kit.ron");
        let tunables = app.world().resource::<Tunables>();
        let bound: Vec<&str> = text.split("tunable: \"").skip(1).filter_map(|t| t.split('"').next()).collect();
        assert_eq!(bound, ["water.caustics.depth_mode", "water.caustics.mip.plane_m", "water.caustics.mip.blend_m", "water.caustics"]);
        for name in bound {
            assert!(tunables.id(name).is_some(), "{name} not registered");
        }
        assert_eq!(sf_water_bevy::WATER_CAUSTICS_DEPTH_MODE.default_value(), "mip", "the panel opens on the one-plane mode");
        assert!(text.contains("value: \"planes\"") && text.contains("value: \"mip\""));
    }

    #[test]
    #[allow(clippy::float_cmp)] // exact: parsed small decimals
    fn caustics_switch_and_tunables_live() {
        use sf_water_bevy::{CausticsFrame, WaterCausticsSettings as C, WaterQuality};
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<C>();
        super::bind_caustics(&mut app);
        app.update();
        let switches = app.world().resource::<FeatureSwitches>();
        assert_eq!(switches.get("water.caustics"), Some(&sf_water_bevy::CAUSTICS), "registered");
        assert_eq!(*app.world().resource::<C>(), C::default());
        let sun = [(bevy_math::Vec3::splat(1.0e5), bevy_math::Vec3::new(0.0, 0.8, 0.6))];
        let frame = |app: &App| CausticsFrame::of(app.world().resource::<C>(), WaterQuality::High, &sun, 1);
        assert!(frame(&app).is_some(), "on by default: the pass runs");
        for (name, value) in [
            ("water.caustics", "off"),
            // The default is the one-plane mode (2026-12-15); the planes arm is chosen to prove the planes reach the frame.
            ("water.caustics.depth_mode", "planes"),
            ("water.caustics.planes", "3"),
            ("water.caustics.max_ratio", "16"),
            ("water.caustics.margin_m", "2"),
            ("water.caustics.strength", "1.5"),
            ("water.caustics.depth_min_m", "1"),
            ("water.caustics.depth_max_m", "10"),
            ("water.caustics.fade_in_m", "0.5"),
            ("water.caustics.fade_start_m", "5"),
            ("water.caustics.view_fade_start_m", "40"),
            ("water.caustics.view_fade_end_m", "120"),
            ("water.caustics.land_once", "off"),
            ("water.caustics.every_plane", "off"),
        ] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let c = *app.world().resource::<C>();
        assert!(!c.enabled);
        assert_eq!((c.planes, c.max_ratio, c.margin_m, c.strength), (3, 16.0, 2.0, 1.5));
        assert_eq!((c.land_once, c.every_plane), (false, false));
        let l = c.look;
        assert_eq!((l.depth_min_m, l.depth_max_m, l.fade_in_m, l.fade_start_m), (1.0, 10.0, 0.5, 5.0));
        assert_eq!((l.view_fade_start_m, l.view_fade_end_m), (40.0, 120.0));
        assert_eq!(frame(&app), None, "off: no extracted frame, no raster");
        app.world_mut().write_message(SetTunable::new("water.caustics", "on", SetBy::Console));
        app.update();
        let back = frame(&app).expect("back on live");
        assert_eq!((back.dims.planes, back.max_ratio, back.margin_m), (3, 16.0, 2.0));
        // The A/B arms reach the frame the render world draws: the per-corner raster, 2 of 3 planes a frame.
        assert_eq!((back.land_once, back.every_plane, back.planes_drawn(false).count_ones()), (false, false, 2));
        // The one-plane mode (HDRP's form) reaches the frame: one plane at plane_m, mips, and the slots' blend depth.
        for (name, value) in [("water.caustics.depth_mode", "mip"), ("water.caustics.mip.plane_m", "3"), ("water.caustics.mip.blend_m", "2"), ("water.caustics.mip.downsample", "off")] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let one = frame(&app).expect("on");
        assert_eq!((one.mode, one.dims.planes, one.dims.mips, one.depths[0]), (sf_water_bevy::CausticsDepthMode::Mip, 1, 3, 3.0));
        assert!(!one.mip_downsample, "the chain's debug arm reaches the frame the render world draws (BG-289)");
        assert_eq!(app.world().resource::<C>().look.mip_blend_m, 2.0);
        let switches = app.world().resource::<FeatureSwitches>();
        assert_eq!(switches.get("water.caustics.every_plane"), Some(&sf_water_bevy::CAUSTICS_EVERY_PLANE), "registered");
    }

    /// U6b2: the shafts switch is registered, on by default, and it and every shafts tunable follow
    /// a set live; switched off, the volume's extracted frame is gone (`ShaftsFrame::of` is what the
    /// render world's extract inserts or removes), and back on it returns with the new grid and reach.
    #[test]
    #[allow(clippy::float_cmp)] // exact: parsed small decimals
    fn shafts_switch_and_tunables_live() {
        use sf_water_bevy::{ShaftsFrame, WaterQuality, WaterShaftsSettings as S};
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<S>();
        super::bind_shafts(&mut app);
        app.update();
        let switches = app.world().resource::<FeatureSwitches>();
        assert_eq!(switches.get("water.shafts"), Some(&sf_water_bevy::SHAFTS), "registered");
        assert_eq!(*app.world().resource::<S>(), S::default());
        let sun = [(bevy_math::Vec3::splat(1.0e5), bevy_math::Vec3::new(0.0, 0.8, 0.6))];
        let frame = |app: &App| ShaftsFrame::of(app.world().resource::<S>(), WaterQuality::High, &sun, 1, bevy_math::IVec3::ZERO);
        assert!(frame(&app).is_some(), "on by default: the volume runs on High");
        for (name, value) in [
            ("water.shafts", "off"),
            ("water.shafts.slices", "32"),
            ("water.shafts.history", "0.5"),
            ("water.shafts.near_m", "0.5"),
            ("water.shafts.far_m", "40"),
            ("water.shafts.strength", "1.5"),
        ] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let s = *app.world().resource::<S>();
        assert!(!s.enabled);
        assert_eq!((s.slices, s.history), (32, 0.5));
        assert_eq!((s.core.near_m, s.core.far_m, s.core.strength), (0.5, 40.0, 1.5));
        assert_eq!(frame(&app), None, "off: no extracted frame, no dispatch");
        app.world_mut().write_message(SetTunable::new("water.shafts", "on", SetBy::Console));
        app.update();
        let back = frame(&app).expect("back on live");
        assert_eq!((back.froxels.size, back.froxels.near, back.froxels.far, back.strength), ([160, 90, 32], 0.5, 40.0, 1.5));
    }

    /// IP-1: an interior with a water level answers the CPU query (a still pool everywhere in it, as
    /// `WaterBody::from_worldspace` makes it), the exterior keeps its sea, and a water camera under
    /// the interior's level goes `Under`.
    #[test]
    #[allow(clippy::float_cmp)] // exact: the level is stored, not computed
    fn interior_pool_in_the_query() {
        use bevy_math::{IVec3, Vec3};
        use bevy_transform::components::GlobalTransform;
        use mw_water::MwWaterSource;
        use sf_coords::WorldPos;
        use sf_water::{MediumState, WaterKind, WaterQuery, WaterSource, WaterWorld, WorldspaceWater};
        use sf_water_bevy::{WaterCamera, WaterMedium, WaterMediumCue, WaterMediumSettings, WaterRegionsInput, WaterWaveHeight};
        use sf_world::{Worldspace, WorldspaceId};

        let exterior = mw_world::ids::exterior();
        let room = WorldspaceId::new("flooded cave");
        let mut ext = Worldspace::new("exterior");
        ext.has_terrain = true;
        ext.sea_level = Some(0.0);
        let mut cave = Worldspace::new("flooded cave");
        cave.sea_level = Some(2.0);
        let dry = WorldspaceId::new("dry room");
        let worldspaces = [(exterior.clone(), ext.clone()), (room.clone(), cave), (dry.clone(), Worldspace::new("dry room"))].into_iter().collect();
        let mut world = WaterWorld::new();
        let mut sea = Vec::new();
        MwWaterSource.bodies(&exterior, &ext, &mut sea);
        world.insert(exterior.clone(), WorldspaceWater::new(sea));
        let levels = super::add_interiors(&mut world, &MwWaterSource, &worldspaces, &exterior);
        assert_eq!(levels, [(room.clone(), 2.0)].into_iter().collect(), "the flooded interior only");

        let at = |y: f32| WorldPos::new(IVec3::ZERO, Vec3::new(3.0, y, -4.0));
        let s = world.sample(&room, at(1.0)).expect("under the interior's level: its pool");
        assert_eq!((s.kind, s.height, s.body.as_str()), (WaterKind::Pool, 2.0, "flooded cave#water"));
        assert!(s.depth.is_infinite(), "no bed in an interior");
        // The query answers the column at an XZ (its Y ignored): above the level the point is dry.
        assert!(world.sample(&room, at(3.0)).is_some_and(|s| s.height < 3.0), "above the level: in air");
        assert!(world.get(&dry).is_none(), "a dry interior has no water");
        assert_eq!(world.sample(&exterior, at(-1.0)).map(|s| s.kind), Some(WaterKind::Ocean), "the sea stays");

        let mut app = App::new();
        app.add_message::<WaterMediumCue>()
            .init_resource::<WaterMediumSettings>()
            .init_resource::<WaterRegionsInput>()
            .init_resource::<WaterWaveHeight>()
            .init_resource::<sf_terrain_bevy::TerrainOrigin>()
            .insert_resource(sf_world_bevy::ActiveWorldspace(Some(room)))
            .insert_resource(super::Water { world, time: 0.0 })
            .add_systems(bevy_app::Update, super::medium);
        let camera = app.world_mut().spawn((WaterCamera, GlobalTransform::from_translation(Vec3::new(3.0, 1.0, -4.0)))).id();
        app.update();
        assert_eq!(app.world().get::<WaterMedium>(camera).map(WaterMedium::state), Some(MediumState::Under));
    }

    /// U4c + U4d: the meniscus and drive band tunables reach the settings live (dev panel / console).
    #[test]
    #[allow(clippy::float_cmp)] // exact: parsed small decimals
    fn meniscus_tunables_live() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).init_resource::<sf_water_bevy::WaterMediumSettings>();
        super::bind_medium(&mut app);
        app.update();
        for (name, value) in [
            ("water.waterline.meniscus_px", "5"),
            ("water.waterline.film_strength", "0.75"),
            ("water.waterline.film_tint", "0.5"),
            ("water.waterline.refract_px", "1"),
            ("water.waterline.refract_band_px", "12"),
            ("water.waterline.crest_hs", "1.5"),
            ("water.waterline.margin_m", "0.25"),
        ] {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        }
        app.update();
        let s = *app.world().resource::<sf_water_bevy::WaterMediumSettings>();
        assert_eq!((s.meniscus_px, s.film_strength, s.film_tint, s.refract_px, s.refract_band_px), (5.0, 0.75, 0.5, 1.0, 12.0));
        assert_eq!((s.crest_hs, s.margin_m), (1.5, 0.25));
    }

    /// The base records turn the looks that have not passed the owner's check off (2026-12-21): foam look and field,
    /// reactive water, terrain blend and the swash sand look read off with the game's records at the `Mod` layer,
    /// and a `CommandLine` value (what a scene's `--set` does) still wins over them.
    #[test]
    fn the_base_records_turn_the_unchecked_looks_off() {
        use sf_tunables_bevy::{TunablesAppExt, Value};
        let mut app = App::new();
        app.add_plugins(TunablesPlugin);
        let _ = app.add_tunable(&sf_water_bevy::foam::WATER_FOAM_LOOK);
        let _ = app.add_tunable(&sf_water_bevy::foam_field::WATER_FOAM_FIELD);
        let _ = app.add_tunable(&sf_water_bevy::reactive::WATER_REACTIVE);
        let _ = app.add_tunable(&sf_terrain_bevy::blend::TERRAIN_BLEND_ENABLED);
        let _ = app.add_tunable(&sf_terrain_bevy::TERRAIN_SAND_LOOK);
        let rows = [
            ("water.foam.look", Value::Bool(false)),
            ("water.foam.field", Value::Bool(false)),
            ("water.reactive", Value::Bool(false)),
            ("terrain.blend.enabled", Value::Bool(false)),
            ("terrain.sand_look.style", Value::Str("off".to_owned())),
        ];
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        for (name, _) in &rows {
            let id = tunables.id(name).unwrap_or_else(|| panic!("{name} is registered"));
            assert_ne!(*tunables.get(id), Value::Bool(false), "{name}: the framework default is on");
        }
        let refused = crate::shadow_tunables::apply_mod_records(&mut tunables, crate::shadow_tunables::base_records());
        assert!(!refused.iter().any(|r| rows.iter().any(|(n, _)| r.contains(n))), "{refused:?}");
        for (name, want) in &rows {
            let id = tunables.id(name).expect("registered");
            assert_eq!(tunables.get(id), want, "{name} reads off with the base records");
        }
        let id = tunables.id("water.foam.look").expect("registered");
        tunables.set_by(id, Value::Bool(true), SetBy::CommandLine).expect("set");
        assert_eq!(*tunables.get(id), Value::Bool(true), "a --set wins over the base record");
        let id = tunables.id("terrain.sand_look.style").expect("registered");
        tunables.set_by(id, Value::Str("swash".to_owned()), SetBy::CommandLine).expect("set");
        assert_eq!(*tunables.get(id), Value::Str("swash".to_owned()));
    }
}


/// U3-T: the share of the sky's lights that reaches the water.
#[cfg(test)]
mod light_transmittance_tests {
    #![allow(clippy::float_cmp)] // exact copies and divisions by 1

    use bevy_app::{App, PostUpdate};
    use bevy_light::DirectionalLight;
    use bevy_math::Vec3;
    use sf_sky_bevy::sf_sky::{RenderPath, SkyLight};
    use sf_sky_bevy::{ActiveRenderPath, CurrentSky, MoonLight, SunLight};
    use sf_water_bevy::WaterLightTransmittance;

    use super::sky_light_transmittance;

    fn sun() -> SkyLight {
        SkyLight { illuminance: 100_000.0, transmittance: Vec3::new(0.3, 0.2, 0.1), ..SkyLight::default() }
    }

    /// Off raster 1 (Solari's light is the ground light); on raster the sun's transmittance as is,
    /// the moon's without its tint; a tint channel of 0 gives 0.
    #[test]
    fn share_per_path_and_light() {
        assert_eq!(sky_light_transmittance(&sun(), false), Vec3::ONE);
        assert_eq!(sky_light_transmittance(&sun(), true), Vec3::new(0.3, 0.2, 0.1));
        let tint = Vec3::new(1.2, 0.9, 0.8);
        let air = Vec3::new(0.6, 0.5, 0.4);
        let moon = SkyLight { illuminance: 0.3, transmittance: air * tint, tint, ..SkyLight::default() };
        assert!((sky_light_transmittance(&moon, true) - air).abs().max_element() < 1e-6);
        let dark = SkyLight { tint: Vec3::new(1.0, 0.0, 1.0), transmittance: Vec3::new(0.5, 0.0, 0.5), ..SkyLight::default() };
        assert_eq!(sky_light_transmittance(&dark, true), Vec3::new(0.5, 0.0, 0.5));
    }

    /// A `SunLight` gets the share as a required component (1 at spawn) and, after one update, the
    /// sky's value on raster, 1 on the ray-traced path; the moon its own.
    #[test]
    fn host_writes_the_share_on_the_sky_lights() {
        let run = |path: RenderPath| {
            let mut app = App::new();
            super::add_light_transmittance(&mut app);
            let tint = Vec3::new(1.2, 0.9, 0.8);
            let moon = SkyLight { transmittance: Vec3::splat(0.5) * tint, tint, ..SkyLight::default() };
            let mut sky = CurrentSky::default();
            sky.0.sun = sun();
            sky.0.moon = moon;
            app.insert_resource(sky).insert_resource(ActiveRenderPath(path));
            let s = app.world_mut().spawn((SunLight, DirectionalLight::default())).id();
            let m = app.world_mut().spawn((MoonLight, DirectionalLight::default())).id();
            assert_eq!(app.world().get::<WaterLightTransmittance>(s), Some(&WaterLightTransmittance(Vec3::ONE)), "required, 1 at spawn");
            app.world_mut().run_schedule(PostUpdate);
            let get = |e| app.world().get::<WaterLightTransmittance>(e).expect("required").0;
            (get(s), get(m))
        };
        let (sun_share, moon_share) = run(RenderPath::Raster);
        assert_eq!(sun_share, Vec3::new(0.3, 0.2, 0.1));
        assert!((moon_share - Vec3::splat(0.5)).abs().max_element() < 1e-6, "{moon_share:?}");
        assert_eq!(run(RenderPath::RayTraced), (Vec3::ONE, Vec3::ONE));
    }
}
