//! A fall's spray: grows with flow and drop, nothing from a dry lip, nearest first, capped (RF-6).

use glam::{DVec2, DVec3};

use super::spray::{Spray, nearest, share_of_cap};
use super::{FallColumn, FallSheet};

/// Eight columns 0.4 m wide along X that fall `drop` m and land 1 m further on +Z.
fn sheet(unit: f64, drop: f64) -> FallSheet {
    let speed = (2.0 * 9.81 * drop).sqrt();
    let column = |i: i32| {
        let x = 0.4 * f64::from(i);
        FallColumn { lip: DVec3::new(x, drop, 0.0), foot: DVec3::new(x, 0.0, 1.0), foot_depth: 1.0, width: 0.4, unit_discharge: unit, time: speed / 9.81, landing: DVec3::new(0.0, -speed, 0.0), on_rock: 0.0 }
    };
    FallSheet { columns: (0..8).map(column).collect(), drop, discharge: 3.2 * unit, ..FallSheet::default() }
}

#[test]
fn spray_grows_with_flow_and_drop_and_a_dry_lip_gives_none() {
    let of = |unit, drop| Spray::of(&sheet(unit, drop)).expect("falls");
    let (base, wetter, higher) = (of(0.5, 3.0), of(2.0, 3.0), of(0.5, 9.0));
    println!("born a second at 10 a metre: {:.1}, four times the water {:.1}, three times the drop {:.1}; mist {:.2} m high, {:.2} m", base.rate(10.0), wetter.rate(10.0), higher.rate(10.0), base.rise(), higher.rise());
    assert!((wetter.rate(10.0) - 2.0 * base.rate(10.0)).abs() < 1e-9);
    assert!(higher.rate(10.0) > base.rate(10.0) && higher.rise() > base.rise());
    assert!((base.width - 3.2).abs() < 1e-9 && (base.drop - 3.0).abs() < 1e-9 && (base.run - 1.0).abs() < 1e-9);
    assert!(base.along.distance(DVec2::Y) < 1e-9 && base.at.distance(DVec3::new(1.4, 0.0, 1.0)) < 1e-9);
    assert!(base.rate(0.0).abs() < 1e-12);
    for nothing in [sheet(0.0, 3.0), sheet(0.001, 3.0), sheet(0.5, 0.0), FallSheet::default()] {
        assert_eq!(Spray::of(&nothing), None);
    }
}

/// The water is where the flow is: a lip that is dry on one side sprays from the other.
#[test]
fn the_wet_side_of_a_lip_weighs() {
    let mut half = sheet(0.5, 3.0);
    half.columns.iter_mut().take(4).for_each(|c| c.unit_discharge = 0.0);
    let s = Spray::of(&half).expect("falls");
    assert!((s.at.x - 2.2).abs() < 1e-9 && (s.unit - 0.25).abs() < 1e-9, "{s:?}");
}

#[test]
fn the_nearest_within_reach_and_never_more_than_the_cap() {
    let at = |x: f64| Spray { at: DVec3::new(x, 0.0, 0.0), ..Spray::default() };
    let sprays = [at(50.0), at(5.0), at(200.0), at(-20.0)];
    assert_eq!(nearest(&sprays, DVec3::ZERO, 100.0, 2), [1, 3]);
    assert_eq!(nearest(&sprays, DVec3::ZERO, 100.0, 8), [1, 3, 0]);
    assert!(nearest(&sprays, DVec3::ZERO, 1.0, 8).is_empty() && nearest(&sprays, DVec3::ZERO, 100.0, 0).is_empty());
    assert!((share_of_cap(4000.0, 1000.0) - 0.25).abs() < 1e-12);
    assert!((share_of_cap(10.0, 1000.0) - 1.0).abs() < 1e-12 && share_of_cap(10.0, 0.0).abs() < 1e-12 && share_of_cap(0.0, 0.0).is_finite());
}
