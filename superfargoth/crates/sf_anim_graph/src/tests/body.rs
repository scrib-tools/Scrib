//! The body over its feet (locomotion.md "Hips, lean and spring").

use std::f32::consts::PI;

use super::pelvis::{NATURAL, rig, rig_of};
use super::*;
use crate::body::BodyTuning;

const DT: f32 = 1.0 / 60.0;

fn feet(more: &str) -> String {
    format!(r#"FootPlacement(pelvis: Joint("hips"), legs: ["l", "r"]{more})"#)
}

/// The hips follow the feet (`anim.body.hips` on).
const ON: BodyTuning = BodyTuning { hips: true, lean: false, lean_scale: 1.0 };
const OFF: BodyTuning = BodyTuning { hips: false, ..ON };

/// Walks the planted walk up a slope of `grade` (rise over run) for `frames`, and gives each update's output to `see`.
fn climb(rig: &Rig, grade: f32, frames: usize, body: BodyTuning, mut see: impl FnMut(usize, &GraphOutput)) {
    let b = rig.binding();
    let (mut inst, mut out) = (GraphInstance::new(&b), GraphOutput::new(&rig.graph));
    let normal = Vec3::new(0.0, 1.0, -grade).normalize();
    let mut ground = vec![None; rig.graph.probe_count()];
    for k in 0..frames {
        let run = NATURAL * DT;
        let moved = RootDelta::new(Vec3::new(0.0, run * grade, run), 0.0);
        let inputs = UpdateInputs { velocity: Vec3::Z * NATURAL, ground: &ground, moved, body, ..UpdateInputs::default() };
        inst.update(&b, DT, 0, &inputs, &mut out);
        see(k, &out);
        for (g, o) in ground.iter_mut().zip(&out.probe_origins) {
            *g = Some(GroundSample { point: Vec3::new(o.x, o.z * grade, o.z), normal });
        }
    }
}

/// Every joint's place after each update.
fn trace(rig: &Rig, grade: f32, body: BodyTuning) -> Vec<Vec<Vec3>> {
    let mut all = Vec::new();
    climb(rig, grade, 180, body, |_, out| all.push((0..rig.skeleton.len()).map(|j| out.model.translation(j)).collect()));
    all
}

#[test]
fn the_hips_follow_the_lowest_foot_unless_the_graph_says_otherwise() {
    let before = rig("planted", &feet(""));
    let new = rig("planted", &feet(", keep_length: 1.0, stretch: 0.5, rise_halflife: 0.3"));
    for grade in [0.36, -0.36] {
        let was = trace(&before, grade, ON);
        // Switched off, the graph that asks for it is the graph that does not, to the bit.
        assert_eq!(was, trace(&new, grade, OFF), "grade {grade}");
        assert_ne!(was, trace(&new, grade, ON), "grade {grade}");
        assert_eq!(was, trace(&rig("planted", &feet(", keep_length: 0.0, stretch: 0.3, rise_halflife: 0.3")), grade, ON));
    }
}

#[test]
fn the_hips_come_up_as_far_as_the_planted_legs_reach() {
    let before = rig("planted", &feet(""));
    let new = rig("planted", &feet(", keep_length: 1.0, stretch: 0.5, guards: (max_rise: 0.0)"));
    let hips = new.joint("hips");
    let soles = [("l", "thigh_l", "shin_l", "foot_l"), ("r", "thigh_r", "shin_r", "foot_r")];
    for deg in [10.0f32, 20.0, 30.0] {
        let grade = deg.to_radians().tan();
        let low = trace(&before, grade, ON);
        let high = trace(&new, grade, ON);
        let (mut gained, mut planted) = (0.0, 0);
        climb(&new, grade, 180, ON, |k, out| {
            if k < 60 {
                return;
            }
            let rise = high[k][hips].y - low[k][hips].y;
            assert!(rise > -1e-3, "{deg} degrees, frame {k}: {rise} under the lowest foot's");
            gained += rise / 120.0;
            for (leg, thigh, shin, foot) in soles {
                let contact = out.curves[new.graph.curve(&format!("contact.foot_{leg}")).unwrap()];
                let at = |j: &str| out.model.translation(new.joint(j));
                if contact > 0.5 {
                    // The planted foot is where the lower hips had it: the leg reached.
                    let off = at(foot).distance(low[k][new.joint(foot)]);
                    assert!(off < 2e-3, "{deg} degrees, frame {k}: foot {leg} {off} m off its place");
                    let long = at(thigh).distance(at(shin)) + at(shin).distance(at(foot));
                    assert!(at(thigh).distance(at(foot)) <= long + 1e-4);
                    planted += 1;
                }
            }
        });
        println!("{deg} degrees: hips {:.1} cm higher", gained * 100.0);
        assert!(gained > 0.005 && planted > 100, "{deg} degrees: {gained} m, {planted} planted");
    }
    // On the flat nothing moves.
    let (a, b) = (trace(&before, 0.0, ON), trace(&new, 0.0, ON));
    for (k, (a, b)) in a.iter().zip(&b).enumerate() {
        assert!(a[hips].distance(b[hips]) < 2e-3, "flat, frame {k}: {} vs {}", a[hips], b[hips]);
    }
}

// --- Lean -----------------------------------------------------------------------------------

const LEAN: BodyTuning = BodyTuning { lean: true, ..OFF };
/// The humanoid's numbers, and the limit in radians.
const SWAY: &str = r#"BodySway(pelvis: Joint("hips"), legs: ["l", "r"], gate: "stands",
    lean: (forward: 0.0087, back: 0.0087, side: 0.0087, max: 0.087, accel_halflife: 0.113, halflife: 0.06))"#;
const MAX: f32 = 0.087;

/// The planted walk under an upper and a full body slot, then `ops`.
fn slotted(ops: &str) -> Rig {
    rig_of(&format!(
        r#"(
        params: [(name: "stands", kind: Bool(true))],
        masks: {{"upper": (rules: [(joint: Joint("chest"), weight: 1.0)])}},
        nodes: {{
            "w": Clip(clip: "planted"),
            "upper": Slot(slot: "upper", input: "w", mask: "upper"),
            "full": Slot(slot: "full", input: "upper"),
        }},
        layers: [(node: "full")],
        legs: [
            (name: "l", hip: Joint("thigh_l"), knee: Joint("shin_l"), foot: Joint("foot_l"), contact: "contact.foot_l"),
            (name: "r", hip: Joint("thigh_r"), knee: Joint("shin_r"), foot: Joint("foot_r"), contact: "contact.foot_r"),
        ],
        procedural: [{ops}],
        slot_clips: ["wave"],
    )"#
    ))
}

/// A body's speed over time: from `a` to `b` (character space, m/s) with the rush of a spring of half-life 0.1 s.
fn push(a: Vec3, b: Vec3) -> impl Fn(f32) -> Vec3 {
    move |t| b + (a - b) * (-t * std::f32::consts::LN_2 / 0.1).exp()
}

/// The lean at each update of `secs` at `hz`, degrees toward +X and +Z: how the hips are turned from where the same updates
/// have them with the switch off. `velocity` at seconds since the start; `turn` radians a second; `at` sees every update.
fn lean(rig: &Rig, hz: f32, secs: f32, velocity: impl Fn(f32) -> Vec3, turn: f32, mut at: impl FnMut(usize, &mut GraphInstance), mut see: impl FnMut(&GraphOutput, &GraphOutput)) -> Vec<Vec2> {
    let b = rig.binding();
    let mut runs = [LEAN, OFF].map(|body| (body, GraphInstance::new(&b), GraphOutput::new(&rig.graph)));
    let (dt, hips) = (1.0 / hz, rig.joint("hips"));
    (0..(secs * hz) as usize)
        .map(|k| {
            for (body, inst, out) in &mut runs {
                at(k, inst);
                let moved = RootDelta::new(Vec3::ZERO, turn * dt);
                let inputs = UpdateInputs { velocity: velocity(k as f32 * dt), moved, body: *body, ..UpdateInputs::default() };
                inst.update(&b, dt, 0, &inputs, out);
            }
            see(&runs[0].2, &runs[1].2);
            let axis = (runs[0].2.model.rotation(hips) * runs[1].2.model.rotation(hips).inverse()).to_scaled_axis();
            Vec2::new(-axis.z, axis.x) * 180.0 / PI
        })
        .collect()
}

#[test]
fn the_body_leans_into_its_acceleration_over_feet_that_stay() {
    let rig = slotted(SWAY);
    let (head, feet) = (rig.joint("chest"), [rig.joint("foot_l"), rig.joint("foot_r")]);
    let contacts = ["contact.foot_l", "contact.foot_r"].map(|c| rig.graph.curve(c).unwrap());
    for (from, to) in [(Vec3::ZERO, Vec3::Z * 4.0), (Vec3::Z * 4.0, Vec3::ZERO), (Vec3::ZERO, Vec3::X * 2.5), (Vec3::X * 2.5, Vec3::ZERO)] {
        let asked = Vec2::new(to.x - from.x, to.z - from.z).normalize();
        let (mut off, mut shift) = (0.0f32, 0.0f32);
        let run = lean(&rig, 60.0, 3.0, push(from, to), 0.0, |_, _| {}, |on, without| {
            // Those that stand: one in mid-swing goes with the body.
            for (f, _) in feet.into_iter().zip(contacts).filter(|(_, c)| without.curves[*c] > 0.99) {
                off = off.max(on.model.translation(f).distance(without.model.translation(f)));
                off = off.max(on.model.rotation(f).angle_between(without.model.rotation(f)) * 0.1);
            }
            let d = on.model.translation(head) - without.model.translation(head);
            shift = shift.max(Vec2::new(d.x, d.z).dot(asked));
        });
        let top = run.iter().copied().max_by(|a, b| a.length().total_cmp(&b.length())).unwrap();
        println!("{from} -> {to} m/s: {:.1} degrees, chest {:.1} cm, feet {:.2} mm off", top.length(), shift * 100.0, off * 1000.0);
        assert!(top.normalize().dot(asked) > 0.999, "{from} -> {to}: {top}");
        assert!(top.length() > 1.0 && top.length() < MAX.to_degrees(), "{from} -> {to}: {top}");
        assert!(shift > 0.02, "the chest goes first: {shift}");
        assert!(off < 1e-3, "the feet stay: {off} m");
        assert!(run.last().unwrap().length() < 0.05, "steady: {:?}", run.last());
    }
}

#[test]
fn a_steady_speed_has_no_lean_and_a_bend_leans_inward() {
    let rig = slotted(SWAY);
    let still = lean(&rig, 60.0, 1.0, |_| Vec3::new(1.0, 0.0, 4.0), 0.0, |_, _| {}, |_, _| {});
    assert!(still.iter().all(|l| l.length() < 1e-2), "from the first update on");
    // Turning under a velocity that stays the same in the world (a strafe round a point of view) is no acceleration.
    let rate = 2.0f32;
    let strafe = lean(&rig, 60.0, 1.0, |t| Quat::from_rotation_y(-rate * t) * Vec3::Z * 4.0, rate, |_, _| {}, |_, _| {});
    assert!(strafe.iter().all(|l| l.length() < 0.1), "{:?}", strafe.last());
    // A turn to the left (+X) at speed.
    let bend = lean(&rig, 60.0, 2.0, |_| Vec3::Z * 4.0, rate, |_, _| {}, |_, _| {});
    let last = bend.last().unwrap();
    println!("4 m/s round a bend at {:.0} degrees a second: {last} degrees", rate.to_degrees());
    assert!(last.x > 1.0, "{last}");
    // Inward, but for what its two filters (half-lives 0.113 and 0.06 s) lag behind the turning body: so far forward of it.
    let lag = [0.113, 0.06].map(|h| (rate * h / std::f32::consts::LN_2).atan()).iter().sum::<f32>();
    assert!((last.y.atan2(last.x) - lag).abs() < 0.03, "{last}: {} radians forward, not {lag}", last.y.atan2(last.x));
}

#[test]
fn switched_off_the_lean_is_the_graph_without_it_to_the_bit() {
    // Starts, turns and stops on the flat and on a slope; the feet are placed after it, on what it probes.
    let run = |ops: &str, grade: f32, body: BodyTuning| {
        let rig = slotted(ops);
        let b = rig.binding();
        let (mut inst, mut out) = (GraphInstance::new(&b), GraphOutput::new(&rig.graph));
        let mut ground = vec![None; rig.graph.probe_count()];
        (0..240)
            .map(|k| {
                let t = k as f32 * DT;
                let velocity = if t < 2.0 { push(Vec3::ZERO, Vec3::Z * 4.0)(t) } else { push(Vec3::Z * 4.0, Vec3::X)(t - 2.0) };
                let moved = RootDelta::new((velocity + Vec3::Y * velocity.z * grade) * DT, if t > 1.0 { 2.0 * DT } else { 0.0 });
                inst.update(&b, DT, 0, &UpdateInputs { velocity, ground: &ground, moved, body, ..UpdateInputs::default() }, &mut out);
                for (g, o) in ground.iter_mut().zip(&out.probe_origins) {
                    *g = Some(GroundSample { point: Vec3::new(o.x, o.z * grade, o.z), normal: Vec3::new(0.0, 1.0, -grade).normalize() });
                }
                let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
                let model: Vec<_> = out.model.mats.iter().map(|m| bits(&m.to_cols_array())).collect();
                let probes: Vec<_> = out.probe_origins.iter().map(|o| bits(&o.to_array())).collect();
                (out.pose.clone(), model, probes)
            })
            .collect::<Vec<_>>()
    };
    let with = format!("{SWAY}, {}", feet(""));
    for grade in [0.0, 0.36] {
        let without = run(&feet(""), grade, LEAN);
        for (off, body) in [("the switch", OFF), ("a host that takes it all (first person)", LEAN.swaying(0.0))] {
            let first = run(&with, grade, body).iter().zip(&without).position(|(a, b)| a != b);
            assert_eq!(first, None, "grade {grade}: off by {off}, the first update that differs");
        }
        assert!(run(&with, grade, LEAN) != without, "grade {grade}: on, it shows");
    }
}

#[test]
fn the_lean_is_the_same_at_any_frame_rate() {
    let rig = slotted(SWAY);
    let at = |hz: f32, t: f32| {
        let run = lean(&rig, hz, 1.5, push(Vec3::ZERO, Vec3::Z * 4.0), 0.0, |_, _| {}, |_, _| {});
        run[(t * hz).round() as usize].y
    };
    for t in [0.1, 0.2, 0.3, 0.5, 1.0] {
        let [slow, mid, fast] = [30.0, 60.0, 150.0].map(|hz| at(hz, t));
        println!("{t} s: {slow:.2} {mid:.2} {fast:.2} degrees");
        assert!((slow - fast).abs() < 0.15 && (mid - fast).abs() < 0.1, "{t} s: {slow} {mid} {fast}");
    }
}

#[test]
fn a_montage_of_the_whole_body_or_the_air_takes_the_lean_away() {
    let rig = slotted(SWAY);
    let b = rig.binding();
    // Speeding up all the while.
    let pushed = |t: f32| Vec3::Z * 8.0 * t;
    let play = |slot: &'static str| {
        let (b, id, clip) = (&b, rig.graph.slot(slot).unwrap(), rig.graph.slot_clip("wave").unwrap());
        move |k: usize, inst: &mut GraphInstance| {
            if k == 60 {
                inst.play_slot(b, id, SlotRequest { loops: crate::slot::LOOP_FOREVER, ..SlotRequest::new(MontageClip::Bound(clip)) }).unwrap();
            }
        }
    };
    let free = lean(&rig, 60.0, 2.0, pushed, 0.0, |_, _| {}, |_, _| {});
    let upper = lean(&rig, 60.0, 2.0, pushed, 0.0, play("upper"), |_, _| {});
    let full = lean(&rig, 60.0, 2.0, pushed, 0.0, play("full"), |_, _| {});
    let stands = rig.graph.param("stands").unwrap();
    let air = lean(&rig, 60.0, 2.0, pushed, 0.0, |k, inst| inst.params.set_bool(stands, k < 60), |_, _| {});
    assert!(free[119].y > 2.0 && (upper[119].y - free[119].y).abs() < 0.05, "{} {}", free[119], upper[119]);
    assert!(full[119].length() < 0.01 && air[119].length() < 0.01, "{} {}", full[119], air[119]);
    for run in [&full, &air] {
        let step = run.windows(2).map(|w| w[0].distance(w[1])).fold(0.0, f32::max);
        assert!(step < 0.8, "it goes smoothly: {step} degrees in an update");
    }
}

#[test]
fn by_speed_gives_each_gait_its_lean_and_the_scale_all_of_them() {
    let spec = crate::body::LeanSpec { forward: 0.01, by_speed: vec![(1.0, 0.5), (3.0, 1.5)], max: 10.0, ..Default::default() };
    for (speed, share) in [(0.0, 0.5), (1.0, 0.5), (2.0, 1.0), (3.0, 1.5), (9.0, 1.5)] {
        let t = spec.tilt(Vec2::Y, speed, 2.0);
        assert!((t.y - 0.02 * share).abs() < 1e-6, "{speed} m/s: {t}");
    }
    assert!((spec.tilt(-Vec2::Y, 2.0, 1.0) + spec.tilt(Vec2::X, 2.0, 1.0)).length() < 1e-9, "no gain, no lean");
    let compiles = |lean: &str| {
        let text = format!(r#"(nodes: {{"w": Clip(clip: "walk")}}, layers: [(node: "w")], procedural: [BodySway(pelvis: Joint("hips"), lean: ({lean}))])"#);
        let skeleton = biped();
        compile_str("lean", &text, &skeleton, &mut source(&skeleton)).is_ok()
    };
    assert!(compiles("max: 0.1, accel_halflife: 0.1"));
    for bad in ["max: 0.1, accel_halflife: 0.1, by_speed: [(2.0, 1.0), (1.0, 1.0)]", "max: 0.1", "accel_halflife: 0.1", "max: 0.1, accel_halflife: 0.1, tilt: 1.0"] {
        assert!(!compiles(bad), "{bad}");
    }
}
