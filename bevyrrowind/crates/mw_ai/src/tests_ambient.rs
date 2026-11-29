//! `AI27d`: who shelters, public occupants, and the Modern rules (`ambient.rs`).

use std::collections::BTreeSet;

use sf_ai::{ActorKey, AmbientRules, NightEdges};
use sf_world::PlacementId;
use tes3::esp::{AiPackage, AiTravelPackage, AiWanderPackage, Npc, NpcFlags, ServiceFlags, TravelDestination};

use crate::ambient::{MorrowindAmbientRules, NoShelter, is_public_occupant, shelter_veto};

fn wanderer(distance: u16) -> Npc {
    Npc {
        id: "commoner".into(),
        class: "Commoner".into(),
        ai_packages: vec![AiPackage::Wander(AiWanderPackage { distance, ..AiWanderPackage::default() })],
        ..Npc::default()
    }
}

#[test]
fn shelter_vetoes_in_order() {
    let base = wanderer(512);
    assert_eq!(shelter_veto(&base), None);
    let cases: Vec<(Npc, Option<NoShelter>)> = vec![
        (wanderer(0), Some(NoShelter::NoWander)),
        (Npc { ai_packages: vec![], ..base.clone() }, Some(NoShelter::NoWander)),
        (
            Npc { ai_packages: vec![AiPackage::Travel(AiTravelPackage { location: [0.0; 3], reset: 0 })], ..base.clone() },
            Some(NoShelter::NoWander),
        ),
        (Npc { npc_flags: NpcFlags::ESSENTIAL, ..base.clone() }, Some(NoShelter::Essential)),
        // Essential is checked before the script.
        (Npc { npc_flags: NpcFlags::ESSENTIAL, script: "questscript".into(), ..base.clone() }, Some(NoShelter::Essential)),
        (Npc { script: "questScript".into(), ..base.clone() }, Some(NoShelter::Scripted)),
        // NoLore only flags dialogue.
        (Npc { script: "NoLore".into(), ..base.clone() }, None),
        (Npc { script: "  ".into(), ..base.clone() }, None),
        (Npc { class: "guard".into(), ..base.clone() }, Some(NoShelter::Guard)),
        (Npc { travel_destinations: vec![TravelDestination::default()], ..base.clone() }, Some(NoShelter::TravelService)),
        (Npc { class: "Guard".into(), travel_destinations: vec![TravelDestination::default()], ..base.clone() }, Some(NoShelter::Guard)),
    ];
    for (i, (npc, want)) in cases.iter().enumerate() {
        assert_eq!(shelter_veto(npc), *want, "case {i}: {npc:?}");
    }
}

#[test]
fn public_occupants_are_publicans_and_serving_temple_or_guild_npcs() {
    let npc = |class: &str, faction: &str, services: ServiceFlags| {
        let mut n = Npc { class: class.into(), faction: faction.into(), ..Npc::default() };
        n.ai_data.services = services;
        n
    };
    let none = ServiceFlags::empty();
    assert!(is_public_occupant(&npc("Publican", "", none)));
    assert!(is_public_occupant(&npc("publican", "Camonna Tong", none)));
    assert!(is_public_occupant(&npc("Priest", "Temple", ServiceFlags::OFFERS_SPELLS)));
    assert!(is_public_occupant(&npc("Healer", "Imperial Cult", ServiceFlags::OFFERS_SPELLS)));
    assert!(is_public_occupant(&npc("Mage", "mages guild", ServiceFlags::OFFERS_SPELLMAKING)));
    assert!(is_public_occupant(&npc("Smith", "Fighters Guild", ServiceFlags::OFFERS_REPAIRS)));
    assert!(is_public_occupant(&npc("Warrior", "Fighters Guild", ServiceFlags::OFFERS_TRAINING)));
    assert!(is_public_occupant(&npc("Enchanter", "Mages Guild", ServiceFlags::OFFERS_ENCHANTING)));
    // A guild member with no service, a trader outside the factions, a commoner: private.
    assert!(!is_public_occupant(&npc("Mage", "Mages Guild", none)));
    assert!(!is_public_occupant(&npc("Mage", "Mages Guild", ServiceFlags::BARTERS_BOOKS)));
    assert!(!is_public_occupant(&npc("Trader", "Hlaalu", ServiceFlags::OFFERS_SPELLS)));
    assert!(!is_public_occupant(&npc("Commoner", "", none)));
}

#[test]
fn modern_rules_answer_from_the_index_and_the_rounds() {
    let night = NightEdges { dusk_h: 19.0, dawn_h: 6.0 };
    let rules = MorrowindAmbientRules::new(night, BTreeSet::from([ActorKey(1), ActorKey(2)]))
        .with_round(ActorKey(9), vec![PlacementId(30), PlacementId(31)]);
    assert_eq!(rules.night(), night);
    assert!(rules.shelters(ActorKey(1)) && rules.shelters(ActorKey(2)));
    assert!(!rules.shelters(ActorKey(9)) && !rules.shelters(ActorKey(3)));
    assert_eq!(rules.lamp_round(ActorKey(9)), [PlacementId(30), PlacementId(31)]);
    assert!(rules.lamp_round(ActorKey(1)).is_empty());
}
