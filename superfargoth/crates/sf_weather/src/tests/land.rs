//! Weather that follows the land (ground.rs), on a made-up island with one ridge from north to south.

use std::time::Instant;

use glam::DVec2;

use super::*;

const CELL_M: f64 = 250.0;
const DAY: f64 = 24.0;
/// The ridge's foot to either side of X = 0, and its top.
const FOOT_M: f64 = 1250.0;
const TOP_M: f64 = 300.0;

const RAIN: GroundEffect = GroundEffect { climb: 0.6, shadow: 0.7, valley: 0.0, inland: 0.2 };

/// Wind that blows to `drift_deg`, one climate with rain and fog, 10 by 8 km of land with sea around it.
fn island(drift_deg: f32, rain: GroundEffect, ridge: bool) -> (WeatherBook, ClimateRaster) {
    let mut b = WeatherBook::new(presets(), [(id("land"), climate(&[("clear", 60.0), ("rain", 25.0), ("snow", 15.0)]))], precip());
    let land = b.climate(&id("land"));
    let cells: Vec<_> = (0..48 * 40).map(|i| if (4..44).contains(&(i % 48)) && (4..36).contains(&(i / 48)) { land } else { None }).collect();
    let mut r = ClimateRaster::new(DVec2::new(-6000.0, -5000.0), CELL_M, 48, 40, &cells, 256.0).unwrap();
    if ridge {
        #[allow(clippy::cast_possible_truncation)]
        r.set_heights(|p| if p.x.abs() < 5000.0 && p.y.abs() < 4000.0 { (10.0 + TOP_M * (1.0 - p.x.abs() / FOOT_M).max(0.0)) as f32 } else { 0.0 });
    }
    let main = MainWeather { drift_deg, drift_jitter_deg: 20.0, ..MainWeather::default() };
    let shower = PatchKind { preset: id("rain"), ground: rain, ..PatchKind::default() };
    let fog = PatchKind { preset: id("snow"), radius_m: [600.0, 900.0], ground: GroundEffect { valley: 0.8, ..GroundEffect::default() }, ..PatchKind::default() };
    b.set_moving_records(MovingRecords::new([(id("sky"), main)], [], [(id("shower"), shower), (id("mist"), fog)]));
    assert!(b.set_moving(Some(&r)));
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    (b, r)
}

/// The mean weight of the kind `name` over the land between two X, over 300 days.
fn over(b: &WeatherBook, name: &str, from_x: f64, to_x: f64) -> f64 {
    let s = WeatherState::new(5);
    let row = b.patch_rows().find(|r| b.climate_id(*r) == &id(name)).unwrap();
    let (mut sum, mut n) = (0.0, 0);
    for i in 0..2400 {
        let mut live = s.patches(b, f64::from(i) * 3.0);
        live.retain(|p| p.row == row);
        for k in 0..12 {
            let p = DVec2::new(from_x + (to_x - from_x) * f64::from(k % 4) / 3.0, -2500.0 + 2500.0 * f64::from(k / 4));
            sum += f64::from(live.iter().map(|p2| p2.weight_at(p)).sum::<f32>().min(1.0));
            n += 1;
        }
    }
    sum / f64::from(n)
}

/// More rain before the ridge than behind it, whichever way the wind blows; without heights both sides are alike.
#[test]
fn it_rains_before_the_ridge_and_little_behind_it() {
    for (drift, flip) in [(0.0, 1.0), (180.0, -1.0)] {
        let sides = |b: &WeatherBook| (over(b, "shower", -1000.0 * flip, -200.0 * flip), over(b, "shower", 200.0 * flip, 1200.0 * flip));
        let (before, behind) = sides(&island(drift, RAIN, true).0);
        let (flat_before, flat_behind) = sides(&island(drift, RAIN, false).0);
        println!("wind to {drift}: before {before:.3}, behind {behind:.3}; on flat land {flat_before:.3}, {flat_behind:.3}");
        assert!(before > 1.4 * behind, "{before} before, {behind} behind");
        assert!(before > flat_before, "the slope gets more than flat land");
        assert!((0.75..1.33).contains(&(flat_before / flat_behind)), "flat: {flat_before}, {flat_behind}");
    }
}

/// The land takes from one side and gives to the other: the whole island still gets about its share.
#[test]
fn the_ridge_does_not_change_how_much_it_rains_on_the_island() {
    let [ridge, flat] = [true, false].map(|r| over(&island(0.0, RAIN, r).0, "shower", -4800.0, 4800.0));
    println!("the island: {ridge:.3} with the ridge, {flat:.3} flat");
    assert!((0.7..1.3).contains(&(ridge / flat)));
}

#[test]
fn a_storm_from_the_sea_weakens_inland_and_fog_keeps_to_low_ground() {
    let only = GroundEffect { inland: 0.8, ..GroundEffect::default() };
    let (b, _) = island(0.0, only, true);
    let (coast, inland) = (over(&b, "shower", -4800.0, -4000.0), over(&b, "shower", 3500.0, 4500.0));
    println!("wind from the west: coast {coast:.3}, far inland {inland:.3}");
    assert!(coast > 1.5 * inland);
    let (foot, top) = (over(&b, "mist", 1100.0, 1500.0), over(&b, "mist", -100.0, 100.0));
    println!("fog: at the foot {foot:.3}, on the ridge {top:.3}");
    assert!(foot > 1.5 * top);
}

/// Without heights, or with the land's say at 0, the patches are to the bit those of a plain; one a script puts down ignores it.
#[test]
fn land_without_a_say_changes_nothing() {
    let s = WeatherState::new(5);
    let all = |b: &WeatherBook| s.patches_between(b, 0.0, 60.0 * DAY);
    let (plain, _) = island(0.0, RAIN, false);
    let (mut off, r) = island(0.0, RAIN, true);
    assert!(all(&off).iter().all(|e| e.ground.is_some()) && all(&off) != all(&plain));
    off.set_patch_scale(PatchScale { ground: 0.0, ..PatchScale::default() });
    assert!(!off.moves_over(&r, PatchScale { ground: 0.0, ..PatchScale::default() }), "the slider resolves them anew");
    assert!(off.set_moving(Some(&r)));
    assert_eq!(all(&off), all(&plain));

    let (b, r) = island(0.0, RAIN, true);
    assert!(!plain.moves_over(&r, PatchScale::default()), "heights make it another world");
    let mut s = WeatherState::new(5);
    let behind = DVec2::new(600.0, 0.0);
    s.park(ParkedPatch { kind: id("shower"), at: behind.to_array(), radius_m: 1500.0, start: 100.0, until: 110.0, grow_hours: 0.5 });
    let parked = s.patches(&b, 105.0).into_iter().find(|p| p.centre == behind).unwrap();
    assert!(parked.ground.is_none() && parked.weight_at(behind) > 0.99);
}

/// The land's factor has no step anywhere, for any wind.
#[test]
fn the_factor_is_smooth() {
    let (b, _) = island(0.0, RAIN, true);
    let e = WeatherState::new(5).patches_between(&b, 0.0, 60.0 * DAY).swap_remove(0);
    let ground = e.ground.unwrap();
    for wind in 0..80 {
        #[allow(clippy::cast_precision_loss)]
        let at = |x: f64, turn: f32| ground.table.gain(ground.kind, (wind as f32 * 0.1 + turn) % 8.0, DVec2::new(x, 100.0));
        for i in 0..1200 {
            let x = -6500.0 + 10.0 * f64::from(i);
            let step = (at(x + 10.0, 0.0) - at(x, 0.0)).abs().max((at(x, 0.01) - at(x, 0.0)).abs());
            assert!(step < 0.05 && (0.0..2.0).contains(&at(x, 0.0)), "a step of {step} at {x}, wind {wind}");
        }
    }
}

#[test]
#[ignore = "measurement: what a large raster costs to resolve"]
fn what_the_table_costs() {
    let (mut b, _) = island(0.0, RAIN, true);
    let land = b.climate(&id("land"));
    for side in [64_u32, 256] {
        let mut r = ClimateRaster::new(DVec2::ZERO, 117.0, side, side, &vec![land; (side * side) as usize], 256.0).unwrap();
        #[allow(clippy::cast_possible_truncation)]
        r.set_heights(|p| (200.0 * (p.x / 900.0).sin()) as f32);
        let t = Instant::now();
        assert!(b.set_moving(Some(&r)));
        println!("{side} squares a side: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    }
}

/// Two worlds with the same weather records and seed, one with its ridge in the west and one in the east: the rain leans on
/// each world's own ridge.
#[test]
fn each_worlds_own_land_steers_the_same_weather() {
    let world = |ridge_x: f64| {
        let (mut b, mut r) = island(0.0, RAIN, false);
        #[allow(clippy::cast_possible_truncation)]
        r.set_heights(|p| if p.x.abs() < 5000.0 && p.y.abs() < 4000.0 { (10.0 + TOP_M * (1.0 - (p.x - ridge_x).abs() / FOOT_M).max(0.0)) as f32 } else { 0.0 });
        assert!(b.set_moving(Some(&r)));
        b
    };
    let (west, east) = (world(-2500.0), world(2500.0));
    // Behind the western ridge, and before the eastern one.
    let [lee_west, lee_east] = [&west, &east].map(|b| over(b, "shower", -2300.0, -1300.0));
    let [foot_west, foot_east] = [&west, &east].map(|b| over(b, "shower", 1500.0, 2300.0));
    println!("behind the western ridge: {lee_west:.3}, the same place in the other world {lee_east:.3}; before the eastern ridge {foot_east:.3}, other world {foot_west:.3}");
    // The eastern slope is far inland, where showers are weaker: a smaller margin than at the coast.
    assert!(lee_east > 1.1 * lee_west && foot_east > 1.1 * foot_west);
}
