//! `MA8g1`: who opens a lock, exactly.

use std::collections::HashMap;

use sf_nav::DoorState;
use sf_world::LinkId;
use tes3::esp::Npc;

use super::*;

fn npc(id: &str, faction: &str, rank: i8, items: &[&str]) -> Npc {
    let mut n = Npc { id: id.into(), faction: faction.into(), ..Npc::default() };
    n.data.rank = rank;
    n.inventory = items.iter().map(|i| (1, tes3::esp::FixedString((*i).to_owned()))).collect();
    n
}

#[test]
fn lock_openers_read_the_reference_fields_lowercase_and_blank_as_unset() {
    let l = LockOpeners::new(Some("Dralosa Athren"), Some("Hlaalu"), Some(3), Some(" "));
    assert_eq!(l, LockOpeners { owner: Some("dralosa athren".into()), faction: Some(("hlaalu".into(), 3)), key: None, keepers: vec![] });
    assert_eq!(LockOpeners::new(None, Some("Hlaalu"), None, Some("Key_X")).faction, Some(("hlaalu".into(), 0)));
    assert_eq!(LockOpeners::new(Some(""), None, None, None), LockOpeners::default());
}

#[test]
fn an_owner_a_faction_member_at_rank_or_a_key_holder_opens_and_nobody_else() {
    let owner = Opener::of_npc(&npc("Dralosa Athren", "", 0, &[]));
    assert_eq!(owner, Opener { id: "dralosa athren".into(), faction: None, items: Vec::new() });
    let house = LockOpeners::new(Some("dralosa athren"), None, None, None);
    assert!(house.opens(&owner));
    assert!(!house.opens(&Opener::of_npc(&npc("dralcea arethi", "", 0, &[]))));

    let hall = LockOpeners::new(None, Some("Hlaalu"), Some(2), None);
    assert!(hall.opens(&Opener::of_npc(&npc("a", "hlaalu", 2, &[]))), "at the rank");
    assert!(hall.opens(&Opener::of_npc(&npc("a", "HLAALU", 5, &[]))), "above it, any case");
    assert!(!hall.opens(&Opener::of_npc(&npc("a", "hlaalu", 1, &[]))), "below it");
    assert!(!hall.opens(&Opener::of_npc(&npc("a", "redoran", 9, &[]))), "another faction");
    assert!(!hall.opens(&owner), "no faction");

    let keyed = LockOpeners::new(None, None, None, Some("Key_Manor"));
    assert!(keyed.opens(&Opener::of_npc(&npc("a", "", 0, &["common_shirt_01", "key_manor"]))));
    assert!(!keyed.opens(&owner));
    assert!(!LockOpeners::default().opens(&owner), "a lock with no owner, faction or key opens for nobody");
}

#[test]
fn a_link_opens_only_when_every_refused_end_does_and_only_locked_reads_closed() {
    let (one, two, other) = (LinkId(1), LinkId(2), LinkId(3));
    let mine = LockOpeners::new(Some("me"), None, None, None);
    let theirs = LockOpeners::new(Some("them"), None, None, None);
    let openers = DoorOpeners(HashMap::from([(one, vec![mine.clone()]), (two, vec![mine, theirs]), (LinkId(4), Vec::new())]));
    let me = Opener::of_npc(&npc("me", "", 0, &[]));
    assert!(openers.opens(one, &me));
    assert!(!openers.opens(two, &me), "the far end is someone else's");
    assert!(!openers.opens(other, &me), "a link not listed opens for nobody");
    assert!(!openers.opens(LinkId(4), &me), "no ends listed: nobody");

    assert_eq!(openers.state_for(one, DoorState::Locked, Some(&me)), DoorState::Closed);
    assert_eq!(openers.state_for(one, DoorState::Locked, None), DoorState::Locked, "no opener (a creature)");
    assert_eq!(openers.state_for(two, DoorState::Locked, Some(&me)), DoorState::Locked);
    assert_eq!(openers.state_for(one, DoorState::Open, Some(&me)), DoorState::Open, "only Locked changes");
    assert_eq!(openers.state_for(other, DoorState::Closed, Some(&me)), DoorState::Closed);
}
