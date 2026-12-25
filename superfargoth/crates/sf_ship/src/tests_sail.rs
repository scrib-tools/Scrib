//! Sails, rudder and anchor by themselves.

#![allow(clippy::float_cmp)] // what must be exactly nothing, or exactly mirrored

use std::f32::consts::PI;

use super::*;
use crate::tests::raft;

const SAIL: Sail = Sail { at: Vec3::new(0.0, 6.0, 0.0), area_m2: 100.0, swing_deg: 90.0, yard: Vec3::ZERO, drawn_m2: 0.0 };

/// At rest, the wind of 10 m/s blowing `off` radians from dead astern.
fn wind(off: f32) -> Motion {
    let wind = glam::Quat::from_rotation_y(off) * Vec3::NEG_Z * 10.0;
    Motion { rotation: glam::Quat::IDENTITY, velocity: Vec3::ZERO, spin: Vec3::ZERO, mass_center: Vec3::Y, wind }
}

fn ahead(yard: f32, set: f32, motion: &Motion, forgiving: f32) -> f32 {
    -SAIL.push(Trim { set, yard }, motion, forgiving).force.z
}

#[test]
fn a_sail_pulls_best_at_half_the_winds_angle_and_not_at_all_dead_against_it() {
    let full = ahead(0.0, 1.0, &wind(0.0), 0.0);
    assert!((full - 0.5 * 1.2 * 1.2 * 100.0 * 100.0).abs() < 1.0, "{full}");
    for off in [0.5_f32, 1.0, 1.6, 2.4] {
        let at = |angle: f32| ahead(angle / (0.5 * PI), 1.0, &wind(off), 0.0);
        let best = at(0.5 * off);
        assert!(best > at(0.5 * off - 0.2) && best > at(0.5 * off + 0.2), "wind {off}");
        assert!((best / full - f32::midpoint(1.0, off.cos())).abs() < 1e-3);
        assert!((ahead(-0.5 * off / (0.5 * PI), 1.0, &wind(-off), 0.0) - best).abs() < 0.1, "left mirrors right");
    }
    assert!((-10_i16..=10).all(|i| ahead(f32::from(i) / 10.0, 1.0, &wind(PI), 0.0) < 1e-2));
}

#[test]
fn no_wind_or_no_sail_no_pull_and_a_forgiving_ship_creeps_against_the_wind() {
    let calm = Motion { wind: Vec3::ZERO, ..wind(0.0) };
    assert_eq!(ahead(0.0, 1.0, &calm, 0.5), 0.0);
    assert_eq!(ahead(0.0, 0.0, &wind(0.0), 0.5), 0.0);
    assert!(ahead(0.0, 1.0, &wind(PI), 0.0) < 0.0, "blown backwards");
    assert!(ahead(0.0, 1.0, &wind(PI), 0.1) > 0.0);
    let fast = Motion { velocity: Vec3::NEG_Z * 10.0, ..wind(0.0) };
    assert_eq!(ahead(0.0, 1.0, &fast, 1.0), 0.0, "no faster than the wind");
}

#[test]
fn the_rudder_needs_way_and_water_and_turns_the_other_way_astern() {
    let rudder = Rudder { at: Vec3::Z * 9.0, area_m2: 2.0, swing_deg: 35.0 };
    let going = |z: f32| Motion { velocity: Vec3::Z * z, ..wind(0.0) };
    let side = |wheel, z, water| rudder.push(wheel, &going(z), water).force.x;
    let still = Some(Vec3::ZERO);
    assert!(side(1.0, -5.0, still) < 0.0, "to the right: the stern goes left");
    assert_eq!(side(1.0, -5.0, still), -side(-1.0, -5.0, still));
    assert!(side(1.0, 5.0, still) > 0.0);
    assert_eq!((side(1.0, 0.0, still), side(1.0, -5.0, None), side(0.0, -5.0, still)), (0.0, 0.0, 0.0));
    assert_eq!(side(1.0, -5.0, Some(Vec3::NEG_Z * 5.0)), 0.0, "adrift on a stream");
}

#[test]
fn the_chain_pulls_only_when_taut_and_a_pull_too_strong_drags_the_anchor() {
    let anchor = Anchor { at: Vec3::ZERO, chain_m: 50.0, slack_m: 5.0, holds_n: 50_000.0 };
    let push = |to: Vec3, astern: f32| anchor.push(to, 100_000.0, &Motion { velocity: Vec3::Z * astern, ..wind(0.0) }, 1.0 / 60.0);
    assert_eq!(push(Vec3::new(0.0, -30.0, -4.0), 3.0).0.force, Vec3::ZERO);
    let (taut, dragged) = push(Vec3::new(0.0, -30.0, -5.2), 0.0);
    assert!(taut.force.z < -1000.0 && taut.force.y == 0.0 && dragged == Vec3::ZERO, "{taut:?}");
    let (torn, dragged) = push(Vec3::new(0.0, -30.0, -8.0), 6.0);
    assert!((torn.force.length() - 50_000.0).abs() < 1.0 && dragged.z > 0.0, "{torn:?} {dragged}");
}

#[test]
fn a_ship_moored_has_its_sails_rolled_up_and_its_anchor_down() {
    let anchor = Anchor { at: Vec3::ZERO, chain_m: 50.0, slack_m: 5.0, holds_n: 1.0 };
    let ship = ShipDef { sails: vec![SAIL, SAIL], anchor: Some(anchor), ..raft() };
    assert_eq!(Controls::moored(&ship), Controls { sails: vec![Trim::default(); 2], wheel: 0.0, anchor: 1.0 });
    assert!(ship.problem().is_none());
    assert!(ShipDef { forgiving: 1.5, ..ship.clone() }.problem().is_some());
    assert!(ShipDef { sails: vec![Sail { swing_deg: 100.0, ..SAIL }], ..ship }.problem().is_some());
}
