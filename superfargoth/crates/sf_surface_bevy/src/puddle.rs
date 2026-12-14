//! The puddle water level's cap (surface-weather.md "Puddles"): the live tunable
//! `surface.puddle.level_cap`, written into the uniform's `misc.z` (twin: `sf_surface::layer`).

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

/// The live values of this module's tunables.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct PuddleSettings {
    /// [`PUDDLE_LEVEL_CAP`].
    pub level_cap: f32,
}

impl Default for PuddleSettings {
    fn default() -> Self {
        Self { level_cap: PUDDLE_LEVEL_CAP.default_value() }
    }
}

fn update(settings: Res<PuddleSettings>, mut uniform: ResMut<SurfaceUniform>) {
    if uniform.puddle_level_cap.to_bits() != settings.level_cap.to_bits() {
        uniform.puddle_level_cap = settings.level_cap;
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<PuddleSettings>()
        .add_systems(PostUpdate, update.in_set(SurfaceSystems).before(crate::shelter::update_shelter));
    let _ = app.add_tunable(&PUDDLE_LEVEL_CAP).bind_resource(|s: &mut PuddleSettings, v| s.level_cap = v);
}
