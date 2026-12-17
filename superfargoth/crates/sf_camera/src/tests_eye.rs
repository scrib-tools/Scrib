//! The first-person eye rig ([`crate::eye`]).

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;

use crate::{CollisionParams, EyeParams, EyeRig, Look};

const DT: f32 = 1.0 / 60.0;
const HEAD: Vec3 = Vec3::new(0.0, 1.5, 0.05);

fn params() -> EyeParams {
    EyeParams {
        up: 0.1,
        forward: 0.2,
        down_start: 0.5,
        down_full: 1.5,
        down_forward: 0.1,
        down_drop: 0.05,
        halflife: 0.2,
        follow: 0.25,
        follow_halflife: 0.1,
        max_lag: 0.15,
        probe: CollisionParams::default(),
        near: 0.1,
        near_down: 0.04,
    }
}

fn near(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-5, "{a} is not {b}");
}

#[test]
fn a_still_head_gives_the_offset_along_the_look() {
    let p = params();
    near(EyeRig::new().update(HEAD, Look::new(0.0, 0.0), None, &p, DT), HEAD + Vec3::new(0.0, 0.1, 0.2));
    near(EyeRig::new().update(HEAD, Look::new(FRAC_PI_2, 0.3), None, &p, DT), HEAD + Vec3::new(0.2, 0.1, 0.0));
}

#[test]
fn looking_down_moves_the_eye_ahead_and_down() {
    let p = params();
    near(EyeRig::new().update(HEAD, Look::new(0.0, -1.5), None, &p, DT), HEAD + Vec3::new(0.0, 0.05, 0.3));
    // Half way between start and full: smoothstep(0.5) = 0.5.
    near(EyeRig::new().update(HEAD, Look::new(0.0, -1.0), None, &p, DT), HEAD + Vec3::new(0.0, 0.075, 0.25));
    assert!((p.near_at(0.4) - 0.1).abs() < 1e-6 && (p.near_at(-1.5) - 0.04).abs() < 1e-6 && (p.near_at(-1.0) - 0.07).abs() < 1e-6);
}

/// One frame after the head jumps by `by`, the eye's move for `follow` (the rig at rest before).
fn moved(follow: f32, by: Vec3) -> Vec3 {
    let (mut rig, p, look) = (EyeRig::new(), params(), Look::default());
    let before = rig.update(HEAD, look, Some(follow), &p, DT);
    rig.update(HEAD + by, look, Some(follow), &p, DT) - before
}

#[test]
fn height_and_side_are_damped_and_ahead_is_not() {
    // One frame of a 0.2 s half-life covers 1 - 2^(-1/12) of the gap.
    let covered = 1.0 - 0.5f32.powf(1.0 / 12.0);
    for axis in [Vec3::X, Vec3::Y] {
        near(moved(0.0, axis * 0.1), axis * 0.1 * covered);
        near(moved(0.5, axis * 0.1), axis * 0.1 * (covered + 0.5 * (1.0 - covered)));
        near(moved(1.0, axis * 0.1), axis * 0.1);
    }
    near(moved(0.0, Vec3::Z * 0.1), Vec3::Z * 0.1);
}

#[test]
fn the_eye_never_trails_the_head_by_more_than_the_limit() {
    near(moved(0.0, Vec3::Y * -1.0), Vec3::Y * -0.85);
}

#[test]
fn a_steady_rig_settles_on_a_new_stance() {
    let (mut rig, p, look) = (EyeRig::new(), params(), Look::default());
    rig.update(HEAD, look, Some(0.0), &p, DT);
    let crouched = HEAD - Vec3::Y * 0.5;
    let mut eye = Vec3::ZERO;
    for _ in 0..300 {
        eye = rig.update(crouched, look, Some(0.0), &p, DT);
    }
    near(eye, crouched + Vec3::new(0.0, 0.1, 0.2));
}
