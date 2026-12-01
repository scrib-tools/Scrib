//! `AI21c` exact tests: [`MwRelations`]'s relation per case (owner, guard, faction by group owner, by the
//! owning NPC, by the actor, stranger) and [`ActorTie::of`]'s record reading.

use glam::DVec3;
use sf_ai::{Concern, ConcernId, ConcernKindId, ConcernObject, ConcernRelation, PerceptTarget, RelationOf};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_world::WorldspaceId;

use crate::relations::{ActorTie, MwRelations, faction_key};

const OWNER: ActorKey = ActorKey(1);
const GUARD: ActorKey = ActorKey(2);
const MATE: ActorKey = ActorKey(3);
const STRANGER: ActorKey = ActorKey(4);
const OWNER_GUARD: ActorKey = ActorKey(5);

fn concern(owner: Option<ActorKey>, owner_group: Option<u64>, object: Option<ConcernObject>) -> Concern {
    Concern {
        id: ConcernId(0),
        kind: ConcernKindId(0),
        object,
        room: None,
        owner,
        owner_group,
        space: WorldspaceId::new("w"),
        at: WorldPos::from_f64(DVec3::ZERO),
        culprit: None,
        known_by: Vec::new(),
        severity: 0.5,
        born: 0,
        last: 0,
        ttl_s: 60.0,
        count: 1,
        claimed_by: None,
    }
}

fn relations() -> MwRelations {
    let mut r = MwRelations::default();
    r.set(OWNER, ActorTie::of("Commoner", "Hlaalu"));
    r.set(GUARD, ActorTie::of("Guard", "Hlaalu"));
    r.set(MATE, ActorTie::of("Trader Service", "hlaalu "));
    r.set(STRANGER, ActorTie::of("Commoner", "Redoran"));
    r.set(OWNER_GUARD, ActorTie::of("guard", ""));
    r
}

#[test]
fn ties_read_class_and_faction_like_the_records() {
    assert_eq!(ActorTie::of("Guard", ""), ActorTie { guard: true, faction: None });
    assert_eq!(ActorTie::of(" guard ", "Hlaalu"), ActorTie { guard: true, faction: faction_key("hlaalu") });
    assert_eq!(ActorTie::of("Commoner", "\0"), ActorTie::default());
    assert_eq!(faction_key("Hlaalu"), faction_key(" hlaalu\0"));
    assert_ne!(faction_key("Hlaalu"), faction_key("Redoran"));
    assert_eq!(faction_key(""), None);
}

#[test]
fn group_owned_object_relation_per_observer() {
    let r = relations();
    let door = concern(None, faction_key("Hlaalu"), None);
    assert_eq!(r.relation(GUARD, &door), ConcernRelation::Guard, "a guard's duty outranks its faction");
    assert_eq!(r.relation(MATE, &door), ConcernRelation::Faction);
    assert_eq!(r.relation(OWNER, &door), ConcernRelation::Faction, "no actor owner: a member is a faction-mate");
    assert_eq!(r.relation(STRANGER, &door), ConcernRelation::Stranger);
    assert_eq!(r.relation(ActorKey(99), &door), ConcernRelation::Stranger, "no tie known");
}

#[test]
fn actor_owned_object_relation_per_observer() {
    let r = relations();
    let chest = concern(Some(OWNER), None, None);
    assert_eq!(r.relation(OWNER, &chest), ConcernRelation::Owner);
    assert_eq!(r.relation(MATE, &chest), ConcernRelation::Faction, "the owning NPC's faction");
    assert_eq!(r.relation(GUARD, &chest), ConcernRelation::Guard);
    assert_eq!(r.relation(STRANGER, &chest), ConcernRelation::Stranger);
    let guards_own = concern(Some(OWNER_GUARD), None, None);
    assert_eq!(r.relation(OWNER_GUARD, &guards_own), ConcernRelation::Owner, "owning outranks guarding");
    assert_eq!(r.relation(MATE, &guards_own), ConcernRelation::Stranger, "the owner has no faction");
}

#[test]
fn actor_concern_relation_is_to_the_actor() {
    let r = relations();
    let drawn = concern(None, None, Some(ConcernObject::Actor(PerceptTarget::Actor(OWNER))));
    assert_eq!(r.relation(MATE, &drawn), ConcernRelation::Faction);
    assert_eq!(r.relation(STRANGER, &drawn), ConcernRelation::Stranger);
    assert_eq!(r.relation(GUARD, &drawn), ConcernRelation::Guard);
    let player = concern(None, None, Some(ConcernObject::Actor(PerceptTarget::Player(sf_ids::PlayerKey(0)))));
    assert_eq!(r.relation(MATE, &player), ConcernRelation::Stranger, "the player's factions are not read");
}

#[test]
fn faction_is_never_matched_on_no_faction() {
    let mut r = MwRelations::default();
    r.set(OWNER, ActorTie::default());
    r.set(STRANGER, ActorTie::default());
    assert_eq!(r.relation(STRANGER, &concern(Some(OWNER), None, None)), ConcernRelation::Stranger);
    assert_eq!(r.len(), 2);
}
