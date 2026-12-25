#![allow(clippy::float_cmp)] // tiles share their edges exactly
//! Beds on a made-up slope: a brook narrower than a guide sample lies in the ground, between banks, without seams.

use super::*;
use crate::water::{Lake, River};

/// Falls 1 in 10 eastwards, 2 in 10 to the south: a brook along it has a high and a low side.
fn slope(x: f64, y: f64) -> f64 {
    100.0 - 0.1 * x + 0.2 * y
}

const RECT: [f64; 4] = [0.0, 0.0, 400.0, 200.0];

fn brook(id: i64, from: [f64; 2], to: [f64; 2]) -> River {
    let at = |t: f64| [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t];
    let points = (0..=40).map(|k| at(f64::from(k) / 40.0)).map(|[x, y]| [x, y, 1.5, slope(x, y) + 0.3]).collect();
    River { id, kind: "river".into(), points, ..River::default() }
}

fn water() -> GuideWater {
    let ring = [[180.0, 40.0], [220.0, 40.0], [220.0, 70.0], [180.0, 70.0]].to_vec();
    let lake = Lake { id: 0, level_m: 87.0, outline: ring, ..Lake::default() };
    GuideWater { sea_level_m: 0.0, lakes: vec![lake], rivers: vec![brook(0, [10.0, 100.0], [390.0, 100.0]), brook(1, [150.0, 190.0], [200.0, 100.0])] }
}

/// The ground as shown: the stamps mixed into the slope.
fn shown(set: &StampSet, x: f64, y: f64) -> f64 {
    let g = slope(x, y);
    set.sample(x, y).map_or(g, |(h, w)| g + (f64::from(h) - g) * f64::from(w))
}

#[test]
fn a_brook_lies_in_its_bed_between_two_banks() {
    let v = BedValues::default();
    let (set, rep) = beds(&water(), &slope, RECT, &v);
    assert!(rep.tiles > 0 && rep.cut_max_m > 0.1 && rep.fill_max_m < 4.0, "{rep:?}");
    for x in [40.0, 77.0, 131.0, 266.0, 351.0] {
        let level = slope(x, 100.0) + 0.3;
        assert!(shown(&set, x, 100.0) < level - 0.2, "bed at {x}");
        for side in [-5.0, 5.0] {
            assert!(shown(&set, x, 100.0 + side) >= level + 0.5 * v.freeboard_m, "bank at {x} {side}");
        }
        let far = v.bank_m + v.blend_m + 8.0;
        assert!((shown(&set, x, 100.0 + far) - slope(x, 100.0 + far)).abs() < 1e-3, "natural ground past the banks");
    }
    // The low side of the lake holds its water.
    assert!(shown(&set, 200.0, 37.0) >= 87.0);
}

#[test]
fn neighbouring_tiles_agree_on_their_edge_and_two_runs_on_every_byte() {
    let v = BedValues::default();
    let (set, _) = beds(&water(), &slope, RECT, &v);
    let mut shared = 0;
    for a in &set.stamps {
        let ([x0, y0, x1, y1], n) = (a.rect_m(), a.dims[0]);
        for b in set.stamps.iter().filter(|b| b.rect_m()[0] == x1 && b.rect_m()[1] == y0 && b.rect_m()[3] == y1) {
            for r in 0..n {
                let (p, q) = (r * n + n - 1, r * n);
                assert_eq!((a.heights[p], a.weights[p]), (b.heights[q], b.weights[q]), "{x0} {r}");
            }
            shared += 1;
        }
    }
    assert!(shared > 5);
    assert_eq!(set, beds(&water(), &slope, RECT, &v).0);
}

#[test]
fn the_sea_bed_is_left_alone() {
    let ground = |x: f64, _: f64| 10.0 - 0.1 * x;
    let points = (0..=40).map(|k| 10.0 * f64::from(k)).map(|x| [x, 100.0, 4.0, (ground(x, 0.0) + 0.3).max(0.0)]).collect();
    let water = GuideWater { sea_level_m: 0.0, lakes: Vec::new(), rivers: vec![River { points, ..River::default() }] };
    let (set, _) = beds(&water, &ground, RECT, &BedValues::default());
    for (x, y) in [(160.0, 108.0), (140.0, 90.0)] {
        let (h, _) = set.sample(x, y).unwrap();
        assert!(f64::from(h) <= ground(x, y) + 1e-6, "no dike into the sea at {x}, {y}");
    }
}
