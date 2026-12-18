use glam::Vec2;
use sf_tunables::{SetBy, Tunables};

use crate::sea::{SeaShape, sea_at, swell_shape as gpu_shape};
use crate::step::{StepInput, TimeStep};
use crate::swell::{LongWaves, SWELL_COUNT, Swell, swell_shape, wavenumber};
use crate::tunables::{SWELL_HEIGHT, ShoreSettings};
use crate::{GRAVITY, ShoreFrame, ShorePlacement};

const SHELF: f64 = 2.2;

#[test]
fn wavenumber_solves_the_dispersion_relation() {
    for (omega, depth) in [(0.816, 2.2), (2.0, 0.5), (0.5, 11.2)] {
        let k: f64 = wavenumber(omega, depth);
        assert!((GRAVITY * k * (k * depth).tanh() - omega * omega).abs() < 1e-9, "{omega} {depth}");
    }
}

#[test]
fn the_gpu_profile_matches_swash_cpu_profile() {
    for (h, k, d) in [(0.42, 0.37, 2.2), (0.9, 0.3, 2.2), (0.1, 0.8, 1.0)] {
        let cpu = swell_shape(h, k, d);
        let odd: f64 = cpu.iter().step_by(2).sum();
        assert!((odd - 1.0).abs() < 1e-12);
        let (a, b) = gpu_shape(h as f32, k as f32, d as f32);
        for (g, c) in a.iter().chain(&b).zip(cpu) {
            assert!((f64::from(*g) - c).abs() < 1e-4, "{g} vs {c}");
        }
    }
}

#[test]
fn swash_defaults_give_its_twelve_components() {
    let waves = LongWaves::new(Swell::default(), SHELF);
    assert_eq!(waves.components.len(), SWELL_COUNT);
    let g = waves.components[0];
    assert!((g[4] - 0.42 / 4.0 * 1.8f64.sqrt()).abs() < 1e-12, "groundswell amplitude");
    assert!((g[2] - 2.0 * std::f64::consts::PI / 7.7).abs() < 1e-12);
    // Every component within LIMIT (45 degrees) of the normal.
    for c in &waves.components {
        assert!((c[7].atan2(c[6]) - std::f64::consts::FRAC_PI_2).abs() <= std::f64::consts::FRAC_PI_4 + 1e-9);
    }
}

#[test]
fn sea_at_inside_the_square_is_swash_elevation() {
    let waves = LongWaves::new(Swell::default(), SHELF);
    let shape = SeaShape { domain: 72.0, shelf: SHELF as f32, far: 11.2 };
    for t in [0.0, 3.3, 61.0] {
        let state = waves.pack(t, 1.0);
        for xz in [[0.0, 0.0], [-20.0, -33.0], [30.0, 10.0]] {
            let gpu = sea_at(&state, &shape, xz, 0.0).height;
            let cpu = waves.elevation(f64::from(xz[0]), f64::from(xz[1]), t);
            assert!((f64::from(gpu) - cpu).abs() < 2e-4, "t {t} at {xz:?}: {gpu} vs {cpu}");
            assert!(gpu.is_finite());
        }
        let far = sea_at(&state, &shape, [5.0, -300.0], 2.0);
        assert!(far.height.is_finite() && far.velocity.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn the_time_step_is_swash_numbers() {
    // Sim map 1.2 (Swash Water.ts:348-356): default swell, tide 0, at 1/60 s: low 8.41 ms / 2, high 4.20 ms / 4.
    for (n, dt_ms, steps) in [(768.0, 8.41, 2), (1536.0, 4.20, 4)] {
        let s = TimeStep::plan(StepInput { frame_dt: 1.0 / 60.0, dx: 72.0 / n, shelf: SHELF, sea_level: 0.0, swell_height: 0.42, measured: 0.0, fastest: 0.0, rise: 0.0, max_steps: 20 });
        assert!((s.deepest - 2.878).abs() < 1e-9);
        assert!((s.dt_max * 1000.0 - dt_ms).abs() < 0.01, "{}", s.dt_max);
        assert_eq!(s.steps, steps);
    }
}

#[test]
fn the_frame_turns_and_the_rim_depth_is_measured() {
    // A 1:20 beach rising to the east, open sea to the west (the beach lab's).
    let frame = ShoreFrame::new(Vec2::new(-12.0, 46.0), 72.0, Vec2::new(-1.0, 0.0));
    let local = frame.to_local(Vec2::new(-48.0, 46.0));
    assert!((local - Vec2::new(0.0, -36.0)).length() < 1e-4, "the seaward rim is local -Z: {local}");
    assert!((frame.to_world(frame.to_local(Vec2::new(3.0, 7.0))) - Vec2::new(3.0, 7.0)).length() < 1e-4);
    let placed = ShorePlacement::measure(&frame, |p| -3.0 + (p.x + 60.0) * 0.05);
    assert!((placed.shelf - 2.4).abs() < 1e-4, "{placed:?}");
    assert!((placed.far - 9.9).abs() < 1e-4, "{placed:?}");
}

#[test]
fn an_override_changes_the_swell() {
    let mut store = Tunables::default();
    let base = ShoreSettings::read(&mut store).expect("registers");
    let id = store.id_of(&SWELL_HEIGHT).expect("registered");
    store.write(id, 0.8, SetBy::User).expect("in range");
    let raised = ShoreSettings::read(&mut store).expect("reads");
    let amp = |s: &ShoreSettings| LongWaves::new(s.swell, SHELF).components[0][4];
    assert!(amp(&raised) > 1.9 * amp(&base), "{} vs {}", amp(&raised), amp(&base));
}
