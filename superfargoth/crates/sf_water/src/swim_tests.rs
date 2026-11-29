//! FL-5c1: the swim rule's hysteresis, current, clamp, wading, dry cases and defaults.

use glam::Vec3;
use sf_records::RecordId;

use crate::query::{Immersion, WaterSample};
use crate::records::WaterKind;
use crate::swim::{SwimParams, TUNABLES, WadeParams, medium, wade_factor};

fn sample(velocity: Vec3) -> WaterSample {
    WaterSample {
        body: RecordId::new("test_river"),
        kind: WaterKind::River,
        height: 0.0,
        normal: Vec3::Y,
        velocity,
        depth: f32::INFINITY,
    }
}

fn immersed(fraction: f32, velocity: Vec3) -> Immersion {
    Immersion { depth: 1.5, fraction, sample: Some(sample(velocity)) }
}

fn hysteresis_params() -> SwimParams {
    SwimParams { enter_fraction: 0.9, exit_fraction: 0.6, ..SwimParams::default() }
}

fn assert_vec_near(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-6, "{a} != {b}");
}

#[test]
fn swim_hysteresis_enters_at_enter_and_leaves_below_exit() {
    let p = hysteresis_params();
    let swims = |fraction, swimming| medium(&immersed(fraction, Vec3::ZERO), swimming, &p).swim;
    assert!(swims(0.9, false));
    assert!(!swims(0.85, false));
    assert!(swims(0.85, true));
    assert!(swims(0.6, true));
    assert!(!swims(0.59, true));
    assert!(!swims(0.89, false));
}

#[test]
fn swim_exit_above_enter_counts_as_enter() {
    let p = SwimParams { enter_fraction: 0.5, exit_fraction: 0.8, ..SwimParams::default() };
    // A swimmer at 0.6 stays: the exit threshold is min(0.8, 0.5) = 0.5.
    assert!(medium(&immersed(0.6, Vec3::ZERO), true, &p).swim);
    assert!(!medium(&immersed(0.49, Vec3::ZERO), true, &p).swim);
}

#[test]
fn swim_current_is_the_horizontal_velocity_times_gain() {
    let v = Vec3::new(1.5, 0.4, -2.0);
    let p = SwimParams { current_gain: 1.0, ..SwimParams::default() };
    let m = medium(&immersed(1.0, v), true, &p);
    assert!(m.swim);
    assert_eq!(m.current, Vec3::new(1.5, 0.0, -2.0));

    let p = SwimParams { current_gain: 0.5, ..SwimParams::default() };
    let m = medium(&immersed(1.0, v), true, &p);
    assert_eq!(m.current, Vec3::new(0.75, 0.0, -1.0));
}

#[test]
fn swim_current_is_clamped_to_max_speed() {
    let p = SwimParams { current_gain: 1.0, max_mps: 3.0, ..SwimParams::default() };
    let m = medium(&immersed(1.0, Vec3::new(6.0, 0.0, 8.0)), true, &p);
    assert_vec_near(m.current, Vec3::new(1.8, 0.0, 2.4));
    assert!((m.current.length() - 3.0).abs() < 1e-6);
}

#[test]
fn swim_wading_scales_the_current_by_wade_gain_and_fraction() {
    let p = SwimParams { current_gain: 1.0, wade_gain: 0.3, ..SwimParams::default() };
    let imm = immersed(0.5, Vec3::new(2.0, 0.0, 0.0));
    let m = medium(&imm, false, &p);
    assert!(!m.swim);
    assert_vec_near(m.current, Vec3::new(0.3, 0.0, 0.0));
    assert!((m.surface - imm.depth).abs() < 1e-6, "{}", m.surface);
}

#[test]
fn swim_dry_without_sample_or_depth() {
    let p = SwimParams::default();
    let dry = |imm: &Immersion| {
        let m = medium(imm, true, &p);
        assert!(!m.swim);
        assert!(m.surface.abs() < 1e-6, "{}", m.surface);
        assert_eq!(m.current, Vec3::ZERO);
    };
    dry(&Immersion { depth: 1.0, fraction: 1.0, sample: None });
    dry(&Immersion { depth: 0.0, fraction: 1.0, sample: Some(sample(Vec3::X)) });
    dry(&Immersion { depth: -0.5, fraction: 1.0, sample: Some(sample(Vec3::X)) });
    dry(&Immersion { depth: f32::NAN, fraction: 1.0, sample: Some(sample(Vec3::X)) });
}

#[test]
fn swim_non_finite_velocity_gives_no_current() {
    let p = SwimParams::default();
    let m = medium(&immersed(1.0, Vec3::new(f32::NAN, 0.0, 1.0)), true, &p);
    assert_eq!(m.current, Vec3::ZERO);
    let m = medium(&immersed(1.0, Vec3::new(f32::INFINITY, 0.0, 1.0)), true, &p);
    assert_eq!(m.current, Vec3::ZERO);
}

#[test]
fn swim_defaults_match_the_defs() {
    let p = SwimParams::default();
    assert_eq!(
        p,
        SwimParams {
            enter_fraction: 0.7,
            exit_fraction: 0.6,
            current_gain: 1.0,
            wade_gain: 0.3,
            max_mps: 3.0,
            wade: WadeParams { start: 0.1, min_factor: 0.5 },
        }
    );
    assert_eq!(TUNABLES.len(), 7);
    for d in TUNABLES {
        assert!(d.name().starts_with("swim."), "{}", d.name());
    }
}

/// WW-1: a body 1.8 m tall at the default enter fraction (0.7) walks on water up to 3.06 m over
/// its feet.
fn floor_at(depth: f32) -> Option<(f64, Vec3)> {
    crate::swim::walk_floor(&Immersion { depth, fraction: 1.0, sample: Some(sample(Vec3::ZERO)) }, 1.8, &SwimParams::default())
}

#[test]
fn walk_floor_within_the_limit() {
    assert_eq!(floor_at(-2.0), Some((0.0, Vec3::Y)), "above the water: the floor to land on");
    assert_eq!(floor_at(0.0), Some((0.0, Vec3::Y)));
    assert_eq!(floor_at(3.0), Some((0.0, Vec3::Y)), "under, within (0.7 + 1) x 1.8 m");
}

#[test]
fn walk_floor_none_too_deep() {
    assert_eq!(floor_at(3.1), None);
}

#[test]
fn walk_floor_none_without_water() {
    let dry = Immersion { depth: 0.0, fraction: 0.0, sample: None };
    assert_eq!(crate::swim::walk_floor(&dry, 1.8, &SwimParams::default()), None);
}

/// WD-1a: 1 when dry and at the ankles, non-increasing, exactly the floor at and past the swim
/// entry, never below it; NaN gives 1; a tuned `enter_fraction <= start` is a step.
#[test]
#[allow(clippy::float_cmp)] // exact: 1 and 0 come out of the formula unrounded
fn wade_factor_eases_from_one_to_the_floor() {
    let p = SwimParams::default();
    assert_eq!(wade_factor(0.0, &p), 1.0);
    assert_eq!(wade_factor(p.wade.start, &p), 1.0);
    let mut last = 1.0_f32;
    for i in 0..=100_u16 {
        let f = f32::from(i) / 100.0;
        let w = wade_factor(f, &p);
        assert!(w <= last + 1e-6, "rises at {f}: {w} > {last}");
        assert!(w >= p.wade.min_factor - 1e-6, "below the floor at {f}: {w}");
        if f >= p.enter_fraction {
            assert!((w - p.wade.min_factor).abs() < 1e-6, "not the floor at {f}: {w}");
        }
        last = w;
    }
    assert_eq!(wade_factor(f32::NAN, &p), 1.0);
    assert_eq!(wade_factor(f32::INFINITY, &p), 1.0);
    let step = SwimParams { enter_fraction: 0.05, ..SwimParams::default() };
    assert_eq!(wade_factor(0.04, &step), 1.0);
    assert!((wade_factor(0.05, &step) - 0.5).abs() < 1e-6);
}

/// WD-1a: the drag is 0 when dry, `1 - wade_factor` for a wader, 0 for a swimmer.
#[test]
#[allow(clippy::float_cmp)] // exact: dry and swimming drags are the literal 0
fn medium_drags_only_waders() {
    let p = SwimParams::default();
    let dry = Immersion { depth: 0.0, fraction: 0.0, sample: None };
    assert_eq!(medium(&dry, false, &p).drag, 0.0);
    let wader = medium(&immersed(0.5, Vec3::ZERO), false, &p);
    assert!(!wader.swim);
    assert!((wader.drag - (1.0 - wade_factor(0.5, &p))).abs() < 1e-6);
    assert!(wader.drag > 0.0 && wader.drag < 0.5, "{}", wader.drag);
    let swimmer = medium(&immersed(1.0, Vec3::ZERO), false, &p);
    assert!(swimmer.swim);
    assert_eq!(swimmer.drag, 0.0);
}
