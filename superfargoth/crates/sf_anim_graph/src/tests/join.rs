//! Joins (animation.md "Joins", [`crate::join`]) as a running graph makes them: kinds by name, the time of one that settles,
//! what keeps it on time, and the machine a montage hid.

use super::*;
use crate::join::{AIR, GAIT, JoinSpec, JoinTuning, STAND, default_join};

const DT: f32 = 1.0 / 60.0;

/// Standing still with an arm out (`held`), the arm on its way further out (`swing`), the idle and a walk.
const STANDS: &str = r#"(
    params: [(name: "moving", kind: Bool(false)), (name: "held", kind: Bool(false))],
    JOINS
    nodes: {
        "machine": StateMachine(
            states: [(name: "idle", node: "idle"), (name: "held", node: "held"), (name: "walk", node: "walk")],
            transitions: [
                (from: "*", to: "walk", when: [IsTrue("moving")], blend: Join("gait")),
                (from: "walk", to: "held", when: [IsFalse("moving"), IsTrue("held")], blend: Join("stand")),
                (from: "walk", to: "idle", when: [IsFalse("moving")], blend: Join("gait")),
                (from: "idle", to: "held", when: [IsTrue("held")], blend: Join("stand")),
                (from: "held", to: "idle", when: [IsFalse("held")], blend: Join("stand")),
            ],
        ),
        "idle": Clip(clip: "idle"),
        "held": Clip(clip: "held"),
        "walk": Clip(clip: "walk"),
        "full": Slot(slot: "full", input: "machine"),
    },
    layers: [(node: "full")],
    slot_clips: ["held", "swing"],
)"#;

fn source_with_arms(s: &Skeleton) -> Source {
    let mut src = source(s);
    let arm = |name: &str, d: f32, at: &dyn Fn(f32) -> f32| {
        let c = SourceClip { name: name.into(), duration: d, tracks: vec![rot(d, "upperarm_l", |t| Quat::from_rotation_z(at(t)))], ..SourceClip::default() };
        cook_clip(s, &c, &rules(false, RootMotionMode::Ignore), &CookSettings::default()).unwrap()
    };
    for c in [arm("held", 1.0, &|_| 0.3), arm("swing", 1.0, &|t| 0.3 + 3.0 * t)] {
        src.clips.insert(c.name.clone(), c);
    }
    src
}

fn stands(joins: &str) -> Rig {
    let skeleton = biped();
    let mut src = source_with_arms(&skeleton);
    let graph = compile_str("stands", &STANDS.replace("JOINS", joins), &skeleton, &mut src).unwrap();
    let clips = graph.clips.iter().map(|c| Arc::new(src.clips[&c.reference].clone())).collect();
    Rig { skeleton, graph, clips }
}

struct Play<'a> {
    rig: &'a Rig,
    inst: GraphInstance,
    out: GraphOutput,
    settles: bool,
    joins: JoinTuning,
}

impl<'a> Play<'a> {
    fn new(rig: &'a Rig, settles: bool, joins: JoinTuning) -> Self {
        let mut p = Self { rig, inst: GraphInstance::new(&rig.binding()), out: GraphOutput::new(&rig.graph), settles, joins };
        p.run(0.5);
        p
    }

    fn step(&mut self) -> Option<f32> {
        let inputs = UpdateInputs { settles: self.settles, joins: self.joins, ..UpdateInputs::default() };
        self.inst.update(&self.rig.binding(), DT, 0, &inputs, &mut self.out);
        self.inst.switched()
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            self.step();
        }
    }

    /// Sets `param` and gives the time of the join that follows at once.
    fn set(&mut self, param: &str, on: bool) -> f32 {
        self.inst.params.set_bool(self.rig.param(param), on);
        self.step().expect("a switch")
    }

    fn state(&self) -> &str {
        let node = self.rig.graph.node("machine").unwrap();
        self.rig.graph.state_names(node)[self.inst.current_state(node).unwrap()]
    }

    /// The hand on the chest (the idle sways the spine).
    fn hand(&self) -> Vec3 {
        let at = |j: &str| self.out.model.mats[self.rig.joint(j)];
        (at("chest").inverse() * at("hand_l")).translation.into()
    }

    fn play(&mut self, clip: &str, req: SlotRequest) {
        let (full, clip) = (self.rig.graph.slot("full").unwrap(), self.rig.graph.slot_clip(clip).unwrap());
        self.inst.play_slot(&self.rig.binding(), full, SlotRequest { clip: MontageClip::Bound(clip), ..req }).unwrap();
    }
}

fn any() -> SlotRequest {
    SlotRequest::new(MontageClip::Bound(0))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn a_join_settles_only_between_standing_poses_of_a_body_nobody_steers() {
    let rig = stands("");
    let t = JoinTuning::default();
    let time = |name| default_join(name).unwrap().time;
    let mut p = Play::new(&rig, true, t);
    let into = p.set("held", true);
    assert!(into > 2.0 * time(STAND) && into <= t.max, "{into} s");
    p.run(1.0);
    assert!(p.set("held", false) > 2.0 * time(STAND));
    // A gait on either side.
    p.run(1.0);
    assert!(near(p.set("moving", true), time(GAIT)));
    p.run(1.0);
    p.inst.params.set_bool(rig.param("held"), true);
    assert!(near(p.set("moving", false), time(STAND)), "out of a walk");
    // Somebody steers it.
    let mut p = Play::new(&rig, false, t);
    assert!(near(p.set("held", true), time(STAND)));
}

#[test]
fn the_tunables_go_over_the_graph_and_the_graph_over_the_defaults() {
    let join = |joins: &str, t: JoinTuning, param: &str| Play::new(&stands(joins), true, t).set(param, true);
    let own = r#"joins: { "gait": (time: 0.4), "stand": (time: 0.1) },"#;
    let t = JoinTuning::default();
    assert!(near(join("", t, "moving"), 0.15) && near(join(own, t, "moving"), 0.4) && near(join(own, t, "held"), 0.1));
    assert!(near(join(own, JoinTuning { gait: Some(0.25), ..t }, "moving"), 0.25));
    assert!(near(join(own, JoinTuning { stand: Some(0.3), ..t }, "held"), 0.3));
    let at = |speed| join("", JoinTuning { speed, max: 3.0, ..t }, "held");
    assert!(at(0.6) > 0.15 && near(at(0.3), 2.0 * at(0.6)), "half as fast, twice as long: {} {}", at(0.3), at(0.6));
    assert!(near(join("", JoinTuning { max: 0.2, ..t }, "held"), 0.2));
    assert!(near(join("", JoinTuning { speed: 0.0, ..t }, "held"), 0.15), "none settles");
    assert!(default_join(AIR).is_some() && default_join("a game's own").is_none());
}

#[test]
fn a_montage_settles_where_its_request_says() {
    let rig = stands("");
    let t = JoinTuning::default();
    let mut p = Play::new(&rig, true, t);
    let blend = 0.2;
    for (settle_in, settle_out) in [(true, false), (false, true)] {
        p.play("held", SlotRequest { blend_in: blend, blend_out: blend, settle_in, settle_out, ..any() });
        let into = p.step().expect("in");
        let out = (0..90).find_map(|_| p.step()).expect("played out");
        assert_eq!((into > 2.0 * blend, out > 2.0 * blend), (settle_in, settle_out), "{into} {out}");
        assert!(settle_in || near(into, blend));
        assert!(settle_out || near(out, blend));
        p.run(1.0);
    }
    // A stop says itself, whatever the request said.
    let full = rig.graph.slot("full").unwrap();
    for (join, settles) in [(JoinSpec::exact(0.1), false), (JoinSpec::new(0.1, true), true)] {
        p.play("held", SlotRequest { settle_in: true, settle_out: !settles, ..any() });
        p.run(0.5);
        p.inst.stop_slot(&rig.binding(), full, join);
        let out = p.step().expect("stopped");
        assert!(if settles { out > 0.2 } else { near(out, 0.1) }, "{out}");
        p.run(1.0);
    }
}

/// A montage over a walk that ended meanwhile: the machine's own switch out of the walk nobody saw does not cut the
/// montage's join short (BG-257: standing up and the pick-up went back to the idle in 0.15 s).
#[test]
fn a_machine_a_montage_hid_switches_unseen() {
    let rig = stands("");
    let mut p = Play::new(&rig, true, JoinTuning::default());
    p.set("moving", true);
    p.run(0.5);
    p.play("held", SlotRequest { settle_in: true, settle_out: true, ..any() });
    assert!(near(p.step().expect("in"), 0.2), "out of a walk it is on time");
    p.inst.params.set_bool(rig.param("moving"), false);
    assert_eq!(p.state(), "walk");
    let out = (0..90).find_map(|_| p.step()).expect("played out");
    assert_eq!(p.state(), "idle");
    assert!(out > 0.3, "{out} s");
    assert_eq!((0..60).find_map(|_| p.step()), None, "one join");
    // Two switches behind: both at once, nothing left to blend to a frame later.
    p.play("held", SlotRequest { settle_out: true, ..any() });
    p.run(0.2);
    p.inst.params.set_bool(rig.param("moving"), true);
    p.run(0.5);
    let walks = (0..60).find_map(|_| p.step()).expect("played out");
    assert!(near(walks, 0.2) && p.state() == "walk", "into a walk it is on time: {walks}");
}

/// An arm cut short on its way out: it comes back without swinging on for as long as the poses are apart.
#[test]
fn a_moving_arm_cut_short_does_not_swing_on() {
    let rig = stands("");
    let full = rig.graph.slot("full").unwrap();
    let further = |join: JoinSpec| {
        let mut p = Play::new(&rig, true, JoinTuning::default());
        let idle = p.hand();
        p.play("swing", any());
        p.run(0.3);
        let cut = p.hand().distance(idle);
        p.inst.stop_slot(&rig.binding(), full, join);
        let took = p.step().expect("stopped");
        let mut most = 0.0f32;
        for _ in 0..60 {
            most = most.max(p.hand().distance(idle));
            p.step();
        }
        assert!(p.hand().distance(idle) < 0.01);
        ((most - cut) / cut, took)
    };
    let (over, took) = further(JoinSpec::new(0.1, true));
    let (free, _) = further(JoinSpec::exact(JoinTuning::default().max));
    println!("{over:.2} of the distance too far in {took:.2} s, {free:.2} at the longest");
    assert!(took > 0.1 && took < JoinTuning::default().max, "{took} s");
    assert!(over < 0.15 && over < free, "{over} against {free}");
}

/// Two subgraphs with their own join of one name keep each its own; the graph that takes them in wins over both.
#[test]
fn subgraphs_keep_their_own_joins() {
    let skeleton = biped();
    let sub = |time: f32| {
        format!(
            r#"(params: [(name: "held", kind: Bool(false))], joins: {{ "stand": (time: {time}) }}, nodes: {{
            "m": StateMachine(states: [(name: "a", node: "i"), (name: "b", node: "h")],
                transitions: [(from: "a", to: "b", when: [IsTrue("held")], blend: Join("stand"))]),
            "i": Clip(clip: "idle"), "h": Clip(clip: "held") }}, layers: [(node: "m")])"#
        )
    };
    let compiled = |joins: &str| {
        let mut src = source_with_arms(&skeleton);
        src.subgraphs.insert("one".into(), sub(0.1));
        src.subgraphs.insert("two".into(), sub(0.5));
        let ron = format!(
            r#"({joins} params: [(name: "held", kind: Bool(false))], masks: {{ "upper": (rules: [(joint: Joint("chest"), weight: 1.0)]) }},
            nodes: {{ "one": Subgraph(graph: "one"), "two": Subgraph(graph: "two") }}, layers: [(node: "one"), (node: "two", mask: "upper")])"#
        );
        compile_str("host", &ron, &skeleton, &mut src).unwrap().joins.iter().map(|j| j.1.time).collect::<Vec<_>>()
    };
    assert_eq!(compiled(""), [0.1, 0.5]);
    assert_eq!(compiled(r#"joins: { "stand": (time: 0.3) },"#), [0.3]);
}
