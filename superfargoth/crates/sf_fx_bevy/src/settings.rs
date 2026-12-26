//! The tunables of [`sf_fx::TUNABLES`], live.

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_fx::{Budget, CoronetSettings, FlameSettings, FX_AMOUNT, FX_ANCHOR_REACH_M, FX_CORONET_OPACITY, FX_CORONET_SIZE, FX_DISTANCE_SCALE, FX_ENABLED, FX_FLAME_BRIGHT, FX_FLAME_STEPS, FX_FLAME_VOLUME, FX_MAX_INSTANCES, FX_MAX_PARTICLES, FX_SHARE_M, FX_SKY_FILL};
use sf_tunables_bevy::TunablesAppExt;

/// What the player and the budget set (bound from the tunables by the plugin).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct FxSettings {
    pub enabled: bool,
    pub amount: f32,
    pub distance_scale: f32,
    pub budget: Budget,
    pub anchor_reach_m: f32,
    pub sky_fill: f32,
    pub share_m: f32,
    pub flame: FlameSettings,
    pub coronet: CoronetSettings,
}

impl Default for FxSettings {
    fn default() -> Self {
        Self {
            enabled: FX_ENABLED.default_value(),
            amount: FX_AMOUNT.default_value(),
            distance_scale: FX_DISTANCE_SCALE.default_value(),
            budget: Budget { instances: instances(FX_MAX_INSTANCES.default_value()), particles: particles(FX_MAX_PARTICLES.default_value()) },
            anchor_reach_m: FX_ANCHOR_REACH_M.default_value(),
            sky_fill: FX_SKY_FILL.default_value(),
            share_m: FX_SHARE_M.default_value(),
            flame: FlameSettings { volume: FX_FLAME_VOLUME.default_value(), steps: FX_FLAME_STEPS.default_value(), bright: FX_FLAME_BRIGHT.default_value() },
            coronet: CoronetSettings { size: FX_CORONET_SIZE.default_value(), opacity: FX_CORONET_OPACITY.default_value() },
        }
    }
}

fn instances(v: i64) -> usize {
    usize::try_from(v).unwrap_or(0)
}

fn particles(v: i64) -> u32 {
    u32::try_from(v.max(0)).unwrap_or(u32::MAX)
}

pub(crate) fn bind(app: &mut App) {
    use FxSettings as S;
    app.init_resource::<S>();
    let _enabled = app.add_tunable(&FX_ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _amount = app.add_tunable(&FX_AMOUNT).bind_resource(|s: &mut S, v| s.amount = v);
    let _distance = app.add_tunable(&FX_DISTANCE_SCALE).bind_resource(|s: &mut S, v| s.distance_scale = v);
    let _instances = app.add_tunable(&FX_MAX_INSTANCES).bind_resource(|s: &mut S, v| s.budget.instances = instances(v));
    let _particles = app.add_tunable(&FX_MAX_PARTICLES).bind_resource(|s: &mut S, v| s.budget.particles = particles(v));
    let _reach = app.add_tunable(&FX_ANCHOR_REACH_M).bind_resource(|s: &mut S, v| s.anchor_reach_m = v);
    let _sky = app.add_tunable(&FX_SKY_FILL).bind_resource(|s: &mut S, v| s.sky_fill = v);
    let _share = app.add_tunable(&FX_SHARE_M).bind_resource(|s: &mut S, v| s.share_m = v);
    let _volume = app.add_tunable(&FX_FLAME_VOLUME).bind_resource(|s: &mut S, v| s.flame.volume = v);
    let _steps = app.add_tunable(&FX_FLAME_STEPS).bind_resource(|s: &mut S, v| s.flame.steps = v);
    let _bright = app.add_tunable(&FX_FLAME_BRIGHT).bind_resource(|s: &mut S, v| s.flame.bright = v);
    let _coronet_size = app.add_tunable(&FX_CORONET_SIZE).bind_resource(|s: &mut S, v| s.coronet.size = v);
    let _coronet_opacity = app.add_tunable(&FX_CORONET_OPACITY).bind_resource(|s: &mut S, v| s.coronet.opacity = v);
}
