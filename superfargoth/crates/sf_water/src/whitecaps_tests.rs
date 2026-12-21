//! The fold of the summed cascades and the white cover it makes (`whitecaps.rs`).
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // measurements on small grids

use glam::Vec2;

use crate::whitecaps::{cover_law, foam_step, fold_deviation, FoldTwin, FOLD_CASCADES};
use crate::{Cascades, SpectrumParams, WindInput};

const PX: usize = 128;
const STEP_S: f32 = 0.1;

fn sea(wind: f32, choppiness: f32) -> SpectrumParams {
    SpectrumParams { wind: WindInput { speed: wind, toward: Vec2::X }, fetch: 50_000.0, choppiness, ..SpectrumParams::default() }
}

/// Folds over `steps` ticks for two seeds, `PX`² points of the 256 m tile each.
fn series(p: &SpectrumParams, steps: usize) -> Vec<Vec<Vec<f32>>> {
    [7u32, 8]
        .map(|seed| {
            let mut twin = FoldTwin::new(p, &Cascades::default(), FOLD_CASCADES, 128, seed);
            (0..steps)
                .map(|s| {
                    twin.evaluate(f64::from(STEP_S) * s as f64);
                    let at = |i: usize| i as f32 * 256.0 / PX as f32;
                    (0..PX * PX).map(|i| twin.fold(at(i % PX), at(i / PX), 0..FOLD_CASCADES)).collect()
                })
                .collect()
        })
        .into()
}

/// Mean foam over the second half of the ticks.
fn cover(folds: &[Vec<Vec<f32>>], threshold: f32, gain: f32, decay: f32) -> f32 {
    let (mut sum, mut count) = (0.0f64, 0usize);
    for run in folds {
        let mut foam = vec![0.0f32; PX * PX];
        for (s, map) in run.iter().enumerate() {
            for (f, j) in foam.iter_mut().zip(map) {
                *f = foam_step(*f, *j, threshold, gain, decay, STEP_S);
            }
            if s >= run.len() / 2 {
                sum += foam.iter().map(|f| f64::from(*f)).sum::<f64>();
                count += foam.len();
            }
        }
    }
    (sum / count as f64) as f32
}

#[test]
fn the_law_is_capped_past_its_data() {
    assert!(cover_law(5.0, 20.0) < 1e-3);
    assert!((cover_law(20.0, 20.0) - 0.105).abs() < 2e-3);
    assert_eq!(cover_law(30.0, 20.0).to_bits(), cover_law(20.0, 20.0).to_bits());
}

#[test]
fn the_fold_has_mean_one_and_the_spectrums_deviation() {
    for wind in [5.0, 12.0, 30.0] {
        let p = sea(wind, 0.8);
        let all: Vec<f32> = series(&p, 20).into_iter().flatten().flatten().collect();
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        let sd = (all.iter().map(|j| (j - mean).powi(2)).sum::<f32>() / all.len() as f32).sqrt();
        let want = fold_deviation(&p, &Cascades::default(), FOLD_CASCADES);
        assert!((mean - 1.0).abs() < 0.01, "{wind} m/s: mean {mean}");
        assert!((sd / want - 1.0).abs() < 0.1, "{wind} m/s: deviation {sd}, spectrum {want}");
    }
}

/// At the game's choppiness the surface never crosses itself, and no single long cascade comes near the old threshold (0.35).
#[test]
fn no_loops_at_the_default_choppiness() {
    let mut twin = FoldTwin::new(&sea(30.0, 0.8), &Cascades::default(), 4, 128, 7);
    let mut least = [f32::MAX; 5];
    for s in 0..20 {
        twin.evaluate(f64::from(s));
        for i in 0..256 * 256 {
            let (x, z) = ((i % 256) as f32, (i / 256) as f32);
            for (c, least) in least.iter_mut().enumerate() {
                *least = least.min(twin.fold(x, z, if c < 4 { c..c + 1 } else { 0..FOLD_CASCADES }));
            }
        }
    }
    println!("least fold at 30 m/s, cascades 0-3 alone, sum of 0-2: {least:.2?}");
    assert!(least[0] > 0.35 && least[1] > 0.35, "{least:?}");
    assert!(least[4] > 0.0, "the sum crosses itself: {least:?}");
}

/// One fixed threshold gives the law's cover from the spectrum alone: none at 5 m/s, growing with the wind, within a factor of
/// two of the law at 10-20 m/s (2 seeds of a 256 m tile).
#[test]
fn a_fixed_threshold_follows_the_cover_law() {
    let mut last = 0.0;
    for wind in [5.0, 10.0, 15.0, 20.0, 30.0] {
        let c = cover(&series(&sea(wind, 0.8), 120), 0.71, 16.0, 2.5);
        let law = cover_law(wind, 20.0);
        println!("{wind:4} m/s: cover {:.2}%, law {:.2}%", c * 100.0, law * 100.0);
        assert!(c > last, "{wind} m/s: {c} after {last}");
        assert!(wind > 5.0 || c < 2e-3, "white at 5 m/s: {c}");
        assert!(!(10.0..=20.0).contains(&wind) || (0.5..2.0).contains(&(c / law)), "{wind} m/s: {c}, law {law}");
        last = c;
    }
}

#[test]
#[ignore = "measurement: the fold's statistics and the threshold the cover law needs, per wind"]
fn fold_statistics_per_wind() {
    let decay = 2.5;
    for (wind, chop) in [(5.0, 0.8), (8.0, 0.8), (10.0, 0.8), (12.0, 0.8), (15.0, 0.8), (20.0, 0.8), (30.0, 0.8), (30.0, 1.0), (30.0, 1.3)] {
        let p = sea(wind, chop);
        let folds = series(&p, 160);
        let sd = fold_deviation(&p, &Cascades::default(), FOLD_CASCADES);
        let all = || folds.iter().flatten().flatten();
        let share = |t: f32| all().filter(|j| **j < t).count() as f32 / all().count() as f32 * 100.0;
        let ramp = 2.0 / sd; // white over half a deviation
        let covers = [1.0, 1.5, 2.0, 2.5, 3.0, 3.5].map(|z| cover(&folds, 1.0 - z * sd, ramp, decay) * 100.0);
        let (mut lo, mut hi) = (0.5f32, 6.0f32);
        for _ in 0..14 {
            let z = f32::midpoint(lo, hi);
            if cover(&folds, 1.0 - z * sd, ramp, decay) > cover_law(wind, 20.0) { lo = z } else { hi = z }
        }
        println!("{wind:4} m/s chop {chop}: sd {sd:.4} min {:.2} %<0.5 {:.4} %<0 {:.4} | cover% at z 1..3.5 {covers:.3?} | law {:.3}% z {lo:.2} T {:.3}", all().fold(f32::MAX, |a, b| a.min(*b)), share(0.5), share(0.0), cover_law(wind, 20.0) * 100.0, 1.0 - lo * sd);
    }
}
