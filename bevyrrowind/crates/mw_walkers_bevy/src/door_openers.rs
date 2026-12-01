//! `MA8g1`: owners pass their own locked doors (`bevyrrowind/docs/specs/ai-adapter.md` "Schedules for
//! vanilla NPCs", `MA8e`: vanilla locks the commoners' house doors, owned by them, with no key).
//!
//! The Creation Kit rule (ck.uesp.net "Locking and Unlocking Doors", read as a search summary): an actor
//! passes a locked door it owns, whose owning faction it belongs to, or whose key it carries, without
//! unlocking it. Here: a refused link ([`sf_nav::DoorState::Locked`]) reads `Closed` for an actor when
//! every refused end of it is a door that is **only locked** (no trap, no `OnActivate` script: those
//! stay shut for everyone) and the actor opens each such lock ([`LockOpeners::opens`]): its NPC id is
//! the reference's `owner`, or it is in the reference's `owner_faction` at or above its rank, or it
//! carries the reference's `key`. The game builds [`DoorOpeners`] beside its refused doors
//! (`mw_exterior_bevy::nav_links`).
//!
//! Who reads it: the directive drive's cross-worldspace `GoTo` (its route and its `Traverse`'s door
//! state, `crate::directive_drive`). Tier 0 (`crate::logical::WorldGraphEnv`) does not yet: its
//! `point_on` re-plans a route without the actor, so a tier-0 owner holds until promoted (`MA8g2`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use sf_character_bevy::Character;
use sf_nav::DoorState;
use sf_records::RecordDb;
use sf_tunables_bevy::sf_tunables::AnyDef;
use sf_world::LinkId;
use tes3::esp::Npc;

/// The game's schedule rules (`mw_ai::schedules`, registered by `mw_exterior_bevy::ai_schedules` and its
/// `shop_locks`): schedules on/off and `MA8f`'s night locks, in the game's tunables catalog.
pub const SCHEDULE_TUNABLES: &[&dyn AnyDef] = &[&mw_ai::schedules::SCHEDULES, &mw_ai::schedules::SHOPS_LOCK_AT_NIGHT];

/// Who opens one locked door, as its reference says (lowercase; `None` = nobody that way).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LockOpeners {
    /// The reference's `owner` (an NPC id).
    pub owner: Option<String>,
    /// The reference's `owner_faction` and its required rank (`owner_faction_rank`, 0 when unset).
    pub faction: Option<(String, i32)>,
    /// The reference's `key` (an item id).
    pub key: Option<String>,
    /// `MA8f`: NPC ids that also pass it (a shop's keepers, at its night lock; `mw_ai::night_locks`).
    pub keepers: Vec<String>,
}

impl LockOpeners {
    /// From a door reference's ownership and key fields (blank strings read as unset).
    #[must_use]
    pub fn new(owner: Option<&str>, faction: Option<&str>, rank: Option<i32>, key: Option<&str>) -> Self {
        let low = |s: Option<&str>| s.map(str::trim).filter(|s| !s.is_empty()).map(str::to_ascii_lowercase);
        Self { owner: low(owner), faction: low(faction).map(|f| (f, rank.unwrap_or(0))), key: low(key), keepers: Vec::new() }
    }

    /// `MA8f`: a lock only `keepers` pass (NPC ids, lowercased here).
    #[must_use]
    pub fn keepers(keepers: &[String]) -> Self {
        Self { keepers: keepers.iter().map(|k| k.trim().to_ascii_lowercase()).collect(), ..Self::default() }
    }

    /// Whether `opener` passes this lock (module docs).
    #[must_use]
    pub fn opens(&self, opener: &Opener) -> bool {
        self.owner.as_ref().is_some_and(|o| *o == opener.id)
            || self.keepers.contains(&opener.id)
            || self.faction.as_ref().zip(opener.faction.as_ref()).is_some_and(|((f, need), (has, rank))| f == has && rank >= need)
            || self.key.as_ref().is_some_and(|k| opener.items.contains(k))
    }
}

/// What an actor opens locks with: its NPC id, its faction and rank, the items it carries (lowercase).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Opener {
    pub id: String,
    pub faction: Option<(String, i32)>,
    pub items: Vec<String>,
}

impl Opener {
    /// From an NPC record (its base inventory: the keys it starts with).
    #[must_use]
    pub fn of_npc(npc: &Npc) -> Self {
        let faction = Some(npc.faction.trim()).filter(|f| !f.is_empty()).map(|f| (f.to_ascii_lowercase(), i32::from(npc.data.rank)));
        Self {
            id: npc.id.to_ascii_lowercase(),
            faction,
            items: npc.inventory.iter().map(|(_, item)| item.to_ascii_lowercase()).collect(),
        }
    }

    /// The opener of a character (a leveled list as the NPC it shows); `None`: not an NPC record (a
    /// creature or a recipe character opens no lock).
    #[must_use]
    pub fn of(db: &RecordDb, character: &Character) -> Option<Self> {
        let Character::Record { id, .. } = character else { return None };
        let picked = mw_actors::leveled_pick(db, id).map(|(_, picked)| picked);
        db.get::<Npc>(picked.as_ref().unwrap_or(id)).map(Self::of_npc)
    }
}

/// The refused links some actors may open: per link, the locks of its refused ends (one or two),
/// all of which an actor must open. A refused link absent here opens for nobody.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct DoorOpeners(pub HashMap<LinkId, Vec<LockOpeners>>);

impl DoorOpeners {
    /// Whether `opener` opens every refused end of `link`.
    #[must_use]
    pub fn opens(&self, link: LinkId, opener: &Opener) -> bool {
        self.0.get(&link).is_some_and(|ends| !ends.is_empty() && ends.iter().all(|e| e.opens(opener)))
    }

    /// `state` (the host's state of `link`) as `opener` sees it: `Locked` reads `Closed` when it
    /// opens the link; anything else, or no opener, is unchanged.
    #[must_use]
    pub fn state_for(&self, link: LinkId, state: DoorState, opener: Option<&Opener>) -> DoorState {
        if state == DoorState::Locked && opener.is_some_and(|o| self.opens(link, o)) { DoorState::Closed } else { state }
    }
}

#[cfg(test)]
#[path = "door_openers_tests.rs"]
mod tests;
