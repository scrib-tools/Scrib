//! The one sea of a world and its shore (`docs/specs/water.md`): the drawn ocean and the query on one spectrum, one clock and one
//! wind, calmed by a shore that is worked out from the ground beside the running game.
//!
//! The game hands in a [`Sea`] (where, how rough, its seed), the bodies of its water ([`Sea::water`]), and for a shore the wet mask of
//! its ground with what it makes of the finished field ([`add_shore`]). The bed is the water's own (`WorldspaceWater::set_bed`).

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

use bevy_app::{App, FixedUpdate, Update};
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_log::{error, info};
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use sf_water::{Cascades, OpticsMap, SeaWind, ShoreField, ShoreSettings, ShoreWaves, SpectrumParams, WaterBody, WaterSource, WaveTwin, WetMask, WindInput, WorldspaceWater};
use sf_water_bevy::{OceanSpectrum, OceanSurface, WaterRegionsInput, WaterShoreInput, WaterSurfFoam, WaterWind};
use sf_world::Worldspace;
use sf_world_bevy::WorldspaceRegistry;

use crate::{SeaPlace, Water, step};

/// A sea as a game hands it in.
#[derive(Clone, Debug, PartialEq)]
pub struct Sea {
    pub place: SeaPlace,
    /// Its state at the start; the wind follows [`WaterWind`] from then on.
    pub params: SpectrumParams,
    pub cascades: Cascades,
    /// One seed for the drawn waves and the query's: they are the same waves.
    pub seed: u32,
    /// How the waves meet a shore, also before [`add_shore`] has worked one out.
    pub shore: ShoreSettings,
}

impl Sea {
    /// The water of the sea's worldspace: `bodies` (its own among them, [`sea_parts`]) under its waves.
    #[must_use]
    pub fn water(&self, bodies: Vec<WaterBody>) -> WorldspaceWater {
        let mut water = WorldspaceWater::new(bodies);
        water.set_waves(Some(WaveTwin::new(&self.params, &self.cascades, self.seed, 1, self.cascades.twin_resolution())));
        water.set_shore_waves(Some(self.shore_waves()));
        water
    }

    fn shore_waves(&self) -> ShoreWaves {
        ShoreWaves::new(&self.params, &self.cascades, &self.shore)
    }
}

/// The sea's spectrum at `wind` and its body at `place`, as `source` makes them.
#[must_use]
pub fn sea_parts(source: &impl WaterSource, place: &SeaPlace, wind: WindInput) -> (SpectrumParams, Vec<WaterBody>) {
    let params = SpectrumParams { wind, ..source.ocean_spectrum(&place.worldspace) };
    let mut ws = Worldspace::new(place.worldspace.as_str());
    ws.has_terrain = true;
    ws.sea_level = Some(place.level);
    let mut bodies = Vec::new();
    source.bodies(&place.worldspace, &ws, &mut bodies);
    (params, bodies)
}

/// The sea `sea`, whose [`Sea::water`] is in the world given to [`crate::add`]; that and [`crate::add_step`] are needed beside it.
/// `wind`: how it follows the weather or its own wind; `None`: it stays as it starts.
pub fn add_sea(app: &mut App, sea: Sea, wind: Option<SeaWind>) {
    let shore = [sea.shore_waves(); 2];
    let Sea { place, params, cascades, seed, shore: settings } = sea;
    let spectrum = OceanSpectrum { params, cascades, seed, transition: None };
    app.insert_resource(place)
        .insert_resource(SeaSync { spectrum: spectrum.clone(), settings, shore })
        .insert_resource(spectrum)
        .insert_resource(WaterWind { weather: None, sea: wind })
        .insert_resource(WaterSurfFoam(settings.surf_foam))
        .init_resource::<WaterShoreInput>()
        .add_systems(FixedUpdate, step_sea.before(step))
        .add_systems(Update, spawn_ocean);
}

/// What a game makes of the finished shore, on the bake's thread: its optics by area, where it has any.
pub type ShoreOptics = Box<dyn FnOnce(&ShoreField) -> Option<OpticsMap> + Send>;

/// Works out the shore of [`add_sea`]'s sea from `mask` on a thread of its own; the drawn waves and the query have it when it is done.
///
/// # Panics
/// The system gives no thread.
pub fn add_shore(app: &mut App, mask: Arc<WetMask>, settings: ShoreSettings, optics: Option<ShoreOptics>) {
    let work = move || {
        let field = ShoreField::bake(&mask, settings);
        let map = optics.and_then(|optics| optics(&field));
        (field, map)
    };
    let handle = std::thread::Builder::new().name("water-shore-bake".into()).spawn(work).expect("spawn the shore bake thread");
    app.init_resource::<WaterRegionsInput>()
        .insert_resource(ShoreBake(Some((handle, Instant::now()))))
        .add_systems(Update, shore_done.run_if(resource_exists::<ShoreBake>));
}

/// The shore bake while it runs.
#[derive(Resource)]
pub(crate) struct ShoreBake(Option<(JoinHandle<ShoreProduct>, Instant)>);

/// The field and the optics map from its openness.
pub(crate) type ShoreProduct = (ShoreField, Option<OpticsMap>);

/// Hands the finished shore bake to the GPU waves and the CPU query, and its openness-aware optics
/// map to the surface and the underwater post (both read `WaterRegionsInput`).
fn shore_done(
    mut commands: Commands,
    place: Res<SeaPlace>,
    mut bake: ResMut<ShoreBake>,
    mut water: ResMut<Water>,
    mut shore: ResMut<WaterShoreInput>,
    mut regions: ResMut<WaterRegionsInput>,
) {
    if !bake.0.as_ref().is_some_and(|(h, _)| h.is_finished()) {
        return;
    }
    let Some((handle, started)) = bake.0.take() else { return };
    commands.remove_resource::<ShoreBake>();
    let Ok((field, map)) = handle.join() else {
        error!("water: the shore bake panicked; waves stay unattenuated");
        return;
    };
    if let Some(map) = map {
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

/// The CPU query's copy of the GPU sea state (W-WIND): rebuilt when [`OceanSpectrum`] changes,
/// blended at the twin's own time like the GPU.
#[derive(Resource)]
struct SeaSync {
    spectrum: OceanSpectrum,
    settings: ShoreSettings,
    /// Shore waves of the transition's `from` and of the sea state.
    shore: [ShoreWaves; 2],
}

/// The sea's twin and shore waves follow the GPU's sea state and transition (W-WIND), before the query's [`step`].
fn step_sea(place: Res<SeaPlace>, time: Res<Time<Fixed>>, spectrum: Res<OceanSpectrum>, shore: Res<WaterShoreInput>, mut sync: ResMut<SeaSync>, mut water: ResMut<Water>) {
    let t = time.elapsed_secs_f64();
    let sea = &place.worldspace;
    let settings = shore.field.as_ref().map_or(sync.settings, |f| f.settings);
    if sync.spectrum != *spectrum || sync.settings != settings {
        let s = &*spectrum;
        let from = s.from_params().unwrap_or(s.params);
        let to = ShoreWaves::new(&s.params, &s.cascades, &settings);
        sync.shore = [s.from_params().map_or(to, |p| ShoreWaves::new(&p, &s.cascades, &settings)), to];
        sync.spectrum = s.clone();
        sync.settings = settings;
        if let Some(ws) = water.world.get_mut(sea) {
            ws.set_waves(Some(WaveTwin::blended(&from, &s.params, &s.cascades, s.seed, 1, s.cascades.twin_resolution())));
        }
    }
    let w = spectrum.weight(t);
    let [from, to] = sync.shore;
    if let Some(ws) = water.world.get_mut(sea) {
        if let Some(twin) = ws.waves_mut() {
            twin.set_mix(w);
        }
        ws.set_shore_waves(Some(ShoreWaves::blend(&from, &to, w)));
    }
}

/// The ocean once the root of its worldspace exists; again for each new world ([`crate::despawn_world`]).
fn spawn_ocean(mut commands: Commands, place: Res<SeaPlace>, registry: Res<WorldspaceRegistry>, oceans: Query<(), With<OceanSurface>>) {
    if !oceans.is_empty() {
        return;
    }
    let Some(entry) = registry.get(&place.worldspace) else { return };
    commands.spawn((OceanSurface, Transform::IDENTITY, Visibility::Visible, RenderLayers::layer(entry.layer)));
}
