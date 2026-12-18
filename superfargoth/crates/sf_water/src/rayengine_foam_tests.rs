//! RayEngine's foam look, the Rust twins (`rayengine_foam.rs`).
#![allow(clippy::float_cmp, clippy::doc_markdown)] // exact: values passed through; the engine's name

use crate::rayengine_foam::{amount, bubble_walls, cell_point, cells, cover, detail, roll_slope, thickness, whitewater_cover, FOAM_MOST, PERIOD_M};

fn close(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}

/// The hash is RayEngine's `FoamCellPoint` bit for bit (values from the same arithmetic on 32-bit words, negatives as their bits).
#[test]
fn the_cell_points_are_rayengines() {
    let k = 1.0 / 65535.0;
    assert_eq!(cell_point([0, 0]), [0.0, 0.0]);
    assert_eq!(cell_point([1, 0]), [567.0 * k, 5185.0 * k]);
    assert_eq!(cell_point([0, 1]), [55699.0 * k, 21571.0 * k]);
    assert_eq!(cell_point([-1, 2]), [64180.0 * k, 11964.0 * k]);
    assert_eq!(cell_point([7, -3]), [27365.0 * k, 63529.0 * k]);
}

/// A cell's own point is its middle (walls 0), half way between two points with no third nearer is a wall (1).
#[test]
fn bubble_walls_are_zero_in_the_middles_and_one_on_the_walls() {
    let n = 64.0;
    // (A neighbour's point may lie close: the middles average near 0, each well under a wall.)
    let mut sum = 0.0;
    for i in 0..100 {
        let c = [i % 10 + 3, i / 10 + 5];
        let o = cell_point(c);
        #[allow(clippy::cast_precision_loss)]
        let w = bubble_walls([c[0] as f32 + o[0], c[1] as f32 + o[1]], n);
        assert!(w < 0.9, "cell {c:?}: {w}");
        sum += w;
    }
    assert!(sum / 100.0 < 0.15, "middles average {}", sum / 100.0);
    // Walk from one cell's point to its neighbour's: the walls are crossed (1) somewhere between.
    let (a, b) = (cell_point([3, 5]), cell_point([4, 5]));
    let (pa, pb) = ([3.0 + a[0], 5.0 + a[1]], [4.0 + b[0], 5.0 + b[1]]);
    #[allow(clippy::cast_precision_loss)]
    let most = (0..=200).map(|i| i as f32 / 200.0).map(|t| bubble_walls([pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t], n)).fold(0.0, f32::max);
    assert!(most > 0.95, "no wall between neighbours: {most}");
}

/// Thin foam is lace: at half the covering amount neither all nor nothing is covered, and the cells' middles are covered less than
/// the rest; at the amount 1 nearly all.
#[test]
fn thin_foam_opens_into_lace() {
    assert_eq!(cover(0.5, 0.0), 0.0);
    assert_eq!(cover(0.5, 1.0), 1.0);
    assert_eq!(cover(1.0, 0.25), 1.0);
    let size = 0.4;
    let n = cells(size);
    let (mut all, mut count, mut full) = (0.0, 0.0, 0.0);
    for y in 0..200 {
        for x in 0..200 {
            #[allow(clippy::cast_precision_loss)]
            let p = [100.0 + x as f32 * 0.02, 200.0 + y as f32 * 0.02];
            all += cover(0.5, detail(p, size, 0.0));
            full += cover(1.0, detail(p, size, 0.0));
            count += 1.0;
        }
    }
    let (half, one) = (all / count, full / count);
    assert!(half > 0.1 && half < 0.9, "half the amount covers {half}");
    assert!(one > 0.9, "the amount 1 covers {one}");
    // The big cells' middles in the same patch.
    let (mut middles, mut m) = (0.0, 0.0);
    #[allow(clippy::cast_possible_truncation)]
    for cy in (200.0 * n / PERIOD_M) as i32 + 1..(204.0 * n / PERIOD_M) as i32 {
        for cx in (100.0 * n / PERIOD_M) as i32 + 1..(104.0 * n / PERIOD_M) as i32 {
            let o = cell_point([cx, cy]);
            #[allow(clippy::cast_precision_loss)]
            let p = [(cx as f32 + o[0]) * PERIOD_M / n, (cy as f32 + o[1]) * PERIOD_M / n];
            middles += cover(0.5, detail(p, size, 0.0));
            m += 1.0;
        }
    }
    assert!(m > 10.0 && middles / m < half, "middles {} against all {half}", middles / m);
}

/// Each part eases to its average once the pixel is larger than it: far away the pattern is one value.
#[test]
fn far_foam_eases_to_its_average() {
    let far = 0.5 * 0.45 + 0.3 * 0.45 + 0.35 * 0.5;
    for p in [[1.0, 2.0], [300.5, 17.25], [1000.0, 999.0]] {
        assert!(close(detail(p, 0.4, 10.0), far, 1e-5), "{}", detail(p, 0.4, 10.0));
    }
}

/// The pattern wraps at the noise period: no seam where the floating origin wraps.
#[test]
fn the_pattern_wraps_at_the_period() {
    for p in [[0.3, 0.7], [511.2, 3.9], [12.0, 1020.5]] {
        let a = detail(p, 0.4, 0.0);
        let b = detail([p[0] + PERIOD_M, p[1]], 0.4, 0.0);
        let c = detail([p[0], p[1] + PERIOD_M], 0.4, 0.0);
        assert!(close(a, b, 2e-3) && close(a, c, 2e-3), "{a} {b} {c}");
    }
}

/// Our share to RayEngine's amount: half covers, four fifths is the most; whitewater from 1 to the most.
#[test]
fn amounts_thickness_and_whitewater() {
    assert_eq!(amount(0.0), 0.0);
    assert!(close(amount(0.5), 1.0, 1e-6));
    assert!(close(amount(0.8), FOAM_MOST, 1e-5));
    assert_eq!(amount(1.0), FOAM_MOST);
    assert_eq!(thickness(1.0, 0.3), 0.0);
    assert_eq!(thickness(0.5, 0.3), 0.0);
    assert!(close(thickness(FOAM_MOST, 0.3), 0.3, 1e-6));
    assert!(close(thickness(2.5, 0.3), 0.15, 1e-6));
    assert_eq!(whitewater_cover(0.0), 0.0);
    assert!(close(whitewater_cover(0.01), 1.0 - (-0.6_f32).exp(), 1e-6));
    assert!(whitewater_cover(0.1) > 0.99);
}

/// The roll's slope from the pixel's neighbours is the gradient that gives them.
#[test]
fn the_roll_slope_is_the_gradient() {
    let (g, dx, dy) = ([0.3_f32, -0.2_f32], [0.01_f32, 0.004_f32], [-0.002_f32, 0.02_f32]);
    let (tx, ty) = (g[0] * dx[0] + g[1] * dx[1], g[0] * dy[0] + g[1] * dy[1]);
    let s = roll_slope(tx, ty, dx, dy);
    assert!(close(s[0], g[0], 1e-4) && close(s[1], g[1], 1e-4), "{s:?}");
    assert_eq!(roll_slope(1.0, 1.0, [0.0, 0.0], [0.0, 0.0]), [0.0, 0.0]);
}
