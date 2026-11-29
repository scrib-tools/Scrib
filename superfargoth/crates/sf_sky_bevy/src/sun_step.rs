//! Stepped sun and moon light directions (ROADMAP 1.38 F1, bug BG-2; the rule is
//! `sf_sky::sun_step`). `apply_lights` writes each sky light's `Transform` from its
//! [`DirectionStep`] instead of the sky's direction, so between steps the light basis, its
//! snapped cascades and their shadow maps are exactly stable. The shading and the drawn sun disk
//! (Bevy's atmosphere reads the light) step with it: a 0.1 deg step is 5 % of the 2 deg disk.
//! The far-cascade hold (`cascade_hold`) reads the stepped light, so a step releases it once.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::entity::EntityHashMap;
use sf_sky::sun_step::{DirectionStep, DirectionStepConfig, STEP, STEP_DEG, TUNABLES};
use sf_tunables_bevy::TunablesAppExt;

/// The step's settings (`sf_sky::sun_step` tunables `shadow.sun.step*`, bound live by
/// `quality::ShadowQualityPlugin`). On by default: a pure stability fix.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct SunDirectionStepping(pub DirectionStepConfig);

/// Each sky light's held direction, by light entity.
#[derive(Default)]
pub(crate) struct HeldDirections(EntityHashMap<DirectionStep>);

impl HeldDirections {
    /// The direction to write for `light` this frame (`sf_sky::sun_step::DirectionStep::update`).
    pub(crate) fn update(&mut self, light: Entity, target: bevy_math::Vec3, step_radians: f32) -> bevy_math::Vec3 {
        self.0.entry(light).or_default().update(target, step_radians)
    }

    /// Forgets lights that were not seen this frame.
    pub(crate) fn retain(&mut self, keep: impl Fn(Entity) -> bool) {
        self.0.retain(|&e, _| keep(e));
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<SunDirectionStepping>().register_tunables(TUNABLES);
}

/// Binds `shadow.sun.step` and `shadow.sun.step_deg` live into [`SunDirectionStepping`]
/// (`quality::ShadowQualityPlugin` calls it; a lab or test without that plugin may too).
pub fn bind_tunables(app: &mut App) {
    app.register_tunables(TUNABLES);
    let _bound = app.add_tunable(&STEP).bind_resource(|s: &mut SunDirectionStepping, v| s.0.enabled = v);
    let _bound = app.add_tunable(&STEP_DEG).bind_resource(|s: &mut SunDirectionStepping, v| s.0.step_deg = v);
}
