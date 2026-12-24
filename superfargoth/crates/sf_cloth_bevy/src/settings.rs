//! The tunables of `sf_cloth`, live.

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_cloth::BendSettings;
use sf_tunables_bevy::TunablesAppExt;

/// What the player and the content set (bound from the tunables by the plugin).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ClothSettings {
    pub enabled: bool,
    pub strength: f32,
    pub roughness: f32,
    pub thickness_m: f32,
    pub bend: BendSettings,
}

impl Default for ClothSettings {
    fn default() -> Self {
        Self {
            enabled: sf_cloth::ENABLED.default_value(),
            strength: sf_cloth::STRENGTH.default_value(),
            roughness: sf_cloth::ROUGHNESS.default_value(),
            thickness_m: sf_cloth::THICKNESS_M.default_value(),
            bend: BendSettings::default(),
        }
    }
}

type Field = fn(&mut ClothSettings) -> &mut f32;

pub(crate) fn bind(app: &mut App) {
    use ClothSettings as S;
    app.init_resource::<S>();
    let _bound = app.add_tunable(&sf_cloth::ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _bound = app.add_tunable(&sf_cloth::MAX_CELLS).bind_resource(|s: &mut S, v| s.bend.max_cells = v);
    let floats: [(_, Field); 17] = [
        (&sf_cloth::STRENGTH, |s| &mut s.strength),
        (&sf_cloth::ROUGHNESS, |s| &mut s.roughness),
        (&sf_cloth::THICKNESS_M, |s| &mut s.thickness_m),
        (&sf_cloth::LIGHT_WIND_MPS, |s| &mut s.bend.light_wind_mps),
        (&sf_cloth::STRONG_WIND_MPS, |s| &mut s.bend.strong_wind_mps),
        (&sf_cloth::LIGHT_WAVES, |s| &mut s.bend.light_waves),
        (&sf_cloth::STRONG_WAVES, |s| &mut s.bend.strong_waves),
        (&sf_cloth::WAVE_SPEED, |s| &mut s.bend.wave_speed),
        (&sf_cloth::MAX_HZ, |s| &mut s.bend.max_hz),
        (&sf_cloth::CREST_SLANT, |s| &mut s.bend.crest_slant),
        (&sf_cloth::ALONG_GRIP, |s| &mut s.bend.along_grip),
        (&sf_cloth::FOLDS, |s| &mut s.bend.folds),
        (&sf_cloth::FOLD_DEG, |s| &mut s.bend.fold_deg),
        (&sf_cloth::FOLD_TURN_DEG, |s| &mut s.bend.fold_turn_deg),
        (&sf_cloth::SHIVER, |s| &mut s.bend.shiver),
        (&sf_cloth::POINT_HOLD, |s| &mut s.bend.point_hold),
        (&sf_cloth::CELLS_PER_WAVE, |s| &mut s.bend.cells_per_wave),
    ];
    for (def, field) in floats {
        let _bound = app.add_tunable(def).bind_resource(move |s: &mut S, v| *field(s) = v);
    }
}
