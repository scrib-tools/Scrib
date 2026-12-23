//! `LW7` host save tests (crime.md "Saves", crime-locks.md "Saves"): the overlay and the ledgers
//! round trip, reverting to the base leaves the overlay, entries for unloaded cells wait for their
//! base, and an absent player's law is kept and handed over when it joins.

use sf_crime::{CrimeSave, ObjectLaw, ObjectLawSave, PlayerLaw, TrapState};
use sf_ids::{PlayerId, PlayerKey};
use sf_script_bevy::PLAYER;
use sf_script_bevy::sf_script::Handle;
use sf_records::RecordId;
use sf_world::PlacementId;

use super::*;
use crate::tests_host::{CHEST, CUPBOARD, DOOR, P1_HANDLE, app, law, open, p1, player, rid, tags, taken, tick};

fn played() -> App {
    let mut a = app();
    open(&mut a, &[P1_HANDLE], DOOR);
    open(&mut a, &[PLAYER], CHEST);
    let cupboard = TakenFrom::Holder(sf_rpg::Holder::Actor(sf_ids::ActorKey(CUPBOARD.0)));
    a.world_mut().write_message(taken(p1(), cupboard, "silver_cup", 2, 10, false));
    tick(&mut a);
    a
}

#[test]
fn the_overlay_and_ledgers_round_trip_and_a_revert_leaves_the_overlay() {
    let mut a = played();
    let save = crime_save(a.world()).expect("something to save");
    assert_eq!(save.check(), Ok(()));
    let objects: Vec<(PlacementId, bool, Option<Option<RecordId>>)> =
        save.objects.iter().map(|o| (o.object, o.lock.as_ref().is_some_and(|l| !l.locked), o.trap.clone())).collect();
    assert_eq!(objects, vec![(DOOR, true, None), (CHEST, false, Some(None))]);
    assert!(save.objects.iter().all(|o| o.ownership.is_none()), "unchanged fields are not saved");
    let p1_law = &save.players[&PlayerKey(2)];
    assert_eq!(p1_law.stolen.stolen_count(&rid("silver_cup")), 2);
    assert_eq!(save.players.len(), 1, "player 0 stole nothing");

    // A fresh game loads it into the same state and saves it again unchanged.
    let mut b = app();
    crime_load(b.world_mut(), save.clone());
    tick(&mut b);
    assert_eq!(crime_save(b.world()), Some(save.clone()));
    assert_eq!(law(&b, DOOR), law(&a, DOOR));
    assert_eq!(law(&b, CHEST), law(&a, CHEST));
    assert!(tags(&b, DOOR).is_empty() && tags(&b, CHEST).is_empty(), "the loaded state reaches the tags");
    assert_eq!(b.world().resource::<StolenLedgers>().get(p1()).map(|l| l.stolen_count(&rid("silver_cup"))), Some(2));

    // Relocking the door as content had it (level 30, its key, full hp) removes it from the overlay.
    a.world_mut().write_message(CrimeCommand::Lock { object: DOOR, level: Some(30) });
    tick(&mut a);
    let objects: Vec<PlacementId> = crime_save(a.world()).expect("chest and ledger").objects.iter().map(|o| o.object).collect();
    assert_eq!(objects, vec![CHEST]);

    // Loading an empty save is a full replace: content state, no ledgers.
    crime_load(b.world_mut(), CrimeSave::default());
    tick(&mut b);
    assert_eq!(crime_save(b.world()), None);
    assert_eq!(tags(&b, CHEST), vec![sf_interaction::TagId::of(sf_crime::TAG_TRAPPED)]);
}

#[test]
fn an_entry_for_an_unloaded_cell_waits_for_its_base() {
    let far = PlacementId(99);
    let entry = ObjectLawSave { object: far, lock: None, trap: Some(None), ownership: None };
    let mut laws = ObjectLaws::default();
    laws.restore(vec![entry.clone()]);
    assert!(laws.get(far).is_none());
    assert_eq!(laws.overlay(), vec![entry], "saved again as it is");
    laws.insert_base(far, ObjectLaw { trap: TrapState { source: Some(rid("trap_frost")) }, ..ObjectLaw::default() });
    assert_eq!(laws.get(far).map(|l| l.trap.source.clone()), Some(None));
    assert_eq!(laws.overlay().len(), 1);
}

#[test]
fn an_absent_players_law_is_kept_and_handed_over_when_it_joins() {
    let mut a = played();
    let mut save = crime_save(a.world()).expect("save");
    let stolen = save.players[&PlayerKey(2)].stolen.clone();
    save.players.insert(PlayerKey(3), PlayerLaw { stolen, ..PlayerLaw::default() });
    let mut b = app();
    crime_load(b.world_mut(), save.clone());
    tick(&mut b);
    assert_eq!(b.world().resource::<HeldLaw>().0.len(), 1, "player 3 has not joined");
    assert_eq!(crime_save(b.world()), Some(save));
    let p2 = PlayerId::new(2).expect("player 2");
    b.world_mut().resource_mut::<CrimeView>().players.push(player(p2, 3, Handle(600)));
    tick(&mut b);
    assert!(b.world().resource::<HeldLaw>().0.is_empty());
    assert_eq!(b.world().resource::<StolenLedgers>().get(p2).map(|l| l.stolen_count(&rid("silver_cup"))), Some(2));
    let _ = &mut a;
}

/// What was made in play has no base, before a save or after: its owner is known all the same, and saved again as it is.
#[test]
fn a_spilled_piece_keeps_its_owner_over_a_load() {
    let (chest, piece, free) = (PlacementId(98), PlacementId(97), PlacementId(96));
    let ownership = sf_crime::Ownership { owner: sf_crime::Owner::Actor(sf_rpg::ActorKey(12)), lifted_by: None };
    let trap = TrapState { source: Some(rid("trap_frost")) };
    let mut laws = ObjectLaws::default();
    laws.insert_base(chest, ObjectLaw { ownership: ownership.clone(), trap, ..ObjectLaw::default() });
    laws.pass_on(chest, piece);
    laws.pass_on(free, PlacementId(95));
    let whose = ObjectLaw { ownership, ..ObjectLaw::default() };
    assert_eq!((laws.get(piece), laws.get(PlacementId(95))), (Some(&whose), None));
    let saved = laws.overlay();
    let mut loaded = ObjectLaws::default();
    loaded.restore(saved.clone());
    assert_eq!((loaded.get(piece), loaded.overlay()), (Some(&whose), saved));
    loaded.restore(Vec::new());
    assert!(loaded.get(piece).is_none(), "a save from before it broke");
}
