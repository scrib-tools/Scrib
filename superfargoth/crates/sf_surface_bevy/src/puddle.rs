//! The puddles' water level and the ground's wet film (surface-weather.md "Puddle water level", P2): live
//! tunables written into the uniform's `misc.z` and `puddle` (twin: `sf_surface::layer::PuddleLook`).

use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::*;
use sf_tunables::{Def, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::{SurfaceSystems, SurfaceUniform};

/// `surface.puddle.level_cap`: [`PuddleSettings::level_cap`].
pub const PUDDLE_LEVEL_CAP: Def<f32> = def!(float "surface.puddle.level_cap" = sf_surface::layer::PUDDLE_LEVEL_CAP)
    .range(0.0, 1.5)
    .unit(Unit::Ratio)
    .help("Puddle water level on open ground, as a share of the surface's relief (0 lowest point, 1 the tops): under 1 the grout and cracks fill and the tops stay dry; a terrain hollow lifts it over them")
    .source(Source::Industry("Lagarde 2013, Water drop 2b: accumulated water fills a height map from its lows; level kept under the tops"));

/// `surface.puddle.flood_start_m`: [`PuddleSettings::flood_start_m`].
pub const PUDDLE_FLOOD_START_M: Def<f32> = def!(float "surface.puddle.flood_start_m" = sf_surface::layer::PuddleLook::DEFAULT.flood_start_m)
    .range(0.0, 1.0)
    .unit(Unit::Meters)
    .help("How deep a hollow in the ground must be (over 2 m around) before its water starts to cover the stone tops")
    .source(Source::Guess);

/// `surface.puddle.filter_m`: [`PuddleSettings::filter_m`].
pub const PUDDLE_FILTER_M: Def<f32> = def!(float "surface.puddle.filter_m" = sf_surface::layer::PuddleLook::DEFAULT.filter_m)
    .range(0.01, 0.5)
    .unit(Unit::Meters)
    .help("Pixel size on the ground from which puddles between stones show as an even wet share instead of single gaps")
    .source(Source::Guess);

/// `surface.wet.ground_film`: [`PuddleSettings::ground_film`].
pub const WET_GROUND_FILM: Def<f32> = def!(float "surface.wet.ground_film" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How much of the shiny water film wet ground keeps above its puddles: 1 smooths the stones' relief away, 0 leaves them dark and glossy only")
    .source(Source::Guess);

/// The live values of this module's tunables.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct PuddleSettings {
    /// [`PUDDLE_LEVEL_CAP`].
    pub level_cap: f32,
    /// [`PUDDLE_FLOOD_START_M`].
    pub flood_start_m: f32,
    /// [`PUDDLE_FILTER_M`].
    pub filter_m: f32,
    /// [`WET_GROUND_FILM`].
    pub ground_film: f32,
}

impl PuddleSettings {
    /// The uniform's `puddle` slot.
    pub(crate) fn slot(&self) -> bevy_math::Vec4 {
        bevy_math::Vec4::new(self.flood_start_m, self.filter_m, self.ground_film, 0.0)
    }
}

impl Default for PuddleSettings {
    fn default() -> Self {
        Self {
            level_cap: PUDDLE_LEVEL_CAP.default_value(),
            flood_start_m: PUDDLE_FLOOD_START_M.default_value(),
            filter_m: PUDDLE_FILTER_M.default_value(),
            ground_film: WET_GROUND_FILM.default_value(),
        }
    }
}

fn update(settings: Res<PuddleSettings>, mut uniform: ResMut<SurfaceUniform>) {
    if uniform.puddle_level_cap.to_bits() != settings.level_cap.to_bits() {
        uniform.puddle_level_cap = settings.level_cap;
    }
    if uniform.puddle != settings.slot() {
        uniform.puddle = settings.slot();
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<PuddleSettings>()
        .add_systems(PostUpdate, update.in_set(SurfaceSystems).before(crate::shelter::update_shelter));
    let _ = app.add_tunable(&PUDDLE_LEVEL_CAP).bind_resource(|s: &mut PuddleSettings, v| s.level_cap = v);
    let _ = app.add_tunable(&PUDDLE_FLOOD_START_M).bind_resource(|s: &mut PuddleSettings, v| s.flood_start_m = v);
    let _ = app.add_tunable(&PUDDLE_FILTER_M).bind_resource(|s: &mut PuddleSettings, v| s.filter_m = v);
    let _ = app.add_tunable(&WET_GROUND_FILM).bind_resource(|s: &mut PuddleSettings, v| s.ground_film = v);
}
