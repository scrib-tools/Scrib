//! Heat haze (`docs/specs/heat-haze.md`): hot air bends what is seen through it. [`HeatSource`] on an entity says which record of
//! [`HeatLibrary`] (kind `sf.heat.source`) is hot there; [`HotGround`] is the land under the sun. Each frame `sf_heat::Held::choose` takes
//! what the picture shows, and one fullscreen pass (`pass.rs`, `shaders/haze.wesl`) bends it.
//!
//! The pass runs after the temporal upscaler and before bloom and tonemapping, like the drops on the lens. With nothing hot in the
//! picture or `heat.enabled` off a camera has no [`HeatPicture`]: nothing is extracted, bound or drawn. No haze with MSAA, through
//! an orthographic camera or in a sub-viewport.
//!
//! The pass and the plume are ported from `bevy_elements` (<https://github.com/bevy-coven/bevy_elements>, commit `2502eac`,
//! `src/heat_haze/{mod,gpu}.rs`, `haze.wesl`, `src/noise.wesl` `perlin3`; MIT OR Apache-2.0); the shader's head lists what changed.

use bevy_app::{App, Plugin, PostUpdate};
use bevy_camera::CameraUpdateSystems;
use bevy_camera::visibility::VisibilitySystems;
use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use bevy_transform::TransformSystems;
use sf_heat::{HEAT, HEAT_ENABLED, HEAT_FADE_S, HEAT_GRAIN, HEAT_KEEP, HEAT_MAX_SOURCES, HEAT_MIN_PX, HEAT_SPEED, HEAT_STRENGTH, Library};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesAppExt;

mod gather;
mod pass;

#[cfg(test)]
mod app_tests;
#[cfg(test)]
mod tests;

pub use gather::HeatStats;
pub use pass::HeatPicture;
pub use sf_heat;

/// Hot air at this entity: the foot of a plume, or the middle of a layer's surface.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(bevy_transform::components::GlobalTransform)]
pub struct HeatSource {
    /// The id of a `sf.heat.source` record. One that is none is warned of once and draws nothing.
    pub source: RecordId,
    /// Times the record's metres: a plume's all, a layer's depth.
    pub size: f32,
    /// Half the sides of a layer's surface along the entity's own x and z, metres. A plume has none.
    pub area: Vec2,
}

impl HeatSource {
    #[must_use]
    pub fn new(source: RecordId) -> Self {
        Self { source, size: 1.0, area: Vec2::ZERO }
    }
}

/// The land under the sun is hot: one endless layer. The host writes it; none by default.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct HotGround {
    /// The id of a `sf.heat.source` record that is a layer.
    pub source: RecordId,
    /// How hot, 0 to 1: times the record's bend.
    pub amount: f32,
    /// The height of the ground, in the space of `GlobalTransform`.
    pub height_m: f32,
}

/// The sources there are (the host fills it from its records, again when they change).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct HeatLibrary(pub Library);

/// What the player and the budget set (bound from the tunables by the plugin).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct HeatSettings {
    pub enabled: bool,
    pub choice: sf_heat::Choice,
    pub steady: sf_heat::Steady,
    pub speed: f32,
}

impl Default for HeatSettings {
    fn default() -> Self {
        Self {
            enabled: HEAT_ENABLED.default_value(),
            choice: sf_heat::Choice {
                max_sources: sources(HEAT_MAX_SOURCES.default_value()),
                min_px: HEAT_MIN_PX.default_value(),
                strength: HEAT_STRENGTH.default_value(),
                grain: HEAT_GRAIN.default_value(),
            },
            steady: sf_heat::Steady { fade_s: HEAT_FADE_S.default_value(), keep: HEAT_KEEP.default_value() },
            speed: HEAT_SPEED.default_value(),
        }
    }
}

fn sources(v: i64) -> usize {
    usize::try_from(v).unwrap_or(0)
}

fn bind(app: &mut App) {
    use HeatSettings as S;
    app.init_resource::<S>();
    let _enabled = app.add_tunable(&HEAT_ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _strength = app.add_tunable(&HEAT_STRENGTH).bind_resource(|s: &mut S, v| s.choice.strength = v);
    let _most = app.add_tunable(&HEAT_MAX_SOURCES).bind_resource(|s: &mut S, v| s.choice.max_sources = sources(v));
    let _fade = app.add_tunable(&HEAT_FADE_S).bind_resource(|s: &mut S, v| s.steady.fade_s = v);
    let _keep = app.add_tunable(&HEAT_KEEP).bind_resource(|s: &mut S, v| s.steady.keep = v);
    let _least = app.add_tunable(&HEAT_MIN_PX).bind_resource(|s: &mut S, v| s.choice.min_px = v);
    let _speed = app.add_tunable(&HEAT_SPEED).bind_resource(|s: &mut S, v| s.speed = v);
    let _grain = app.add_tunable(&HEAT_GRAIN).bind_resource(|s: &mut S, v| s.choice.grain = v);
    app.add_feature_switch(&HEAT);
}

/// Bends the picture behind every [`HeatSource`]. After `TunablesPlugin` and the renderer's plugins.
pub struct HeatPlugin;

impl Plugin for HeatPlugin {
    fn build(&self, app: &mut App) {
        bind(app);
        app.init_resource::<HeatLibrary>().init_resource::<HeatStats>().init_resource::<gather::HeatClock>().init_resource::<gather::Lists>().add_systems(
            PostUpdate,
            (
                gather::gather.run_if(|s: Res<HeatSettings>| s.enabled),
                gather::clear.run_if(|s: Res<HeatSettings>| s.is_changed() && !s.enabled),
            )
                .after(TransformSystems::Propagate)
                .after(CameraUpdateSystems)
                .after(VisibilitySystems::VisibilityPropagate),
        );
        pass::build(app);
    }
}
