//! What Morrowind's records say about somebody whose schedule window picks an activity ([`sf_people_bevy::doing`], the host):
//! the class, faction and rank an offer's `when` may read, and the record's id for the log.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use sf_character_bevy::Character;
use sf_interaction_bevy::sf_interaction::life::FactValue;
use sf_people_bevy::doing::{HOUR_FACT, PersonFacts};
use sf_records::{RecordDb, RecordId};
use tes3::esp::Npc;

use crate::walkers::WalkerContent;

/// The facts an offer's `when` may read. Any other is missing.
// content: code (the fact names of the condition language)
pub const FACTS: [&str; 4] = ["self.class", "self.faction", "self.rank", HOUR_FACT];

/// What an actor's record says about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActorFacts {
    class: Option<RecordId>,
    faction: Option<RecordId>,
    rank: Option<i64>,
}

impl ActorFacts {
    /// Of an NPC record (of the one a levelled list shows); anything else has none.
    #[must_use]
    pub fn of(db: &RecordDb, character: &Character) -> Self {
        let Character::Record { id, .. } = character else { return Self::default() };
        let picked = mw_actors::leveled_pick(db, id).map(|(_, picked)| picked);
        db.get::<Npc>(picked.as_ref().unwrap_or(id)).map(Self::of_npc).unwrap_or_default()
    }

    /// Of `npc`.
    #[must_use]
    pub fn of_npc(npc: &Npc) -> Self {
        let id = |s: &str| (!s.trim().is_empty()).then(|| RecordId::new(s.trim()));
        let faction = id(&npc.faction);
        let rank = faction.as_ref().map(|_| i64::from(npc.data.rank));
        Self { class: id(&npc.class), faction, rank }
    }

    /// The fact `key` (one of [`FACTS`]) for this actor at `hour`.
    #[must_use]
    pub fn get(&self, key: &str, hour: f32) -> FactValue {
        if key == HOUR_FACT { FactValue::Float(hour) } else { self.own(key) }
    }

    /// The fact `key` of the actor itself.
    fn own(&self, key: &str) -> FactValue {
        let id = |v: &Option<RecordId>| v.clone().map_or(FactValue::Missing, FactValue::Id);
        let [class, faction, rank, _] = FACTS;
        match key {
            k if k == class => id(&self.class),
            k if k == faction => id(&self.faction),
            k if k == rank => self.rank.map_or(FactValue::Missing, FactValue::Int),
            _ => FactValue::Missing,
        }
    }
}

/// The records behind the actors ([`PersonFacts`]).
#[derive(SystemParam)]
pub struct RecordFacts<'w, 's> {
    content: Option<Res<'w, WalkerContent>>,
    characters: Query<'w, 's, &'static Character>,
}

impl PersonFacts for RecordFacts<'static, 'static> {
    type Known = ActorFacts;

    fn of(param: &RecordFacts<'_, '_>, body: Entity) -> ActorFacts {
        param.content.as_deref().zip(param.characters.get(body).ok()).map(|(c, ch)| ActorFacts::of(&c.db, ch)).unwrap_or_default()
    }

    fn fact(known: &ActorFacts, key: &str) -> FactValue {
        known.own(key)
    }

    fn name(param: &RecordFacts<'_, '_>, body: Entity) -> Option<String> {
        match param.characters.get(body).ok()? {
            Character::Record { id, .. } => Some(id.as_str().to_owned()),
            Character::Recipe(_) => None,
        }
    }
}
