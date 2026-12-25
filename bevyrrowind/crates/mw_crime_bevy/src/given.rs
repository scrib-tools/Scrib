//! Law that a made place brings with it (a test level: superfargoth test-levels.md "Whose things are whose"): what the
//! cells of the content say of their refs, for things no cell holds. [`give`] once, after [`crate::add`]; without the
//! crime host it does nothing.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_crime::{MwCellKey, MwPrisonMarker, MwResolvedBy, clean, jurisdiction_id, lock_from_content, trap_from_content};
use sf_coords::WorldPos;
use sf_crime::{ObjectLaw, Owner, Ownership, PlaceView, StandardLockRules};
use sf_crime_bevy::{CrimeHostSettings, ObjectLaws};
use sf_ids::ActorKey;
use sf_records::RecordId;
use sf_world::{PlacementId, WorldspaceId};

use crate::MwCrimeContent;
use crate::bounty::MwJurisdictions;

/// One thing's owner, lock and trap.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GivenThing {
    pub owner: Option<ActorKey>,
    pub lock: Option<u16>,
    pub key: Option<String>,
    pub trap: Option<String>,
}

/// Whose law holds in a worldspace, where its sentences are served and where stolen goods go.
#[derive(Clone, Debug, PartialEq)]
pub struct GivenLaw {
    pub worldspace: WorldspaceId,
    /// A jurisdiction by its short name (`mw_crime::MwJurisdictionDef::short`).
    pub authority: String,
    pub jail: WorldPos,
    pub evidence: Option<PlacementId>,
}

/// Puts `things` and `law` beside what the content's cells say.
pub fn give(world: &mut World, things: &[(PlacementId, GivenThing)], law: Option<&GivenLaw>) {
    if !world.contains_resource::<MwCrimeContent>() || !world.contains_resource::<ObjectLaws>() {
        return;
    }
    let rules = StandardLockRules(world.resource::<CrimeHostSettings>().lock);
    for (object, t) in things {
        let owner = t.owner.map_or(Owner::None, Owner::Actor);
        let given = ObjectLaw {
            ownership: Ownership { owner, lifted_by: None },
            lock: lock_from_content(t.lock.map(i32::from), t.key.as_deref(), &rules),
            trap: trap_from_content(t.trap.as_deref()),
        };
        world.resource_mut::<ObjectLaws>().insert_base(*object, given);
        if let Some(key) = &t.key {
            world.resource_mut::<MwCrimeContent>().keys.insert(RecordId::new(&clean(key)));
        }
    }
    let Some(law) = law else { return };
    let authority = jurisdiction_id(&law.authority);
    if !world.resource::<MwJurisdictions>().0.rows.defs.iter().any(|d| d.id == authority) {
        warn!("crime: {} has no law {:?}: the default holds", law.worldspace.as_str(), law.authority);
        return;
    }
    let place = clean(law.worldspace.as_str());
    let jail = PlaceView { worldspace: Some(law.worldspace.clone()), pos: law.jail };
    let mut map = world.resource_mut::<MwJurisdictions>();
    let map = Arc::make_mut(&mut map.0);
    map.cells.insert(MwCellKey::Interior(place.clone()), (authority.clone(), MwResolvedBy::CellRow));
    map.prison_markers.push((authority, MwPrisonMarker { place: jail, prison: Some(place.clone()) }));
    if let Some(chest) = law.evidence {
        let mut content = world.resource_mut::<MwCrimeContent>();
        content.never_take.insert(chest);
        content.evidence.insert(place, chest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_crime::JurisdictionRules;

    #[test]
    fn a_made_place_has_owners_locks_a_law_a_jail_and_a_chest_for_stolen_goods() {
        let mut app = crate::tests::app(Arc::default());
        let (chest, evidence) = (PlacementId(71), PlacementId(72));
        let here = WorldspaceId::new("level/made-up");
        let jail = PlaceView { worldspace: Some(here.clone()), pos: WorldPos::ORIGIN };
        let thing = GivenThing { owner: Some(ActorKey(9)), lock: Some(20), key: Some("Made_Up_Key".into()), trap: Some("made_up_sting".into()) };
        let law = |authority: &str| GivenLaw { worldspace: here.clone(), authority: authority.into(), jail: jail.pos, evidence: Some(evidence) };

        give(app.world_mut(), &[(chest, thing)], Some(&law("telvanni")));
        let laws = app.world().resource::<ObjectLaws>().get(chest).cloned().expect("the chest has its law");
        assert_eq!(laws.ownership.owner, Owner::Actor(ActorKey(9)));
        assert!(laws.lock.as_ref().is_some_and(|l| l.locked && l.level == 20 && l.hp > 0));
        assert_eq!(laws.trap.source, Some(RecordId::new("made_up_sting")));
        let content = app.world().resource::<MwCrimeContent>();
        assert!(content.keys.contains(&RecordId::new("made_up_key")), "the player's bag is searched for it");
        assert!(content.never_take.contains(&evidence));
        let map = &app.world().resource::<MwJurisdictions>().0;
        let telvanni = jurisdiction_id("telvanni");
        assert_eq!(map.at(&jail), telvanni, "not the default");
        assert_eq!(map.jail_for(&telvanni, &jail).map(|m| m.place.clone()), Some(jail.clone()));

        give(app.world_mut(), &[], Some(&law("nobody's")));
        assert_eq!(app.world().resource::<MwJurisdictions>().0.at(&jail), telvanni, "an unknown law changes nothing");
    }
}
