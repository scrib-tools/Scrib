//! Settle steps (foot-steps.md): a standing foot that has to go elsewhere steps there, one at a time, and none slides.

use super::*;
use crate::foot_steps::StepTuning;

const DT: f32 = 1.0 / 60.0;
const FLAT: [Option<GroundSample>; 2] = [Some(GroundSample { point: Vec3::ZERO, normal: Vec3::Y }); 2];
const ON: StepTuning = StepTuning { on: true, min: 0.08, time: 0.28, height: 0.2, height_max: 0.1, start_phase: false, start_swing: 0.1, fit_pace: 0.0 };
/// A foot lower than this over where it stands is on the ground, m.
const NEAR: f32 = 0.005;

/// The long step's thighs, radians.
const APART: f32 = 0.28;

/// A still pose: per leg (left, right) the thigh's and the shin's pitch, and whether it carries. The hips are as low as the
/// left leg, straight, needs to stand.
fn pose(s: &Skeleton, name: &str, thighs: [f32; 2], shins: [f32; 2], down: [bool; 2]) -> Clip {
    let src = SourceClip {
        name: name.into(),
        duration: 1.0,
        tracks: vec![
            trans(1.0, "hips", move |_| Vec3::new(0.0, 1.0 - 0.9 * (1.0 - thighs[0].cos()), 0.0)),
            rot(1.0, "thigh_l", move |_| Quat::from_rotation_x(-thighs[0])),
            rot(1.0, "shin_l", move |_| Quat::from_rotation_x(shins[0])),
            rot(1.0, "foot_l", move |_| Quat::from_rotation_x(thighs[0] - shins[0])),
            rot(1.0, "thigh_r", move |_| Quat::from_rotation_x(-thighs[1])),
            rot(1.0, "shin_r", move |_| Quat::from_rotation_x(shins[1])),
            rot(1.0, "foot_r", move |_| Quat::from_rotation_x(thighs[1] - shins[1])),
        ],
        curves: [("contact.foot_l", down[0]), ("contact.foot_r", down[1])]
            .map(|(n, d)| SourceCurve { name: n.into(), curve: sampled(1.0, move |_| f32::from(d)) })
            .into(),
        ..SourceClip::default()
    };
    cook_clip(s, &src, &rules(true, RootMotionMode::Ignore), &CookSettings::default()).unwrap()
}

/// States by the number `to`: 0 `stride` (a long step, both feet down), 1 `stand`, 2 `walk`, 3 `lifted` (the same step, the
/// right foot in the air).
fn rig() -> Rig {
    let skeleton = biped();
    let mut src = source(&skeleton);
    for c in [
        pose(&skeleton, "stride", [APART, -APART], [0.0, 0.0], [true, true]),
        pose(&skeleton, "stand", [0.0, 0.0], [0.0, 0.0], [true, true]),
        pose(&skeleton, "lifted", [0.2, -0.2], [0.0, 0.7], [true, false]),
    ] {
        src.clips.insert(c.name.clone(), c);
    }
    let names = ["stride", "stand", "walk", "lifted"];
    let mut transitions = Vec::new();
    for (i, to) in names.iter().enumerate() {
        for from in names.iter().filter(|n| *n != to) {
            let (lo, hi) = (i as f32 - 0.5, i as f32 + 0.5);
            transitions.push(format!(r#"(from: "{from}", to: "{to}", when: [Greater("to", {lo:?}), Less("to", {hi:?})], blend: Inertialize(0.15))"#));
        }
    }
    let transitions = transitions.join(",");
    let states = names.map(|n| format!(r#"(name: "{n}", node: "{n}")"#)).join(",");
    let nodes = names.map(|n| format!(r#""{n}": Clip(clip: "{n}")"#)).join(",");
    let ron = format!(
        r#"(
    params: [(name: "to", kind: Float(0.0))],
    legs: [
        (name: "l", joints: [Joint("thigh_l"), Joint("shin_l"), Joint("foot_l")], contact: "contact.foot_l"),
        (name: "r", joints: [Joint("thigh_r"), Joint("shin_r"), Joint("foot_r")], contact: "contact.foot_r"),
    ],
    nodes: {{ "sm": StateMachine(states: [{states}], transitions: [{transitions}]), {nodes} }},
    layers: [(node: "sm")],
    procedural: [FootPlacement(pelvis: Joint("hips"), legs: ["l", "r"])],
)"#
    );
    let graph = compile_str("test", &ron, &skeleton, &mut src).unwrap();
    let clips = graph.clips.iter().map(|c| Arc::new(src.clips[&c.reference].clone())).collect();
    Rig { skeleton, graph, clips }
}

/// A body on flat ground in the world, and what its feet do there.
struct Body<'a> {
    rig: &'a Rig,
    inst: GraphInstance,
    out: GraphOutput,
    steps: StepTuning,
    at: Vec3,
    yaw: f32,
    /// Per update: both feet in the world.
    feet: Vec<[Vec3; 2]>,
    stepped: u32,
}

impl<'a> Body<'a> {
    fn new(rig: &'a Rig, steps: StepTuning) -> Self {
        let (inst, out) = (GraphInstance::new(&rig.binding()), GraphOutput::new(&rig.graph));
        Self { rig, inst, out, steps, at: Vec3::ZERO, yaw: 0.0, feet: Vec::new(), stepped: 0 }
    }

    /// In the state `to` for `frames`, the body going forward by `speed` (m/s, of the update) and turning by `turn` rad/s.
    fn run(&mut self, to: f32, frames: usize, speed: impl Fn(f32) -> f32, turn: f32) {
        self.inst.params.set_float(self.rig.param("to"), to);
        for k in 0..frames {
            let t = k as f32 * DT;
            let (v, before) = (speed(t), speed((t - DT).max(0.0)));
            let step = RootDelta::new(Vec3::new(0.0, 0.0, v * DT), turn * DT);
            let inputs = UpdateInputs {
                ground: &FLAT,
                steps: self.steps,
                moved: step,
                velocity: Vec3::new(0.0, 0.0, v),
                acceleration: Vec3::new(0.0, 0.0, (v - before) / DT),
                ..UpdateInputs::default()
            };
            self.inst.update(&self.rig.binding(), DT, 0, &inputs, &mut self.out);
            self.at += Quat::from_rotation_y(self.yaw) * step.translation;
            self.yaw += step.yaw;
            let world = Quat::from_rotation_y(self.yaw);
            self.feet.push(["foot_l", "foot_r"].map(|f| self.at + world * self.out.model.translation(self.rig.joint(f))));
            self.stepped += self.out.feet.stepped;
        }
    }

    /// Both feet off the clip's own place in the character's frame, m.
    fn off(&self, plain: &str) -> [f32; 2] {
        let z = if plain == "stride" { 0.9 * APART.sin() } else { 0.0 };
        let back = Quat::from_rotation_y(-self.yaw);
        let feet = self.feet.last().unwrap();
        [0, 1].map(|i| ((back * (feet[i] - self.at)) - Vec3::new([0.1, -0.1][i], 0.0, [z, -z][i])).with_y(0.0).length())
    }
}

/// How the feet went from update `from` on: the furthest a foot slid between two lifts, the most of both feet in the air at
/// once (the lower one's height), and the largest way of a foot in one update.
struct Gait {
    slid: f32,
    both_up: f32,
    jump: f32,
}

fn read(feet: &[[Vec3; 2]]) -> Gait {
    let floor = feet.last().unwrap()[0].y.min(feet.last().unwrap()[1].y);
    let mut g = Gait { slid: 0.0, both_up: 0.0, jump: 0.0 };
    for i in 0..2 {
        let mut stood: Option<Vec3> = None;
        for w in feet.windows(2) {
            g.jump = g.jump.max(w[1][i].distance(w[0][i]));
        }
        for f in feet {
            if f[i].y - floor < NEAR {
                let from = *stood.get_or_insert(f[i]);
                g.slid = g.slid.max((f[i] - from).with_y(0.0).length());
            } else {
                stood = None;
            }
        }
    }
    g.both_up = feet.iter().map(|f| f[0].y.min(f[1].y) - floor).fold(0.0, f32::max);
    g
}

/// Braking from `v` m/s to rest in `s` seconds.
fn brake(v: f32, s: f32) -> impl Fn(f32) -> f32 {
    move |t| if t >= s { 0.0 } else { v * (1.0 - t / s) }
}

#[test]
fn a_stop_out_of_a_long_step_sets_one_foot_after_the_other() {
    let rig = rig();
    for (name, v, s) in [("at rest", 0.0, 1.0), ("a short stop", 1.4, 0.15), ("a long stop", 1.4, 0.6)] {
        let mut b = Body::new(&rig, ON);
        b.run(0.0, 30, |_| 0.0, 0.0);
        b.run(1.0, 120, brake(v, s), 0.0);
        let g = read(&b.feet[29..]);
        println!("{name}: slid {:.4} m, both up {:.4} m, most in one update {:.4} m, {} steps, off {:?}", g.slid, g.both_up, g.jump, b.stepped, b.off("stand"));
        assert!(g.slid < 0.01, "{name}: a foot on the ground slid {} m", g.slid);
        assert!(g.both_up < NEAR, "{name}: both feet {} m up", g.both_up);
        assert!(b.off("stand").iter().all(|&o| o < ON.min), "{name}: they end at the stance: {:?}", b.off("stand"));
        // The eased way's fastest update is 1.5 times the mean one.
        let way = 0.9 * APART.sin() + 0.5 * v * s;
        assert!(g.jump < 1.6 * way * DT / ON.time, "{name}: {} m in one update", g.jump);
        assert!(b.stepped >= 2);
    }
}

#[test]
fn without_the_switch_the_feet_glide_as_before() {
    let rig = rig();
    let run = |steps| {
        let mut b = Body::new(&rig, steps);
        b.run(0.0, 30, |_| 0.0, 0.0);
        b.run(1.0, 60, brake(1.4, 0.2), 0.0);
        b.run(2.0, 40, |_| 1.2, 0.5);
        b
    };
    // The other numbers change nothing while it is off, and the switch does.
    let (plain, tuned) = (run(StepTuning::default()), run(StepTuning { on: false, min: 0.0, time: 1.0, height: 1.0, height_max: 1.0, start_phase: false, start_swing: 0.1, fit_pace: 0.0 }));
    assert!(plain.feet == tuned.feet && plain.stepped == 0);
    assert!(read(&plain.feet[29..80]).slid > 0.1, "what the steps are for");
    assert_ne!(run(ON).feet, plain.feet);
}

#[test]
fn a_foot_in_the_air_goes_first_and_on_from_where_it_is() {
    let rig = rig();
    let mut b = Body::new(&rig, ON);
    b.run(3.0, 30, |_| 0.0, 0.0);
    let up = b.feet[29][1];
    assert!(up.y - b.feet[29][0].y > 0.03, "the right foot is up: {up}");
    b.run(1.0, 8, |_| 0.0, 0.0);
    let left = (b.feet[37][0] - b.feet[29][0]).with_y(0.0).length();
    assert!(left < 0.01 && b.feet[37][1].z > up.z + 0.03, "the right foot goes, the left waits: {left} m");
    b.run(1.0, 90, |_| 0.0, 0.0);
    let g = read(&b.feet[29..]);
    println!("slid {:.4} m, both up {:.4} m, most in one update {:.4} m", g.slid, g.both_up, g.jump);
    assert!(g.slid < 0.01 && g.both_up < NEAR, "{} m, {} m", g.slid, g.both_up);
    let way = b.feet[29][1].distance(b.feet[127][1]);
    assert!(g.jump < 1.6 * way * DT / ON.time, "no jump: {} m of {way} m", g.jump);
}

#[test]
fn a_foot_near_its_place_stays() {
    let rig = rig();
    let mut b = Body::new(&rig, StepTuning { min: 0.26, ..ON });
    b.run(0.0, 30, |_| 0.0, 0.0);
    b.run(1.0, 120, |_| 0.0, 0.0);
    assert!(b.stepped == 0 && read(&b.feet[29..]).slid < 0.01, "{} steps", b.stepped);
}

#[test]
fn a_walk_that_starts_in_mid_step_does_not_pop() {
    let rig = rig();
    let run = |steps, after| {
        let mut b = Body::new(&rig, steps);
        b.run(0.0, 30, |_| 0.0, 0.0);
        b.run(1.0, after, |_| 0.0, 0.0);
        let (from, before) = (b.feet.len() - 2, b.stepped);
        b.run(2.0, 60, |_| 1.2, 0.0);
        assert_eq!(b.stepped, before, "a gait has its own steps");
        // Both feet's largest change of speed from one update to the next, as a way.
        let change = |feet: &[[Vec3; 2]]| feet.windows(3).flat_map(|w| [0, 1].map(|i| (w[2][i] - 2.0 * w[1][i] + w[0][i]).length())).fold(0.0, f32::max);
        // All of it, and where the walk takes the feet over.
        (change(&b.feet[from - 1..]), change(&b.feet[from - 1..from + 4]))
    };
    let (mut worst, mut first) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    for after in 1..40 {
        let (on, off) = (run(ON, after), run(StepTuning::default(), after));
        worst = (worst.0.max(on.0), worst.1.max(off.0));
        first = (first.0.max(on.1), first.1.max(off.1));
    }
    println!("most change of a foot's way in one update: {:.4} m with the steps, {:.4} m without; as the walk begins {first:.4?}", worst.0, worst.1);
    assert!(first.0 < 1.1 * first.1, "as the walk begins: {first:?}");
    assert!(worst.0 < 1.1 * worst.1, "{} m with the steps, {} m without", worst.0, worst.1);
}

#[test]
fn a_body_turning_on_the_spot_steps_after_itself() {
    let rig = rig();
    let turn = |steps| {
        let mut b = Body::new(&rig, steps);
        b.run(1.0, 30, |_| 0.0, 0.0);
        b.run(1.0, 60, |_| 0.0, 1.2);
        b.run(1.0, 90, |_| 0.0, 0.0);
        b
    };
    let b = turn(ON);
    let g = read(&b.feet[29..]);
    println!("{} steps, slid {:.4} m, both up {:.4} m, off {:?}", b.stepped, g.slid, g.both_up, b.off("stand"));
    assert!(b.stepped >= 2 && g.slid < 0.01 && g.both_up < NEAR, "{} steps, {} m, {} m", b.stepped, g.slid, g.both_up);
    assert_eq!(turn(StepTuning::default()).stepped, 0);
}

/// The steps hold on the ground there is: a slope along the way, sampled under each probe.
#[test]
fn the_feet_land_on_a_slope() {
    let rig = rig();
    let slope = 0.2f32;
    let b = rig.binding();
    let (mut inst, mut out) = (GraphInstance::new(&b), GraphOutput::new(&rig.graph));
    let normal = Vec3::new(0.0, 1.0, -slope).normalize();
    let mut probes = [Vec3::ZERO; 2];
    for k in 0..150 {
        inst.params.set_float(rig.param("to"), f32::from(k >= 30));
        let ground = probes.map(|p| Some(GroundSample { point: Vec3::new(p.x, p.z * slope, p.z), normal }));
        inst.update(&b, DT, 0, &UpdateInputs { ground: &ground, steps: ON, ..UpdateInputs::default() }, &mut out);
        probes = [out.probe_origins[0], out.probe_origins[1]];
        for foot in ["foot_l", "foot_r"] {
            let at = out.model.translation(rig.joint(foot));
            assert!(at.y - at.z * slope > 0.04, "update {k}: {foot} in the ground: {at}");
        }
    }
    for foot in ["foot_l", "foot_r"] {
        let at = out.model.translation(rig.joint(foot));
        assert!((at.y - at.z * slope - 0.05).abs() < 0.01 && at.z.abs() < 0.08, "{foot}: {at}");
    }
}
