//! The player's concern on its body (crime roadmap `LW-AI1`; superfargoth `crime.md`, ai.md "Who sight
//! concerns", `MA4g`): the host's `CrimeConcerns` decides whether the player concerns every observer
//! (wanted where it stands, caught offending); [`mirror_concern`] keeps a marker on the player's body,
//! the entity the AI's sight perceives (`mw_walkers_bevy` puts `Perceivable` on `PlayerBody`).
//!
//! The marker is `sf_ai_bevy::AiConcerning` in the game. That type exists only on the AI lane's branch
//! until the merge, so [`crate::add`] registers [`log_concerns`] only; after the merge it adds
//! `mirror_concern::<AiConcerning>` after `CrimeHostSystems::Concern` (one line).

use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_game_core::player::PlayerBody;
use sf_crime_bevy::{ConcernChanged, CrimeConcerns};
use sf_ids::PlayerId;

/// Puts `M` on the host player's body while it concerns every observer, removes it after (module docs).
/// A new body (the free camera's comes and goes) gets it on the next tick.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn mirror_concern<M: Component + Default>(
    mut commands: Commands,
    concerns: Res<CrimeConcerns>,
    bodies: Query<(Entity, Has<M>), With<PlayerBody>>,
) {
    let want = concerns.concerning(PlayerId::HOST);
    for (body, has) in &bodies {
        if want && !has {
            commands.entity(body).try_insert(M::default());
        } else if !want && has {
            commands.entity(body).try_remove::<M>();
        }
    }
}

/// One `crime: concern` line per change (the proof line of the AI checks that need it).
pub fn log_concerns(mut changed: MessageReader<ConcernChanged>) {
    for c in changed.read() {
        info!("crime: concern {:?} {}", c.player, if c.concerning { "on" } else { "off" });
    }
}
