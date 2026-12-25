//! Bevy plugin for [`sf_weather`] (weather.md "Canonical technique"; as
//! built: "WE3 as built").
//!
//! Each frame, in `Update` after `SkySystems::Clock` (the fixed tick advanced the clock) and
//! before `SkySystems::Apply`:
//!
//! 1. [`WeatherSystems::Evaluate`]: the game clock ([`GameClock`]) and the
//!    camera's climates ([`WeatherSite`], written by the app: it knows its
//!    world's regions) go through [`sf_weather::evaluate_into`] into
//!    [`CurrentWeather`]. The weather is a pure function of the records, the
//!    seed and overrides ([`WorldWeather`]), the clock and the site, so a
//!    host that replicates those three replicates the weather.
//! 2. [`WeatherSystems::Apply`]: the frame drives the sky medium (haze,
//!    dust, dust tint on `sf_sky_bevy::WeatherState`; [`WeatherOverrides`]
//!    pins either; plus the cloud cover and its dimming), the clouds
//!    (`sf_atmos_bevy::Clouds`: the blended layer and its wind), the fog
//!    (`sf_atmos_bevy::Fog`: height fog, banks, albedo; the renderer's look
//!    fields stay) and the wind field (`sf_wind_bevy::WindField`: the ground
//!    wind target and one radial source per storming climate). Every term is
//!    a blend of the presets' (each channel on its own transition window), so
//!    a weather change glides: no pops.
//!
//! Distant weather (`WE4c`): with a [`WorldWeatherMap`] (the app's region raster), the same
//! system set also refreshes the world weather map each frame (every
//! climate's row and the window around the camera) and mirrors it into
//! `sf_atmos_bevy::CloudWeatherMap`, so distant regions show their own
//! clouds; the app takes the camera's [`WeatherSite`] from
//! [`WorldWeatherMap::site_at`], so near and far agree.
//!
//! Part 2b (`fx`): precipitation into `sf_precip_bevy::Precip` (when the
//! host draws it), the lightning flash (a directional light, cloud glow)
//! and [`WeatherSound`] messages (loops; thunder delayed by distance / 343).
//!
//! Where it lands (`landing`, particles.md "Rain on the ground"): the effects a precipitation kind names, asked for with
//! `sf_fx::FxRequest` around the eye (`weather.precip.landing`, off).
//!
//! Leaves (`leaves`, fall-leaves.md): what the wind shakes loose from the crowns a host lists (`fx.leaves.enabled`, off).
//!
//! Surface weather (`surface`, surface-weather.md W1): [`WorldSurface`] (wetness and puddles per
//! climate, snow and ash per 32 m cell of the map's worldspace) steps on the game clock after
//! `evaluate`, from the same seed, overrides and clock; console `surface set/dump/clear`.

use std::sync::Arc;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_math::{DVec2, Vec2};
use bevy_platform::time::Instant;
use sf_atmos_bevy::sf_atmos::{CloudWeather, FogBanks, FogLayer, FogSettings};
use sf_diag_bevy::DiagCounters;
use sf_sky_bevy::{GameClock, SkyConfig, SkySystems};
use sf_weather::{ClimateIx, ClimateRaster, MAP_SIZE, PatchScale, Site, WeatherBook, WeatherFrame, WeatherInput, WeatherMap, WeatherState, evaluate_into};
use sf_wind_bevy::WindField;
use sf_wind_bevy::sf_wind::{Wind, WindSourceId};
use sf_tunables::{AnyDef, Def, Group, Lifetime, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use smallvec::SmallVec;

pub use sf_surface;
pub use sf_weather;

mod fx;
mod landing;
mod leaves;
mod lightning;
mod request;
mod surface;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod counts;
#[cfg(test)]
mod landing_tests;
#[cfg(test)]
mod leaves_tests;
#[cfg(test)]
mod lightning_tests;
#[cfg(test)]
mod surface_tests;

/// `sky.haze.scale`: x the weather's haze (aerosol density of the sky medium) after its hour curve and any
/// [`WeatherOverrides::haze`]. A look knob over the records (cloud lab "Image" tab, WE-23): 1 = the weather's own.
pub const HAZE_SCALE: Def<f32> = def!(float "sky.haze.scale" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Distance haze: x the weather's haze (1 = the weather's own, 0 = no aerosols, only the air's blue)")
    .source(Source::Reference("identity: the weather records' haze unchanged"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.fog.scale`: x the weather's fog densities (height fog and banks), on top of [`WeatherOverrides::fog_scale`].
pub const FOG_SCALE: Def<f32> = def!(float "sky.fog.scale" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Weather fog: x the weather's height fog and fog banks (1 = the weather's own, 0 = none)")
    .source(Source::Reference("identity: the weather records' fog unchanged"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.fog.precip_local` (WE-23, weather/fog.md "Precipitation fog is local"): the weather's precipitation
/// share of its height fog (`FogTerms::precip_share`) surrounds the camera and fades over
/// [`FOG_PRECIP_REACH`]; farther out the rain fog lives under the rain cells (the far curtains), so distant
/// storms are seen through the dry share only. Off: one fog layer over the whole sky (the A/B).
pub const FOG_PRECIP_LOCAL: Def<bool> = def!(bool "sky.fog.precip_local" = true)
    .help("Rain fog stays where it rains: distant storms and the clear air between rain cells show; off: one fog over the whole sky")
    .source(Source::Industry("RDR2 rain fog under the rain clouds (Bauer, SIGGRAPH 2019 Advances)"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.fog.precip_reach_m`: the horizontal distance over which the camera's precipitation fog falls to 1/e
/// ([`FOG_PRECIP_LOCAL`]). Past the near effects' reach (64 m boxes, the far curtains' 128-256 m hand-off),
/// short of a rain core's width (km), so the player stands in the whole fog and the far rain is the cells'.
pub const FOG_PRECIP_REACH: Def<f32> = def!(float "sky.fog.precip_reach_m" = 1_000.0)
    .range(100.0, 10_000.0)
    .unit(Unit::Meters)
    .help("How far around you the rain fog you stand in reaches before the clear air between rain cells")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.fog.valley` (weather/fog.md "Valley fog"): weathers with a valley fog (`FogTerms::valley`) lie in the
/// low ground around each place, seen from afar and from inside. Off: their fog fills the whole sky and their
/// low cloud deck stands for it (the A/B).
pub const FOG_VALLEY: Def<bool> = def!(bool "sky.fog.valley" = true)
    .help("Foggy weather lies in valleys and low ground and thins out at its border; off = a flat white cloud sheet from afar")
    .source(Source::Industry("RDR2 fog map (Bauer, SIGGRAPH 2019 Advances, slides 20-21)"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `weather.moving` (weather/patches.md): one main weather for the whole world, with rain, storms and fog that drift over
/// it. Off: every climate has its own weather on its own clock (the classic setting). A world without a `weather.main`
/// record has none either way. The same seed gives the same weather each time it is switched on.
pub const MOVING: Def<bool> = def!(bool "weather.moving" = false)
    .help("Weather travels: rain, storms and fog drift across the land and its regions share one main weather; off: each region has its own")
    .source(Source::Reference("off until the owner has judged it (specs/weather/patches.md)"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `weather.patches.amount` ([`MOVING`]): x how much of the time a place lies under drifting weather.
pub const PATCH_AMOUNT: Def<f32> = def!(float "weather.patches.amount" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("How often rain, storms and fog drift by (1 = as the weather records say, 0 = never); another value draws other weather")
    .source(Source::Reference("identity: the weather records unchanged"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `weather.patches.size` ([`MOVING`]): x the radius of the drifting patches; larger ones are fewer.
pub const PATCH_SIZE: Def<f32> = def!(float "weather.patches.size" = 1.0)
    .range(0.5, 4.0)
    .unit(Unit::Ratio)
    .help("Size of the rain, storms and fog that drift by (1 = as the weather records say); larger ones are fewer, so it rains as often")
    .source(Source::Reference("identity: the weather records unchanged"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `weather.patches.speed` ([`MOVING`]): x the speed of the drifting patches.
pub const PATCH_SPEED: Def<f32> = def!(float "weather.patches.speed" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("How fast rain, storms and fog drift by (1 = as the weather records say, 0 = they stand)")
    .source(Source::Reference("identity: the weather records unchanged"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `weather.patches.land` ([`MOVING`]): x what the land does to the drifting patches (`sf_weather::GroundEffect`).
pub const PATCH_LAND: Def<f32> = def!(float "weather.patches.land" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("How much mountains, valleys and the way inland change the rain, storms and fog that drift by (1 = as the weather records say, 0 = as over a plain)")
    .source(Source::Reference("identity: the weather records unchanged"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `weather.precip.landing`: what falls plays the effects its kind names where it lands (`landing.rs`). Needs `fx.enabled`.
pub const PRECIP_LANDING: Def<bool> = def!(bool "weather.precip.landing" = false)
    .help("Rain splashes on the ground, rings the water and drips off edges; needs fx.enabled")
    .source(Source::Reference("off until the owner passed its look and its cost (CONTRIBUTING.md)"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// This crate's tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &HAZE_SCALE, &FOG_SCALE, &FOG_PRECIP_LOCAL, &FOG_PRECIP_REACH, &FOG_VALLEY, &MOVING, &PATCH_AMOUNT, &PATCH_SIZE, &PATCH_SPEED, &PATCH_LAND, &PRECIP_LANDING,
    &BOLT_BRIGHTNESS, &BOLT_PX, &BOLT_NEAR, &BOLT_FAR, &CLOUD_GLOW, &CLOUD_GLOW_REACH, &FLASH_MAX, &MAX_FLASHES, &REDUCED, &REDUCED_LEVEL, &REDUCED_FLASHES,
];

/// [`HAZE_SCALE`], [`FOG_SCALE`], [`FOG_PRECIP_LOCAL`] and [`FOG_PRECIP_REACH`] as the apply systems read them.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WeatherLookScale {
    pub haze: f32,
    pub fog: f32,
    pub precip_local: bool,
    pub precip_reach_m: f32,
    /// [`FOG_VALLEY`].
    pub valley: bool,
    /// [`MOVING`].
    pub moving: bool,
    /// [`PATCH_AMOUNT`], [`PATCH_SIZE`], [`PATCH_SPEED`], [`PATCH_LAND`].
    pub patches: PatchScale,
}

impl Default for WeatherLookScale {
    fn default() -> Self {
        Self {
            haze: HAZE_SCALE.default_value(),
            fog: FOG_SCALE.default_value(),
            precip_local: FOG_PRECIP_LOCAL.default_value(),
            precip_reach_m: FOG_PRECIP_REACH.default_value(),
            valley: FOG_VALLEY.default_value(),
            moving: MOVING.default_value(),
            patches: PatchScale { amount: PATCH_AMOUNT.default_value(), size: PATCH_SIZE.default_value(), speed: PATCH_SPEED.default_value(), ground: PATCH_LAND.default_value() },
        }
    }
}

pub use request::WeatherRequest;
pub use surface::{ProbeRequest, ProbeStatus, SurfaceDebug, SurfaceProbe, WorldSurface, dump as surface_dump, set as surface_set};
pub use leaves::SeasonPin;
pub use fx::{
    CUE_STEP, WeatherSound, assign_slots, precip_brightness, precip_slot, PrecipWind, capped_slot,
};
pub use lightning::{
    BOLT_BRIGHTNESS, BOLT_FAR, BOLT_NEAR, BOLT_PX, BoltPart, CLOUD_GLOW, CLOUD_GLOW_REACH, CallLightning, LIGHTNING_CLOUD_GAIN, LIGHTNING_ELEVATION,
    FLASH_MAX, LIGHTNING_GLOW, LIGHTNING_GLOW_HEIGHT, LIGHTNING_LUX, LIGHTNING_NEAR_M, LightningFlash, LightningLight, LightningLook, LiveStrike, MAX_FLASHES,
    REDUCED, REDUCED_FLASHES, REDUCED_LEVEL, RibbonView, StrikeGroundLand, lightning_direction, near_factor, ribbons, white_lux,
};
pub use sf_precip_bevy;

/// Longest stretch of game time one frame evaluates lightning over, game
/// hours: a clock jump (sleep, wait, time-lapse) skips strikes instead of
/// firing a backlog.
pub const MAX_STEP_HOURS: f64 = 0.25;

/// The plugin: the records and the starting [`WeatherState`] (seed and
/// overrides, from a new game or a save).
pub struct WeatherPlugin {
    pub book: Arc<WeatherBook>,
    pub state: WeatherState,
}

/// The resolved weather records.
#[derive(Resource, Clone)]
pub struct WeatherRecords(pub Arc<WeatherBook>);

/// The world's weather state: seed and explicit overrides (forced changes,
/// weight edits). The save data; scripts and `--weather` force through it.
#[derive(Resource, Clone, Debug, Default)]
pub struct WorldWeather(pub WeatherState);

/// Where the weather is evaluated: the camera's climates with their spatial
/// weights (one, or two across a border band) and its altitude (meters
/// above sea level). Written by the app; empty keeps the last weather. Climates only: the patches of
/// a travelling weather are added where it is read ([`WorldWeatherMap::under_patches`]).
#[derive(Resource, Clone, Debug, Default)]
pub struct WeatherSite {
    pub climates: SmallVec<[(ClimateIx, f32); 2]>,
    pub altitude: f32,
}

/// This frame's weather. `frame` is meaningful once `valid` (a site with a
/// climate has been evaluated).
#[derive(Resource, Clone, Debug, Default)]
pub struct CurrentWeather {
    pub frame: WeatherFrame,
    /// Game hours since the clock's epoch the frame was evaluated at.
    pub hours: f64,
    pub valid: bool,
}

/// Fixed terms instead of the weather's (debug flags, photo modes).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherOverrides {
    pub haze: Option<f32>,
    pub dust: Option<f32>,
    /// A pinned cloud layer (a genus) instead of the weather's; its wind
    /// still follows the weather.
    pub clouds: Option<CloudWeather>,
    /// Multiplier on the weather's fog densities (height fog and banks).
    pub fog_scale: Option<f32>,
    /// Raises every cloud layer's base by this, meters (the uniform layer and the world weather map's
    /// climates): a per-world setting for a world whose summits reach the weather's cloud heights.
    pub cloud_base_lift_m: f32,
    /// The cloud layer's wind speed, m/s, instead of the weather's (a lab or photo-mode slider): the
    /// direction stays the weather's ([`cloud_wind`]).
    pub cloud_wind_mps: Option<f32>,
    /// The wind near the ground: what is pinned here stays while the weather changes. The clouds keep their own.
    pub wind: WindPin,
}

/// Terms of the wind held fast against the weather (a level's own wind, a lab's slider); none: the weather's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindPin {
    /// Mean speed at the reference height, m/s.
    pub speed_mps: Option<f32>,
    /// The way it blows, world (x, z), any length but 0.
    pub toward: Option<Vec2>,
    /// [`Wind::gustiness`].
    pub gustiness: Option<f32>,
}

impl WindPin {
    /// The weather's `wind` with what is pinned.
    #[must_use]
    pub fn over(self, wind: Wind) -> Wind {
        let toward = self.toward.and_then(Vec2::try_normalize).unwrap_or_else(|| wind.velocity.normalize_or(Vec2::X));
        let velocity = if self.speed_mps.is_none() && self.toward.is_none() { wind.velocity } else { toward * self.speed_mps.unwrap_or(wind.speed()) };
        Wind { velocity, gustiness: self.gustiness.unwrap_or(wind.gustiness), ..wind }
    }
}

/// Texel size of the world weather map, meters: a quarter of the default
/// border band (`sf_weather::BORDER_BAND_M`, 256 m), so the band spans 4
/// texels; the 256² window covers 16.4 km around the camera.
pub const MAP_TEXEL_M: f64 = 64.0;

/// The world weather map (`WE4c`, weather.md "Distant weather"): the app's
/// region raster and every climate's row. The app inserts it per worldspace
/// and writes `camera` (absolute world X, Z, meters) each frame; the plugin
/// refreshes it after `evaluate` (in [`WeatherSystems::Evaluate`]) and
/// mirrors it into `sf_atmos_bevy::CloudWeatherMap` (CPU texels off: the
/// GPU resolves the window).
#[derive(Resource)]
pub struct WorldWeatherMap {
    pub map: WeatherMap,
    /// The camera's world X, Z (`None`: not placed yet; the map waits).
    pub camera: Option<DVec2>,
    /// The worldspace the raster covers (its record id): with it, surface weather keeps snow
    /// and ash cover per 32 m cell there ([`WorldSurface`]).
    pub worldspace: Option<sf_records::RecordId>,
}

impl WorldWeatherMap {
    pub fn new(raster: ClimateRaster) -> Self {
        let mut map = WeatherMap::new(raster, MAP_SIZE, MAP_TEXEL_M);
        map.set_cpu_texels(false);
        Self { map, camera: None, worldspace: None }
    }

    /// Names the worldspace the raster covers (surface cover cells).
    #[must_use]
    pub fn with_worldspace(mut self, worldspace: sf_records::RecordId) -> Self {
        self.worldspace = Some(worldspace);
        self
    }

    /// The climates at world X, Z `p` with their weights: the camera's site
    /// by the map's own rule, so the near weather equals the map there.
    pub fn site_at(&self, p: DVec2) -> Site {
        self.map.raster().site_at(p)
    }

    /// The camera's `climates` ([`WeatherSite`]) with the patches that lie over the camera at `hours`: the same climates while
    /// no weather travels or the camera is not placed. For whoever asks what the weather is where the player stands. The
    /// patches' rows belong to this `book` as it is now ([`MOVING`] takes them away): use the site at once, don't keep it.
    pub fn under_patches(&self, book: &WeatherBook, state: &WeatherState, climates: &[(ClimateIx, f32)], hours: f64) -> Site {
        match self.camera {
            Some(at) if !climates.is_empty() => state.site_under_patches(book, climates, at, hours),
            _ => Site::from_slice(climates),
        }
    }

    /// Every climate of the raster, once each.
    pub fn climates(&self) -> &[ClimateIx] {
        self.map.raster().climates()
    }
}

/// CPU cost of [`WeatherSystems`] (evaluate + apply), milliseconds.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct WeatherStats {
    pub last_ms: f32,
    /// Exponential mean (α 0.05).
    pub mean_ms: f32,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeatherSystems {
    /// `Update`, after `SkySystems::Clock`: fill [`CurrentWeather`].
    Evaluate,
    /// `Update`, before `SkySystems::Apply`: sky medium, clouds, fog, wind.
    Apply,
}

/// The flash and its bolts, in [`WeatherSystems::Apply`]: not run while there is no lightning.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct LightningSystems;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(WeatherRecords(self.book.clone()))
            .insert_resource(WorldWeather(self.state.clone()))
            .init_resource::<WeatherSite>()
            .init_resource::<CurrentWeather>()
            .init_resource::<WeatherOverrides>()
            .init_resource::<WeatherLookScale>()
            .init_resource::<WeatherStats>()
            .init_resource::<LightningFlash>()
            .init_resource::<LightningLook>()
            .init_resource::<lightning::LightningDue>()
            .init_resource::<lightning::BoltPool>()
            .add_message::<CallLightning>()
            .add_message::<WeatherRequest>()
            .init_resource::<PrecipWind>()
            .init_resource::<WorldSurface>()
            .init_resource::<SurfaceDebug>()
            .init_resource::<SurfaceProbe>()
            .add_message::<WeatherSound>()
            .configure_sets(
                Update,
                (WeatherSystems::Evaluate, WeatherSystems::Apply)
                    .chain()
                    .after(SkySystems::Clock)
                    .before(SkySystems::Apply),
            )
            .configure_sets(Update, LightningSystems.after(WeatherSystems::Evaluate).run_if(lightning::lightning_waits))
            .add_systems(Update, (valley_switch, moving_switch, request::carry_out.run_if(on_message::<WeatherRequest>), evaluate, update_map, surface::advance).chain().in_set(WeatherSystems::Evaluate))
            .add_systems(
                Update,
                (
                    apply_sky,
                    apply_clouds,
                    apply_fog,
                    apply_wind,
                    (lightning::apply_lightning.in_set(LightningSystems), (fx::apply_precip, lightning::draw_bolts.in_set(LightningSystems))).chain(),
                    fx::emit_cues,
                )
                    .in_set(WeatherSystems::Apply)
                    .before(sf_precip_bevy::PrecipSystems),
            );
        // After who draws the drops: only then is it settled whether any fall here (`Precip::enabled`, the host's word).
        app.add_message::<sf_fx::FxRequest>()
            .add_systems(Update, landing::play.after(WeatherSystems::Apply).after(sf_precip_bevy::PrecipSystems));
        let _read_where_used = app.add_tunable(&PRECIP_LANDING);
        leaves_resources(app);
        app.add_systems(Update, leaves::shed.after(WeatherSystems::Apply));
        app.add_systems(bevy_app::Last, surface::probe_to_console);
        surface::register_console(app);
        request::register_console(app);
        let _bound = app.add_tunable(&HAZE_SCALE).bind_resource(|s: &mut WeatherLookScale, v| s.haze = v);
        let _bound = app.add_tunable(&FOG_SCALE).bind_resource(|s: &mut WeatherLookScale, v| s.fog = v);
        let _bound = app.add_tunable(&FOG_PRECIP_LOCAL).bind_resource(|s: &mut WeatherLookScale, v| s.precip_local = v);
        let _bound = app.add_tunable(&FOG_PRECIP_REACH).bind_resource(|s: &mut WeatherLookScale, v| s.precip_reach_m = v);
        let _bound = app.add_tunable(&FOG_VALLEY).bind_resource(|s: &mut WeatherLookScale, v| s.valley = v);
        let _bound = app.add_tunable(&MOVING).bind_resource(|s: &mut WeatherLookScale, v| s.moving = v);
        let _bound = app.add_tunable(&PATCH_AMOUNT).bind_resource(|s: &mut WeatherLookScale, v| s.patches.amount = v);
        let _bound = app.add_tunable(&PATCH_SIZE).bind_resource(|s: &mut WeatherLookScale, v| s.patches.size = v);
        let _bound = app.add_tunable(&PATCH_SPEED).bind_resource(|s: &mut WeatherLookScale, v| s.patches.speed = v);
        let _bound = app.add_tunable(&PATCH_LAND).bind_resource(|s: &mut WeatherLookScale, v| s.patches.ground = v);
        lightning::add_tunables(app);
    }
}

/// What `leaves` reads: the crowns, the season of a panel, its tunables.
fn leaves_resources(app: &mut App) {
    app.init_resource::<sf_fx::SheddingCrowns>().init_resource::<SeasonPin>();
    let _read_where_used = app.add_tunable(&sf_fx::FX_LEAVES);
    let _read_where_used = app.add_tunable(&sf_fx::FX_LEAVES_SEASONS);
    let _read_where_used = app.add_tunable(&sf_fx::FX_LEAVES_AMOUNT);
    let _read_where_used = app.add_tunable(&sf_fx::FX_LEAVES_REACH_M);
    let _read_where_used = app.add_tunable(&sf_fx::FX_LEAVES_MAX_CROWNS);
    let _read_where_used = app.add_tunable(&sf_fx::FX_LEAVES_MAX);
}

/// Sets the book's [`FOG_VALLEY`] switch; a hot reload brings a new book, so it is compared every frame.
fn valley_switch(scale: Res<WeatherLookScale>, mut records: ResMut<WeatherRecords>) {
    if records.0.valley_fog != scale.valley {
        Arc::make_mut(&mut records.0).valley_fog = scale.valley;
    }
}

/// Turns the book's travelling weather on for the map's world, or off ([`MOVING`]); compared every frame, as a hot reload
/// brings a new book and another world another map. A slider on the patches ([`PATCH_SIZE`]) resolves them anew.
fn moving_switch(scale: Res<WeatherLookScale>, map: Option<Res<WorldWeatherMap>>, mut records: ResMut<WeatherRecords>) {
    let wanted = scale.moving && records.0.moving_records().main.is_some();
    let raster = map.as_deref().filter(|_| wanted).map(|m| m.map.raster());
    let done = raster.map_or(!records.0.is_moving(), |r| records.0.moves_over(r, scale.patches));
    if !done {
        // What is wrong in the records stands in the book's warnings, which the map page's tool prints.
        let book = Arc::make_mut(&mut records.0);
        book.set_patch_scale(scale.patches);
        book.set_moving(raster);
    }
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn evaluate(
    time: Res<GameClock>,
    config: Res<SkyConfig>,
    records: Res<WeatherRecords>,
    world: Res<WorldWeather>,
    site: Res<WeatherSite>,
    world_map: Option<Res<WorldWeatherMap>>,
    (overrides, strike_land, mut calls): (Res<WeatherOverrides>, Option<Res<StrikeGroundLand>>, MessageReader<CallLightning>),
    mut current: ResMut<CurrentWeather>,
    mut stats: ResMut<WeatherStats>,
    counters: Option<Res<DiagCounters>>,
) {
    if site.climates.is_empty() {
        return;
    }
    let t0 = Instant::now();
    let calendar = &config.0.calendar;
    let hours = time.now.hours();
    // Lightning fires for strikes in (prev, hours]: none on the first frame
    // or when the clock went back, at most MAX_STEP_HOURS after a jump.
    let prev = if current.valid && current.hours <= hours {
        current.hours.max(hours - MAX_STEP_HOURS)
    } else {
        hours
    };
    let input = WeatherInput {
        hours,
        prev_hours: prev,
        hour_of_day: config.sky_clock(&time).hour(calendar),
        altitude: site.altitude,
        climates: &world_map.as_deref().map_or_else(|| site.climates.clone(), |m| m.under_patches(&records.0, &world.0, &site.climates, hours)),
    };
    let current = &mut *current;
    evaluate_into(&records.0, &world.0, &input, &mut current.frame);
    // World-anchored strikes (WE4e) replace the camera-relative ones.
    let ground = sf_weather::StrikeGround { land: strike_land.as_deref().map(|l| &*l.0), cloud_base_lift_m: overrides.cloud_base_lift_m };
    if let Some(m) = world_map.as_deref()
        && let Some(cam) = m.camera
    {
        let mut out = Vec::new();
        sf_weather::world_strikes(&records.0, &world.0, m.map.raster(), &ground, cam, prev, hours, &mut out);
        out.sort_by(|a, b| a.time.total_cmp(&b.time));
        current.frame.lightning = out;
    }
    // Strikes called by hand come with the frame's own.
    if let Some((climate, _)) = site.climates.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
        let cam = world_map.as_deref().and_then(|m| m.camera).unwrap_or_default();
        for c in calls.read() {
            let strike = sf_weather::called_strike(&records.0, &world.0, &ground, *climate, cam, hours, (c.at, c.altitude), c.seed);
            current.frame.lightning.push(strike);
        }
    }
    current.hours = hours;
    current.valid = true;
    #[expect(clippy::cast_possible_truncation, reason = "milliseconds fit f32")]
    let ms = (t0.elapsed().as_secs_f64() * 1000.0) as f32;
    stats.last_ms = ms;
    stats.mean_ms += 0.05 * (ms - stats.mean_ms);
    if let Some(c) = counters {
        let unit = sf_diag_bevy::sf_diag::unit::MS;
        c.add_named("weather/eval/ms", unit, f64::from(ms));
        #[expect(clippy::cast_precision_loss, reason = "a handful of strikes")]
        c.add_named(
            "weather/strikes",
            "count",
            current.frame.lightning.len() as f64,
        );
    }
}

/// Distant weather (`WE4c`): the world weather map's table (each climate at weight 1) and window
/// for this frame's clock and camera, mirrored into the clouds' map.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn update_map(
    time: Res<GameClock>,
    config: Res<SkyConfig>,
    records: Res<WeatherRecords>,
    world: Res<WorldWeather>,
    map: Option<ResMut<WorldWeatherMap>>,
    clouds: Option<ResMut<sf_atmos_bevy::CloudWeatherMap>>,
    (overrides, scale): (Res<WeatherOverrides>, Res<WeatherLookScale>),
    counters: Option<Res<DiagCounters>>,
) {
    let (Some(mut map), Some(mut clouds)) = (map, clouds) else { return };
    let Some(camera) = map.camera else { return };
    let t0 = Instant::now();
    let calendar = &config.0.calendar;
    let hours = time.now.hours();
    let map = &mut *map;
    let update = map.map.update(&records.0, &world.0, hours, config.sky_clock(&time).hour(calendar), camera);
    clouds.set_base_lift(overrides.cloud_base_lift_m);
    clouds.set_fog_scale(overrides.fog_scale.unwrap_or(1.0) * scale.fog);
    clouds.sync(&map.map, update);
    if let Some(c) = counters {
        c.add_named("weather/map/ms", sf_diag_bevy::sf_diag::unit::MS, t0.elapsed().as_secs_f64() * 1000.0);
    }
}

/// The sky medium: haze (with the preset's hour curve), dust and its tint,
/// the cloud cover (the drawn layer's: a pinned genus counts) and its
/// dimming. Written only when they change, so the sky's rate-limited rebuild
/// sees no churn.
#[allow(clippy::needless_pass_by_value)]
fn apply_sky(
    current: Res<CurrentWeather>,
    overrides: Res<WeatherOverrides>,
    scale: Res<WeatherLookScale>,
    sky: Option<ResMut<sf_sky_bevy::WeatherState>>,
) {
    let Some(mut sky) = sky else { return };
    if !current.valid {
        return;
    }
    let f = &current.frame.sky;
    let haze = overrides.haze.unwrap_or(f.haze) * scale.haze.max(0.0);
    let dust = overrides.dust.unwrap_or(f.dust);
    let cover = overrides
        .clouds
        .map_or(f.cloud_cover, |c| c.mean_cover());
    let w = &sky.0;
    if ((w.haze, w.dust, w.dust_tint, w.cloud_cover, w.overcast_dimming, w.deck_light, w.sun_breaks, w.deck_shadow, w.deck_sun, w.eye_dark), (w.fog_light, w.sun_glare, w.ambient_tint, w.cloud_ambient, w.night_sky_tint, w.moonlight_tint))
        != ((haze, dust, f.dust_tint, cover, f.overcast_dimming, f.deck_light, f.sun_breaks, f.deck_shadow, f.deck_sun, f.eye_dark), (f.fog_light, f.sun_glare, f.ambient_tint, f.cloud_ambient, f.night_sky_tint, f.moonlight_tint))
    {
        let w = &mut sky.0;
        w.haze = haze;
        w.dust = dust;
        w.dust_tint = f.dust_tint;
        w.cloud_cover = cover;
        w.overcast_dimming = f.overcast_dimming;
        w.deck_light = f.deck_light;
        w.sun_breaks = f.sun_breaks;
        w.deck_shadow = f.deck_shadow;
        w.deck_sun = f.deck_sun;
        w.eye_dark = f.eye_dark;
        w.fog_light = f.fog_light;
        w.sun_glare = f.sun_glare;
        w.ambient_tint = f.ambient_tint;
        w.cloud_ambient = f.cloud_ambient;
        w.night_sky_tint = f.night_sky_tint;
        w.moonlight_tint = f.moonlight_tint;
    }
}

/// The cloud layer: the frame's blend (coverage, type, heights, wind at
/// cloud altitude), or the pinned genus moving with the weather's wind. The
/// scroll integrates the wind, so a speed change never jumps the clouds.
#[allow(clippy::needless_pass_by_value)]
fn apply_clouds(
    current: Res<CurrentWeather>,
    overrides: Res<WeatherOverrides>,
    clouds: Option<ResMut<sf_atmos_bevy::Clouds>>,
    records: Res<WeatherRecords>,
    shape: Option<ResMut<sf_atmos_bevy::CloudShape2>>,
    (forms, map): (Option<ResMut<sf_atmos_bevy::CloudForms>>, Option<Res<WorldWeatherMap>>),
    sky: Option<Res<sf_sky_bevy::CurrentSky>>,
) {
    // The genus table (CL-7) follows the book, which a records reload swaps.
    if let Some(mut shape) = shape {
        let table = records.0.genus_table();
        if shape.0.genus != *table {
            shape.0.genus = *table;
        }
    }
    if let Some(mut forms) = forms {
        let recipes = records.0.form_recipes();
        if !Arc::ptr_eq(&forms.recipes, recipes) {
            forms.recipes = recipes.clone();
        }
        // The weather's own forms at the camera, else those of a region in sight.
        let far = || map.iter().flat_map(|m| m.map.rows()).find_map(|r| r.own_forms);
        let own = current.frame.own_forms.or_else(far).filter(|_| current.valid).map(|own| (own, current.frame.own_share));
        if forms.own != own {
            forms.own = own;
        }
    }
    let Some(mut clouds) = clouds else { return };
    if !current.valid {
        return;
    }
    let mut w = cloud_weather(&current.frame.clouds, overrides.clouds.as_ref());
    w.base += overrides.cloud_base_lift_m;
    if let Some(speed) = overrides.cloud_wind_mps {
        w.wind = cloud_wind(w.wind, speed);
    }
    if clouds.settings.weather != w {
        clouds.settings.weather = w;
    }
    // How the deck meets the light, the sun's height and `sky.breaks.enabled` counted in.
    if let Some(sky) = sky {
        let (deck, s) = (sky.0.deck, &clouds.settings);
        let light = sf_atmos_bevy::sf_atmos::deck::DeckLight { sun: deck.sun, breaks: deck.breaks };
        if (s.deck, s.look.shadow_strength) != (light, deck.shadow) {
            (clouds.settings.deck, clouds.settings.look.shadow_strength) = (light, deck.shadow);
        }
    }
}

/// The cloud layer for a frame's clouds and an optional pinned genus.
pub fn cloud_weather(frame: &CloudWeather, pinned: Option<&CloudWeather>) -> CloudWeather {
    pinned.map_or(*frame, |p| CloudWeather {
        wind: frame.wind,
        ..*p
    })
}

/// A cloud wind of `speed` m/s along `wind`'s direction (+X when the weather is calm, so a speed
/// set on a still day still moves the clouds).
pub fn cloud_wind(wind: Vec2, speed: f32) -> Vec2 {
    wind.try_normalize().unwrap_or(Vec2::X) * speed.max(0.0)
}

/// The fog: the frame's weather part, densities × `fog_scale` × `sky.fog.scale`, its sky fill × the deck's share of it by day.
#[allow(clippy::needless_pass_by_value)]
fn apply_fog(
    current: Res<CurrentWeather>,
    overrides: Res<WeatherOverrides>,
    scale: Res<WeatherLookScale>,
    sky: Option<Res<sf_sky_bevy::CurrentSky>>,
    fog: Option<ResMut<sf_atmos_bevy::Fog>>,
) {
    let Some(mut fog) = fog else { return };
    if !current.valid {
        return;
    }
    let mut settings = fog_settings(
        &current.frame.fog,
        overrides.fog_scale.unwrap_or(1.0) * scale.fog,
        &fog.settings,
    );
    if let Some(sky) = sky {
        settings.ambient *= current.frame.sky.fog_light_factor(sky.0.celestial.sun.elevation);
    }
    settings.local.reach = if scale.precip_local { scale.precip_reach_m.max(0.0) } else { 0.0 };
    if fog.settings != settings {
        fog.settings = settings;
    }
}

/// The weather part of `frame` (height fog, the banks' layer and coverage,
/// albedo, phase, ambient, wind) with densities × `scale`, over the
/// renderer's look fields in `look` (reach, sky distance, bank noise).
pub fn fog_settings(frame: &FogSettings, scale: f32, look: &FogSettings) -> FogSettings {
    let scale = scale.max(0.0);
    FogSettings {
        height: FogLayer {
            density: frame.height.density * scale,
            ..frame.height
        },
        banks: FogBanks {
            layer: FogLayer {
                density: frame.banks.layer.density * scale,
                ..frame.banks.layer
            },
            coverage: frame.banks.coverage,
            ..look.banks
        },
        albedo: frame.albedo,
        phase_g: frame.phase_g,
        ambient: frame.ambient,
        wind: frame.wind,
        local: frame.local,
        valley: sf_atmos_bevy::sf_atmos::ValleyFog { density: frame.valley.density * scale, ..frame.valley },
        ..*look
    }
}

/// The wind target and the storm sources (one per storming climate, its
/// strength retuned in place as the storm blends in and out).
#[allow(clippy::needless_pass_by_value)]
fn apply_wind(
    current: Res<CurrentWeather>,
    overrides: Res<WeatherOverrides>,
    wind: Option<ResMut<WindField>>,
    mut storms: Local<SmallVec<[(ClimateIx, WindSourceId); 2]>>,
    counters: Option<Res<DiagCounters>>,
) {
    let Some(mut wind) = wind else { return };
    if !current.valid {
        return;
    }
    let t0 = Instant::now();
    let frame = &current.frame;
    let blows = overrides.wind.over(*frame.wind());
    if wind.state.wind != blows {
        wind.state.wind = blows;
    }
    let state = &mut wind.state;
    storms.retain(|(c, id)| {
        let keep = frame.storms.iter().any(|s| s.climate == *c) && state.source_mut(*id).is_some();
        if !keep {
            state.remove_source(*id);
        }
        keep
    });
    for s in &frame.storms {
        let strength = s.source.strength * s.strength.clamp(0.0, 1.0);
        if let Some((_, id)) = storms.iter().find(|(c, _)| *c == s.climate) {
            if let Some(source) = state.source_mut(*id)
                && (source.strength - strength).abs() > 1e-4
            {
                source.strength = strength;
            }
        } else {
            let source = sf_wind_bevy::sf_wind::WindSource {
                strength,
                duration: None,
                ..s.source
            };
            if let Some(id) = state.add_source(source) {
                storms.push((s.climate, id));
            }
        }
    }
    if let Some(c) = counters {
        c.add_named(
            "weather/apply/ms",
            sf_diag_bevy::sf_diag::unit::MS,
            t0.elapsed().as_secs_f64() * 1000.0,
        );
    }
}
