//! RF-6d: the sheets of falls on synthetic channels, each number printed.

use glam::{DVec2, Vec3};

use super::falls_tests::{Q, solve, stepped};
use super::{FallSheet, Network, SheetSettings};

type Ground = dyn Fn(DVec2) -> Option<f64> + Sync;

/// Every sheet of `water`, checked: it starts on the river's own vertices, ends under the foot's water, keeps out of the
/// ground, and its triangles all face out.
fn checked(name: &str, ground: &Ground, water: &Network) -> Vec<FallSheet> {
    let mesh = water.mesh(ground, DVec2::ZERO);
    let sheets: Vec<FallSheet> = water.falls().iter().flat_map(|f| f.sheets(ground, &|p| water.sample(p), DVec2::ZERO, &SheetSettings::default())).collect();
    for s in &sheets {
        let count = s.columns.len();
        let vertex = |i: usize| Vec3::from(s.positions[i]);
        assert!(s.positions.iter().chain(&s.normals).flatten().chain(s.fall.iter().chain(&s.sheet).flatten()).all(|v| v.is_finite()));
        assert!(s.positions.len().is_multiple_of(count));
        assert!(s.positions.len() <= 33 * count);
        let gap = (0..count).map(|k| mesh.positions.iter().map(|p| vertex(k).distance(Vec3::from(*p))).fold(f32::MAX, f32::min)).fold(0.0, f32::max);
        let over = s.positions[s.positions.len() - count..].iter().zip(&s.columns).map(|(p, c)| f64::from(p[1]) - c.foot.y).fold(f64::MIN, f64::max);
        // The sides start under the bank, as the river's own edge does: the columns between them, once they left the lip.
        let inner = |i: usize| !i.is_multiple_of(count) && i % count < count - 1 && s.fall[i][1] > 0.1;
        let deep = (0..s.positions.len() - count).filter(|&i| inner(i)).filter_map(|i| Some(ground(DVec2::new(f64::from(s.positions[i][0]), f64::from(s.positions[i][2])))? - f64::from(s.positions[i][1]))).fold(f64::MIN, f64::max);
        let turned = s.indices.as_chunks::<3>().0.iter().filter(|t| {
            let [a, b, c] = t.map(|i| vertex(i as usize));
            let out: Vec3 = t[..].iter().map(|&i| Vec3::from(s.normals[i as usize])).sum();
            // Slivers at the end steps of a slanted lip's stairs stand edge-on: both sides are drawn, under 0.05 m2 is none.
            let area = (b - a).cross(c - a);
            area.dot(out) < 0.0 && area.length() * 0.5 > 0.05
        }).count();
        let wide = |row: usize| (1..count).map(|k| (vertex(row * count + k) - vertex(row * count + k - 1)).with_y(0.0).length()).sum::<f32>();
        println!("{name}: {:.2} m3/s {:.2} m, {count} columns, {} vertices, lip gap {gap:.6} m, end over the foot {over:.3} m, deepest in the ground {deep:.3} m, {turned} turned of {}, width {:.2} -> {:.2} m, {:.2} s",
            s.discharge, s.drop, s.positions.len(), s.indices.len() / 3, wide(0), wide(s.positions.len() / count - 1), s.columns[count / 2].time);
        assert!(gap < 1e-4, "the lip");
        assert!(over < 0.0, "the foot");
        assert!(deep < 0.1, "in the ground");
        assert_eq!(turned, 0);
    }
    sheets
}

#[test]
fn a_free_fall_joins_the_river_and_takes_the_time_of_a_free_fall() {
    let ground = stepped(3.0, false);
    let water = solve(&ground, None);
    let sheets = checked("free", &ground, &water);
    let [s] = &sheets[..] else { panic!("one sheet, not {}", sheets.len()) };
    assert!((s.discharge - Q).abs() < 0.15 * Q && (s.drop - water.falls()[0].drop).abs() < 0.3);
    let c = s.columns[s.columns.len() / 2];
    let free = (2.0 * (c.lip.y - c.foot.y) / 9.81).sqrt();
    println!("middle: {:.3} s against {free:.3} s, lands at {:.2} m/s", c.time, c.landing.length());
    assert!((c.time - free).abs() < 0.02 && c.on_rock < 0.05 && c.landing.y < -6.0);
    // Continuity, and the pattern's clock runs on down every column.
    let n = s.columns.len();
    for (i, f) in s.fall.iter().enumerate().skip(n) {
        assert!(f[1] >= s.fall[i - n][1] && f[3] <= s.fall[i - n][3]);
    }
}

#[test]
fn a_rock_parts_the_sheet_and_a_slanted_lip_is_one() {
    let ground = stepped(3.0, true);
    assert_eq!(checked("rock", &ground, &solve(&ground, None)).len(), 2);
    let ground = |p: DVec2| stepped(0.0, false)(p).map(|b| b - if p.x + p.y > 40.0 { 3.0 } else { 0.0 });
    assert_eq!(checked("slanted", &ground, &solve(&ground, None)).len(), 1);
}

/// A steep rock face of 5 m over 4 m: the water slides down it, slower than it would fall, and never goes into it.
#[test]
fn over_a_steep_face_the_water_follows_the_rock() {
    let ground = |p: DVec2| stepped(0.0, false)(p).map(|b| b - 5.0 * ((p.x - 40.0) / 4.0).clamp(0.0, 1.0));
    let sheets = checked("face", &ground, &solve(&ground, None));
    let c = sheets[0].columns[sheets[0].columns.len() / 2];
    let free = (2.0 * (c.lip.y - c.foot.y) / 9.81).sqrt();
    println!("face: {:.2} on rock, {:.2} s against {free:.2} s free, lands at {:.2} m/s", c.on_rock, c.time, c.landing.length());
    assert!(c.on_rock > 0.3 && c.time > free);
    for p in &sheets[0].positions[..sheets[0].positions.len() - sheets[0].columns.len()] {
        assert!(ground(DVec2::new(f64::from(p[0]), f64::from(p[2]))).is_none_or(|g| f64::from(p[1]) > g - 0.05), "{p:?} in the rock");
    }
}
