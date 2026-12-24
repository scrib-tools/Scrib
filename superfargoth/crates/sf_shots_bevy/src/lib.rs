//! The host of a shot, beside `sf_combat_bevy` (combat-delivery.md): what happens to a projectile outside the combat step.
//!
//! - [`flight`]: from the release over the air to the hit.
//! - [`hand`]: the shot as seen in the air, and the hand it left.
//! - [`look`]: what is seen of any flight, and how that is handed to the thing it leaves.
//! - [`stick`]: what a shot leaves in the world it hit.
//! - [`body`]: what it leaves in the body that took it.
//! - [`ShotItems`]: what the game says of the things that are shot.

pub mod body;
pub mod flight;
pub mod hand;
mod items;
pub mod look;
pub mod stick;

pub use items::{ItemsShot, ShotItems};

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action_bevy::ActionBody;
use sf_combat::projectile::ProjectileSpec;
use sf_combat::{ranged, shot};
use sf_combat_bevy::CombatSystems;
use sf_coords::WorldPos;
use sf_tunables_bevy::TunablesAppExt;

/// The live values of `combat.ranged.enabled`, `combat.ranged.height_frac`, `combat.ranged.promote_wait_s`, `combat.ranged.gravity_mult` and `combat.delivery.aim.min_point_m`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShotSettings {
    /// There are shots at all.
    pub enabled: bool,
    /// Where a shot leaves its shooter, share of its height ([`Self::muzzle`]).
    pub height_frac: f32,
    pub promote_wait_s: f32,
    pub gravity_mult: f32,
    pub min_point_m: f32,
}

impl Default for ShotSettings {
    fn default() -> Self {
        Self {
            enabled: ranged::ENABLED.default_value(),
            height_frac: ranged::HEIGHT_FRAC.default_value(),
            promote_wait_s: ranged::PROMOTE_WAIT_S.default_value(),
            gravity_mult: ranged::GRAVITY_MULT.default_value(),
            min_point_m: shot::MIN_POINT.default_value(),
        }
    }
}

impl ShotSettings {
    /// Where a shot leaves `body`: on its axis, so no wall is ever between the two.
    #[must_use]
    pub fn muzzle(&self, body: &ActionBody) -> WorldPos {
        body.loco.position.offset(Vec3::Y * self.muzzle_m(body))
    }

    /// How far over `body`'s feet that is, m.
    #[must_use]
    pub fn muzzle_m(&self, body: &ActionBody) -> f32 {
        body.params.height * self.height_frac
    }

    /// `spec` with the drop of now.
    #[must_use]
    pub fn flown(&self, spec: ProjectileSpec) -> ProjectileSpec {
        ProjectileSpec { gravity_scale: spec.gravity_scale * self.gravity_mult, ..spec }
    }
}

/// The parts of a shot's host in `FixedUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShotSystems {
    /// After [`CombatSystems::Step`], before [`CombatSystems::Launch`]: what was let go leaves ([`flight`]).
    Loose,
    /// After [`CombatSystems::Delivery`]: what ended lands ([`flight::land`]).
    Land,
}

/// The host of the shots. The game adds [`ItemsShot`]; without it nothing is shot.
pub struct SfShotsPlugin;

impl Plugin for SfShotsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShotSettings>()
            .configure_sets(FixedUpdate, ShotSystems::Loose.after(CombatSystems::Step).before(CombatSystems::Launch))
            .configure_sets(FixedUpdate, ShotSystems::Land.after(CombatSystems::Delivery));
        flight::add(app);
        hand::add(app);
        look::add(app);
        stick::add(app);
        body::add(app);
        let _ = app.add_tunable(&ranged::ENABLED).bind_resource(|s: &mut ShotSettings, v| s.enabled = v);
        let _ = app.add_tunable(&ranged::HEIGHT_FRAC).bind_resource(|s: &mut ShotSettings, v| s.height_frac = v);
        let _ = app.add_tunable(&ranged::PROMOTE_WAIT_S).bind_resource(|s: &mut ShotSettings, v| s.promote_wait_s = v);
        let _ = app.add_tunable(&ranged::GRAVITY_MULT).bind_resource(|s: &mut ShotSettings, v| s.gravity_mult = v);
        let _ = app.add_tunable(&shot::MIN_POINT).bind_resource(|s: &mut ShotSettings, v| s.min_point_m = v);
    }
}
