//! Deaths that last (the host of `sf_character_bevy::death`; save.md "Dead actors"): a killed NPC or creature stays
//! dead when its cell loads again and after a save is loaded.
//!
//! - **Remembered** ([`remember_deaths`]): a placement character that becomes [`Dead`] (the console's `kill`, a
//!   combat death, a fighter's [`Kill`]) records its [`DeathFact`] in the world overlay at the game time of the
//!   death (`OverlayReset::now_ms`). Where it lies is the pose every actor keeps ([`crate::poses`]): its cell's
//!   unload, a save, and a crossing into another cell ([`crate::crossing`], through `Streaming::rehome`) write it,
//!   and for a dead body that pose is its rig's, where the ragdoll brought it to rest. Nothing here writes a pose:
//!   a write past the streaming bookkeeping would list the body in a cell that does not own it (a twin, or a
//!   corpse gone with its old cell). The overlay is what the save's `sf/overlay` section writes.
//! - **Laid out again** ([`lay_out_dead`]): a dressed character spawned [`DiedBefore`] dies where it stands, with no
//!   blow ([`Kill`], zero impulse): the same death as a living one's (the physics layer's takeover for a human, else
//!   the `dead` clip and the limp ragdoll), so it gets [`Dead`] (no AI, the Search verb, no crime) and a parked mover
//!   (the focus ray finds it). It waits for the ground around it as a walker does (the collision-ready gate,
//!   `walkers::GroundReady`): its ragdoll would fall through a floor still streaming in. Until then it stays a
//!   dormant walker (`processing_range` wakes it on the same gate, in the same frame's `Update`, before it is
//!   killed here and before the next fixed tick could run its AI). `OpenMW` plays a loaded dead actor's saved death
//!   animation from its end (apps/openmw/mwmechanics/character.cpp 2438-2447, commit bbd200cd); here the body
//!   crumples once where it lies: the exact rest pose of its ragdoll is not saved, only where it came to rest.
//! - Its store (what was taken from it) is the actor store `mw_rpg_bevy` saves by the same placement key.
//!
//! Needs the physics plugin ([`crate::physics`]: [`Kill`], [`Dead`]); without it nothing dies.

use std::sync::PoisonError;

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::Vec3;
use sf_character_bevy::death::{DeathFact, DiedBefore, record_death};
use sf_character_bevy::{CharacterBody, CharacterPlacement};
use sf_world_bevy::{OverlayReset, WorldOverlay, WorldPosOf};

use crate::physics::{Dead, Kill};
use crate::walkers::GroundReady;

/// Records every new death of a placement character (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn remember_deaths(corpses: Query<&CharacterPlacement, Added<Dead>>, overlay: Option<Res<WorldOverlay>>, reset: Option<Res<OverlayReset>>) {
    let Some(overlay) = overlay else { return };
    let died_ms = reset.map_or(0, |r| r.now_ms);
    for placement in &corpses {
        let id = placement.0;
        if record_death(&mut overlay.0.write().unwrap_or_else(PoisonError::into_inner), id, DeathFact { died_ms }) {
            info!("death kept: {:032x} at {died_ms} game ms", id.0);
        }
    }
}

/// Dressed bodies spawned dead and not dead yet.
type ToLayOut = (With<DiedBefore>, With<CharacterBody>, Without<Dead>);

/// Dressed characters spawned [`DiedBefore`] die again where they stand once the ground around them is in
/// (module docs); asked every frame until the death lands. Without the walkers' ground (no `GroundReady`)
/// nothing streams, so nothing waits.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn lay_out_dead(bodies: Query<Entity, ToLayOut>, pos_of: WorldPosOf, ground: Option<GroundReady>, mut kills: MessageWriter<Kill>) {
    for root in &bodies {
        let Some(feet) = pos_of.location(root) else { continue };
        if ground.as_ref().is_some_and(|g| g.loading(&feet.worldspace, feet.pos)) {
            continue;
        }
        kills.write(Kill { root, point: feet.pos.offset(Vec3::Y), impulse: Vec3::ZERO });
    }
}

#[cfg(test)]
#[path = "deaths_tests.rs"]
mod tests;
