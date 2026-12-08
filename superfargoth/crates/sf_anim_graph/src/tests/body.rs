//! The body over its feet (locomotion.md "Hips, lean and spring").

use super::pelvis::{NATURAL, rig};
use super::*;
use crate::body::BodyTuning;

const DT: f32 = 1.0 / 60.0;

fn feet(more: &str) -> String {
    format!(r#"FootPlacement(pelvis: Joint("hips"), legs: ["l", "r"]{more})"#)
}

/// The hips follow the feet (`anim.body.hips` on).
const ON: BodyTuning = BodyTuning { hips: true };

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
        assert_eq!(was, trace(&new, grade, BodyTuning { hips: false }), "grade {grade}");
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
