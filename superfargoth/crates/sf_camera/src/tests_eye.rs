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
        ..EyeParams::from_values(sf_controller::sf_tunables::Def::default_value)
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

#[test]
fn sneaking_sinks_to_its_share_and_comes_back_at_any_frame_rate() {
    let p = EyeParams::from_values(sf_controller::sf_tunables::Def::default_value);
    let look = Look::new(0.0, 0.0);
    let head = Vec3::new(0.0, 1.2 + p.up, 0.0);
    let after = |fps: u16, secs: u16, sneaking: bool, rig: &mut EyeRig| {
        (0..fps * secs).fold(head, |_, _| rig.sneak(head, look, sneaking, Some(1.6), &p, 1.0 / f32::from(fps)))
    };
    for fps in [30, 144] {
        let mut rig = EyeRig::new();
        let low = after(fps, 2, true, &mut rig);
        assert!((low.y - (1.6 + p.up) * p.sneak_height).abs() < 1e-3 && (low.z - p.sneak_forward).abs() < 1e-3, "{low}");
        assert!((after(fps, 2, false, &mut rig) - head).length() < 1e-3, "back on the head");
    }
    assert_eq!(EyeRig::new().sneak(head, look, true, None, &p, 1.0), head, "no body known: on the head");
}

#[test]
fn a_low_eye_leaves_the_body_ahead_or_else_upward() {
    let chest = [crate::BodyPart { a: Vec3::ZERO, b: Vec3::Y, radius: 0.2 }];
    let look = Look::new(0.0, 0.0);
    let (eye, clear) = (Vec3::new(0.0, 0.8, 0.1), |e: Vec3| chest[0].distance(e) >= 0.05 - 1e-3);
    let ahead = crate::clear_of_body(eye, look, 1.6, &chest, 0.05, 0.3);
    assert!(clear(ahead) && (ahead.z - 0.25).abs() < 2e-3 && (ahead.y - 0.8).abs() < 1e-6, "{ahead}");
    let up = crate::clear_of_body(eye, look, 1.6, &chest, 0.05, 0.0);
    assert!(clear(up) && up.y < 1.6 && (up.z - 0.1).abs() < 1e-6, "{up}");
    assert_eq!(crate::clear_of_body(eye, look, 0.8, &chest, 0.05, 0.3), eye, "an eye on the head is left alone");
}

#[test]
fn a_dip_stops_above_an_arm_and_never_passes_it() {
    let arm = [crate::BodyPart { a: Vec3::new(-0.3, 1.2, 0.0), b: Vec3::new(0.3, 1.2, 0.0), radius: 0.05 }];
    let eye = Vec3::Y * 1.6;
    let (look, disc) = (Look::new(0.0, 0.0), crate::NearDisc { near: 0.1, radius: 0.2 });
    let moved = |z: f32| arm.map(|b| crate::BodyPart { a: b.a + Vec3::Z * z, b: b.b + Vec3::Z * z, ..b });
    let depth = |d: f32, parts: &[crate::BodyPart]| crate::clear_depth(eye, look, d, parts, disc);
    assert!((0.1..=0.13).contains(&depth(0.8, &moved(0.1))), "{}", depth(0.8, &moved(0.1)));
    assert!((depth(0.05, &moved(0.1)) - 0.05).abs() < 1e-6 && (depth(0.8, &[]) - 0.8).abs() < 1e-6);
    assert!((depth(0.8, &moved(-0.2)) - 0.8).abs() < 1e-6, "a shoulder behind the near plane does not stop it");
}

/// A striding head that bobs, sways, nods ahead and snaps once a step leaves nothing of itself in the eye; a lean that comes to stay
/// does, and the eye is never behind it.
#[test]
fn a_striding_head_leaves_only_its_slow_part() {
    let p = EyeParams::from_values(sf_controller::sf_tunables::Def::default_value);
    let (mut rig, look, dt, period) = (EyeRig::new(), Look::new(0.7, 0.0), 1.0 / 130.0, 0.69f32);
    let (ahead, right) = (Vec3::new(0.7f32.sin(), 0.0, 0.7f32.cos()), look.right());
    let mut seen = Vec::new();
    for i in 0..1560u16 {
        let t = f32::from(i) * dt;
        let beat = std::f32::consts::TAU * t / period;
        let snap = if (t * 2.0 / period).fract() < 0.5 { 0.012 } else { 0.0 };
        let lean = if i < 780 { 0.1 } else { 0.3 };
        let head = Vec3::Y * (1.6 + 0.05 * (2.0 * beat).sin() + snap) + right * 0.03 * beat.sin() + ahead * (lean + 0.08 * (2.0 * beat).cos());
        rig.striding(Some(period));
        let eye = rig.update(head, look, None, &p, dt);
        seen.push(Vec3::new(eye.dot(right), eye.y, eye.dot(ahead)));
        assert!(i < 300 || (780..1000).contains(&i) || eye.dot(ahead) > head.dot(ahead) + p.forward - 0.01, "never behind the head: {i}");
    }
    let range = |s: &[Vec3]| s.iter().fold(Vec3::MIN, |m, v| m.max(*v)) - s.iter().fold(Vec3::MAX, |m, v| m.min(*v));
    assert!(range(&seen[400..780]).max_element() < 0.002, "{}", range(&seen[400..780]));
    assert!((seen[1559].z - seen[779].z - 0.2).abs() < 0.002, "the lean is in it");
    // Turning takes the eye along at once.
    let before = seen[1559];
    let turned = rig.update(Vec3::ZERO, Look::new(2.2, 0.0), None, &p, 0.0);
    near(Vec3::new(turned.dot(Look::new(2.2, 0.0).right()), turned.y, turned.dot(Vec3::new(2.2f32.sin(), 0.0, 2.2f32.cos()))), before);
}

#[test]
fn an_eye_held_back_through_its_body_knows_it() {
    use crate::{BodyPart, enters_body};
    let chest = [BodyPart { a: Vec3::new(0.0, 1.2, 0.2), b: Vec3::new(0.0, 1.5, 0.25), radius: 0.13 }];
    let wish = Vec3::new(0.0, 1.55, 0.55);
    assert!(!enters_body(wish, wish, &chest, 0.05) && !enters_body(wish, wish - Vec3::Z * 0.05, &chest, 0.05), "clear of it");
    assert!(enters_body(wish, Vec3::new(0.0, 1.55, 0.2), &chest, 0.05), "in it");
    assert!(enters_body(wish, Vec3::new(0.0, 1.55, -0.1), &chest, 0.05), "and out at its back");
}

/// A body that leans ahead running and stands up at a stop: with room ahead for that lean the eye stays where it was, without it
/// the view is pulled back by all of it. A move that has the head itself is not held.
#[test]
fn a_stop_does_not_pull_the_eye_back() {
    let fell = |ahead_least: f32| {
        let p = EyeParams { ahead_least, ..EyeParams::from_values(sf_controller::sf_tunables::Def::default_value) };
        let (mut rig, look) = (EyeRig::new(), Look::default());
        let at = |rig: &mut EyeRig, lean: f32, period: Option<f32>, follow: Option<f32>| {
            rig.striding(period);
            (0..180).fold(0.0, |_, _| rig.update(HEAD.with_z(lean), look, follow, &p, DT).z)
        };
        let (stood, ran) = (at(&mut rig, 0.05, None, None), at(&mut rig, 0.2, Some(0.6), None));
        let (stopped, seated) = (at(&mut rig, 0.05, None, None), at(&mut rig, 0.05, None, Some(1.0)));
        assert!((seated - p.forward - 0.05).abs() < 1e-3, "{seated}");
        (ran - stood, ran - stopped)
    };
    let (held, free) = (fell(0.2), fell(0.0));
    assert!(held.0.abs() < 1e-3 && held.1.abs() < 1e-3, "{held:?}");
    assert!((free.1 - 0.15).abs() < 1e-3, "{free:?}");
}
