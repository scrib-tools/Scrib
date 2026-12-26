//! BG-623: the mirrored level beside a river that lies over the sea's level, up to its bank and out to its mouth.

use super::*;
use crate::sspr::{blended_level, nearest_plane};
use crate::{LevelPoint, PlaneCandidate, ShoreSettings, WetMask, mirror_plane};

const BAND: f32 = 0.5;
const RISE: f32 = 0.5;

/// Land 4 m high; a river bed under the sea's level along X (|z| < 10), its water 0.5 m over the sea until x = 200, down to it
/// at 260; the sea from x = 280 on.
fn coast() -> (ShoreField, WetTiles, WaterLevels) {
    let ground = |p: DVec2| Some(if p.x > 280.0 { -6.0 } else if p.y.abs() < 10.0 { -1.5 } else { 4.0 });
    let mask = WetMask::from_ground(DVec2::splat(-400.0), DVec2::splat(400.0), 3.66, 0.0, ground);
    let field = ShoreField::bake(&mask, ShoreSettings::default());
    let tiles = WetTiles::from_field(&field, -16.0);
    let level = |x: f32| RISE * (1.0 - ((x - 200.0) / 60.0).clamp(0.0, 1.0));
    let cells = (-190..140_i16).flat_map(move |i| (-5..5_i16).map(move |k| { let x = 2.0 * f32::from(i) + 1.0; LevelPoint { at: Vec3::new(x, level(x), 2.0 * f32::from(k) + 1.0), area: 4.0 } }));
    (field, tiles, WaterLevels::gather(cells, 2.0))
}

/// The rule of before (a sea without bounds, the nearest wins) and the one of now.
fn planes((field, tiles, river): &(ShoreField, WetTiles, WaterLevels), eye: Vec3) -> (f32, f32) {
    let r = mirror_plane(eye, Vec3::new(0.0, -0.2, -1.0).normalize(), &[(river, Vec3::ZERO)]).expect("below");
    let (sea, _) = nearest_plane(eye, &[PlaneCandidate { level: 0.0, bounds: None }]).expect("below");
    let now = sea_distance(eye, 0.0, DVec2::ZERO, field, Some(tiles), &[(river, Vec3::ZERO)]);
    (if r.distance < sea { r.level } else { 0.0 }, blended_level(&[(now, 0.0), (r.distance, r.level)], BAND).expect("below"))
}

fn most(walk: &[f32]) -> f32 {
    walk.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

#[test]
fn walking_up_to_a_river_over_the_sea_keeps_its_level() {
    let coast = coast();
    let walk: Vec<(f32, f32)> = (0..2_500_i16).map(|i| planes(&coast, Vec3::new(0.0, 5.7, 60.0 - 0.02 * f32::from(i)))).collect();
    let (before, now): (Vec<f32>, Vec<f32>) = walk.into_iter().unzip();
    println!("60 m to the bank: largest step before {:.3} m, now {:.5} m", most(&before), most(&now));
    assert!(most(&before) > 0.4, "the fault is not reproduced");
    assert!(now.iter().all(|l| (l - RISE).abs() < 0.01), "{:?}", now.iter().fold((f32::MAX, f32::MIN), |m, l| (m.0.min(*l), m.1.max(*l))));
}

#[test]
fn at_the_mouth_the_level_goes_over_to_the_sea_without_a_jump() {
    let coast = coast();
    // Along the bank, over the river's lower end, out over the open sea.
    let walk: Vec<f32> = (0..19_000_i16).map(|i| planes(&coast, Vec3::new(0.02 * f32::from(i), 5.7, 12.0)).1).collect();
    println!("river to sea: from {:.3} to {:.3} m, largest step {:.4} m in 2 cm", walk[0], walk[walk.len() - 1], most(&walk));
    assert!((walk[0] - RISE).abs() < 0.01 && walk[walk.len() - 1].abs() < 0.01);
    assert!(most(&walk) < 0.005, "{}", most(&walk));
}

#[test]
fn the_distance_is_to_the_sea_that_shows() {
    let (field, tiles, river) = coast();
    let at = |x: f32, rivers: &[(&WaterLevels, Vec3)]| sea_distance(Vec3::new(x, 3.0, 0.0), 0.0, DVec2::ZERO, &field, Some(&tiles), rivers);
    assert!((at(330.0, &[]) - 3.0).abs() < 1e-4, "over it");
    assert!((at(0.0, &[]) - 3.0).abs() < 1e-4, "the bed is under the sea's level: without a river the sea lies in it");
    assert!(at(0.0, &[(&river, Vec3::ZERO)]) > 100.0, "the river lies on it");
    // The same place under another origin of the render space.
    let moved = sea_distance(Vec3::new(-1000.0, 3.0, 0.0), 0.0, DVec2::new(1000.0, 0.0), &field, Some(&tiles), &[(&river, Vec3::new(-1000.0, 0.0, 0.0))]);
    assert!((moved - at(0.0, &[(&river, Vec3::ZERO)])).abs() < 0.01, "{moved}");
}

#[test]
fn a_blend_is_exact_outside_its_band_and_even_inside() {
    assert_eq!(blended_level(&[], BAND), None);
    assert_eq!(blended_level(&[(5.0, 40.0), (7.6, 0.0)], BAND), Some(40.0));
    assert_eq!(blended_level(&[(5.0, 40.0), (5.0, 0.0)], BAND), Some(20.0));
    let sweep: Vec<f32> = (0..=1000_i16).map(|i| blended_level(&[(5.0, 1.0), (2.5 + 0.01 * f32::from(i), 0.0)], BAND).expect("some")).collect();
    assert!(most(&sweep) < 0.02 && sweep[0].abs() < 1e-6 && (sweep[1000] - 1.0).abs() < 1e-6, "{}", most(&sweep));
}
