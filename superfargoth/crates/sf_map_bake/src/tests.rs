//! `MAP2a` tests of the raster maths on synthetic heights (made-up world, no game data).

use crate::raster::{box4, height_color};
use crate::*;

/// A cone of `n x n` samples (plus the border), peak in the middle.
fn cone(n: usize) -> Vec<f32> {
    let stride = n + 2;
    let c = (stride as f32 - 1.0) / 2.0;
    (0..stride * stride)
        .map(|k| {
            let (x, y) = ((k % stride) as f32 - c, (k / stride) as f32 - c);
            (c - (x * x + y * y).sqrt()).max(0.0) * 4.0
        })
        .collect()
}

#[test]
fn hillshade_of_a_cone_is_brightest_on_the_north_west_flank() {
    let n = 41;
    let shade = hillshade(&cone(n), n as u32, n as u32, 10.0, 2.0, 315.0, 45.0);
    let at = |i: usize, j: usize| shade[j * n + i];
    let mid = n / 2;
    // North is -z (row 0), west is -x (column 0).
    let (nw, se, ne, sw) = (at(mid - 8, mid - 8), at(mid + 8, mid + 8), at(mid + 8, mid - 8), at(mid - 8, mid + 8));
    assert!(nw > ne && nw > sw && nw > se, "nw {nw} ne {ne} sw {sw} se {se}");
    assert!(se < ne && se < sw);
    let best = shade.iter().copied().fold(0.0_f32, f32::max);
    assert!(nw > best - 0.15, "the north-west flank is at the top of the range");
    // Flat ground is 1.0.
    let flat = hillshade(&[5.0; 7 * 7], 5, 5, 10.0, 2.0, 315.0, 45.0);
    assert!(flat.iter().all(|v| (v - 1.0).abs() < 1e-6));
}

#[test]
fn the_box_filter_averages_in_linear_light() {
    let (black, white) = ([0, 0, 0, 255], [255, 255, 255, 255]);
    let mid = box4([black, white, black, white]);
    // Half of linear white is sRGB 188, not the 128 of an average of the bytes.
    assert_eq!(mid[0], 188);
    assert_eq!(box4([white; 4]), white);
}

#[test]
fn the_height_gradient_interpolates_between_stops() {
    let stops = [(0.0, [0, 0, 0]), (100.0, [200, 100, 50])];
    assert_eq!(height_color(&stops, -5.0, [9, 9, 9]), [0, 0, 0]);
    assert_eq!(height_color(&stops, 50.0, [9, 9, 9]), [100, 50, 25]);
    assert_eq!(height_color(&stops, 500.0, [9, 9, 9]), [200, 100, 50]);
}

#[test]
fn the_bake_defaults_are_the_specs() {
    let p = BakeParams::default();
    assert_eq!((p.m_per_px, p.max_mib, p.relief_exaggeration), (8.0, 96.0, 2.0));
}
