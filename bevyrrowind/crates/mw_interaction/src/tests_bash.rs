//! `IN37c1` bash core (interaction-adapter.md "Bashing (IN37c)"): the blow from strength, readiness and
//! the weapon (armed by condition, fists otherwise), the rules from every tunable and the GMST, fragile
//! contents, wear points, and the `bash` verb last and only while `locked`.
#![allow(clippy::float_cmp)] // the forces are exact in f32 (small integers and halves)

use sf_interaction::{TagId, VERB_BASH};
use sf_records::RecordId;
use tes3::esp::WeaponType as W;

use crate::activation::RecordClass;
use crate::bash::*;
use crate::breakable::kind;
use crate::defs::{CLASS_VERB_PRIORITY, POSE_VERB_PRIORITY, door_def};
use crate::material;

/// The vanilla strength GMSTs: `fDamageStrengthBase` 0.5, `fDamageStrengthMult` 0.1 (str term 1.0 at 50).
fn facts(strength: f32, drawn: bool, weapon: Option<HeldWeapon>) -> BlowFacts {
    BlowFacts { strength, drawn, weapon, str_base: 0.5, str_mult: 0.1 }
}

fn club(condition: i32) -> HeldWeapon {
    HeldWeapon { kind: W::BluntOneHand, best_max: 14.0, condition, max_condition: 100 }
}

#[test]
fn armed_blow_scales_with_condition_and_strength() {
    let p = BashParams::default();
    let full = blow(&facts(50.0, true, Some(club(100))), &p);
    assert_eq!((full.force, full.kind, full.bare_handed), (14.0, kind::BLUNT, false));
    assert_eq!(blow(&facts(50.0, true, Some(club(50))), &p).force, 7.0);
    assert_eq!(blow(&facts(100.0, true, Some(club(100))), &p).force, 21.0);
    // A blade's kind is blade (the rules halve it).
    let sword = HeldWeapon { kind: W::LongBladeOneHand, ..club(100) };
    assert_eq!(blow(&facts(50.0, true, Some(sword)), &p).kind, kind::BLADE);
}

#[test]
fn fists_when_sheathed_marksman_or_broken() {
    let p = BashParams::default();
    let bow = HeldWeapon { kind: W::MarksmanBow, ..club(100) };
    for f in [facts(50.0, false, Some(club(100))), facts(50.0, true, Some(bow)), facts(50.0, true, Some(club(0))), facts(50.0, true, None)] {
        let b = blow(&f, &p);
        assert_eq!((b.force, b.kind, b.bare_handed), (4.0, kind::HAND, true), "{f:?}");
    }
}

#[test]
fn weapon_kinds() {
    for t in [W::BluntOneHand, W::BluntTwoClose, W::BluntTwoWide] {
        assert_eq!(weapon_kind(t), Some(kind::BLUNT), "{t:?}");
    }
    for t in [W::ShortBladeOneHand, W::LongBladeOneHand, W::LongBladeTwoClose, W::SpearTwoWide, W::AxeOneHand, W::AxeTwoHand] {
        assert_eq!(weapon_kind(t), Some(kind::BLADE), "{t:?}");
    }
    for t in [W::MarksmanBow, W::MarksmanCrossbow, W::MarksmanThrown, W::Arrow, W::Bolt] {
        assert_eq!(weapon_kind(t), None, "{t:?}");
    }
}

#[test]
fn rules_map_every_tunable_and_the_gmst() {
    let p = BashParams {
        enabled: true,
        blunt: 1.25,
        blade: 0.75,
        hand: 0.5,
        threshold_metal: 11.0,
        threshold_stone: 16.0,
        self_per_force: 0.5,
        contents_risk_per_force: 0.01,
        contents_risk_max: 0.3,
        fist_force: 5.0,
    };
    let r = bash_rules(&p, 0.1);
    assert_eq!(r.bare_kind, Some(kind::HAND));
    assert_eq!(r.kind_factor.len(), 3);
    assert_eq!(r.kind_factor[&kind::BLUNT], 1.25);
    assert_eq!(r.kind_factor[&kind::BLADE], 0.75);
    assert_eq!(r.kind_factor[&kind::HAND], 0.5);
    assert_eq!(r.threshold.len(), 2);
    assert_eq!(r.threshold[&material::METAL], 11.0);
    assert_eq!(r.threshold[&material::STONE], 16.0);
    assert_eq!(r.self_per_force, 0.5);
    assert_eq!(r.wear_per_force, 0.1);
    assert_eq!(r.contents_risk_per_force, 0.01);
    assert_eq!(r.contents_risk_max, 0.3);
    // The fist force reaches the blow.
    assert_eq!(blow(&facts(50.0, false, None), &p).force, 5.0);
    // The defaults are the declarations (interaction-adapter.md "InteractionBashRules").
    let d = BashParams::default();
    assert!(d.enabled);
    assert_eq!((d.blunt, d.blade, d.hand), (1.0, 0.5, 1.0));
    assert_eq!((d.threshold_metal, d.threshold_stone), (10.0, 15.0));
    assert_eq!((d.self_per_force, d.contents_risk_per_force, d.contents_risk_max, d.fist_force), (0.25, 0.005, 0.2, 4.0));
    // A max-14 blunt at Strength 50 forces a dwemer door; a blade (x0.5 = 7) does not.
    let r = bash_rules(&d, 0.1);
    let door = Some(material::METAL);
    let hit = |b| sf_interaction::bash(&r, &b, door).lock_damage;
    assert_eq!(hit(blow(&facts(50.0, true, Some(club(100))), &d)), 14);
    assert_eq!(hit(blow(&facts(50.0, true, Some(HeldWeapon { kind: W::LongBladeOneHand, ..club(100) })), &d)), 0);
}

#[test]
fn fragile_contents() {
    assert!(fragile(&crate::break_class::tests::SHIPPED, RecordClass::Alchemy, "p_restore_health_s"));
    assert!(fragile(&crate::break_class::tests::SHIPPED, RecordClass::MiscItem, "misc_de_glass_green_01"));
    assert!(fragile(&crate::break_class::tests::SHIPPED, RecordClass::MiscItem, "misc_com_redware_cup"));
    assert!(!fragile(&crate::break_class::tests::SHIPPED, RecordClass::Weapon, "iron club"));
    assert!(!fragile(&crate::break_class::tests::SHIPPED, RecordClass::MiscItem, "misc_dwrv_bowl00"));
    assert!(!fragile(&crate::break_class::tests::SHIPPED, RecordClass::MiscItem, "misc_com_wood_spoon_01"));
}

#[test]
fn wear_points_floor_at_one_and_cap_at_condition() {
    assert_eq!(wear_points(1.4, 50), 1);
    assert_eq!(wear_points(0.2, 50), 1);
    assert_eq!(wear_points(5.0, 3), 3);
    assert_eq!(wear_points(0.0, 50), 0);
    assert_eq!(wear_points(f32::NAN, 50), 0);
    assert_eq!(wear_points(2.0, 0), 0);
}

#[test]
fn bash_verb_is_last_and_needs_locked() {
    const { assert!(BASH_PRIORITY < POSE_VERB_PRIORITY && POSE_VERB_PRIORITY < CLASS_VERB_PRIORITY) };
    let door = door_def(&RecordId::new("ex_door_01"), glam::Vec3::ZERO);
    let before = door.verbs.len();
    let bashed = with_bash(door);
    assert_eq!(bashed.verbs.len(), before + 1);
    let v = bashed.verbs.last().expect("bash");
    assert_eq!((v.verb, v.priority), (VERB_BASH, BASH_PRIORITY));
    assert!(!v.requires.matches(&[]));
    assert!(v.requires.matches(&[LOCKED]));
    assert_eq!(LOCKED, TagId::of("locked"));
    // Once only.
    assert_eq!(with_bash(bashed).verbs.len(), before + 1);
}

#[test]
fn bash_def_is_class_verb_plus_bash_with_hard_material() {
    let chest = bash_def(&RecordId::new("chest_small_01"), RecordClass::Container);
    let verbs: Vec<_> = chest.verbs.iter().map(|v| (v.verb, v.priority)).collect();
    assert_eq!(verbs, [(TagId::of("open"), CLASS_VERB_PRIORITY), (VERB_BASH, BASH_PRIORITY)]);
    assert!(chest.slots.is_empty() && chest.destructible.is_none() && chest.carry.is_none());
    assert_eq!(chest.material, None, "wood stays None");
    let door = bash_def(&RecordId::new("in_dwrv_door00"), RecordClass::Door);
    assert_eq!(door.verbs[0].verb, TagId::of("open"));
    assert_eq!(door.material, Some(material::METAL));
    assert_eq!(bash_material("in_stone_door_01"), Some(material::STONE));
    assert_eq!(bash_material("furn_basket_01"), None, "straw is not a bash material");
}
