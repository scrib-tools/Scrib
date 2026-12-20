//! Deaths that last (the host of `sf_character_bevy::death`; save.md "Dead actors"): a killed NPC or creature stays
//! dead when its cell loads again and after a save is loaded.
//!
//! - **Remembered** ([`remember_deaths`]): a placement character that becomes [`Dead`] (the console's `kill`, a
//!   combat death, a fighter's [`Kill`]) records its [`DeathFact`] in the world overlay at the game time of the
//!   death (`OverlayReset::now_ms`), and its placement moves to where it died (its parked mover, else its root: a
//!   fighter's corpse has lost its action body), so the body lies there, not at its authored spot. The overlay is what
//!   the save's `sf/overlay` section writes; nothing else is saved.
//! - **Laid out again** ([`lay_out_dead`]): a dressed character spawned [`DiedBefore`] dies where it stands, with no
//!   blow ([`Kill`], zero impulse): the same death as a living one's (the physics layer's takeover for a human, else
//!   the `dead` clip and the limp ragdoll), so it gets [`Dead`] (no AI, the Search verb, no crime) and a parked mover
//!   (the focus ray finds it). It is killed in the `Update` pass that dresses it, before the fixed tick that would run
//!   its AI. `OpenMW` plays a loaded dead actor's saved death animation from its end (apps/openmw/mwmechanics/
//!   character.cpp 2438-2447, commit bbd200cd); here the body crumples once where it lies: the exact rest pose of
//!   its ragdoll is not saved.
//! - Its store (what was taken from it) is the actor store `mw_rpg_bevy` saves by the same placement key.
//!
//! Needs the physics plugin ([`crate::physics`]: [`Kill`], [`Dead`]); without it nothing dies.

use std::sync::PoisonError;

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::Vec3;
use bevy_transform::prelude::*;
use sf_character_bevy::death::{DeathFact, DiedBefore, record_death};
use sf_character_bevy::{CharacterBody, CharacterPlacement, Characters};
use sf_controller_bevy::Mover;
use sf_world::Location;
use sf_world_bevy::{OverlayReset, WorldOverlay, WorldPosOf};

use crate::physics::{Dead, Kill};
use crate::poses::{ResidentActors, content_turn, held_placement, placement_rotation};
use crate::walkers::ActorSpace;

/// Where a new corpse lies: its mover's pose (exact), else its root's.
type NewCorpses<'w, 's> =
    Query<'w, 's, (Entity, &'static CharacterPlacement, &'static Transform, Option<&'static Mover>, Option<&'static ActorSpace>, Has<DiedBefore>), Added<Dead>>;

/// Records every new death of a placement character (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn remember_deaths(
    corpses: NewCorpses,
    pos_of: WorldPosOf,
    overlay: Option<Res<WorldOverlay>>,
    reset: Option<Res<OverlayReset>>,
    resident: Option<Res<ResidentActors>>,
    characters: Option<Res<Characters>>,
) {
    let Some(overlay) = overlay else { return };
    let died_ms = reset.map_or(0, |r| r.now_ms);
    let turn = content_turn(characters.as_deref());
    for (entity, placement, transform, mover, space, again) in &corpses {
        let id = placement.0;
        let first = record_death(&mut overlay.0.write().unwrap_or_else(PoisonError::into_inner), id, DeathFact { died_ms });
        if !first || again {
            continue;
        }
        let at = match (mover, space) {
            (Some(m), Some(s)) => Some((Location::new(s.0.clone(), m.loco.position), m.loco.motion.yaw)),
            _ => pos_of.location(entity).map(|l| (l, Mover::yaw_of(transform.rotation))),
        };
        let held = resident.as_deref().and_then(|r| held_placement(r, &overlay, id));
        if let (Some((to, yaw)), Some(p)) = (at, held) {
            overlay.0.write().unwrap_or_else(PoisonError::into_inner).move_to(&p, &to, placement_rotation(yaw, turn));
        }
        info!("death kept: {:032x} at {died_ms} game ms", id.0);
    }
}

/// Dressed bodies spawned dead and not dead yet.
type ToLayOut = (With<DiedBefore>, With<CharacterBody>, Without<Dead>);

/// Dressed characters spawned [`DiedBefore`] die again where they stand (module docs); asked every frame until the
/// death lands.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn lay_out_dead(bodies: Query<Entity, ToLayOut>, pos_of: WorldPosOf, mut kills: MessageWriter<Kill>) {
    for root in &bodies {
        let Some(feet) = pos_of.get(root) else { continue };
        kills.write(Kill { root, point: feet.offset(Vec3::Y), impulse: Vec3::ZERO });
    }
}

#[cfg(test)]
#[path = "deaths_tests.rs"]
mod tests;
