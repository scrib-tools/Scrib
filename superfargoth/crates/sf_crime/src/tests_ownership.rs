//! `LW1` ownership tests (crime.md "Tests", Ownership): exact verdicts.

use sf_ids::ActorKey;
use sf_records::RecordId;

use crate::{
    ActorTargetState, Owner, OwnerCtx, OwnerKey, OwnerRules, Ownership, OwnershipVerdict, StandardOwnership, StandardUse,
    UseCtx, UseRules, UseVerdict,
};

const TAKER: ActorKey = ActorKey(1);
const ARRILLE: ActorKey = ActorKey(7);

fn fighters() -> RecordId {
    RecordId::new("Fighters Guild")
}

fn owned_for(ownership: &Ownership, rank: Option<i32>, lifted: bool) -> OwnershipVerdict {
    StandardOwnership.owned_for(&OwnerCtx { ownership, taker: TAKER, rank, lifted })
}

fn actor_owned() -> Ownership {
    Ownership { owner: Owner::Actor(ARRILLE), lifted_by: None }
}

fn faction_owned() -> Ownership {
    Ownership { owner: Owner::Faction { id: fighters(), min_rank: 3 }, lifted_by: Some(RecordId::new("GuildLift")) }
}

#[test]
fn actor_owned_is_owned_with_the_owner_as_victim() {
    assert_eq!(
        owned_for(&actor_owned(), None, false),
        OwnershipVerdict::Owned { owner: OwnerKey::Actor(ARRILLE), victim: Some(ARRILLE) }
    );
}

#[test]
fn own_property_and_unowned_are_free() {
    let mine = Ownership { owner: Owner::Actor(TAKER), lifted_by: None };
    assert_eq!(owned_for(&mine, None, false), OwnershipVerdict::Free);
    assert_eq!(owned_for(&Ownership::default(), None, false), OwnershipVerdict::Free);
}

#[test]
fn faction_rank_gate_is_inclusive() {
    let owned = OwnershipVerdict::Owned { owner: OwnerKey::Faction(fighters()), victim: None };
    assert_eq!(owned_for(&faction_owned(), Some(2), false), owned);
    assert_eq!(owned_for(&faction_owned(), Some(3), false), OwnershipVerdict::Free);
    assert_eq!(owned_for(&faction_owned(), Some(9), false), OwnershipVerdict::Free);
    // A non-member is never free.
    assert_eq!(owned_for(&faction_owned(), None, false), owned);
}

#[test]
fn a_lifting_global_frees_actor_and_faction_ownership() {
    assert_eq!(owned_for(&actor_owned(), None, true), OwnershipVerdict::Free);
    assert_eq!(owned_for(&faction_owned(), None, true), OwnershipVerdict::Free);
}

#[test]
fn a_container_hands_its_owner_to_its_contents_and_an_actor_owns_its_inventory() {
    let chest = faction_owned();
    assert_eq!(Ownership::contents_of(&chest), chest);
    assert_eq!(Ownership::inventory_of(ARRILLE), actor_owned());
    assert_eq!(
        owned_for(&Ownership::contents_of(&chest), Some(1), false),
        OwnershipVerdict::Owned { owner: OwnerKey::Faction(fighters()), victim: None }
    );
}

fn use_ctx(verdict: OwnershipVerdict, actor: Option<ActorTargetState>, never_take: bool) -> UseCtx {
    UseCtx { verdict, actor, never_take }
}

#[test]
fn use_allowed_follows_ownership_for_objects() {
    let owned = owned_for(&actor_owned(), None, false);
    assert_eq!(
        StandardUse.use_allowed(&use_ctx(owned, None, false)),
        UseVerdict::Crime { owner: Some(OwnerKey::Actor(ARRILLE)), victim: Some(ARRILLE) }
    );
    assert!(StandardUse.use_allowed(&use_ctx(OwnershipVerdict::Free, None, false)).is_allowed());
}

#[test]
fn dead_or_fighting_actors_are_free_helpless_ones_are_not() {
    let owned = || owned_for(&Ownership::inventory_of(ARRILLE), None, false);
    let crime = UseVerdict::Crime { owner: Some(OwnerKey::Actor(ARRILLE)), victim: Some(ARRILLE) };
    let verdict = |s| StandardUse.use_allowed(&use_ctx(owned(), Some(s), false));
    assert!(verdict(ActorTargetState::Dead).is_allowed());
    assert!(verdict(ActorTargetState::InCombat).is_allowed());
    assert_eq!(verdict(ActorTargetState::KnockedOut), crime);
    assert_eq!(verdict(ActorTargetState::Sleeping), crime);
    assert_eq!(verdict(ActorTargetState::Awake), crime);
}

#[test]
fn never_take_is_always_a_crime() {
    assert_eq!(
        StandardUse.use_allowed(&use_ctx(OwnershipVerdict::Free, None, true)),
        UseVerdict::Crime { owner: None, victim: None }
    );
    // Even a dead owner's never-take chest.
    let owned = owned_for(&actor_owned(), None, false);
    assert!(!StandardUse.use_allowed(&use_ctx(owned, Some(ActorTargetState::Dead), true)).is_allowed());
}
