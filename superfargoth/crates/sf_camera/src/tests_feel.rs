//! The first-person feel layers ([`crate::feel`]).

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use sf_controller::sf_tunables::Def;

use crate::feel::{MOTION, widened};
use crate::{ArmsLag, FeelEvents, FeelInput, FeelOffset, FeelParams, FeelRig, Look, Stride};

const AHEAD: Look = Look::new(0.0, 0.0);

fn params() -> FeelParams {
    FeelParams {
        full_speed: 7.0,
        dip: 0.1,
        dip_from: 2.0,
        dip_second: 4.0,
        dip_third: 7.0,
        dip_full: 10.0,
        dip_time: 0.1,
        dip_back: 0.3,
        roll_turn: 0.02,
        roll_strafe: 0.03,
        roll_halflife: 0.1,
        push: 0.04,
        push_time: 0.1,
        step: 0.01,
        run: 5.6,
        lean_pitch: 0.008,
        start: 0.035,
        start_time: 0.19,
        start_from: 0.5,
        step_angle: 0.008,
        step_least: 5.1,
        step_time: 0.1, step_lock: 0.25,
        widen: 0.1,
        widen_run: 0.2,
        widen_from: 3.5,
        widen_halflife: 0.045,
        arms: 0.05,
        arms_halflife: 0.05,
        arms_dip: 0.25,
        hands_step: 0.0,
    }
}

/// [`params`] with every strength at 0.
fn off() -> FeelParams {
    FeelParams { dip: 0.0, roll_turn: 0.0, roll_strafe: 0.0, push: 0.0, step: 0.0, step_angle: 0.0, lean_pitch: 0.0, start: 0.0, widen: 0.0, arms: 0.0, ..params() }
}

fn moving(x: f32, z: f32) -> FeelInput {
    FeelInput { velocity: Vec3::new(x, 0.0, z), ..FeelInput::default() }
}

fn landing(speed: f32) -> FeelInput {
    FeelInput { events: FeelEvents { landing: speed, stride: None }, ..FeelInput::default() }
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
    let busy = FeelInput { velocity: Vec3::new(3.0, -2.0, 6.0), turn_rate: 4.0, sprinting: true, events: FeelEvents { landing: 12.0, stride: Some(Stride { phase: 0.3, side: 1.0, share: 0.5 }) } };
    for (i, input) in [busy, FeelInput::default(), busy].into_iter().cycle().take(60).enumerate() {
        let look = if i % 2 == 0 { AHEAD } else { Look::new(1.0, -0.5) };
        assert_eq!(rig.update(&input, look, &p, 1.0 / 60.0), FeelOffset::default());
        assert_eq!(widened(1.2, rig.widening()).to_bits(), 1.2f32.to_bits());
        assert_eq!(arms.update(look, true, &p, 1.0 / 60.0), Look::default());
    }
}

/// The player's slider over an eye of its own: nothing at 0, a landing and living hands in the middle, more of the view after it.
#[test]
fn the_motion_slider_goes_from_a_still_eye_to_a_full_step() {
    let at = |motion: f32| FeelParams::own_eye(|d: &Def<f32>| if d.name() == MOTION.name() { motion } else { d.default_value() });
    let stride = Some(Stride { phase: 0.5, side: 1.0, share: 0.5 });
    // The most a run's stride and a plain jump's landing give: view up, view angle, landing down, hands.
    let most = |motion: f32| {
        let p = at(motion);
        let run = FeelInput { velocity: Vec3::Z * p.run, events: FeelEvents { landing: 0.0, stride }, ..FeelInput::default() };
        let (rig, out) = play(&run, &run, &p, 240, 1.0 / 60.0);
        let (_, down) = play(&landing(6.0), &FeelInput::default(), &p, 8, 1.0 / 60.0);
        ([out.eye.y, out.pitch.abs() + out.roll.abs(), -down.eye.y], rig.hands())
    };
    assert_eq!(most(0.0), ([0.0; 3], Vec2::ZERO));
    let (quarter, middle, full) = (most(0.25), most(0.5), most(1.0));
    assert!(middle.0[2] > 0.03, "a jump's landing is felt in the middle: {middle:?}");
    assert!(middle.0[1] < 1e-6 && full.0[1] > 0.0, "angles only past the middle: {middle:?} {full:?}");
    assert!(middle.1.x > 0.0 && middle.1.y > 0.0, "the hands go over the planted foot and up: {middle:?}");
    for i in [0, 2] {
        assert!(0.0 < quarter.0[i] && quarter.0[i] < middle.0[i] && middle.0[i] < full.0[i], "grows along the slider: {quarter:?} {middle:?} {full:?}");
    }
    assert!((full.1 - middle.1).length() < 1e-6, "the hands are whole from the middle on");
}

#[test]
fn everything_returns_to_rest() {
    let p = params();
    let mut rig = FeelRig::new();
    let mut arms = ArmsLag::default();
    let dt = 1.0 / 60.0;
    let busy = FeelInput { velocity: Vec3::new(3.0, 0.0, 6.0), turn_rate: 4.0, sprinting: true, events: FeelEvents { landing: 12.0, stride: Some(Stride { phase: 0.3, side: 1.0, share: 0.5 }) } };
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
    let busy = FeelInput { velocity: Vec3::new(3.0, 0.0, 6.0), turn_rate: 4.0, sprinting: true, events: FeelEvents { landing: 12.0, stride: Some(Stride { phase: 0.3, side: 1.0, share: 0.5 }) } };
    let broken = FeelInput { velocity: Vec3::NAN, turn_rate: f32::INFINITY, ..busy };
    for dt in [0.0, 1e-9, 1e-4, 0.25, 10.0, 1e30, -1.0, f32::NAN, f32::INFINITY] {
        for input in [busy, FeelInput::default(), broken] {
            let out = rig.update(&input, Look::new(dt.clamp(-1.0, 1.0).max(-1.0), 0.1), &p, dt);
            assert!(out.eye.is_finite() && out.roll.is_finite() && rig.widening().is_finite(), "dt {dt}: {out:?}");
            assert!(out.eye.length() < p.dip + p.step * 1.25 + p.push + 1e-4, "dt {dt}: {out:?}");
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
    assert!((deepest(6.0) + p.dip * 0.5).abs() < 1e-5, "half of it from the second speed");
    assert!(deepest(40.0) >= -p.dip - 1e-6, "never deeper");
    assert_eq!(play(&landing(1.9), &still, &p, 9, 0.01).1, FeelOffset::default(), "a step down is no landing");
}

#[test]
fn a_harder_landing_takes_over_without_a_jump_and_the_dip_ends() {
    let p = params();
    let mut rig = FeelRig::new();
    let mut last = rig.update(&landing(5.0), AHEAD, &p, 0.001).eye.y;
    for i in 0..450 {
        let y = rig.update(&if i == 60 { landing(20.0) } else { FeelInput::default() }, AHEAD, &p, 0.001).eye.y;
        assert!((y - last).abs() < 0.003, "{last} to {y} at {i} ms");
        last = y;
    }
    assert!((0..100).map(|_| rig.update(&FeelInput::default(), AHEAD, &p, 0.001).eye.y).last() == Some(0.0), "back up after 0.4 s");
}

#[test]
fn one_strength_stills_every_layer() {
    let p = FeelParams::from_values(|d| if d.name() == "camera.fp.feel.strength" { 0.0 } else { d.default_value() });
    let busy = FeelInput { velocity: Vec3::new(3.0, 0.0, 6.0), turn_rate: 4.0, sprinting: true, events: FeelEvents { landing: 20.0, stride: Some(Stride { phase: 0.3, side: 1.0, share: 0.5 }) } };
    let (rig, out) = play(&FeelInput::default(), &busy, &p, 30, 0.01);
    assert!(out == FeelOffset::default() && rig.widening() <= 0.0, "{out:?}");
}

#[test]
fn each_planted_foot_bumps_once_and_tips_to_its_side() {
    let p = params();
    let at = |speed: f32, phase: f32, side: f32| {
        let input = FeelInput { events: FeelEvents { landing: 0.0, stride: Some(Stride { phase, side, share: 0.5 }) }, ..moving(0.0, speed) };
        play(&input, &input, &p, 300, 0.01).1
    };
    let (plant, left, right) = (at(5.6, 0.0, 1.0), at(5.6, 0.5, 1.0), at(5.6, 0.5, -1.0));
    assert!(plant.eye.y.abs() < 1e-5 && plant.roll.abs() < 1e-5, "lowest and level on the plant: {plant:?}");
    assert!((left.eye.y - p.step).abs() < 1e-5 && (left.roll - p.step_angle).abs() < 1e-5 && (right.roll + p.step_angle).abs() < 1e-5);
    assert!((plant.pitch - left.pitch - p.step_angle).abs() < 1e-5, "forward");
    let walk = at(1.6, 0.5, 1.0);
    assert!((walk.eye.y - p.step * 1.6 / 5.6).abs() < 1e-5 && walk.roll > 0.8 * p.step_angle, "a walk still tips: {walk:?}");
    assert_eq!(at(0.0, 0.5, 1.0), FeelOffset::default(), "standing");
}

#[test]
fn a_start_nods_once_and_a_run_stays_tipped() {
    let p = params();
    let mut rig = FeelRig::new();
    rig.update(&FeelInput::default(), AHEAD, &p, 0.01);
    let pitch: Vec<f32> = (0..300).map(|_| rig.update(&moving(0.0, 5.6), AHEAD, &p, 0.01).pitch).collect();
    assert!(pitch[18] < -p.start && pitch[18] > -p.start - p.lean_pitch, "down at its time: {}", pitch[18]);
    assert!(pitch[60..].iter().all(|x| x.abs() <= p.lean_pitch + 1e-5) && (pitch[299] + p.lean_pitch).abs() < 1e-5, "and only once");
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
    let right_strafe = moving(-5.6, 0.0);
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
    let run = moving(0.0, 5.6);
    assert!((play(&run, &run, &p, 600, 0.01).0.widening() - p.widen * p.widen_run).abs() < 1e-5, "a small share");
    // From the sprint's first frame, whatever the speed yet.
    let sprint = FeelInput { sprinting: true, ..moving(0.0, 1.0) };
    assert!(play(&sprint, &sprint, &p, 0, 0.01).0.widening() > 0.1 * p.widen);
    assert!(play(&sprint, &sprint, &p, 14, 0.01).0.widening() > 0.88 * p.widen, "nearly whole after 0.15 s");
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
            let events = FeelEvents { landing: if frame == 0 { landing } else { 0.0 }, stride: None };
            let eye = rig.update(&FeelInput { velocity, turn_rate: turn, sprinting: turn > 0.0, events }, AHEAD, &p, dt);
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

/// Feet on a steady beat at `t` seconds, `steps` per second.
fn feet(t: f32, steps: f32) -> Stride {
    let at = (t * steps).rem_euclid(2.0);
    Stride { phase: at.fract(), side: if at < 1.0 { 1.0 } else { -1.0 }, share: 0.5 }
}

/// The step has no corner at a planted foot: the speed of the view changes from a frame to the next by no more than the curve's own.
#[test]
fn the_step_passes_a_planted_foot_without_a_corner() {
    let (p, dt, steps) = (params(), 1.0 / 130.0, 2.9);
    let mut rig = FeelRig::new();
    let out: Vec<FeelOffset> = (0..780u16)
        .map(|i| {
            let input = FeelInput { events: FeelEvents { landing: 0.0, stride: Some(feet(f32::from(i) * dt, steps)) }, ..moving(0.0, 5.6) };
            rig.update(&input, AHEAD, &p, dt)
        })
        .collect();
    let beat = std::f32::consts::TAU * steps;
    let most = |of: fn(&FeelOffset) -> f32, from: usize| out[from..].windows(3).map(|w| ((of(&w[2]) - 2.0 * of(&w[1]) + of(&w[0])) / dt).abs()).fold(0.0, f32::max);
    assert!(most(|o| o.eye.y, 0) < 0.55 * p.step * beat * beat * dt, "height, from the first step on");
    assert!(most(|o| o.roll, 390) < 1.1 * p.step_angle * beat * beat * 0.25 * dt, "side");
    // Higher by one lift, twice a stride; over to each side once.
    let high = out[390..].iter().map(|o| o.eye.y).fold(0.0, f32::max);
    let (left, right) = out[390..].iter().fold((0.0f32, 0.0f32), |(l, r), o| (l.max(o.roll), r.min(o.roll)));
    assert!((high - p.step).abs() < 0.02 * p.step && (left - p.step_angle).abs() < 0.02 * p.step_angle && (left + right).abs() < 0.02 * p.step_angle, "{high} {left} {right}");
}

/// `camera.fp.feel.travel` takes away what walking and running do to the view, and nothing of a landing or of the sprint's width.
#[test]
fn a_calm_run_still_lands_and_widens() {
    use crate::feel::TRAVEL;
    let with = |travel: f32| FeelParams::from_values(|d| if d.name() == TRAVEL.name() { travel } else { d.default_value() });
    let (still, full) = (with(0.0), with(1.0));
    let run = FeelInput { velocity: Vec3::new(2.0, 0.0, 5.0), turn_rate: 1.0, sprinting: false, events: FeelEvents { landing: 0.0, stride: Some(Stride { phase: 0.4, side: 1.0, share: 0.5 }) } };
    let (rig, out) = play(&run, &run, &still, 60, 1.0 / 60.0);
    assert_eq!((out, rig.widening()), (FeelOffset::default(), 0.0));
    assert_ne!(play(&run, &run, &full, 60, 1.0 / 60.0).1, FeelOffset::default());
    assert_eq!((still.dip.to_bits(), still.widen.to_bits()), (full.dip.to_bits(), full.widen.to_bits()));
}
