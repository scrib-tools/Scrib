//! SW-7: the breath rule's countdown, drowning damage, refill, water breathing, knock-out and the
//! submerged test. `dt = 1/64` s is binary-exact, so every tick count below is exact in f32.
#![allow(clippy::float_cmp)] // exact: dt = 1/64 and every value here are binary-exact

use crate::breath::{Breath, BreathInput, BreathParams, TUNABLES, step, submerged};
use crate::query::Immersion;

const DT: f32 = 1.0 / 64.0;

fn params() -> BreathParams {
    BreathParams { hold_s: 20.0, refill_s: 2.0, damage_per_s: 3.0, submerged_fraction: 1.1 }
}

const UNDER: BreathInput =
    BreathInput { submerged: true, water_breathing: false, knocked_out_in_water: false };
const DRY: BreathInput =
    BreathInput { submerged: false, water_breathing: false, knocked_out_in_water: false };

#[test]
fn holding_the_breath_drowns_from_the_tick_it_runs_out() {
    let p = params();
    let mut b = Breath::full(&p);
    for tick in 1..=1279 {
        assert_eq!(step(&mut b, UNDER, &p, DT), 0.0, "tick {tick}");
    }
    assert_eq!(b.left_s, DT);
    assert_eq!(step(&mut b, UNDER, &p, DT), 3.0 / 64.0, "tick 1280");
    assert_eq!(b.left_s, 0.0);
    for tick in 1281..=1400 {
        assert_eq!(step(&mut b, UNDER, &p, DT), 3.0 / 64.0, "tick {tick}");
        assert_eq!(b.left_s, 0.0);
    }
}

#[test]
fn out_of_the_water_the_breath_refills_over_refill_s() {
    let p = params();
    let mut b = Breath { left_s: 0.0 };
    for _ in 0..64 {
        assert_eq!(step(&mut b, DRY, &p, DT), 0.0);
    }
    assert_eq!(b.left_s, 10.0);
    for _ in 0..63 {
        step(&mut b, DRY, &p, DT);
    }
    assert!(!b.is_full(&p));
    step(&mut b, DRY, &p, DT);
    assert_eq!(b.left_s, 20.0);
    assert!(b.is_full(&p));
    step(&mut b, DRY, &p, DT);
    assert_eq!(b.left_s, 20.0, "clamped at hold_s");
}

#[test]
fn refill_zero_is_full_in_one_tick() {
    let p = BreathParams { refill_s: 0.0, ..params() };
    let mut b = Breath { left_s: 0.0 };
    assert_eq!(step(&mut b, DRY, &p, DT), 0.0);
    assert_eq!(b.left_s, 20.0);
}

#[test]
fn water_breathing_under_water_neither_counts_down_nor_drowns() {
    let p = params();
    let breathing = BreathInput { water_breathing: true, ..UNDER };
    let mut b = Breath::full(&p);
    for _ in 0..3000 {
        assert_eq!(step(&mut b, breathing, &p, DT), 0.0);
    }
    assert_eq!(b.left_s, 20.0);
    let mut low = Breath { left_s: 5.0 };
    step(&mut low, breathing, &p, DT);
    assert!(low.left_s > 5.0, "the timer refills");
    let knocked = BreathInput { knocked_out_in_water: true, ..breathing };
    assert_eq!(step(&mut low, knocked, &p, DT), 0.0, "knocked out but breathing water");
}

#[test]
fn knocked_out_with_the_feet_in_water_loses_the_breath_at_once() {
    let p = params();
    let knocked = BreathInput { knocked_out_in_water: true, ..DRY };
    let mut b = Breath::full(&p);
    assert_eq!(step(&mut b, knocked, &p, DT), 3.0 / 64.0);
    assert_eq!(b.left_s, 0.0);
}

#[test]
fn submerged_needs_the_surface_past_the_fraction_of_the_height() {
    let p = params();
    let at = |depth: f32| Immersion { depth, fraction: 1.0, sample: None };
    assert!(submerged(&at(2.0), 1.8, &p));
    assert!(!submerged(&at(1.95), 1.8, &p));
    assert!(!submerged(&at(0.0), 1.8, &p));
    assert!(!submerged(&at(f32::NAN), 1.8, &p));
}

#[test]
fn lowering_hold_s_clamps_the_breath_left() {
    let mut p = params();
    let mut b = Breath::full(&p);
    p.hold_s = 10.0;
    step(&mut b, DRY, &p, DT);
    assert_eq!(b.left_s, 10.0);
    let mut b = Breath::full(&params());
    step(&mut b, UNDER, &p, DT);
    assert_eq!(b.left_s, 10.0 - DT);
}

#[test]
fn defaults_read_the_tunables() {
    let p = BreathParams::default();
    assert_eq!(p, params());
    assert_eq!(TUNABLES.len(), 4);
}
