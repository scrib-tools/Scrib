//! How a Morrowind NPC relates to a concern (`AI21c`; world-reactions.md "Pipeline" 5): the game's
//! [`RelationOf`] hook, read by the concern rules (`sf_ai::ConcernRules`) when an NPC notices a concern.
//!
//! - **Ties** ([`ActorTie`]): what an NPC record says about who it answers to: its class is the guards' class
//!   ([`crate::ambient::GUARD_CLASS`], the class crime's guards share: `mw_crime::GUARD_CLASS`), and its
//!   faction (the record's `faction`, as the same key the concern's group owner carries, [`faction_key`]).
//! - **Snapshot** ([`MwRelations`]): `ActorKey -> ActorTie`, filled by the walkers when an NPC spawns (the
//!   leveled pick it shows, `mw_walkers_bevy::relations`). Not saved: rebuilt as NPCs spawn.
//! - **Relation**, first match wins: the observer owns the object (`Concern::owner`) is `Owner`; a guard is
//!   `Guard` (a guard keeps the peace whoever owns it, so its duty outranks its faction ties: a Hlaalu guard
//!   at a Hlaalu door answers as a guard); the object's group owner (`Concern::owner_group`), or its owning
//!   NPC's faction, or for an actor concern the actor's faction, is the observer's faction is `Faction`;
//!   anything else is `Stranger`.
//! - **Temperament** (`AI49`): the tie also carries the NPC's pick from the loaded `sf.ai.temperament_of` rows
//!   ([`temperament_keys`]: the NPC record first, then its class), answered as [`RelationOf::temperament`]; none
//!   (no row, or the Classic rules) keeps the concern table's rung.
//! - **Not yet**: `Kin` (Morrowind records no households; a later row may read a house's residents) and
//!   `Employer` (no employment record). Faction rank and expulsion are not read: membership is the record's.
//!
//! Bevy-free.

use std::collections::HashMap;

use mw_interaction::TagId;
use sf_ai::{Concern, ConcernObject, ConcernRelation, PerceptTarget, RelationOf, TemperamentId, Temperaments};
use sf_ids::ActorKey;

use crate::ambient::GUARD_CLASS;

/// A faction id's group key: the key `sf_ai_bevy::group_key` gives the `ChangeOwner::Group` tag
/// `mw_interaction::owner::change_owner` makes of it (lowercase, trimmed); `None` for no faction.
#[must_use]
pub fn faction_key(faction: &str) -> Option<u64> {
    let f = faction.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_ascii_lowercase();
    (!f.is_empty()).then(|| u64::from(TagId::of(&f).0))
}

/// What an NPC answers to (module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActorTie {
    /// Its class is the guards'.
    pub guard: bool,
    /// Its faction's group key ([`faction_key`]).
    pub faction: Option<u64>,
    /// Its temperament (module docs).
    pub temperament: Option<TemperamentId>,
}

impl ActorTie {
    /// From an NPC record's class and faction ids (no temperament).
    #[must_use]
    pub fn of(class: &str, faction: &str) -> Self {
        Self { guard: class.trim().eq_ignore_ascii_case(GUARD_CLASS), faction: faction_key(faction), temperament: None }
    }

    /// [`Self::of`] with the temperament `temperaments` picks for the NPC record `npc` of `class`
    /// ([`temperament_keys`]).
    #[must_use]
    pub fn with_temperament(class: &str, faction: &str, npc: &str, temperaments: &Temperaments) -> Self {
        let keys = temperament_keys(npc, class);
        Self { temperament: temperaments.pick(keys.iter().map(String::as_str)), ..Self::of(class, faction) }
    }
}

/// The `sf.ai.temperament_of` keys of an NPC record, in priority order: `npc:<id>`, then `class:<class>`
/// (lowercase, trimmed).
#[must_use]
pub fn temperament_keys(npc: &str, class: &str) -> [String; 2] {
    let clean = |s: &str| s.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_ascii_lowercase();
    [format!("npc:{}", clean(npc)), format!("class:{}", clean(class))]
}

/// The game's relation hook (module docs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MwRelations {
    ties: HashMap<ActorKey, ActorTie>,
}

impl MwRelations {
    /// Records (or replaces) `actor`'s tie.
    pub fn set(&mut self, actor: ActorKey, tie: ActorTie) {
        self.ties.insert(actor, tie);
    }

    /// `actor`'s tie, the default (no guard, no faction) when unknown.
    #[must_use]
    pub fn tie(&self, actor: ActorKey) -> ActorTie {
        self.ties.get(&actor).copied().unwrap_or_default()
    }

    /// How many actors have a tie.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ties.len()
    }

    /// Whether no actor has a tie.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ties.is_empty()
    }

    /// The faction the concern's object answers to: its group owner, else its owning NPC's faction, else
    /// for an actor concern the actor's faction.
    fn object_faction(&self, concern: &Concern) -> Option<u64> {
        concern.owner_group.or_else(|| concern.owner.and_then(|o| self.tie(o).faction)).or_else(|| match concern.object {
            Some(ConcernObject::Actor(PerceptTarget::Actor(a))) => self.tie(a).faction,
            _ => None,
        })
    }
}

impl RelationOf for MwRelations {
    fn relation(&self, observer: ActorKey, concern: &Concern) -> ConcernRelation {
        if concern.owner == Some(observer) {
            return ConcernRelation::Owner;
        }
        let tie = self.tie(observer);
        if tie.guard {
            return ConcernRelation::Guard;
        }
        if tie.faction.is_some() && tie.faction == self.object_faction(concern) {
            return ConcernRelation::Faction;
        }
        ConcernRelation::Stranger
    }

    fn temperament(&self, observer: ActorKey) -> Option<TemperamentId> {
        self.tie(observer).temperament
    }
}
