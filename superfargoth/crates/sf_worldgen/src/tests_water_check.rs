//! The water check on a small made-up slope to a sea: a sound network passes, and each fault is named.

use super::*;
use crate::water::Lake;

const N: usize = 65;
const S: f64 = 10.0;

/// A valley falling east to a sea at 0 beyond x = 560, a hill 60 m high across it when `hill`.
fn guide(hill: bool) -> Guide {
    let heights = (0..N * N)
        .map(|i| {
            let (x, y) = ((i % N) as f64 * S, (i / N) as f64 * S - 320.0);
            let bump = if hill { 60.0 * (-((x - 300.0) / 40.0).powi(2)).exp() } else { 0.0 };
            ((560.0 - x) * 0.1 + y.abs() * 0.2 + bump) as f32
        })
        .collect();
    Guide { w: N, h: N, spacing_m: S, sea_level_m: 0.0, fill_m: None, origin_m: [0.0, 320.0], heights, regions: None }
}

/// A river down the valley from `x0` to `x1`, its surface 0.3 m over the bed.
fn river(id: i64, x0: f64, x1: f64) -> River {
    let points = (0..=20).map(|k| x0 + (x1 - x0) * f64::from(k) / 20.0).map(|x| [x, 0.0, 4.0, (560.0 - x) * 0.1 + 0.3]).collect();
    River { id, kind: "river".into(), points, ..River::default() }
}

fn lake(x: f64, level_m: f64) -> Lake {
    let outline = [[-15.0, -15.0], [15.0, -15.0], [15.0, 15.0], [-15.0, 15.0]].map(|p| [p[0] + x, p[1]]).to_vec();
    Lake { id: 7, kind: "open".into(), level_m, outline, ..Lake::default() }
}

fn run(lakes: Vec<Lake>, rivers: Vec<River>, hill: bool) -> WaterReport {
    let (now, before) = (guide(false), guide(hill));
    let shown = |x: f64, y: f64| at(&now, x, y);
    check_water(&GuideWater { sea_level_m: 0.0, lakes, rivers }, &now, Some(&before), &shown, &Limits::default())
}

#[test]
fn a_sound_network_passes_and_names_every_end() {
    let mut side = river(2, 100.0, 300.0);
    // Down the valley side onto the first river.
    for (k, p) in side.points.iter_mut().enumerate() {
        let y = 200.0 - 10.0 * k as f64;
        *p = [300.0, y, 2.0, 26.0 + y * 0.2 - 0.05];
    }
    let r = run(vec![lake(200.0, 36.1)], vec![river(1, 220.0, 555.0), side, river(3, 60.0, 190.0)], false);
    assert!(r.faults.is_empty(), "{:?}", r.faults);
    assert_eq!(r.ends, BTreeMap::from([(End::Sea, 1), (End::Lake, 1), (End::River, 1)]));
    assert!(r.buried_share == 0.0 && r.worst_hill_m < 1.0, "{r:?}");
}

#[test]
fn each_fault_is_named() {
    let says = |r: &WaterReport, what: &str| assert!(r.faults.iter().any(|f| f.contains(what)), "{what}: {:?}", r.faults);
    let mut up = river(1, 60.0, 555.0);
    up.points[10][3] += 9.0;
    says(&run(vec![], vec![up], false), "uphill");
    says(&run(vec![], vec![river(1, 60.0, 300.0)], false), "nowhere");
    says(&run(vec![], vec![river(1, 60.0, 555.0)], true), "through a hill");
    says(&run(vec![lake(200.0, 45.0)], vec![], false), "hangs");
    let mut low = river(1, 60.0, 555.0);
    low.points.iter_mut().for_each(|p| p[3] = 0.0);
    assert!(run(vec![], vec![low], false).buried_share > 0.9);
}
