//! The first-person feel layers ([`crate::feel`]).

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;

use crate::feel::widened;
use crate::{ArmsLag, FeelEvents, FeelInput, FeelOffset, FeelParams, FeelRig, Look};

const AHEAD: Look = Look::new(0.0, 0.0);

fn params() -> FeelParams {
    FeelParams {
        full_speed: 7.0,
        dip: 0.1,
        dip_from: 2.0,
        dip_full: 10.0,
        dip_time: 0.1,
        roll_turn: 0.02,
        roll_strafe: 0.03,
        roll_halflife: 0.1,
        push: 0.04,
        push_time: 0.1,
        step: 0.01,
        step_time: 0.05,
        widen: 0.1,
        widen_from: 3.5,
        widen_halflife: 0.2,
        arms: 0.05,
        arms_halflife: 0.05,
    }
}

/// [`params`] with every strength at 0.
fn off() -> FeelParams {
    FeelParams { dip: 0.0, roll_turn: 0.0, roll_strafe: 0.0, push: 0.0, step: 0.0, widen: 0.0, arms: 0.0, ..params() }
}

fn moving(x: f32, z: f32) -> FeelInput {
    FeelInput { velocity: Vec3::new(x, 0.0, z), ..FeelInput::default() }
}

fn landing(speed: f32) -> FeelInput {
    FeelInput { events: FeelEvents { landing: speed, steps: 0.0 }, ..FeelInput::default() }
}

/// `first` for one frame, then `rest` for `frames` more.
fn play(first: &FeelInput, rest: &FeelInput, p: &FeelParams, frames: u16, dt: f32) -> (FeelRig, FeelOffset) {
    let mut rig = FeelRig::new();
    let mut out = rig.update(first, AHEAD, p, dt);
    for _ in 0..frames {
        out = rig.update(rest, AHEAD, p, dt);
    }
    (rig, out)
}

#[test]
fn zero_strength_changes_nothing() {
    let p = off();
    let mut rig = FeelRig::new();
    let mut arms = ArmsLag::default();
    let busy = FeelInput { velocity: Vec3::new(3.0, -2.0, 6.0), turn_rate: 4.0, events: FeelEvents { landing: 12.0, steps: 1.0 } };
    for (i, input) in [busy, FeelInput::default(), busy].into_iter().cycle().take(60).enumerate() {
        let look = if i % 2 == 0 { AHEAD } else { Look::new(1.0, -0.5) };
        assert_eq!(rig.update(&input, look, &p, 1.0 / 60.0), FeelOffset::default());
        assert_eq!(widened(1.2, rig.widening()).to_bits(), 1.2f32.to_bits());
        assert_eq!(arms.update(look, true, &p, 1.0 / 60.0), Look::default());
    }
}

#[test]
fn everything_returns_to_rest() {
    let p = params();
    let mut rig = FeelRig::new();
    let mut arms = ArmsLag::default();
    let dt = 1.0 / 60.0;
    let busy = FeelInput { velocity: Vec3::new(3.0, 0.0, 6.0), turn_rate: 4.0, events: FeelEvents { landing: 12.0, steps: 1.0 } };
    rig.update(&FeelInput::default(), AHEAD, &p, dt);
    let hit = rig.update(&busy, AHEAD, &p, dt);
    assert!(hit.eye.length() > 0.0 && rig.widening() > 0.0);
    arms.update(AHEAD, true, &p, dt);
    arms.update(Look::new(0.3, 0.2), true, &p, dt);
    let mut out = hit;
    let mut behind = Look::default();
    for _ in 0..300 {
        out = rig.update(&FeelInput::default(), AHEAD, &p, dt);
        behind = arms.update(Look::new(0.3, 0.2), true, &p, dt);
    }
    assert!(out.eye.length() < 1e-5 && out.roll.abs() < 1e-5 && rig.widening() < 1e-5, "{out:?}");
    assert!(behind.yaw.abs() < 1e-5 && behind.pitch.abs() < 1e-5, "{behind:?}");
}

#[test]
fn finite_at_any_frame_time() {
    let p = params();
    let mut rig = FeelRig::new();
    let mut arms = ArmsLag::default();
    let busy = FeelInput { velocity: Vec3::new(3.0, 0.0, 6.0), turn_rate: 4.0, events: FeelEvents { landing: 12.0, steps: 1.0 } };
    let broken = FeelInput { velocity: Vec3::NAN, turn_rate: f32::INFINITY, ..busy };
    for dt in [0.0, 1e-9, 1e-4, 0.25, 10.0, 1e30, -1.0, f32::NAN, f32::INFINITY] {
        for input in [busy, FeelInput::default(), broken] {
            let out = rig.update(&input, Look::new(dt.clamp(-1.0, 1.0).max(-1.0), 0.1), &p, dt);
            assert!(out.eye.is_finite() && out.roll.is_finite() && rig.widening().is_finite(), "dt {dt}: {out:?}");
            assert!(out.eye.length() < p.dip + p.step + p.push + 1e-4, "dt {dt}: {out:?}");
            let behind = arms.update(Look::new(2.0, -1.0), true, &p, dt);
            assert!(behind.yaw.abs() <= p.arms && behind.pitch.abs() <= p.arms, "dt {dt}: {behind:?}");
        }
    }
}

#[test]
fn a_landing_dips_by_its_speed_and_is_deepest_after_its_time() {
    let p = params();
    let still = FeelInput::default();
    let deepest = |speed: f32| play(&landing(speed), &still, &p, 9, 0.01).1.eye.y;
    assert!((deepest(10.0) + p.dip).abs() < 1e-5, "the whole dip after 0.1 s: {}", deepest(10.0));
    assert!((deepest(6.0) + p.dip * 0.5).abs() < 1e-5, "half of it half way between the two speeds");
    assert!(deepest(40.0) >= -p.dip - 1e-6, "never deeper");
    assert_eq!(play(&landing(2.0), &still, &p, 9, 0.01).1, FeelOffset::default(), "a step down is no landing");
}

#[test]
fn a_planted_foot_pulses_by_speed() {
    let p = params();
    let run = moving(0.0, 7.0);
    let plant = FeelInput { events: FeelEvents { landing: 0.0, steps: 1.0 }, ..run };
    assert!((play(&plant, &run, &p, 4, 0.01).1.eye.y + p.step).abs() < 1e-5);
    let creep = moving(0.0, 1.4);
    let plant = FeelInput { events: FeelEvents { landing: 0.0, steps: 1.0 }, ..creep };
    assert!((play(&plant, &creep, &p, 4, 0.01).1.eye.y + p.step * 0.2).abs() < 1e-5);
}

#[test]
fn the_eye_trails_a_start_and_runs_on_at_a_stop() {
    let p = params();
    let (still, run) = (FeelInput::default(), moving(0.0, 7.0));
    let start = play(&still, &run, &p, 10, 0.01).1.eye;
    let stop = play(&run, &still, &p, 10, 0.01).1.eye;
    assert!(start.z < -0.03 && start.z >= -p.push, "{start}");
    assert!(stop.z > 0.03 && stop.z <= p.push, "{stop}");
    // Turning the look alone is no start.
    let mut rig = FeelRig::new();
    rig.update(&run, AHEAD, &p, 0.01);
    assert!(rig.update(&run, Look::new(FRAC_PI_2, 0.0), &p, 0.01).eye.length() < 1e-6);
}

#[test]
fn the_roll_leans_into_turns_and_strafes() {
    let p = params();
    // Yaw turns left when it grows; right of the look at yaw 0 is -X.
    let left_turn = FeelInput { turn_rate: 1.5, ..moving(0.0, 5.0) };
    assert!(play(&left_turn, &left_turn, &p, 60, 0.01).1.roll > 0.0);
    let right_strafe = moving(-7.0, 0.0);
    let roll = play(&right_strafe, &right_strafe, &p, 300, 0.01).1.roll;
    assert!((roll + p.roll_strafe).abs() < 1e-5, "whole at full speed, to the right: {roll}");
    let on_the_spot = FeelInput { turn_rate: 5.0, ..FeelInput::default() };
    assert_eq!(play(&on_the_spot, &on_the_spot, &p, 60, 0.01).1, FeelOffset::default(), "no speed, no lean");
}

#[test]
fn the_view_widens_with_speed_only() {
    let p = params();
    let walk = moving(0.0, 3.0);
    assert!(play(&walk, &walk, &p, 300, 0.01).0.widening() <= 0.0);
    let sprint = moving(0.0, 7.0);
    let widening = play(&sprint, &sprint, &p, 600, 0.01).0.widening();
    assert!((widening - p.widen).abs() < 1e-5);
    // The width on screen grows by that share, at any base.
    for base in [0.3f32, 1.2] {
        let ratio = (widened(base, 0.1) * 0.5).tan() / (base * 0.5).tan();
        assert!((ratio - 1.1).abs() < 1e-4, "{ratio}");
    }
}

#[test]
fn the_arms_trail_the_look_and_never_past_their_limit() {
    let p = params();
    let mut arms = ArmsLag::default();
    let mut behind = Look::default();
    for i in 0..60u8 {
        // Across the ±180° seam.
        behind = arms.update(Look::new(crate::wrap_angle(3.0 + f32::from(i) * 0.02), f32::from(i) * -0.01), true, &p, 0.01);
        assert!(behind.yaw.abs() <= p.arms && behind.pitch.abs() <= p.arms);
    }
    assert!(behind.yaw < 0.0 && behind.pitch > 0.0, "against the look's turn: {behind:?}");
    // Something else takes the hands: the lag eases out even while the look turns on.
    for i in 0..60u8 {
        behind = arms.update(Look::new(f32::from(i) * 0.02, 0.0), false, &p, 0.01);
    }
    assert!(behind.yaw.abs() < 1e-4, "{behind:?}");
}

/// The same second of play at a frame rate: the body starts, lands, strafes and stops; the look
/// turns. The state at the end of each third.
fn second(fps: u16) -> Vec<(FeelOffset, f32, Look)> {
    let p = params();
    let dt = 1.0 / f32::from(fps);
    let mut rig = FeelRig::new();
    let mut arms = ArmsLag::default();
    let mut out = Vec::new();
    let mut yaw = 0.0;
    for (velocity, landing, turn) in [(Vec3::ZERO, 0.0, 0.0), (Vec3::Z * 7.0, 0.0, 1.0), (Vec3::new(4.0, 0.0, 4.0), 8.0, -2.0), (Vec3::ZERO, 0.0, 0.0)] {
        let mut last = (FeelOffset::default(), 0.0, Look::default());
        // 1/3 s: whole frames at 30 and at 144.
        for frame in 0..fps / 3 {
            yaw += turn * dt;
            let events = FeelEvents { landing: if frame == 0 { landing } else { 0.0 }, steps: 0.0 };
            let eye = rig.update(&FeelInput { velocity, turn_rate: turn, events }, AHEAD, &p, dt);
            last = (eye, rig.widening(), arms.update(Look::new(yaw, 0.0), true, &p, dt));
        }
        out.push(last);
    }
    out
}

#[test]
fn the_same_at_30_and_144_fps() {
    let p = params();
    for (slow, fast) in second(30).into_iter().zip(second(144)) {
        assert!((slow.0.eye - fast.0.eye).length() < 0.06 * p.push, "{slow:?} and {fast:?}");
        assert!((slow.0.roll - fast.0.roll).abs() < 1e-4, "{slow:?} and {fast:?}");
        assert!((slow.1 - fast.1).abs() < 1e-4, "{slow:?} and {fast:?}");
        assert!((slow.2.yaw - fast.2.yaw).abs() < 0.05 * p.arms, "{slow:?} and {fast:?}");
    }
}
