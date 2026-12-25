//! Start on the right foot (foot-steps.md "Design of 2"): a walk begun from standing takes up its cycle where the feet are.

use super::*;
use crate::compiled::{NodeKind, PlayerNode};
use crate::foot_steps::StepTuning;

const DT: f32 = 1.0 / 60.0;
const FLAT: [Option<GroundSample>; 2] = [Some(GroundSample { point: Vec3::ZERO, normal: Vec3::Y }); 2];
/// Half a step's thigh, radians, and how far that puts the foot.
const APART: f32 = 0.28;
const LEG: f32 = 0.9;

/// A clip of the biped: per leg its thigh's pitch forward, its shin's bend and whether it carries; the hips over the carrying
/// leg (else the longer one).
fn legs_clip(s: &Skeleton, name: &str, (duration, speed): (f32, f32), leg: impl Fn(usize, f32) -> (f32, f32, bool) + Copy) -> Clip {
    let mut tracks = vec![
        trans(duration, "root", move |t| Vec3::new(0.0, 0.0, speed * t)),
        trans(duration, "hips", move |t| {
            let (l, r) = (leg(0, t), leg(1, t));
            let on = if l.2 { l } else { r };
            Vec3::new(0.0, 1.0 - LEG * (1.0 - on.0.cos()), 0.0)
        }),
    ];
    for (i, side) in ["l", "r"].into_iter().enumerate() {
        tracks.push(rot(duration, &format!("thigh_{side}"), move |t| Quat::from_rotation_x(-leg(i, t).0)));
        tracks.push(rot(duration, &format!("shin_{side}"), move |t| Quat::from_rotation_x(leg(i, t).1)));
        tracks.push(rot(duration, &format!("foot_{side}"), move |t| Quat::from_rotation_x(leg(i, t).0 - leg(i, t).1)));
    }
    let src = SourceClip {
        name: name.into(),
        duration,
        tracks,
        curves: [0, 1].map(|i| SourceCurve { name: ["contact.foot_l", "contact.foot_r"][i].into(), curve: sampled(duration, move |t| f32::from(leg(i, t).2)) }).into(),
        markers: if speed > 0.0 { vec![marker(0.0, "down.l"), marker(duration * 0.5, "down.r")] } else { Vec::new() },
        ..SourceClip::default()
    };
    let mode = if speed > 0.0 { RootMotionMode::Match } else { RootMotionMode::Ignore };
    cook_clip(s, &src, &rules(true, mode), &CookSettings::default()).unwrap()
}

/// A gait of `duration`: the left foot is down in its first half, the right in its second, each carried straight back.
fn gait(s: &Skeleton, name: &str, duration: f32) -> Clip {
    let reach = LEG * APART.sin();
    legs_clip(s, name, (duration, 4.0 * reach / duration), move |i, t| {
        let u = (t / duration + if i == 0 { 0.0 } else { 0.5 }).rem_euclid(1.0);
        if u < 0.5 {
            ((APART.sin() * (1.0 - 4.0 * u)).asin(), 0.0, true)
        } else {
            let s = (u - 0.5) * 2.0;
            (-APART * (std::f32::consts::PI * s).cos(), 0.5 * (std::f32::consts::PI * s).sin(), false)
        }
    })
}

/// States by the number `to`: 0 `stand` (feet together), 1 `left` (a step apart, the left foot ahead), 2 `right`, 3 `walk`, 4 `run`, 5 `mix`
/// (half of each).
const NAMES: [&str; 6] = ["stand", "left", "right", "walk", "run", "mix"];

fn rig(mirrored: bool) -> Rig {
    let skeleton = biped();
    let mut src = source(&skeleton);
    let still = |name: &str, by: f32| legs_clip(&skeleton, name, (1.0, 0.0), move |i, _| (if i == 0 { by } else { -by }, 0.0, true));
    for c in [still("stand", 0.0), still("left", APART * 0.5), still("right", -APART * 0.5), gait(&skeleton, "walk", 1.0), gait(&skeleton, "run", 0.6)] {
        src.clips.insert(c.name.clone(), c);
    }
    let mut transitions = Vec::new();
    for (i, to) in NAMES.iter().enumerate() {
        for from in NAMES.iter().filter(|n| *n != to) {
            let (lo, hi) = (i as f32 - 0.5, i as f32 + 0.5);
            transitions.push(format!(r#"(from: "{from}", to: "{to}", when: [Greater("to", {lo:?}), Less("to", {hi:?})], blend: Inertialize(0.15))"#));
        }
    }
    let transitions = transitions.join(",");
    let states = NAMES.map(|n| format!(r#"(name: "{n}", node: "{n}")"#)).join(",");
    let node = |n: &str| match n {
        "walk" | "run" => format!(r#""{n}": Clip(clip: "{n}", sync: (group: "gait"))"#),
        "mix" => r#""mix": BlendSpace1D(x: "speed", samples: [(clip: "walk", at: 0.0), (clip: "run", at: 1.0)], sync: (group: "gait"))"#.into(),
        _ => format!(r#""{n}": Clip(clip: "{n}")"#),
    };
    let nodes = NAMES.map(node).join(",");
    let top = if mirrored { r#""top": Mirror(input: "sm", weight: "one"),"# } else { "" };
    let layer = if mirrored { "top" } else { "sm" };
    let ron = format!(
        r#"(
    params: [(name: "to", kind: Float(0.0)), (name: "one", kind: Float(1.0)), (name: "speed", kind: Float(0.5))],
    mirror: (pairs: [("thigh_l", "thigh_r"), ("shin_l", "shin_r"), ("foot_l", "foot_r")]),
    legs: [
        (name: "l", joints: [Joint("thigh_l"), Joint("shin_l"), Joint("foot_l")], contact: "contact.foot_l"),
        (name: "r", joints: [Joint("thigh_r"), Joint("shin_r"), Joint("foot_r")], contact: "contact.foot_r"),
    ],
    nodes: {{ {top} "sm": StateMachine(states: [{states}], transitions: [{transitions}]), {nodes} }},
    layers: [(node: "{layer}")],
    procedural: [SpeedMatch(min: 0.2, max: 2.0), FootPlacement(pelvis: Joint("hips"), legs: ["l", "r"])],
)"#
    );
    let graph = compile_str("test", &ron, &skeleton, &mut src).unwrap();
    let clips = graph.clips.iter().map(|c| Arc::new(src.clips[&c.reference].clone())).collect();
    Rig { skeleton, graph, clips }
}

/// Runs the states `script` (state, updates, speed) and returns both feet in the world and the playhead of the state's clip.
fn play(rig: &Rig, steps: StepTuning, script: &[(usize, usize, f32)]) -> (Vec<[Vec3; 2]>, Vec<f32>) {
    let (mut inst, mut out) = (GraphInstance::new(&rig.binding()), GraphOutput::new(&rig.graph));
    let (mut at, mut speed) = (Vec3::ZERO, 0.0f32);
    let (mut feet, mut heads) = (Vec::new(), Vec::new());
    for &(to, updates, goal) in script {
        inst.params.set_float(rig.param("to"), to as f32);
        for _ in 0..updates {
            // A mover: 8 m/s2 to its speed.
            let before = speed;
            speed += (goal - speed).clamp(-8.0 * DT, 8.0 * DT);
            let step = Vec3::new(0.0, 0.0, speed * DT);
            let inputs = UpdateInputs {
                ground: &FLAT,
                steps,
                moved: RootDelta::new(step, 0.0),
                velocity: Vec3::new(0.0, 0.0, speed),
                acceleration: Vec3::new(0.0, 0.0, (speed - before) / DT),
                ..UpdateInputs::default()
            };
            inst.update(&rig.binding(), DT, 0, &inputs, &mut out);
            at += step;
            feet.push(["foot_l", "foot_r"].map(|f| at + out.model.translation(rig.joint(f))));
            let (clip, lanes) = if NAMES[to] == "mix" { ("walk", 2) } else { (NAMES[to], 1) };
            let of = |p: &PlayerNode| p.lanes.len() == lanes && rig.graph.clips[usize::from(p.lanes[0])].reference == clip;
            let playing = rig.graph.nodes.iter().position(|n| matches!(&n.kind, NodeKind::Player(p) if of(p))).unwrap();
            heads.push(inst.player(u32::try_from(playing).unwrap()).unwrap().0[0].0);
        }
    }
    (feet, heads)
}

/// Meters the foot that carries the body slid from update `from` on, for `n` updates: the one that went less while low.
fn slid(feet: &[[Vec3; 2]], from: usize, n: usize) -> f32 {
    let way = |i: usize| feet[from - 1..from + n].windows(2).map(|w| w[1][i].distance(w[0][i])).sum::<f32>();
    way(0).min(way(1))
}

const START: StepTuning = StepTuning { on: false, min: 0.08, time: 0.28, height: 0.2, height_max: 0.1, start_phase: true, start_swing: 0.1, fit_pace: 0.0 };

/// Both feet in the world and the playheads after `script`, as [`play`], with the start on and off.
fn both(rig: &Rig, script: &[(usize, usize, f32)]) -> [(Vec<[Vec3; 2]>, Vec<f32>); 2] {
    [START, StepTuning { start_phase: false, ..START }].map(|t| play(rig, t, script))
}

#[test]
fn a_gait_begins_on_the_foot_that_stands() {
    let rig = rig(false);
    let mut off_most = 0.0f32;
    for (from, name) in ["stand", "left", "right"].into_iter().enumerate() {
        for (gait, speed) in [(3, 1.0), (4, 1.66), (5, 1.3)] {
            let [on, off] = both(&rig, &[(from, 40, 0.0), (gait, 36, speed)]);
            let (a, b) = (slid(&on.0, 40, 12), slid(&off.0, 40, 12));
            println!("{name} to {}: the standing foot slid {a:.3} m (off {b:.3}), from {:.2} s (off {:.2})", NAMES[gait], on.1[40], off.1[40]);
            assert!(a < 0.05 && a < 0.4 * b, "{name} to {}: {a} m, without {b} m", NAMES[gait]);
            off_most = off_most.max(b);
        }
        // The other foot swings, it does not skim to its place, and it lands without a stamp.
        let [on, _] = both(&rig, &[(from, 40, 0.0), (3, 24, 1.0)]);
        let feet = &on.0[39..];
        let skims = [0, 1].map(|i| feet.windows(2).filter(|w| w[0][i].y.max(w[1][i].y) < 0.06).map(|w| w[0][i].distance(w[1][i])).sum::<f32>());
        let falls = feet.windows(2).flat_map(|w| [0, 1].map(|i| w[0][i].y - w[1][i].y)).fold(0.0, f32::max);
        println!("  along the ground {skims:.3?} m, down {falls:.3} m in one update");
        assert!(skims[0].max(skims[1]) < 0.06 && falls < 0.03, "{name}: {skims:?}, {falls}");
        assert!(feet.iter().any(|f| (f[0].y - f[1].y).abs() > 0.06), "{name}: one foot up");
    }
    assert!(off_most > 0.2, "what the start is for: {off_most} m");
}

/// A stance with one foot ahead starts on that foot, mirrored stances on mirrored points of the cycle.
#[test]
fn the_foot_ahead_carries_first() {
    let rig = rig(false);
    let head = |from: usize| both(&rig, &[(from, 40, 0.0), (3, 1, 1.0)])[0].1[40];
    let (left, right) = (head(1), head(2));
    assert!(left < 0.5 && (right - left - 0.5).abs() < 0.03, "left ahead {left} s, right ahead {right} s");
}

#[test]
fn off_changes_nothing_and_a_join_keeps_its_phase() {
    let rig = rig(false);
    let script = [(0, 20, 0.0), (3, 50, 1.0), (4, 30, 1.66), (1, 30, 0.0), (3, 20, 1.0)];
    let off = StepTuning { start_phase: false, ..START };
    assert_eq!(play(&rig, off, &script), play(&rig, StepTuning { start_swing: 1.0, min: 0.0, time: 1.0, ..off }, &script));
    // Never stood before: nothing to go by; from a gait into the next, the group's phase.
    let [on, off] = both(&rig, &[(3, 47, 1.0), (4, 30, 1.66), (3, 20, 1.0)]);
    assert_eq!(on, off);
    let [on, _] = both(&rig, &[(0, 20, 0.0), (3, 47, 1.0), (4, 30, 1.66)]);
    let (walk, run) = (on.1[66] / 1.0, on.1[67] / 0.6);
    assert!((run - walk).rem_euclid(1.0) < 0.06, "the run goes on at {run:.2} of its cycle, the walk was at {walk:.2}");
}

#[test]
fn a_mirrored_gait_starts_as_before() {
    let [on, off] = both(&rig(true), &[(1, 20, 0.0), (3, 20, 1.0)]);
    assert_eq!(on, off);
}

/// Out of a stop whose settle steps still run, the walk goes on from a foot in the air.
#[test]
fn a_start_in_mid_step_goes_on() {
    let rig = rig(false);
    for after in 1..30 {
        let (feet, _) = play(&rig, StepTuning { on: true, ..START }, &[(1, 20, 0.0), (2, after, 0.0), (3, 40, 1.0)]);
        let most = feet.windows(2).flat_map(|w| [0, 1].map(|i| w[1][i].distance(w[0][i]))).fold(0.0, f32::max);
        assert!(most < 0.09, "after {after} updates: {most} m in one update");
    }
}
