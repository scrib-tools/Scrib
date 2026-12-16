//! The foot of a fall: pieces, foam, pulses (RF-6).

#![allow(clippy::cast_precision_loss)] // a handful of columns

use glam::DVec3;

use super::foot::feet;
use super::{FallColumn, FallSheet};

/// `n` columns 0.4 m apart along X at z = 0, a fall of `drop` m, `unit` m²/s a column, landing in `depth` m of water.
fn sheet(n: usize, unit: f64, drop: f64, depth: f64) -> FallSheet {
    let speed = (2.0 * 9.81 * drop).sqrt();
    let columns = (0..n)
        .map(|i| {
            let x = 0.4 * i as f64;
            FallColumn { lip: DVec3::new(x, drop, 0.0), foot: DVec3::new(x, 0.0, 1.0), foot_depth: depth, width: 0.4, unit_discharge: unit, time: speed / 9.81, landing: DVec3::new(0.0, -speed, 0.5), on_rock: 0.0 }
        })
        .collect();
    FallSheet { columns, drop, discharge: unit * 0.4 * n as f64, ..FallSheet::default() }
}

fn total(s: &FallSheet, scale: f64) -> f32 {
    feet(s).iter().map(|f| f.foam_rate(scale)).sum()
}

#[test]
fn foam_grows_with_flow_and_with_the_drop_and_a_dry_foot_gives_none() {
    let base = total(&sheet(8, 0.5, 3.0, 1.5), 1.0);
    let (more_water, higher, thin) = (total(&sheet(8, 2.0, 3.0, 1.5), 1.0), total(&sheet(8, 0.5, 9.0, 1.5), 1.0), total(&sheet(8, 0.05, 3.0, 1.5), 1.0));
    println!("foam rate in total: {base:.2}; four times the water {more_water:.2}; three times the drop {higher:.2}; a tenth of the water {thin:.2}");
    assert!(more_water > 1.5 * base && higher > 1.5 * base && thin < 0.5 * base && base > 0.0);
    assert!((total(&sheet(8, 0.5, 3.0, 1.5), 2.0) - 2.0 * base).abs() < 1e-4, "the scale is linear");
    assert!(feet(&sheet(8, 0.5, 3.0, 0.0)).is_empty(), "dry ground");
    // A foot that is dry in the middle: two runs, nothing between.
    let mut s = sheet(12, 0.5, 3.0, 1.5);
    s.columns[5..8].iter_mut().for_each(|c| c.foot_depth = 0.0);
    let f = feet(&s);
    assert!(f.iter().all(|f| f.middle().x < 0.4 * 4.5 || f.middle().x > 0.4 * 7.5), "none on the dry part: {f:?}");
}

#[test]
fn a_lip_of_thirteen_columns_gives_a_handful_of_pieces_that_cover_all() {
    let s = sheet(13, 0.5, 3.0, 1.5);
    let f = feet(&s);
    println!("13 columns: {} pieces of {:?} m", f.len(), f.iter().map(|f| (f.width * 10.0).round() / 10.0).collect::<Vec<_>>());
    assert!((3..=5).contains(&f.len()));
    assert!((f.iter().map(|f| f.width).sum::<f64>() - 0.4 * 13.0).abs() < 1e-9);
    assert!(f.iter().all(|f| (f.drop - 3.0).abs() < 1e-9 && (f.depth - 1.5).abs() < 1e-9 && f.from.y.abs() < 1e-9));
}

#[test]
fn the_pulses_never_push_up_never_line_up_and_are_the_same_bodies_each_frame() {
    let f = feet(&sheet(8, 1.0, 5.0, 1.5));
    let at = |t: f64| {
        let mut out = Vec::new();
        for (i, foot) in f.iter().enumerate() {
            foot.plunges(u32::try_from(i).unwrap(), t, 0.5, 1.2, &mut out);
        }
        out
    };
    let (a, b) = (at(0.0), at(0.3));
    assert!(a.len() >= 2 && a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.key == y.key));
    let keys: std::collections::HashSet<u64> = a.iter().map(|p| p.key).collect();
    assert_eq!(keys.len(), a.len(), "one key each");
    let (mut low, mut high) = (0.0f32, f32::MIN);
    for step in 0..120 {
        for p in at(f64::from(step) * 0.01) {
            assert!(p.velocity_y <= 0.0 && p.velocity_y.is_finite());
            low = low.min(p.velocity_y);
            high = high.max(p.velocity_y);
        }
    }
    let spread = a.iter().map(|p| p.velocity_y).fold((0.0f32, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    println!("pulses between {high:.2} and {low:.2} m/s; at one moment {:.2} to {:.2}", spread.1, spread.0);
    assert!(low < -1.0 && high > -0.05, "they swing from rest to the top");
    assert!(spread.0 < spread.1 - 0.1, "not in step");
}
