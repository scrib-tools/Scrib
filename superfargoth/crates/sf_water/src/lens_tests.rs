//! W-LENS1: the lens wetness state (`water-underwater.md` "W-LENS" "Test"). `dt = 1/64` s and the
//! settings are binary-exact, so every value below is exact in f32.
#![allow(clippy::float_cmp)] // exact: dt = 1/64, duration 4 s, full after 1 s

use crate::lens::{
    BLUR, DENSITY, DURATION_S, FULL_AFTER_S, LensSettings, LensWetness, MIN_WET, REFRACT, TRAIL_SPEED,
    TUNABLES,
};

const DT: f32 = 1.0 / 64.0;

fn settings() -> LensSettings {
    LensSettings { enabled: true, duration_s: 4.0, full_after_s: 1.0, min_wet: 0.3 }
}

/// Dives, stays under for `frames` frames in all (the dive's own frame included), then surfaces;
/// returns the wetness on the surfacing frame.
fn dive(lens: &mut LensWetness, frames: u32, s: &LensSettings) -> f32 {
    lens.update(Some(true), DT, s);
    for _ in 1..frames {
        assert_eq!(lens.update(None, DT, s), 0.0, "the lens is dry under water");
    }
    lens.update(Some(false), DT, s)
}

#[test]
fn two_seconds_under_surfaces_fully_wet() {
    let s = settings();
    let mut lens = LensWetness::default();
    assert_eq!(dive(&mut lens, 128, &s), 1.0); // 128 / 64 = 2 s, clamped to 1
    assert!(!lens.under);
    assert_eq!(lens.under_s, 0.0);
}

#[test]
fn wetness_follows_the_time_under_between_the_bounds() {
    let s = settings();
    let mut lens = LensWetness::default();
    assert_eq!(dive(&mut lens, 32, &s), 0.5); // 0.5 s of full_after_s = 1 s
}

#[test]
fn a_short_dip_leaves_min_wet() {
    let s = settings();
    let mut lens = LensWetness::default();
    assert_eq!(dive(&mut lens, 6, &s), 0.3); // 0.09375 s, under min_wet
}

#[test]
fn the_lens_dries_linearly_to_zero_at_duration_s() {
    let s = settings();
    let mut lens = LensWetness::default();
    assert_eq!(dive(&mut lens, 128, &s), 1.0);
    // 4 s to dry = 256 frames, 1/256 per frame.
    for k in 1..=256_u16 {
        let wet = lens.update(None, DT, &s);
        assert_eq!(wet, 1.0 - f32::from(k) / 256.0, "frame {k}");
    }
    assert_eq!(lens.wet, 0.0);
    for _ in 0..64 {
        assert_eq!(lens.update(None, DT, &s), 0.0, "stays dry, never negative");
    }
}

#[test]
fn going_under_clears_the_lens() {
    let s = settings();
    let mut lens = LensWetness::default();
    assert_eq!(dive(&mut lens, 128, &s), 1.0);
    lens.update(None, DT, &s);
    assert!(lens.wet > 0.0);
    assert_eq!(lens.update(Some(true), DT, &s), 0.0);
    assert!(lens.under);
    assert_eq!(lens.under_s, DT, "a new dive counts from its own frame");
}

#[test]
fn switch_off_never_wets_the_lens() {
    let s = LensSettings { enabled: false, ..settings() };
    let mut lens = LensWetness::default();
    assert_eq!(dive(&mut lens, 128, &s), 0.0);
    assert_eq!(lens.update(None, DT, &s), 0.0);
    assert_eq!(dive(&mut lens, 6, &s), 0.0);
}

#[test]
fn lens_tunables_match_the_spec_table() {
    assert_eq!(DURATION_S.default_value(), 4.0);
    assert_eq!(FULL_AFTER_S.default_value(), 1.0);
    assert_eq!(MIN_WET.default_value(), 0.3);
    assert_eq!(DENSITY.default_value(), 14);
    assert_eq!(REFRACT.default_value(), 0.005);
    assert_eq!(BLUR.default_value(), 0.0015);
    assert_eq!(TRAIL_SPEED.default_value(), 0.35);
    let names: Vec<&str> = TUNABLES.iter().map(|d| d.name()).collect();
    assert_eq!(
        names,
        [
            "water.lens.duration_s",
            "water.lens.full_after_s",
            "water.lens.min_wet",
            "water.lens.density",
            "water.lens.refract",
            "water.lens.blur",
            "water.lens.trail_speed",
        ]
    );
    let d = LensSettings::default();
    assert!(d.enabled);
    assert_eq!((d.duration_s, d.full_after_s, d.min_wet), (4.0, 1.0, 0.3));
}
