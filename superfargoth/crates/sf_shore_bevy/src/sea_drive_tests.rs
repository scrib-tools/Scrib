//! Sea state at the rim on the GPU (`shore-sim.md` "Sea state at the rim"): the solver on the 1:20 synthetic beach of
//! `gpu_tests::beach_setup` (rim 2.4 m, far 9.9 m) driven by the open sea's own swell (`sf_shore::swell_from_sea`) at
//! 6, 12 and 30 m/s, after Swash's 24 s warm-up. Proven: the swell just inside the seaward rim grows with the wind, stays
//! under the depth-limited cap, and the solver stays finite at full gale.

use sf_shore::{ShoreSettings, swell_from_sea};
use sf_tunables::Tunables;
use sf_water::{Cascades, SpectrumParams, WindInput};

use crate::gpu_tests::{Sim, beach_setup};

#[test]
fn the_rim_swell_follows_the_wind_and_the_solver_stays_finite() {
    let mut store = Tunables::default();
    let settings = ShoreSettings::read(&mut store).expect("registers");
    let setup = beach_setup();
    let (shelf, far) = (f64::from(setup.placement.shelf), f64::from(setup.placement.far));
    let n = setup.cells as usize;
    let dx = setup.frame.size / setup.cells as f32;
    // A row just inside the seaward rim (local z = -36 m + rim + 2 m), across the middle half of the beach.
    let row = ((settings.rim + 2.0) / dx).ceil() as usize;
    let cols: Vec<usize> = (n / 4..3 * n / 4).step_by(4).collect();
    let mut measured = Vec::new();
    for speed in [6.0f32, 12.0, 30.0] {
        let Some(mut sim) = Sim::new(setup.clone(), settings) else { return };
        let sea = SpectrumParams { wind: WindInput { speed, toward: setup.frame.ez }, fetch: 50_000.0, ..SpectrumParams::default() };
        let waves = swell_from_sea(&settings, &setup.frame, &sea, &Cascades::default(), shelf, far);
        let rim = waves.rim_sea.expect("from the sea");
        sim.planner.waves = waves;
        let warm = (f64::from(settings.warmup) * 30.0).ceil() as usize; // the harness steps at 1/30 s
        let mut steps = 0;
        for _ in 0..warm {
            steps = steps.max(sim.step().steps);
        }
        // 12 s of the surface at the row: its standard deviation over time, per column, gives Hs = 4 sigma.
        let mut series: Vec<Vec<f64>> = vec![Vec::new(); cols.len()];
        for _ in 0..360 {
            steps = steps.max(sim.step().steps);
            let state = sim.read_state();
            assert!(state.iter().all(|c| c.iter().all(|v| v.is_finite())), "{speed} m/s: the solver blew up");
            for (s, &i) in series.iter_mut().zip(&cols) {
                let c = state[row * n + i];
                s.push(f64::from(c[0] + c[3]));
            }
        }
        let hs = series
            .iter()
            .map(|s| {
                let mean = s.iter().sum::<f64>() / s.len() as f64;
                4.0 * (s.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / s.len() as f64).sqrt()
            })
            .sum::<f64>()
            / cols.len() as f64;
        eprintln!("{speed} m/s: rim swell in {:.2} m (unbroken {:.2}), solver Hs {hs:.2} m at {row} cells in, {steps} substeps", rim.rim, rim.unbroken);
        assert!(hs > 0.05 && hs.is_finite(), "{speed} m/s: a flat rim ({hs})");
        measured.push((speed, rim.rim, hs));
    }
    let (calm, mid, gale) = (measured[0], measured[1], measured[2]);
    assert!(mid.2 > calm.2 && gale.2 > calm.2, "the rim swell follows the wind: {measured:?}");
    assert!(gale.1 <= f64::from(settings.breaking) * shelf + 1e-9, "the cap holds at full gale: {gale:?}");
}
