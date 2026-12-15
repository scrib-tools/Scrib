//! The valley fog's guards (weather/fog.md "Valley fog"), on a made-up terrain: valleys 900 m wide between
//! ridges, all far above the sea, one foggy region on the east side.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::many_single_char_names)]

use crate::valley_fog::{column, low_ground, read, slice_end, spread, FogMapTexel, Grid, ValleyFog};

const N: usize = 128;
const TEXEL: f32 = 64.0;
const FADE: f32 = 1_000.0;
const FOG: ValleyFog = ValleyFog { density: 0.01, falloff: 25.0, lift: 10.0 };

/// Valley floors at 200 m, ridges at 320 m, every 900 m.
fn terrain(x: f32) -> f32 {
    260.0 - 60.0 * (x / 900.0 * std::f32::consts::TAU).cos()
}

fn map() -> Vec<FogMapTexel> {
    let heights: Vec<f32> = (0..N * N).map(|i| terrain((i % N) as f32 * TEXEL)).collect();
    let ground = low_ground(&Grid { size: N, values: &heights }, 8);
    let border = 0.5 * N as f32 * TEXEL;
    (0..N * N)
        .map(|i| {
            let x = (i % N) as f32 * TEXEL;
            let density = spread(FADE, |dx, _| if x + dx > border { FOG.density } else { 0.0 });
            FogMapTexel { density, ..FOG.over(ground[i]) }
        })
        .collect()
}

fn at(map: &[FogMapTexel], x: f32) -> FogMapTexel {
    let texel = (x / TEXEL).clamp(0.0, (N - 2) as f32);
    let (i, f) = (texel as usize, texel.fract());
    let (a, b) = (map[N * N / 2 + i], map[N * N / 2 + i + 1]);
    let mix = |a: f32, b: f32| a + (b - a) * f;
    FogMapTexel { start: mix(a.start, b.start), density: mix(a.density, b.density), falloff: mix(a.falloff, b.falloff) }
}

#[test]
fn a_valley_fills_and_a_ridge_of_the_same_region_stays_clear() {
    let map = map();
    // Both deep in the foggy half; nothing here is near sea level.
    let (valley, ridge) = (7_200.0, 6_750.0);
    assert!(terrain(valley) < 201.0 && terrain(ridge) > 319.0);
    let inside = at(&map, valley).density_at(terrain(valley) + 2.0);
    let above = at(&map, ridge).density_at(terrain(ridge) + 2.0);
    println!("valley {inside:.5}/m, ridge {above:.5}/m");
    assert!(inside > 0.9 * FOG.density, "the valley is not full: {inside}");
    assert!(above < 0.05 * FOG.density, "the ridge is in the fog: {above}");
}

#[test]
fn the_edge_fades_over_the_fade_distance() {
    let map = map();
    let border = 0.5 * N as f32 * TEXEL;
    let d = |x: f32| at(&map, border + x).density / FOG.density;
    assert!(d(-0.6 * FADE) < 1e-3 && d(0.6 * FADE) > 0.999);
    let steps: Vec<f32> = (-12..=12).map(|i| d(i as f32 * 50.0)).collect();
    for w in steps.windows(2) {
        assert!(w[1] >= w[0] - 1e-4 && w[1] - w[0] < 0.2, "a step in the edge: {steps:?}");
    }
}

/// The fog at a place does not depend on where the camera is: what one ray gathers is the two halves', seen
/// from either side of the border.
#[test]
fn walking_in_shows_no_jump() {
    let map = map();
    let tau = |from: f32, to: f32| {
        let dir = (to - from).signum();
        let c = column(215.0, 0.0, 4_000.0, 64, 2, |t| at(&map, from + dir * t));
        read(&c, 4_000.0, (to - from).abs())
    };
    let (a, b) = (3_000.0, 5_400.0);
    let seen = [tau(a, b), tau(b, a), tau(a, 4_100.0) + tau(4_100.0, b)];
    println!("{seen:?}");
    assert!(seen[0] > 1.0, "no fog on the way");
    for s in seen {
        assert!((s - seen[0]).abs() < 0.03 * seen[0], "{seen:?}");
    }
    // Step by step across the border the view changes little.
    let far = 5_400.0;
    let walk: Vec<f32> = (0..40).map(|i| (-tau(3_400.0 + 25.0 * i as f32, far)).exp()).collect();
    assert!(walk.windows(2).all(|w| (w[1] - w[0]).abs() < 0.1), "{walk:?}");
}

#[test]
fn the_column_matches_a_fine_march() {
    let map = map();
    for (h, mu) in [(215.0, 0.0), (420.0, -0.1), (420.0, -0.03), (205.0, 0.08)] {
        let reach = 4_000.0;
        let c = column(h, mu, reach, 64, 2, |t| at(&map, 4_000.0 + t));
        for d in [30.0, 400.0, 1_500.0, 3_000.0] {
            let n = 20_000;
            let dt = d / n as f32;
            let fine: f32 = (0..n).map(|i| (i as f32 + 0.5) * dt).map(|t| at(&map, 4_000.0 + t).density_at(h + mu * t) * dt).sum();
            let (a, b) = ((-read(&c, reach, d)).exp(), (-fine).exp());
            assert!((a - b).abs() < 0.04, "h {h} mu {mu} d {d}: transmittance {a} against {b}");
        }
    }
    assert!((slice_end(63, 64, 4_000.0) - 4_000.0).abs() < 1e-2);
}

#[test]
fn a_segment_is_the_layers_integral() {
    let f = FOG.over(200.0);
    for (h0, h1) in [(190.0_f32, 290.0_f32), (290.0, 190.0), (150.0, 160.0), (260.0, 261.0), (230.0, 230.0)] {
        let n = 10_000;
        let fine: f32 = (0..n).map(|i| f.density_at(h0 + (h1 - h0) * (i as f32 + 0.5) / n as f32) * 500.0 / n as f32).sum();
        let closed = f.optical_depth(h0, h1, 500.0);
        assert!((closed - fine).abs() < 5e-3 * fine.max(1e-3), "{h0} to {h1}: {closed} against {fine}");
    }
}

/// The volume holds one ray per row and the readers blend between rows. Looking down on fog from a
/// hill, the ground shows through its thin top: the blend must not band there. Two rows per fog tile
/// (90 tiles over a 45 degree view) against one.
#[test]
fn valley_rows_hold_the_fogs_edge() {
    let worst = |rows: f32| {
        let step = 45.0_f32.to_radians() / rows;
        let fog = FOG.over(0.0);
        let tau = |h: f32, pitch: f32, d: f32| fog.optical_depth(h, h - pitch.sin() * d, d);
        let mut worst = (0.0_f32, 0.0, 0.0);
        for h in [80.0, 200.0, 400.0] {
            for ground in [0.0, 20.0, 40.0, 70.0] {
                for d in [1_000.0_f32, 2_000.0, 4_000.0, 7_000.0] {
                    let pitch = ((h - ground) / d).asin();
                    let between = tau(h, pitch - 0.5 * step, d).midpoint(tau(h, pitch + 0.5 * step, d));
                    let e = ((-between).exp() - (-tau(h, pitch, d)).exp()).abs();
                    if e > worst.0 {
                        worst = (e, ground, d);
                    }
                }
            }
        }
        worst
    };
    let (one, two) = (worst(90.0), worst(180.0));
    println!("worst transmittance error between rows: one per tile {one:?}, two {two:?}");
    // Measured 0.050 at 7 km (one row: 0.180).
    assert!(two.0 < 0.06 && two.0 < 0.5 * one.0, "{two:?} against {one:?}");
}
