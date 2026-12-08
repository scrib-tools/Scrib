//! Foot lock tests (`foot_lock.rs`): the fixture biped's feet skating on the
//! floor, held still by the lock, the clip's ends kept, the ramps smooth, and
//! the verdict on clips a lock can't clean.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

use glam::{Affine3A, Quat, Vec2, Vec3};

use crate::fixtures::biped;
use crate::ik::{LimbGoal, LimbSolver, solve_limb};
use crate::*;

const RATE: f32 = 30.0;
/// Planted foot joint height (the floor is 0).
pub(crate) const ANKLE: f32 = 0.06;
const SIDES: [(&str, f32); 2] = [("l", 0.1), ("r", -0.1)];

pub(crate) type Root = fn(f32) -> (Vec3, f32);

pub(crate) fn still_root(_: f32) -> (Vec3, f32) {
    (Vec3::ZERO, 0.0)
}

/// A walking-pace root that turns a little: the lock works in clip space.
fn moving_root(t: f32) -> (Vec3, f32) {
    (Vec3::new(0.02 * t, 0.0, 0.05 * t), 0.05 * t)
}

fn root_affine(r: (Vec3, f32)) -> Affine3A {
    Affine3A::from_rotation_translation(Quat::from_rotation_y(r.1), r.0)
}

/// `seconds` of the fixture biped, hips 0.85 m over its root (knees bent: every foot below in reach), each foot
/// solved onto `feet(side, t)` (clip space: through `root`), feet flat. With
/// `looped`, the last frame repeats the first (`Looping::Whole`).
pub(crate) fn clip(seconds: f32, looped: bool, root: Root, feet: impl Fn(usize, f32) -> Vec3) -> FrameClip {
    clip_at(RATE, seconds, looped, root, feet)
}

/// [`clip`] at `rate` frames a second.
fn clip_at(rate: f32, seconds: f32, looped: bool, root: Root, feet: impl Fn(usize, f32) -> Vec3) -> FrameClip {
    let s = biped();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (seconds * rate).round() as usize + 1;
    let mut frames = Vec::with_capacity(n * s.len());
    let mut track = Vec::with_capacity(n);
    for f in 0..n {
        let t = if looped && f == n - 1 { 0.0 } else { f as f32 / rate };
        let r = root(t);
        let mut lp = LocalPose::rest(&s);
        lp.set_translation(s.find("hips").unwrap(), Vec3::new(0.0, 0.85, 0.0));
        let mut mp = ModelPose::new(s.len());
        local_to_model(&s, &lp, &mut mp, &Affine3A::IDENTITY);
        for (i, (side, _)) in SIDES.iter().enumerate() {
            let j: Vec<usize> = ["thigh", "shin", "foot"].iter().map(|n| s.find(&format!("{n}_{side}")).unwrap()).collect();
            let hip = mp.translation(j[0]);
            let position = root_affine(r).inverse().transform_point3(feet(i, t));
            let goal = LimbGoal { position, rotation: Some(Quat::IDENTITY), pole: hip + Vec3::new(0.0, -0.45, 1.0), weight: 1.0 };
            solve_limb(&s, &mut lp, &mut mp, &Affine3A::IDENTITY, &j, LimbSolver::TwoBone, &goal);
        }
        frames.extend(lp.to_vec());
        let end = if looped && f == n - 1 { root(seconds) } else { r };
        track.push([end.0.x, end.0.y, end.0.z, end.1]);
    }
    let duration = (n - 1) as f32 / rate;
    FrameClip {
        name: "skate".into(),
        rate,
        duration,
        frame_count: n,
        frames,
        root_motion: Some(RootMotionTrack { frames: track, attitude: Vec::new() }),
        curves: Vec::new(),
        events: Vec::new(),
        markers: Vec::new(),
        loop_range: looped.then_some((0.0, duration)),
        meta: ClipMeta::default(),
    }
}

/// Each foot's clip-space position per frame.
pub(crate) fn feet_of(clip: &FrameClip) -> Vec<[Vec3; 2]> {
    let s = biped();
    let j = s.len();
    let ids = SIDES.map(|(side, _)| s.find(&format!("foot_{side}")).unwrap());
    (0..clip.frame_count)
        .map(|f| {
            let mut mp = ModelPose::new(j);
            local_to_model(&s, &LocalPose::from_trs(&clip.frames[f * j..(f + 1) * j]), &mut mp, &Affine3A::IDENTITY);
            let [x, y, z, yaw] = clip.root_motion.as_ref().unwrap().frames[f];
            let r = root_affine((Vec3::new(x, y, z), yaw));
            ids.map(|id| r.transform_point3(mp.translation(id)))
        })
        .collect()
}

fn lock(clip: &mut FrameClip, rule: &FootLock) -> FootLockStats {
    let s = biped();
    let profile = detect_profile(&s, &RigHints::default()).unwrap();
    lock_frame_clip(&s, &profile, clip, rule).unwrap()
}

fn xz(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

/// A foot that skates 5 cm/s while planted: planted 0-0.5 s, swings to
/// 0.9 s, planted to 2.1 s, swings to 2.5 s, planted to the end (3 s).
fn skating_left(t: f32) -> Vec3 {
    let skate = 0.05 * t;
    let lift = |a: f32, b: f32| (std::f32::consts::PI * ((t - a) / (b - a)).clamp(0.0, 1.0)).sin() * 0.15;
    let stride = 0.15 * ((t - 0.5) / 0.4).clamp(0.0, 1.0) + 0.15 * ((t - 2.1) / 0.4).clamp(0.0, 1.0);
    let y = if (0.5..0.9).contains(&t) {
        lift(0.5, 0.9)
    } else if (2.1..2.5).contains(&t) {
        lift(2.1, 2.5)
    } else {
        0.0
    };
    Vec3::new(0.1, ANKLE + y, skate + stride - 0.2)
}

fn steps(root: Root) -> FrameClip {
    clip(3.0, false, root, |side, t| if side == 0 { skating_left(t) } else { Vec3::new(-0.1, ANKLE, 0.0) })
}

/// Frames of `0..n` whose time is in `[a, b]` with `margin` seconds off both ends.
fn frames_in(a: f32, b: f32, margin: f32, n: usize) -> Vec<usize> {
    (0..n).filter(|&f| (a + margin..=b - margin).contains(&(f as f32 / RATE))).collect()
}

fn spread(feet: &[[Vec3; 2]], side: usize, frames: &[usize]) -> f32 {
    let first = xz(feet[frames[0]][side]);
    frames.iter().map(|&f| (xz(feet[f][side]) - first).length()).fold(0.0, f32::max)
}

#[test]
fn a_skating_planted_foot_is_held_still() {
    for root in [still_root as Root, moving_root] {
        let mut c = steps(root);
        let before = feet_of(&c);
        let stats = lock(&mut c, &FootLock::default());
        let after = feet_of(&c);
        let n = c.frame_count;
        // Before: each stance skates; after: within 1 mm (a little inside the runs:
        // the Schmitt trigger finds the plants, not the authored times).
        for (a, b) in [(0.0, 0.5), (0.9, 2.1), (2.5, 3.0)] {
            let frames = frames_in(a, b, 0.07, n);
            assert!(spread(&before, 0, &frames) > 0.01, "the fixture skates in {a}-{b}");
            let d = spread(&after, 0, &frames);
            assert!(d < 1e-3, "left foot moved {d} m in its stance {a}-{b}");
        }
        assert_eq!(stats.legs, 2);
        assert!(stats.runs >= 4, "{stats}");
        assert_eq!(stats.rejection(&FootLock::default()), None, "{stats}");
        assert!(stats.max_residual_m < 1e-3, "{stats}");
    }
}

#[test]
fn the_clip_ends_stay_exact() {
    let mut c = steps(moving_root);
    let before = feet_of(&c);
    let frames = c.frames.clone();
    lock(&mut c, &FootLock::default());
    let after = feet_of(&c);
    let (j, n) = (biped().len(), c.frame_count);
    for f in [0, n - 1] {
        for k in 0..2 {
            assert!(after[f][k].distance(before[f][k]) < 1e-4, "foot {k} moved at frame {f}");
        }
        for i in 0..j {
            let d = angle_between(c.frames[f * j + i].rotation, frames[f * j + i].rotation);
            assert!(d < 1e-4, "joint {i} turned {d} rad at frame {f}");
        }
    }
}

#[test]
fn the_correction_fades_without_a_jump() {
    let mut c = steps(still_root);
    let before = feet_of(&c);
    let stats = lock(&mut c, &FootLock::default());
    let after = feet_of(&c);
    // The largest frame-to-frame step of the left foot: a correction applied in one frame (a pop)
    // would add the whole correction to the take's own largest step; the ramp spreads it.
    let step = |feet: &[[Vec3; 2]]| feet.windows(2).map(|w| (xz(w[1][0]) - xz(w[0][0])).length()).fold(0.0, f32::max);
    let (a, b) = (step(&before), step(&after));
    assert!(stats.max_correction_m > 0.02, "{stats}");
    assert!(b < a + 0.5 * stats.max_correction_m, "a step of {b} m against the take's {a} m ({stats})");
}

#[test]
fn a_foot_sliding_between_the_hubs_is_rejected() {
    // The right foot never lifts and drifts 5 cm from the first frame to the last.
    let mut c = clip(2.0, false, still_root, |side, t| if side == 0 { Vec3::new(0.1, ANKLE, 0.0) } else { Vec3::new(-0.1, ANKLE, 0.025 * t) });
    let stats = lock(&mut c, &FootLock::default());
    assert!((stats.max_end_gap_m - 0.05).abs() < 0.005, "{stats}");
    let why = stats.rejection(&FootLock::default()).expect("rejected");
    assert!(why.contains("between the hubs"), "{why}");
    // Under the limit it slides from one hub's spot to the other's: both ends exact.
    let mut c = clip(2.0, false, still_root, |side, t| if side == 0 { Vec3::new(0.1, ANKLE, 0.0) } else { Vec3::new(-0.1, ANKLE, 0.005 * t) });
    let before = feet_of(&c);
    let stats = lock(&mut c, &FootLock::default());
    assert_eq!(stats.rejection(&FootLock::default()), None, "{stats}");
    let after = feet_of(&c);
    let n = c.frame_count;
    assert!(after[0][1].distance(before[0][1]) < 1e-4 && after[n - 1][1].distance(before[n - 1][1]) < 1e-4);
}

#[test]
fn a_slide_too_long_to_hide_is_rejected() {
    // The middle stance skates 40 cm: its mean lock moves the foot 20 cm.
    let mut c = clip(3.0, false, still_root, |side, t| {
        let mut p = skating_left(t);
        if side == 1 {
            return Vec3::new(-0.1, ANKLE, 0.0);
        }
        // (the skate's own 5 cm/s plus 28 cm/s: 40 cm over the stance, ending back where it would have)
        if (0.9..2.1).contains(&t) {
            p.z += 0.28 * (t - 0.9) - 0.17;
        }
        p
    });
    let stats = lock(&mut c, &FootLock::default());
    let why = stats.rejection(&FootLock::default()).expect("rejected");
    assert!(why.contains("slides"), "{why}");
    assert_eq!(stats.rejection(&FootLock::default().unlimited()), None);
}

/// The body of a travelling loop, m/s along +Z.
const PACE: f32 = 1.2;

fn walking_root(t: f32) -> (Vec3, f32) {
    (Vec3::new(0.0, 0.0, PACE * t), 0.0)
}

/// One stride (1 s) of a walk at [`PACE`]: stance for 0.6 s around mid-stance at 0 m, drifting `drift` m/s over the
/// ground, then a swing forward whose last third (0.13 s) crosses the plant band 1.5 cm over the floor.
fn walking_foot(side: usize, t: f32, drift: f32) -> Vec3 {
    // tunables: const (test fixture)
    const STANCE: f32 = 0.6;
    const LOW: f32 = 0.27;
    let phase = t + if side == 0 { 0.0 } else { 0.5 };
    let (lap, u) = (phase.floor(), phase.rem_euclid(1.0));
    let start = PACE * (lap - if side == 0 { 0.0 } else { 0.5 }) + 0.5 * STANCE * PACE;
    let (y, z) = if u < STANCE {
        (0.0, drift * (u - 0.5 * STANCE))
    } else {
        let s = u - STANCE;
        let k = s / (1.0 - STANCE);
        let lift = if s < LOW { (std::f32::consts::PI * s / LOW).sin() * 0.12 } else { 0.0 };
        (lift.max(0.015 * (1.0 - k)), 0.5 * drift * STANCE + (PACE - drift * STANCE) * k)
    };
    Vec3::new(SIDES[side].1, ANKLE + y, start + z)
}

#[test]
fn a_low_and_fast_foot_is_a_swing() {
    // Straight steps, feet still in stance: only the swing's low end could be corrected.
    let walk = || clip(1.0, true, walking_root, |side, t| walking_foot(side, t, 0.0));
    let by_height = FootLock { swing_speed: f32::INFINITY, smooth_s: 0.0, ..FootLock::default() };
    let mut c = walk();
    let stats = lock(&mut c, &by_height);
    assert!(stats.rejection(&by_height).is_some(), "height alone locks the low swing: {stats}");
    let rule = FootLock { smooth_s: 0.0, ..FootLock::default() };
    let mut c = walk();
    let stats = lock(&mut c, &rule);
    assert_eq!(stats.rejection(&rule), None, "{stats}");
    assert_eq!(stats.runs, 2, "one stance per foot: {stats}");
    // 0.6 s at 30 Hz, the frames at touchdown and lift-off already moving.
    assert!((32..=38).contains(&stats.frames_locked), "{stats}");
    assert!(stats.max_correction_m < 0.01, "{stats}");
}

#[test]
fn a_low_and_slow_foot_is_planted_under_a_travelling_body() {
    // The stance skates at 10 cm/s (6 cm): held still, as a standing clip's foot is.
    let mut c = clip(1.0, true, walking_root, |side, t| walking_foot(side, t, 0.1));
    let before = feet_of(&c);
    let rule = FootLock { smooth_s: 0.0, ..FootLock::default() };
    let stats = lock(&mut c, &rule);
    assert_eq!(stats.rejection(&rule), None, "{stats}");
    let after = feet_of(&c);
    let stance = frames_in(0.0, 0.6, 0.07, c.frame_count);
    assert!(spread(&before, 0, &stance) > 0.03, "the fixture skates");
    let d = spread(&after, 0, &stance);
    assert!(d < 1e-3, "left foot moved {d} m in its stance ({stats})");
}

#[test]
fn the_body_sinks_to_reach_a_locked_foot() {
    // Long strides at 1.8 m/s under hips 0.85 m up: the stance ends 54 cm ahead of and behind the hips, out of reach.
    const FAST: f32 = 1.8;
    let walk = || {
        clip(1.0, true, |t| (Vec3::new(0.0, 0.0, FAST * t), 0.0), |side, t| {
            let mut p = walking_foot(side, t, 0.0);
            p.z = (p.z - PACE * t) * (FAST / PACE) + FAST * t;
            p
        })
    };
    let rule = FootLock { smooth_s: 0.0, ..FootLock::default() };
    let stats = lock(&mut walk(), &rule);
    assert!(stats.rejection(&rule).is_some_and(|w| w.contains("reach")), "{stats}");
    let sinking = FootLock { max_drop_m: 0.15, ..rule };
    let mut c = walk();
    let stats = lock(&mut c, &sinking);
    assert_eq!(stats.rejection(&sinking), None, "{stats}");
    assert!(stats.max_drop_m > 0.005 && stats.max_drop_m <= 0.15, "{stats}");
    let (after, stance) = (feet_of(&c), frames_in(0.0, 0.6, 0.07, c.frame_count));
    let d = spread(&after, 0, &stance);
    assert!(d < 2e-3, "left foot moved {d} m in its stance ({stats})");
    let j = biped().len();
    assert_eq!(c.frames[..j], c.frames[(c.frame_count - 1) * j..], "the loop stays closed");
}

#[test]
fn a_loop_that_travels_without_planting_is_rejected() {
    // Both feet float 20 cm up but for one frame: nothing to slide, and no stride either.
    let mut c = clip(1.0, true, walking_root, |side, t| Vec3::new(SIDES[side].1, ANKLE + if t < 0.02 { 0.0 } else { 0.2 }, PACE * t));
    let rule = FootLock { smooth_s: 0.0, ..FootLock::default() };
    let stats = lock(&mut c, &rule);
    assert_eq!(stats.unplanted, 2, "{stats}");
    assert!(stats.rejection(&rule).is_some_and(|w| w.contains("never plant")), "{stats}");
}

#[test]
fn speed_never_excuses_a_slide() {
    let rule = FootLock { smooth_s: 0.0, ..FootLock::default() };
    let still = Vec3::new(-0.1, ANKLE, 0.0);
    // A foot dragged 40 cm at 0.8 m/s between two stances, never leaving the floor.
    let mut c = clip(2.0, true, still_root, move |side, t| {
        let drag = 0.8 * (t.min(2.0 - t) - 0.4).clamp(0.0, 0.5);
        if side == 0 { Vec3::new(0.1, ANKLE, drag - 0.2) } else { still }
    });
    let stats = lock(&mut c, &rule);
    assert!(stats.rejection(&rule).is_some(), "dragged: {stats}");
    // A foot that lands from a step and slides on 18 cm at 0.5 m/s before it stops (the furniture exits' feet).
    let mut c = clip(2.0, false, still_root, move |side, t| {
        let lift = if (0.3..0.7).contains(&t) { (std::f32::consts::PI * (t - 0.3) / 0.4).sin() * 0.15 } else { 0.0 };
        let z = 0.2 * ((t - 0.3) / 0.4).clamp(0.0, 1.0) + 0.5 * (t - 0.7).clamp(0.0, 0.36);
        if side == 0 { Vec3::new(0.1, ANKLE + lift, z - 0.2) } else { still }
    });
    let before = lock(&mut c.clone(), &FootLock { swing_speed: f32::INFINITY, ..rule.clone() });
    assert!(before.rejection(&rule).is_some(), "by height: {before}");
    let stats = lock(&mut c, &rule);
    assert_eq!(stats, before, "the speed test frees nothing of a landing slide");
    // A stance carried along at 60 % of the body's speed: over the slow limit on every frame, but a swing would
    // overtake the body.
    let mut c = clip(1.0, true, walking_root, |side, t| walking_foot(side, t, 0.6 * PACE));
    let stats = lock(&mut c, &rule);
    assert!(stats.rejection(&rule).is_some(), "carried: {stats}");
}

#[test]
fn a_loop_locks_through_its_seam() {
    // Left foot planted from 1.4 s through the seam to 0.6 s (of 2 s), skating; lifted between.
    let left = |t: f32| {
        let u = if t >= 1.4 { t - 1.4 } else { t + 0.6 };
        let y = if (0.6..1.4).contains(&t) { (std::f32::consts::PI * (t - 0.6) / 0.8).sin() * 0.15 } else { 0.0 };
        let z = if (0.6..1.4).contains(&t) { 0.06 * (1.0 - (t - 0.6) / 0.8) } else { 0.05 * u };
        Vec3::new(0.1, ANKLE + y, z)
    };
    let mut c = clip(2.0, true, still_root, move |side, t| if side == 0 { left(t) } else { Vec3::new(-0.1, ANKLE, 0.0) });
    lock(&mut c, &FootLock::default());
    let after = feet_of(&c);
    let n = c.frame_count;
    let mut run = frames_in(1.4, 2.0, 0.07, n);
    run.extend(frames_in(0.0, 0.6, 0.07, n));
    let d = spread(&after, 0, &run);
    assert!(d < 1e-3, "left foot moved {d} m through the seam");
    let j = biped().len();
    for i in 0..j {
        assert_eq!(c.frames[(n - 1) * j + i].rotation, c.frames[i].rotation, "joint {i}: the last frame repeats the first");
    }
}

#[test]
fn without_the_rule_the_clip_and_its_key_do_not_change() {
    let rules = ClipRules::default();
    assert_eq!(rules.foot_lock, None);
    let with = ClipRules { foot_lock: Some(FootLock::default()), ..ClipRules::default() };
    assert_ne!(rules.key_bytes(), with.key_bytes());
    // No legs: the rule reports it and leaves the clip alone.
    let s = biped();
    let mut c = steps(still_root);
    let frames = c.frames.clone();
    let none = RigProfile { limbs: Vec::new(), ..detect_profile(&s, &RigHints::default()).unwrap() };
    assert_eq!(lock_frame_clip(&s, &none, &mut c, &FootLock::default()), Err(FootLockError::NoLegs));
    assert_eq!(c.frames, frames);
}

/// How far the lock moved a foot at the clip's first and last frames.
fn end_moves(before: &[[Vec3; 2]], after: &[[Vec3; 2]]) -> f32 {
    [0, before.len() - 1].iter().flat_map(|&f| (0..2).map(move |k| before[f][k].distance(after[f][k]))).fold(0.0, f32::max)
}

/// The left foot's fastest frame-to-frame ground move.
fn fastest(feet: &[[Vec3; 2]]) -> f32 {
    feet.windows(2).map(|w| xz(w[1][0] - w[0][0]).length()).fold(0.0, f32::max)
}

const STILL: Vec3 = Vec3::new(-0.1, ANKLE, 0.0);

#[test]
fn a_one_shot_that_ends_or_starts_mid_swing_keeps_its_ends() {
    let rule = FootLock { smooth_s: 0.0, ..FootLock::default() };
    // A stance that skates 5 cm/s, after a high step; the clip then ends 0.1 s into the next swing, which stays in the
    // plant band (`rise` 0) or leaves it.
    for rise in [0.0, 1.5] {
        let path = move |t: f32| {
            let lift = if t < 0.4 { (std::f32::consts::PI * t / 0.4).sin() * 0.15 } else { rise * (t - 1.4).max(0.0) };
            let z = 0.3 * (t / 0.4).min(1.0) + 0.05 * (t - 0.4).clamp(0.0, 1.0) + 1.5 * (t - 1.4).max(0.0);
            Vec3::new(0.1, ANKLE + lift, z - 0.3)
        };
        for reversed in [false, true] {
            let mut c = clip(1.5, false, still_root, move |side, t| if side == 0 { path(if reversed { 1.5 - t } else { t }) } else { STILL });
            let before = feet_of(&c);
            let stats = lock(&mut c, &rule);
            let after = feet_of(&c);
            assert_eq!(stats.rejection(&rule), None, "{stats}");
            assert!(stats.max_correction_m > 0.01, "the fixture's stance is corrected: {stats}");
            let moved = end_moves(&before, &after);
            assert!(moved < 1e-4, "rise {rise}, reversed {reversed}: an end moved {moved} m ({stats})");
            assert!(fastest(&after[if reversed { 0..20 } else { 25..46 }]) < fastest(&before) + 2e-3, "no jump into the swing ({stats})");
        }
    }
}

#[test]
fn a_low_swing_at_the_edge_of_a_foot_that_never_lifts_is_free() {
    // A walk's last step: the left foot comes in 1 cm over the floor at 1.5 m/s, lands within 0.2 s and stands.
    let rule = FootLock { smooth_s: 0.0, ..FootLock::default() };
    let path = |t: f32| if t < 0.2 { Vec3::new(0.1, ANKLE + 0.01 * (1.0 - t / 0.2), 1.5 * (t - 0.2)) } else { Vec3::new(0.1, ANKLE, 0.0) };
    let mut c = clip(1.5, false, still_root, move |side, t| if side == 0 { path(t) } else { STILL });
    let by_height = FootLock { swing_speed: f32::INFINITY, ..rule.clone() };
    assert!(lock(&mut c.clone(), &by_height).rejection(&by_height).is_some_and(|w| w.contains("between the hubs")));
    let before = feet_of(&c);
    let stats = lock(&mut c, &rule);
    assert_eq!(stats.rejection(&rule), None, "{stats}");
    let after = feet_of(&c);
    assert!(end_moves(&before, &after) < 1e-4, "{stats}");
    assert!(stats.max_correction_m < 0.03, "{stats}");
}

/// A foot that moves `far` m in `seconds` from rest to rest (smoothstep) at `from`, `lift` m high half way.
fn low_step(t: f32, from: f32, seconds: f32, far: f32, lift: f32) -> Vec3 {
    let k = ((t - from) / seconds).clamp(0.0, 1.0);
    Vec3::new(0.0, lift * (std::f32::consts::PI * k).sin(), far * k * k * (3.0 - 2.0 * k))
}

#[test]
fn a_low_step_inside_a_stance_splits_it() {
    let rule = FootLock { smooth_s: 0.0, ..FootLock::default() };
    let at = Vec3::new(0.1, ANKLE, -0.15);
    // A turn's step: 30 cm in 0.3 s (1.5 m/s at its fastest), 2 cm high.
    let mut c = clip(2.0, false, still_root, move |side, t| if side == 0 { at + low_step(t, 0.8, 0.3, 0.3, 0.02) } else { STILL });
    let before = feet_of(&c);
    let stats = lock(&mut c, &rule);
    assert_eq!(stats.rejection(&rule), None, "{stats}");
    assert_eq!(stats.runs, 3, "{stats}");
    let after = feet_of(&c);
    assert!(end_moves(&before, &after) < 1e-4, "{stats}");
    for (a, b) in [(0.0, 0.8), (1.1, 2.0)] {
        let d = spread(&after, 0, &frames_in(a, b, 0.04, c.frame_count));
        assert!(d < 1e-3, "left foot moved {d} m in its stance {a}-{b} ({stats})");
    }
    // The same on a loop: there and back, never off the floor band.
    let mut c = clip(2.0, true, still_root, move |side, t| {
        if side == 0 { at + low_step(t, 0.4, 0.3, 0.3, 0.02) - low_step(t, 1.4, 0.3, 0.3, -0.02) } else { STILL }
    });
    let stats = lock(&mut c, &rule);
    assert_eq!(stats.rejection(&rule), None, "{stats}");
    assert_eq!(stats.runs, 3, "{stats}");
    // The same 30 cm in 0.8 s (0.56 m/s at its fastest) is a slide.
    let mut c = clip(2.0, false, still_root, move |side, t| if side == 0 { at + low_step(t, 0.6, 0.8, 0.3, 0.02) } else { STILL });
    let stats = lock(&mut c, &rule);
    assert!(stats.rejection(&rule).is_some_and(|w| w.contains("between the hubs")), "{stats}");
    // The step again, then the foot slides on at 0.5 m/s for 0.4 s instead of stopping.
    let mut c = clip(2.0, false, still_root, move |side, t| {
        if side == 0 { at + low_step(t, 0.8, 0.3, 0.3, 0.02) + Vec3::Z * 0.5 * (t - 1.05).clamp(0.0, 0.4) } else { STILL }
    });
    let stats = lock(&mut c, &rule);
    assert!(stats.rejection(&rule).is_some(), "{stats}");
}

#[test]
fn a_landing_brakes_the_same_at_any_frame_rate() {
    let rule = FootLock { smooth_s: 0.0, ..FootLock::default() };
    // The left foot comes in low at 1.6 m/s for 0.2 s, then loses its speed at `brake` per second.
    let locked = |rate: f32, brake: f32| {
        let path = move |t: f32| {
            let z = if t < 0.2 { 1.6 * (t - 0.2) } else { 1.6 * (1.0 - (-brake * (t - 0.2)).exp()) / brake };
            Vec3::new(0.1, ANKLE, z)
        };
        let mut c = clip_at(rate, 1.5, false, still_root, move |side, t| if side == 0 { path(t) } else { STILL });
        let stats = lock(&mut c, &rule);
        // The right foot is locked throughout; the left from where it stopped swinging.
        (stats.frames_locked - u32::try_from(c.frame_count).unwrap()) as f32 / rate
    };
    for (brake, landed) in [(14.0, 0.32), (6.0, 0.28)] {
        let (slow, fast) = (locked(30.0, brake), locked(60.0, brake));
        assert!((slow - fast).abs() < 0.04, "braking at {brake}/s: locked {slow} s at 30 Hz, {fast} s at 60 Hz");
        assert!((1.5 - slow - landed).abs() < 0.05, "braking at {brake}/s: locked {slow} s, landed at {landed} s");
    }
}
