//! Sea state at the rim (`shore-sim.md` "Sea state at the rim"): the 1:20 synthetic beach of `gpu_tests::beach_setup`
//! (rim 2.4 m, far 9.9 m) driven by the open sea's own swell (`sf_shore::swell_from_sea`). Proven, on the CPU for the
//! swell that goes in and on a real GPU for the solver behind it: the swell just inside the seaward rim grows with the
//! wind until breaking caps it, 12 and 30 m/s then stand equally high (BG-351), and the solver stays finite.
//!
//! Twelve waves with fixed phases beat for minutes: a window of 12 s reads 0.9 to 2.3 m of one and the same sea. So a
//! height here is taken over [`SETS`] sets of phases of [`WINDOW`] seconds each, five minutes together.

use std::f64::consts::TAU;

use sf_shore::{LongWaves, ShoreSettings, ShoreSetup, swell_from_sea};
use sf_tunables::Tunables;
use sf_water::{Cascades, SpectrumParams, WindInput};

use crate::gpu_tests::{Sim, beach_setup};

const SETS: usize = 5; // tunables: const (test fixture)
const WINDOW: f64 = 60.0; // tunables: const (test fixture)
/// Frames of the harness (1/30 s) between two readings: 0.2 s, more than ten to the shortest wave of the swell.
const EVERY: usize = 6; // tunables: const (test fixture)

fn settings() -> ShoreSettings {
    ShoreSettings::read(&mut Tunables::default()).expect("registers")
}

/// The rim's swell of a sea under `speed` m/s of wind over 50 km, with the phases of `set` (0: the game's own).
fn waves(settings: &ShoreSettings, setup: &ShoreSetup, speed: f32, set: usize) -> LongWaves {
    let sea = SpectrumParams { wind: WindInput { speed, toward: setup.frame.ez }, fetch: 50_000.0, ..SpectrumParams::default() };
    let (shelf, far) = (f64::from(setup.placement.shelf), f64::from(setup.placement.far));
    let mut waves = swell_from_sea(settings, &setup.frame, &sea, &Cascades::default(), shelf, far);
    for (i, c) in waves.components.iter_mut().enumerate() {
        // Each set turns every wave by its own irrational share of a circle.
        c[3] = (c[3] + TAU * (set as f64 * ((i + 2) as f64).sqrt().fract() * 1.618_033_988_75)).rem_euclid(TAU);
    }
    waves
}

/// The row just inside the seaward rim (local z = -36 m + rim + 2 m) and its columns across the middle half of the beach.
fn row(settings: &ShoreSettings, setup: &ShoreSetup) -> (usize, Vec<usize>) {
    let n = setup.cells as usize;
    let dx = setup.frame.size / setup.cells as f32;
    (((settings.rim + 2.0) / dx).ceil() as usize, (n / 4..3 * n / 4).step_by(4).collect())
}

/// Hs = 4 sigma of the elevations of one sea in `windows[set][column]`, all taken about their common mean.
fn hs(windows: &[Vec<Vec<f64>>]) -> f64 {
    let all = || windows.iter().flatten().flatten();
    let n = all().count() as f64;
    let mean = all().sum::<f64>() / n;
    4.0 * (all().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n).sqrt()
}

/// The swell that goes in at that row, in the windows the solver is read in.
fn input(settings: &ShoreSettings, setup: &ShoreSetup, speed: f32) -> Vec<Vec<Vec<f64>>> {
    let (row, cols) = row(settings, setup);
    let dx = f64::from(setup.frame.size) / f64::from(setup.cells);
    let at = |i: usize| (i as f64 + 0.5 - 0.5 * f64::from(setup.cells)) * dx;
    let step = EVERY as f64 / 30.0;
    (0..SETS)
        .map(|set| {
            let waves = waves(settings, setup, speed, set);
            let times = || (1..=(WINDOW / step).round() as usize).map(|k| f64::from(settings.warmup) + k as f64 * step);
            cols.iter().map(|&i| times().map(|t| waves.elevation(at(i), at(row), t)).collect()).collect()
        })
        .collect()
}

#[test]
fn the_swell_that_goes_in_is_as_high_in_a_gale_as_in_a_fresh_wind() {
    let (settings, setup) = (settings(), beach_setup());
    let measured = [6.0f32, 12.0, 30.0].map(|speed| {
        let windows = input(&settings, &setup, speed);
        let sets: Vec<f64> = windows.iter().map(|w| hs(std::slice::from_ref(w))).collect();
        let hs = hs(&windows);
        eprintln!("{speed} m/s: swell in {hs:.2} m, per set {sets:.2?}");
        hs
    });
    let [calm, fresh, gale] = measured;
    assert!(fresh > calm, "the rim swell follows the wind: {measured:?}");
    assert!((gale / fresh - 1.0).abs() <= 0.1, "the cap makes 12 and 30 m/s alike: {measured:?}");
}

#[test]
fn the_rim_swell_follows_the_wind_and_the_solver_stays_finite() {
    let (settings, setup) = (settings(), beach_setup());
    let n = setup.cells as usize;
    let (row, cols) = row(&settings, &setup);
    let warm = (f64::from(settings.warmup) * 30.0).ceil() as usize; // the harness steps at 1/30 s
    let mut measured = Vec::new();
    for speed in [6.0f32, 12.0, 30.0] {
        let mut windows = Vec::new();
        let mut steps = 0;
        let rim = waves(&settings, &setup, speed, 0).rim_sea.expect("from the sea");
        for set in 0..SETS {
            let Some(mut sim) = Sim::new(setup.clone(), settings) else { return };
            sim.planner.waves = waves(&settings, &setup, speed, set);
            for _ in 0..warm {
                steps = steps.max(sim.step().steps);
            }
            let mut series: Vec<Vec<f64>> = vec![Vec::new(); cols.len()];
            for _ in 0..(WINDOW * 30.0) as usize / EVERY {
                for _ in 0..EVERY {
                    steps = steps.max(sim.step().steps);
                }
                let state = sim.read_state();
                assert!(state.iter().all(|c| c.iter().all(|v| v.is_finite())), "{speed} m/s: the solver blew up");
                for (s, &i) in series.iter_mut().zip(&cols) {
                    let c = state[row * n + i];
                    s.push(f64::from(c[0] + c[3]));
                }
            }
            windows.push(series);
        }
        let (solved, swell) = (hs(&windows), hs(&input(&settings, &setup, speed)));
        let sets: Vec<f64> = windows.iter().map(|w| hs(std::slice::from_ref(w))).collect();
        eprintln!(
            "{speed} m/s: rim swell in {:.2} m (unbroken {:.2}), {swell:.2} m in these windows; solver Hs {solved:.2} m at {row} cells in, per set {sets:.2?}, {steps} substeps",
            rim.rim, rim.unbroken
        );
        assert!(solved > 0.05 && solved.is_finite(), "{speed} m/s: a flat rim ({solved})");
        measured.push((speed, rim.rim, solved));
    }
    let (calm, fresh, gale) = (measured[0], measured[1], measured[2]);
    assert!(fresh.2 > calm.2 && gale.2 > calm.2, "the rim swell follows the wind: {measured:?}");
    assert!(gale.1 <= f64::from(settings.breaking) * f64::from(setup.placement.shelf) + 1e-9, "the cap holds at full gale: {gale:?}");
    assert!((gale.2 / fresh.2 - 1.0).abs() <= 0.1, "the cap makes 12 and 30 m/s alike (BG-351): {measured:?}");
}
