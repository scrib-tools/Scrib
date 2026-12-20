//! Deaths that last (save.md "Dead actors"): a dead actor placement stays dead across cell streaming and saves.
//!
//! - **The fact** ([`DeathFact`]) is the [`DEATH_STATE_OWNER`] state blob of the actor's placement in the world
//!   overlay, so the overlay's save section carries it and a cell that loads again reads it; an overlay (or a save)
//!   without it holds no dead actor, so older saves load as they did. The host writes it when its own death lands
//!   ([`record_death`]); the first death's time is kept.
//! - **Pinned**: recording a death clears the placement's reset stamp, so no cell reset brings the actor back alive.
//!   Corpse disposal and respawn (`OpenMW` `CellStore::clearCorpse` / `Creature::respawn`: dead for
//!   `fCorpseClearDelay` or `fCorpseRespawnDelay`, from the saved time of death) are a later rule that reads
//!   [`DeathFact::died_ms`].
//! - **Spawned dead** ([`mark_died_before`]): a character spawned from a placement whose overlay holds the fact gets
//!   [`DiedBefore`]; the host lays it out dead (its death pose, no AI), as `OpenMW` plays a loaded dead actor's death
//!   animation from its end (apps/openmw/mwmechanics/character.cpp 946-967 and 2438-2447, commit bbd200cd).
//!
//! What `OpenMW` saves of a dead actor (components/esm3/creaturestats.hpp 55-88, cpp 233-285, commit bbd200cd): the
//! dead flags, the death animation's index and the time of death; health stays 0. Here: the fact and its time; the
//! pose is the host's (the body lies where it died: its placement, moved there by the host).

use bevy_ecs::prelude::*;
use sf_world::{PlacementId, PlacementOverlay, ResetClass};
use sf_world_bevy::WorldOverlay;

use crate::CharacterPlacement;

/// The overlay state blob of a dead actor ([`DeathFact`]).
pub const DEATH_STATE_OWNER: &str = "death";

/// The blob's layout version (a byte before the fields).
// tunables: const (format version)
const DEATH_BLOB_VERSION: u8 = 1;

/// A dead actor's saved fact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeathFact {
    /// The host's game milliseconds at the death (`sf_ids::GameInstant`'s).
    pub died_ms: u64,
}

impl DeathFact {
    fn encode(self) -> Vec<u8> {
        std::iter::once(DEATH_BLOB_VERSION).chain(self.died_ms.to_le_bytes()).collect()
    }

    /// Any blob means dead: one this build cannot read (a newer layout) is a death with no known time.
    fn decode(bytes: &[u8]) -> Self {
        match bytes.split_first() {
            Some((&DEATH_BLOB_VERSION, rest)) => rest.try_into().map_or_else(|_| Self::default(), |b| Self { died_ms: u64::from_le_bytes(b) }),
            _ => Self::default(),
        }
    }
}

/// Records that placement `id` died (module docs). An actor already recorded dead keeps its first fact: false.
pub fn record_death(overlay: &mut PlacementOverlay, id: PlacementId, fact: DeathFact) -> bool {
    if overlay.state(id, DEATH_STATE_OWNER).is_some() {
        return false;
    }
    overlay.set_state(id, DEATH_STATE_OWNER, fact.encode());
    overlay.mark(id, ResetClass::Pinned, fact.died_ms);
    true
}

/// The death fact of placement `id`, if it died.
#[must_use]
pub fn death_of(overlay: &PlacementOverlay, id: PlacementId) -> Option<DeathFact> {
    overlay.state(id, DEATH_STATE_OWNER).map(DeathFact::decode)
}

/// On a character spawned from a placement that died before (module docs): the host lays it out dead.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiedBefore(pub DeathFact);

/// New placement characters whose placement holds a [`DeathFact`] get [`DiedBefore`] (any spawner: the stock one,
/// a level's, a test's).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn mark_died_before(mut commands: Commands, fresh: Query<(Entity, &CharacterPlacement), Added<CharacterPlacement>>, overlay: Option<Res<WorldOverlay>>) {
    let Some(overlay) = overlay else { return };
    if fresh.is_empty() {
        return;
    }
    let overlay = overlay.0.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (entity, placement) in &fresh {
        if let Some(fact) = death_of(&overlay, placement.0) {
            commands.entity(entity).try_insert(DiedBefore(fact));
        }
    }
}
