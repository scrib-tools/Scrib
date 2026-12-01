//! `MA5`: the awareness check against its formula (`awareness.rs`; cases from crime-adapter history, "Awareness").

use std::f32::consts::{FRAC_PI_2, PI};

use crate::awareness::{
    AwarenessGmst, Geometry, Observer, Sneaker, awareness_check, classic_concealment, observer_term, target_term,
};

/// The cases' settings: a fatigue term of exactly 1 at full fatigue.
fn gmst() -> AwarenessGmst {
    AwarenessGmst {
        skill_mult: 0.75,
        boot_mult: 0.5,
        distance_base: 0.5,
        distance_mult: 0.002,
        view_mult: 1.5,
        no_view_mult: 0.5,
        fatigue_base: 1.0,
        fatigue_mult: 0.5,
    }
}

fn sneaker() -> Sneaker {
    Sneaker { sneaking: true, sneak: 40.0, agility: 50.0, luck: 50.0, fatigue: 100.0, fatigue_max: 100.0, ..Sneaker::default() }
}

fn observer() -> Observer {
    Observer { sneak: 30.0, agility: 40.0, luck: 40.0, fatigue: 80.0, fatigue_max: 80.0, ..Observer::default() }
}

fn at(angle: f32) -> Geometry {
    Geometry { distance_units: 500.0, angle_rad: Some(angle) }
}

/// The first roll (0..=99) that notices, 100 for none.
fn first_noticing(t: &Sneaker, o: &Observer, g: &Geometry) -> u8 {
    (0..=99).find(|r| awareness_check(&gmst(), t, o, g, *r)).unwrap_or(100)
}

#[test]
fn sneaking_in_front_and_behind_match_the_formula() {
    let (t, o) = (sneaker(), observer());
    // x = (0.75 × 40 + 0.2 × 50 + 0.1 × 50) × (0.5 + 0.002 × 500) × 1 = 45 × 1.5.
    assert!((target_term(&gmst(), &t, 500.0) - 67.5).abs() < 1e-4);
    // obsTerm = 30 + 8 + 4 = 42; in front × 1.5, behind × 0.5.
    assert!((observer_term(&gmst(), &o, Some(0.0)) - 63.0).abs() < 1e-4);
    assert!((observer_term(&gmst(), &o, Some(PI)) - 21.0).abs() < 1e-4);
    assert!((classic_concealment(&gmst(), &t, &o, &at(0.0)) - 4.5).abs() < 1e-4);
    assert_eq!(first_noticing(&t, &o, &at(0.0)), 5, "in front: roll 4 safe, 5 seen");
    assert_eq!(first_noticing(&t, &o, &at(PI)), 47, "behind: target 46.5, roll 46 safe, 47 seen");
    assert_eq!(first_noticing(&t, &o, &at(FRAC_PI_2)), 5, "exactly 90 degrees is still in view");
}

#[test]
fn not_sneaking_invisibility_and_a_dead_observer() {
    let o = observer();
    let upright = Sneaker { sneaking: false, ..sneaker() };
    assert!(target_term(&gmst(), &upright, 500.0).abs() < 1e-6, "not sneaking: no sneak term");
    assert_eq!(first_noticing(&upright, &o, &at(PI)), 0, "seen on any roll");
    let invisible = Sneaker { invisibility: 1.0, ..sneaker() };
    assert!((classic_concealment(&gmst(), &invisible, &o, &at(0.0)) - 104.5).abs() < 1e-4);
    assert_eq!(first_noticing(&invisible, &o, &at(0.0)), 100, "never seen");
    let dead = Observer { out: true, ..o };
    assert_eq!(first_noticing(&upright, &dead, &at(0.0)), 100, "a dead or disabled observer never notices");
}

#[test]
fn boots_chameleon_blind_fatigue_and_no_facing_enter_as_written() {
    let g = gmst();
    let o = observer();
    // Boots: + weight × fSneakBootMult inside the sneak term (× distance term 1.5).
    let booted = Sneaker { boot_weight: 20.0, ..sneaker() };
    assert!((target_term(&g, &booted, 500.0) - (45.0 + 10.0) * 1.5).abs() < 1e-4);
    // Chameleon adds after the product; it counts while standing too.
    let chameleon = Sneaker { sneaking: false, chameleon: 30.0, ..sneaker() };
    assert!((target_term(&g, &chameleon, 500.0) - 30.0).abs() < 1e-4);
    // Fatigue: base - mult × (1 - ratio); half fatigue = 0.75; a max that floors to 0 reads full.
    assert!((g.fatigue_term(50.0, 100.0) - 0.75).abs() < 1e-6);
    assert!((g.fatigue_term(-10.0, 100.0) - 0.5).abs() < 1e-6, "never below an empty pool");
    assert!((g.fatigue_term(0.0, 0.5) - 1.0).abs() < 1e-6);
    let tired = Sneaker { fatigue: 50.0, ..sneaker() };
    assert!((target_term(&g, &tired, 500.0) - 67.5 * 0.75).abs() < 1e-4);
    // Blind takes from the observer term; an observer with no facing has none at all.
    let blind = Observer { blind: 12.0, ..o };
    assert!((observer_term(&g, &blind, Some(0.0)) - 30.0 * 1.5).abs() < 1e-4);
    assert!(observer_term(&g, &o, None).abs() < 1e-6, "no facing: no observer term");
    let far = Geometry { distance_units: 2000.0, angle_rad: Some(0.0) };
    assert!((target_term(&g, &sneaker(), far.distance_units) - 45.0 * 4.5).abs() < 1e-3, "distance term 0.5 + 4");
}

#[test]
fn the_vanilla_settings_are_openmw_defaults() {
    let d = AwarenessGmst::default();
    assert_eq!(
        (d.skill_mult, d.boot_mult, d.distance_base, d.distance_mult, d.view_mult, d.no_view_mult, d.fatigue_base, d.fatigue_mult),
        (1.0, -1.0, 0.5, 0.002, 1.5, 0.5, 1.25, 0.5)
    );
    // An empty db reads every fallback.
    let mut db = sf_records::RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    assert_eq!(AwarenessGmst::from_db(&db), d);
}
