//! The host of a shot, beside `sf_combat_bevy` (combat-delivery.md): what happens to a projectile outside the combat step.
//!
//! - [`look`]: what is seen of a flight, and how that is handed to the thing it leaves.
//! - [`stick`]: what a shot leaves in the world it hit.
//! - [`body`]: what it leaves in the body that took it.
//! - [`ShotItems`]: what the game says of the things that are shot.

pub mod body;
mod items;
pub mod look;
pub mod stick;

pub use items::{ItemsShot, ShotItems};

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use sf_combat::{ranged, shot};
use sf_combat_bevy::CombatSystems;
use sf_tunables_bevy::TunablesAppExt;

/// The live values of `combat.ranged.enabled`, `combat.ranged.promote_wait_s`, `combat.ranged.gravity_mult` and `combat.delivery.aim.min_point_m`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShotSettings {
    /// There are shots at all.
    pub enabled: bool,
    pub promote_wait_s: f32,
    pub gravity_mult: f32,
    pub min_point_m: f32,
}

impl Default for ShotSettings {
    fn default() -> Self {
        Self {
            enabled: ranged::ENABLED.default_value(),
            promote_wait_s: ranged::PROMOTE_WAIT_S.default_value(),
            gravity_mult: ranged::GRAVITY_MULT.default_value(),
            min_point_m: shot::MIN_POINT.default_value(),
        }
    }
}

/// The parts of a shot's host in `FixedUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShotSystems {
    /// After [`CombatSystems::Delivery`]: who shot learns what ended and hands it over ([`stick::Stopping`]).
    Land,
}

/// The host of the shots. The game adds [`ItemsShot`]; without it a shot leaves nothing.
pub struct SfShotsPlugin;

impl Plugin for SfShotsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShotSettings>().configure_sets(FixedUpdate, ShotSystems::Land.after(CombatSystems::Delivery));
        look::add(app);
        stick::add(app);
        body::add(app);
        let _ = app.add_tunable(&ranged::ENABLED).bind_resource(|s: &mut ShotSettings, v| s.enabled = v);
        let _ = app.add_tunable(&ranged::PROMOTE_WAIT_S).bind_resource(|s: &mut ShotSettings, v| s.promote_wait_s = v);
        let _ = app.add_tunable(&ranged::GRAVITY_MULT).bind_resource(|s: &mut ShotSettings, v| s.gravity_mult = v);
        let _ = app.add_tunable(&shot::MIN_POINT).bind_resource(|s: &mut ShotSettings, v| s.min_point_m = v);
    }
}
