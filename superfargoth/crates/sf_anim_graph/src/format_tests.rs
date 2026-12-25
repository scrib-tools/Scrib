//! The guard of [`GRAPH_FORMAT`]: the bytes of one compiled graph with every node, op, condition and blend, written by
//! hand, so nothing but the format of the types changes them.

use sf_bake::Digest;

use crate::{Blend, CompiledGraph, Condition, GRAPH_FORMAT, NodeKind, Op};

/// The format number and the digest of [`EVERYTHING`]'s bytes after it.
const PINNED: (u32, &str) = (25, "9808d76a6b85c3d5");

const RAISE: &str = "the compiled graph format changed. A graph baked before would not decode, or would decode wrongly, and \
    every character would stand without animation: raise GRAPH_FORMAT (compiled.rs) by one, give the fixture here the new \
    fields, then pin the new number and digest";

const EVERYTHING: &str = r#"(
  name: "g", skeleton: (7), joint_count: 2, root_joint: 1,
  params: [(name: "f", ty: Float, default: (1.0, 2.0), switch: None), (name: "b", ty: Bool, default: (1.0, 0.0), switch: Some("x.on")), (name: "v", ty: Vec2, default: (0.5, 0.25), switch: None), (name: "t", ty: Trigger, default: (0.0, 0.0), switch: None)],
  clips: [(reference: "a", product: (step: "s", subject: "c"), duration: 1.5, additive: true, provenance: (source: "x", license: "y", redistributable: false))],
  resolutions: [(name: "a", missing: ["m"], slot: Some(0))],
  masks: [[0.5, 1.0]],
  nodes: [
    (name: "player", subtree_end: 1, additive: false, kind: Player((
      lanes: [0], lane_rates: [1.5], rate: Param(0, 1), looping: true, start: 0.25, sync: Some((0, AlwaysLead)), root_motion: Progress,
      space: Some((x: Param(2, 0), y: Some(Const(0.5)), min: (0.0, -1.0), max: (2.0, 1.0), smoothing: 0.1, points: [(0.0, 1.0)], triangles: [(0, 0, 0)], edges: [(0, 0)])),
      rate_clamp: Some((0.5, 2.0)), distance: Some((value: Const(3.0), curve: 0, rate_clamp: (0.5, 2.0)))))),
    (name: "blend", subtree_end: 2, additive: false, kind: Blend(a: 0, b: 0, alpha: Const(0.5), smoothing: 0.1, mask: Some(0))),
    (name: "additive", subtree_end: 3, additive: true, kind: Additive(base: 0, additive: 0, weight: Const(1.0), mask: Some(0))),
    (name: "layers", subtree_end: 4, additive: false, kind: Layers(base: 0, layers: [(node: 1, mode: Override, mask: None, weight: Const(1.0)), (node: 2, mode: Additive, mask: Some(0), weight: Const(0.5))])),
    (name: "machine", subtree_end: 5, additive: false, kind: StateMachine((states: [(name: "s", node: 0)], initial: 0, transitions: [
      (from: None, to: 0, blend: Inertialize(0.1), interruptible: true, at: None, when: [IsTrue(Param(1, 0)), IsFalse(Param(1, 0)), Greater(Param(0, 0), 1.0), Less(Param(0, 0), 2.0), Trigger(3)]),
      (from: Some(0), to: 0, blend: Crossfade(0.2), interruptible: false, at: Some(0.25), when: [Event(0), PhaseAtLeast(0.5), PhaseNear(0.0, 0.1), WayFits(node: 0, share: 0.3), TimeLeft(0.25), Finished, StateTime(1.0)]),
      (from: Some(0), to: 0, blend: Join(0), interruptible: true, at: None, when: []),
      (from: Some(0), to: 0, blend: Cut, interruptible: true, at: None, when: [])]))),
    (name: "rate", subtree_end: 6, additive: false, kind: RateScale(input: 0, rate: Const(1.5))),
    (name: "mirror", subtree_end: 7, additive: false, kind: Mirror(input: 0, weight: Const(1.0))),
    (name: "pose", subtree_end: 8, additive: false, kind: PoseInput(slot: 0)),
    (name: "slot", subtree_end: 9, additive: false, kind: Slot(slot: 0, input: 0, mask: Some(0))),
  ],
  root: 3, sync_groups: ["feet"], joins: [("stand", (time: 0.3, settle: true))], events: ["e"], clip_events: [[0]],
  curves: ["c"], clip_curves: [[(0, 0)]], pose_inputs: ["p"], ik_targets: ["i"], warp_targets: ["w"],
  warp_windows: [[
    (start: 0.1, end: 0.9, target: 0, mode: Scale, rotation: Facing, vertical: true, rot_time: 0.5, max_dist: 1.0, max_turn: 2.0, ease: 0.25, point: (1.0, 2.0, 3.0)),
    (start: 0.1, end: 0.9, target: 0, mode: Skew, rotation: None, vertical: false, rot_time: 0.5, max_dist: 1.0, max_turn: 2.0, ease: 0.25, point: (1.0, 2.0, 3.0)),
  ]],
  legs: [(name: "l", joints: [0, 1], solver: TwoBoneAnkle, girdle: 0, pole: Some((0.0, 0.0, 1.0)), support: true, contact: Some(0), roll: Some(0), toe: Some((1, 0, 0.125)), sole: 0.0625)],
  ops: [
    (max_lod: 1, op: SpeedMatch(min: 0.5, max: 1.5, rate_share: 0.25, gate: Some(0))),
    (max_lod: 1, op: StrideWarp(pelvis: 0, legs: [0], girdles: [(joint: 0, spine: [1], legs: [0])], min: 0.5, max: 1.5, grade: (up: 0.1, down: 0.2), pelvis_halflife: 0.1, hold: 0.2, max_drop: 0.3, blend_halflife: 0.4, gate: Some(0))),
    (max_lod: 1, op: BodySway(pelvis: 0, legs: [0], lean: Some((forward: 0.1, back: 0.2, side: 0.3, max: 0.4, pivot: 0.5, accel_halflife: 0.6, halflife: 0.7, by_speed: [(1.0, 0.5)])), counter: [(1, 0.5)], land: 0.1, pelvis_halflife: 0.2, hold: 0.3, max_drop: 0.4, blend_halflife: 0.5, gate: Some(0))),
    (max_lod: 1, op: OrientationWarp(pelvis: 0, spine: [(1, 0.5)], max_angle: 1.0, halflife: 0.1)),
    (max_lod: 1, op: FootPlacement(legs: [0], girdles: [(joint: 0, spine: [1], legs: [0])], max_foot_angle: 0.5, release: 0.1, pelvis_halflife: 0.2, body: Fit, keep_length: 0.3, stretch: 0.4, land: 0.5, rise_halflife: 0.6, roll: 0.7,
      guards: (max_step: 0.1, max_drop: 0.2, max_rise: 0.3, unplant: 0.4, unplant_angle: 0.5, extension: 0.6, plant_speed: 0.7, heel_rise: 0.8, toe_rise: 0.9, lift: 1.0, hold: 1.1, hold_angle: 1.2, max_speed: 1.3, blend_halflife: 1.4, foot_halflife: 1.5), gate: Some(0))),
    (max_lod: 1, op: LookAt(chain: [(1, 0.5, 0.25)], forward: (0.0, 0.0, 1.0), total_limit: 1.0, halflife: 0.1, release: 0.2, rejoin: 0.3)),
    (max_lod: 1, op: SpineBend(spine: [(1, 0.5)], gain: 1.0, max_angle: 0.5, halflife: 0.1)),
    (max_lod: 1, op: Lean(joints: [(0, 0.5)], counter: [(1, 0.5)], gain: 1.0, max_angle: 0.5, grade: (up: 0.1, down: 0.2, max: 0.3, fade_from: 0.4, fade_to: 0.5, rise_from: 0.6, rise_to: 0.7), halflife: 0.1, gate: Some(0))),
    (max_lod: 1, op: LimbIk(limb: (name: "a", joints: [0, 1], solver: TwoBone, girdle: 0, pole: None, support: false, contact: None, roll: None, toe: None, sole: 0.0), target: 0, weight: Const(1.0), rotation: true)),
    (max_lod: 1, op: FullBodyIk(body: (
        joints: [(joint: 0, parent: 1, children: [1], primary: 1, role: Spine, compliance: 0.1, limit: 0.2, inv_mass: 0.3, hinge: Some((prev: 0, next: 1, pole: Some((1, (0.0, 0.0, 1.0))))))],
        settings: (root_compliance: 1.0, reach: 0.5), lookup: [0, 1], limbs: [(joints: [0, 1], solver: Fabrik, pole: Some((1, (0.0, 0.0, 1.0))))], limb_of: [0], active: [0]),
      effectors: [(joint: 1, target: 0, weight: Const(1.0), pull: 0.5, rotation: true)], pins: [0], iterations: 4)),
    (max_lod: 1, op: ChainIk(joints: [0, 1], solver: Ccd, target: 0, weight: Const(1.0))),
    (max_lod: 1, op: HitReact((joints: [(1, 0.5)], depth: 2, falloff: 0.5, gain: 1.0, max_angle: 0.25, halflife: 0.1))),
    (max_lod: 1, op: SpringBones((chains: [[0, 1]], frequency: 2.0, damping: 0.5, gravity: 9.5, inertia: 0.25, max_angle: 1.0))),
    (max_lod: 1, op: AimPitch(joints: [(0, 0.5)], counter: [(1, 0.5)])),
  ],
  mirror: Some((axis: X, pairs: [1, 0], corrections: [(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0)])),
  slots: [(name: "upper", group: 0)], slot_groups: ["full"], slot_clips: [("a", 0)],
  styles: (table_digest: 9, classes: [(name: "brisk", remap: [0], at: [(0, 0, 1.5)])]),
)"#;

/// A number per variant: a new one does not compile here until it has its own, and then the fixture lacks it.
fn node(k: &NodeKind) -> usize {
    match k {
        NodeKind::Player(_) => 0,
        NodeKind::Blend { .. } => 1,
        NodeKind::Additive { .. } => 2,
        NodeKind::Layers { .. } => 3,
        NodeKind::StateMachine(_) => 4,
        NodeKind::RateScale { .. } => 5,
        NodeKind::Mirror { .. } => 6,
        NodeKind::PoseInput { .. } => 7,
        NodeKind::Slot { .. } => 8,
    }
}

fn op(o: &Op) -> usize {
    match o {
        Op::SpeedMatch { .. } => 0,
        Op::StrideWarp { .. } => 1,
        Op::BodySway { .. } => 2,
        Op::OrientationWarp { .. } => 3,
        Op::FootPlacement { .. } => 4,
        Op::LookAt { .. } => 5,
        Op::SpineBend { .. } => 6,
        Op::Lean { .. } => 7,
        Op::LimbIk { .. } => 8,
        Op::FullBodyIk { .. } => 9,
        Op::ChainIk { .. } => 10,
        Op::HitReact(_) => 11,
        Op::SpringBones(_) => 12,
        Op::AimPitch { .. } => 13,
    }
}

fn condition(c: &Condition) -> usize {
    match c {
        Condition::IsTrue(_) => 0,
        Condition::IsFalse(_) => 1,
        Condition::Greater(..) => 2,
        Condition::Less(..) => 3,
        Condition::Trigger(_) => 4,
        Condition::Event(_) => 5,
        Condition::PhaseAtLeast(_) => 6,
        Condition::PhaseNear(..) => 7,
        Condition::WayFits { .. } => 8,
        Condition::TimeLeft(_) => 9,
        Condition::Finished => 10,
        Condition::StateTime(_) => 11,
    }
}

fn blend(b: Blend) -> usize {
    match b {
        Blend::Inertialize(_) => 0,
        Blend::Crossfade(_) => 1,
        Blend::Join(_) => 2,
        Blend::Cut => 3,
    }
}

#[test]
fn a_changed_format_has_a_new_number() {
    let g: CompiledGraph = ron::from_str(EVERYTHING).unwrap_or_else(|e| panic!("{RAISE} ({e})"));
    assert!(g.nodes.iter().map(|n| node(&n.kind)).eq(0..9), "the fixture has every node, in the order of the enum");
    assert!(g.ops.iter().map(|o| op(&o.op)).eq(0..14), "and every op");
    let NodeKind::StateMachine(m) = &g.nodes[4].kind else { panic!("the machine") };
    assert!(m.transitions.iter().flat_map(|t| &t.when).map(condition).eq(0..12), "and every condition");
    assert!(m.transitions.iter().map(|t| blend(t.blend)).eq(0..4), "and every blend");
    let digest = Digest::of(&g.to_bytes()[8..]).hex();
    assert_eq!((GRAPH_FORMAT, &digest[..16]), PINNED, "{RAISE}");
}
