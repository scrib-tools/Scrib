//! The tunables of `sf_cloth`, live.

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_cloth::{BendSettings, SimSettings};
use sf_tunables_bevy::TunablesAppExt;

/// What the player and the content set (bound from the tunables by the plugin).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "independent switches")]
pub struct ClothSettings {
    pub enabled: bool,
    pub strength: f32,
    pub roughness: f32,
    pub thickness_m: f32,
    /// The soft bright edge, and how bright.
    pub sheen: bool,
    pub sheen_strength: f32,
    /// Lights behind it show in it: the glow, how wide, and the sun's disc.
    pub through: bool,
    pub through_glow: f32,
    pub through_width: f32,
    pub through_sun: f32,
    pub bend: BendSettings,
    pub touch: bool,
    pub touch_distance_m: f32,
    pub touch_keep_m: f32,
    pub blend_m: f32,
    pub blend_s: f32,
    pub max_near: i64,
    pub push_fastest_mps: f32,
    pub sim: SimSettings,
}

impl Default for ClothSettings {
    fn default() -> Self {
        Self {
            enabled: sf_cloth::ENABLED.default_value(),
            strength: sf_cloth::STRENGTH.default_value(),
            roughness: sf_cloth::ROUGHNESS.default_value(),
            thickness_m: sf_cloth::THICKNESS_M.default_value(),
            sheen: sf_cloth::SHEEN.default_value(),
            sheen_strength: sf_cloth::SHEEN_STRENGTH.default_value(),
            through: sf_cloth::THROUGH.default_value(),
            through_glow: sf_cloth::THROUGH_GLOW.default_value(),
            through_width: sf_cloth::THROUGH_WIDTH.default_value(),
            through_sun: sf_cloth::THROUGH_SUN.default_value(),
            bend: BendSettings::default(),
            touch: sf_cloth::TOUCH.default_value(),
            touch_distance_m: sf_cloth::TOUCH_DISTANCE_M.default_value(),
            touch_keep_m: sf_cloth::TOUCH_KEEP_M.default_value(),
            blend_m: sf_cloth::BLEND_M.default_value(),
            blend_s: sf_cloth::BLEND_S.default_value(),
            max_near: sf_cloth::MAX_NEAR.default_value(),
            push_fastest_mps: sf_cloth::PUSH_FASTEST_MPS.default_value(),
            sim: SimSettings::default(),
        }
    }
}

type Field = fn(&mut ClothSettings) -> &mut f32;

pub(crate) fn bind(app: &mut App) {
    use ClothSettings as S;
    app.init_resource::<S>();
    let _bound = app.add_tunable(&sf_cloth::ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _bound = app.add_tunable(&sf_cloth::MAX_CELLS).bind_resource(|s: &mut S, v| s.bend.max_cells = v);
    let _bound = app.add_tunable(&sf_cloth::SHEEN).bind_resource(|s: &mut S, v| s.sheen = v);
    let _bound = app.add_tunable(&sf_cloth::THROUGH).bind_resource(|s: &mut S, v| s.through = v);
    let _bound = app.add_tunable(&sf_cloth::TOUCH).bind_resource(|s: &mut S, v| s.touch = v);
    let _bound = app.add_tunable(&sf_cloth::MAX_NEAR).bind_resource(|s: &mut S, v| s.max_near = v);
    let _bound = app.add_tunable(&sf_cloth::MAX_STEPS).bind_resource(|s: &mut S, v| s.sim.max_steps = v);
    let _bound = app.add_tunable(&sf_cloth::SIM_PARTICLES).bind_resource(|s: &mut S, v| s.sim.max_particles = v);
    let floats: [(_, Field); 41] = [
        (&sf_cloth::TOUCH_DISTANCE_M, |s| &mut s.touch_distance_m),
        (&sf_cloth::TOUCH_KEEP_M, |s| &mut s.touch_keep_m),
        (&sf_cloth::BLEND_M, |s| &mut s.blend_m),
        (&sf_cloth::BLEND_S, |s| &mut s.blend_s),
        (&sf_cloth::PUSH_FASTEST_MPS, |s| &mut s.push_fastest_mps),
        (&sf_cloth::STEP_HZ, |s| &mut s.sim.step_hz),
        (&sf_cloth::SPACING_M, |s| &mut s.sim.spacing_m),
        (&sf_cloth::STRETCH, |s| &mut s.sim.stretch),
        (&sf_cloth::SHEAR_SOFT, |s| &mut s.sim.shear_soft),
        (&sf_cloth::SHEAR_STIFF, |s| &mut s.sim.shear_stiff),
        (&sf_cloth::BEND_SOFT, |s| &mut s.sim.bend_soft),
        (&sf_cloth::BEND_STIFF, |s| &mut s.sim.bend_stiff),
        (&sf_cloth::BROADSIDE_GRIP, |s| &mut s.sim.broadside_grip),
        (&sf_cloth::FLUTTER, |s| &mut s.sim.flutter),
        (&sf_cloth::EDDY_MPS, |s| &mut s.sim.eddy_mps),
        (&sf_cloth::DAMPING, |s| &mut s.sim.damping),
        (&sf_cloth::INNER_FRICTION, |s| &mut s.sim.inner_friction),
        (&sf_cloth::GAP_M, |s| &mut s.sim.gap_m),
        (&sf_cloth::THIN_PUSH, |s| &mut s.sim.thin_push),
        (&sf_cloth::SNAP_DEG, |s| &mut s.sim.snap_deg),
        (&sf_cloth::STRENGTH, |s| &mut s.strength),
        (&sf_cloth::ROUGHNESS, |s| &mut s.roughness),
        (&sf_cloth::THICKNESS_M, |s| &mut s.thickness_m),
        (&sf_cloth::SHEEN_STRENGTH, |s| &mut s.sheen_strength),
        (&sf_cloth::THROUGH_GLOW, |s| &mut s.through_glow),
        (&sf_cloth::THROUGH_WIDTH, |s| &mut s.through_width),
        (&sf_cloth::THROUGH_SUN, |s| &mut s.through_sun),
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
