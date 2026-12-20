//! The rim's swell from the open sea's spectrum (`shore-sim.md` "Sea state at the rim"; `LongWaves::from_spectrum`):
//! its height is the spectrum's, shoaling and refraction follow their closed forms, depth-limited breaking caps the rim,
//! a new sea state keeps each component's phase, and bigger seas raise the substeps.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use glam::Vec2;
use sf_tunables::Tunables;
use sf_water::{Cascades, SpectrumParams, WindInput};

use crate::swell::{LongWaves, SeaDrive, group_velocity, shoal, wavenumber};
use crate::{GRAVITY, PlanInput, SeaShape, ShoreFrame, ShorePlanner, ShoreSettings, swell_from_sea};

/// The open sea of the level tests: a wind of `speed` m/s over 50 km of fetch, deep water.
fn sea(speed: f32) -> SpectrumParams {
    SpectrumParams { wind: WindInput { speed, toward: Vec2::Y }, fetch: 50_000.0, ..SpectrumParams::default() }
}

/// level-swash's rim depth, m (the doc's 2.2 m) and an open sea 10 m deep beyond the shelf.
const RIM: f64 = 2.2; // tunables: const (test fixture)
const FAR: f64 = 10.0; // tunables: const (test fixture)

fn drive<'a>(sea: &'a SpectrumParams, cascades: &'a Cascades, shelf: f64, far: f64, breaking: f64) -> SeaDrive<'a> {
    SeaDrive { sea, cascades, direction: FRAC_PI_2, shelf, far, breaking }
}

fn hs(waves: &LongWaves) -> f64 {
    4.0 * (waves.components.iter().map(|c| c[4] * c[4]).sum::<f64>() / 2.0).sqrt()
}

#[test]
fn the_sea_swell_carries_the_spectrums_height_at_the_far_depth() {
    let cascades = Cascades::default();
    let k_lo = TAU / f64::from(cascades.size(0));
    let k_hi = cascades.band(1).1;
    for speed in [6.0, 12.0, 20.0, 30.0] {
        let s = sea(speed);
        // No depth change (rim = far) and no cap: the twelve components hold the band's whole variance.
        let waves = LongWaves::from_spectrum(crate::Swell::default(), &drive(&s, &cascades, 20.0, 20.0, 10.0));
        let rim = waves.rim_sea.expect("from the sea");
        let want = 4.0 * s.band_variance(k_lo, k_hi).sqrt();
        assert!((rim.far - want).abs() <= 2e-3 * want, "{speed} m/s: Hs {} vs the spectrum's {want}", rim.far);
        assert!((hs(&waves) - rim.far).abs() <= 1e-9 * rim.far, "{speed} m/s: components {} vs {}", hs(&waves), rim.far);
        assert!((rim.unbroken - rim.far).abs() <= 1e-9 * rim.far && rim.rim == rim.unbroken);
        // Equal shares, the carrier first near the spectral peak.
        let a0 = waves.components[0][4];
        assert!(waves.components.iter().all(|c| (c[4] - a0).abs() < 1e-12), "equal shares");
        let ratio = waves.components[0][2] / s.omega_peak();
        assert!((0.9..1.4).contains(&ratio), "{speed} m/s: carrier at {ratio} of the peak");
        assert!((waves.swell.period - TAU / waves.components[0][2]).abs() < 1e-12);
        eprintln!("{speed} m/s: Hs(cascades 0-1) {:.3} m, carrier period {:.2} s", rim.far, waves.swell.period);
    }
}

#[test]
fn shoaling_and_refraction_follow_their_closed_forms() {
    // A long wave from deep water onto a 1 m rim: Ks -> sqrt(cg_deep / sqrt(g h)), Snell sin -> sin(off) omega sqrt(h / g).
    let (omega, off, far, shelf) = (0.5, 30f64.to_radians(), 1000.0, 1.0);
    let (gain, rim) = shoal(omega, off, far, shelf);
    let ks = (GRAVITY / (2.0 * omega) / (GRAVITY * shelf).sqrt()).sqrt();
    let sin_rim = off.sin() * omega * (shelf / GRAVITY).sqrt();
    let kr = (off.cos() / (1.0 - sin_rim * sin_rim).sqrt()).sqrt();
    assert!((rim.sin() - sin_rim).abs() < 0.02 * sin_rim, "Snell: {} vs {sin_rim}", rim.sin());
    assert!((gain - ks * kr).abs() < 0.02 * ks * kr, "shoaling: {gain} vs {}", ks * kr);
    // Exact against the solved dispersion at intermediate depth.
    let (gain, rim) = shoal(1.2, 0.4, 10.0, RIM);
    let (kf, kr_) = (wavenumber(1.2, 10.0), wavenumber(1.2, RIM));
    let sin_rim = 0.4f64.sin() * kf / kr_;
    let want = (group_velocity(1.2, 10.0) / group_velocity(1.2, RIM)).sqrt() * (0.4f64.cos() / (1.0 - sin_rim * sin_rim).sqrt()).sqrt();
    assert!((gain - want).abs() < 1e-12 && (rim - sin_rim.asin()).abs() < 1e-12);
    // Along or away from the beach: nothing arrives; a steep angle is capped at Swash's 45 degrees.
    assert_eq!(shoal(1.2, FRAC_PI_2 + 0.1, 10.0, RIM).0, 0.0);
    assert!(shoal(0.3, 1.5, 1000.0, 50.0).1 <= PI / 4.0 + 1e-12);
}

#[test]
fn breaking_caps_the_rim_at_high_wind_and_leaves_a_light_sea_alone() {
    let cascades = Cascades::default();
    let breaking = 0.68;
    for (speed, capped) in [(3.0, false), (12.0, true), (20.0, true), (30.0, true)] {
        let s = sea(speed);
        let waves = LongWaves::from_spectrum(crate::Swell::default(), &drive(&s, &cascades, RIM, FAR, breaking));
        let rim = waves.rim_sea.expect("from the sea");
        assert!(rim.rim <= breaking * RIM + 1e-9 && (hs(&waves) - rim.rim).abs() < 1e-9, "{speed} m/s: rim {rim:?}");
        assert_eq!(rim.unbroken > breaking * RIM, capped, "{speed} m/s: {rim:?}");
        assert!((rim.reach - rim.unbroken / breaking).abs() < 1e-12 && (waves.swell.height - rim.rim).abs() < 1e-12);
        assert!((waves.pack(0.0, 1.0).reach - rim.reach as f32).abs() < 1e-6, "the reach reaches the GPU");
        eprintln!("{speed} m/s on a {RIM} m rim: far {:.2} unbroken {:.2} rim {:.2} m, reach {:.2} m", rim.far, rim.unbroken, rim.rim, rim.reach);
    }
}

#[test]
fn a_new_sea_state_keeps_each_components_phase() {
    let cascades = Cascades::default();
    let (a, b) = (sea(12.0), sea(20.0));
    let mut waves = LongWaves::from_spectrum(crate::Swell::default(), &drive(&a, &cascades, RIM, FAR, 0.68));
    let next = LongWaves::from_spectrum(crate::Swell::default(), &drive(&b, &cascades, RIM, FAR, 0.68));
    let t = 1234.5;
    let before: Vec<f64> = waves.components.iter().map(|c| c[3] - c[2] * t).collect();
    waves.follow(next.clone(), t);
    for (i, (c, p)) in waves.components.iter().zip(&before).enumerate() {
        let d = (c[3] - c[2] * t - p).rem_euclid(TAU);
        assert!(d.min(TAU - d) < 1e-6, "component {i} jumped by {d}");
        assert!((c[2] - next.components[i][2]).abs() < 1e-15 && (c[4] - next.components[i][4]).abs() < 1e-15);
    }
}

#[test]
fn a_bigger_sea_raises_the_substeps_and_stays_inside_the_budget() {
    let mut store = Tunables::default();
    let settings = ShoreSettings::read(&mut store).expect("registers");
    assert!(settings.from_sea && (settings.breaking - 0.68).abs() < 1e-6, "the sea's own swell is the default");
    let frame = ShoreFrame::new(Vec2::ZERO, 72.0, Vec2::Y);
    let shape = SeaShape { domain: 72.0, shelf: RIM as f32, far: FAR as f32 };
    let cascades = Cascades::default();
    let steps = |waves: LongWaves| {
        let mut planner = ShorePlanner::new(settings.swell, RIM);
        planner.waves = waves;
        let input = PlanInput { frame_dt: 1.0 / 60.0, shape, sea_level: 0.0, cells: settings.cells, dx: 72.0 / settings.cells as f32, grid_origin: [0.0, 0.0], settings: &settings };
        let plan = planner.plan(&input);
        assert!(plan.swells.iter().all(|s| s.world[3].is_finite()));
        plan.steps
    };
    let fixed = steps(LongWaves::new(settings.swell, RIM));
    let mut last = fixed;
    for speed in [12.0, 20.0, 30.0] {
        let s = SpectrumParams { wind: WindInput { speed, toward: frame.ez }, ..sea(speed) };
        let n = steps(swell_from_sea(&settings, &frame, &s, &cascades, RIM, FAR));
        assert!(n >= last && n <= settings.max_steps, "{speed} m/s: {n} substeps after {last}");
        eprintln!("{speed} m/s: {n} substeps per 1/60 s frame (Swash's fixed 0.42 m: {fixed})");
        last = n;
    }
    assert!(last > fixed, "the capped sea needs more substeps than Swash's 0.42 m: {last} vs {fixed}");
}
