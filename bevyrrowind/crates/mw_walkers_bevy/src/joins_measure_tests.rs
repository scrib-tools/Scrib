//! BG-257, what steps where one animation joins the next: over this build's humanoid and clips, every inertialized switch of a
//! scenario (a turn in place, the cup and chair round), and how the drawn joints move around it, at each stage of the pose:
//! the clips alone, with the inertialization's offset, and drawn (with foot placement and the other ops). Positions are the
//! world's, so the root's own step shows too. Prints only; skips without an install or the clip library.
#![allow(clippy::cast_precision_loss)]

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::{Affine3A, Vec3};
use mw_graphs::names::{LOCOMOTION, ik, params, slots};
use sf_ai::{DirectiveKind, DirectiveSource};
use sf_ai_bevy::slots::SLOTS_POSE_BLEND_S;
use sf_anim::{LocalPose, ModelPose, Skeleton, local_to_model};
use sf_anim_bevy::{AnimAsset, Animator};
use sf_anim_graph::MontageClip;
use sf_controller_bevy::{ControllerSettings, LocomotionIntent, Mover};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::USE_CLIP_BLEND_S;
use sf_physics_bevy::Physics;
use sf_records::RecordId;

use super::activity_tests::{NPC, ROUND, SHIPPED, doing, push_from, results, tavern_laid, until};
use super::drive_tests::nav_ws;
use super::held_real_tests::SKELETON;
use super::lead_in_tests::chair_at;
use super::turn_clips_real_tests::{Rig, turning_body};

const DT: f32 = 1.0 / 60.0;
/// Frames looked at before and after a switch.
const BEFORE: usize = 12;
const AFTER: usize = 36;
/// An acceleration the ops add that counts as a step, m/s2 (5 cm/s more from one frame to the next is 3).
const OP_STEP: f32 = 60.0;
const STAGES: [&str; 3] = ["clips", "blended", "drawn"];
const JOINTS: [&str; 10] = [
    "Bip01 Pelvis",
    "Bip01 Spine2",
    "Bip01 Head",
    "Bip01 L Hand",
    "Bip01 R Hand",
    "Bip01 L Forearm",
    "Bip01 R Forearm",
    "Bip01 L Calf",
    "Bip01 L Foot",
    "Bip01 R Foot",
];

const LEFT_KNEE: usize = 7;
const LEFT_FOOT: usize = 8;
const RIGHT_FOOT: usize = 9;
/// A foot this little above its lowest in a join stands on the floor, m.
const DOWN: f32 = 0.01;

struct Frame {
    /// Per stage, per [`JOINTS`] entry: world position.
    at: [Vec<Vec3>; 3],
    /// Per stage, every joint's local pose.
    local: [LocalPose; 3],
    switched: Option<f32>,
    plays: String,
    /// Facing and its goal (degrees), the turn fed and the speed; what the ops were fed: hand and trunk IK weights, hand targets, foot locks let go.
    ops: String,
}

#[derive(Default)]
struct Trace(Vec<Frame>);

/// What the graph plays: the whole body's montage, the upper body's, else the movement state.
fn plays(a: &Animator) -> String {
    let g = &a.asset.graph;
    let montage = |slot: &str| match a.instance.montage_clip(g.slot(slot)?)? {
        MontageClip::Bound(c) => Some(g.slot_clips.iter().find(|s| s.1 == *c).map_or_else(|| g.clips[usize::from(*c)].reference.clone(), |s| s.0.clone())),
        MontageClip::Late(_) => Some("a late clip".to_owned()),
    };
    let node = g.node(LOCOMOTION).expect("the machine");
    let state = || a.instance.current_state(node).map_or_else(String::new, |s| g.state_names(node)[s].to_owned());
    montage(slots::FULL).or_else(|| montage(slots::UPPER).map(|m| format!("{m}+{}", state()))).unwrap_or_else(state)
}

impl Trace {
    fn sample(&mut self, app: &App, walker: Entity) {
        let m = app.world().get::<Mover>(walker).expect("a mover");
        let a = app.world().get::<Animator>(m.animator.expect("drawn")).expect("an animator");
        let Some((clips, blended)) = a.instance.stages() else { return };
        let (frame, skeleton) = (m.drawn_frame(), &a.asset.skeleton);
        let local = [clips, blended.clone(), a.output.pose.clone()];
        let at = local.each_ref().map(|pose| {
            let mut model = ModelPose::new(pose.len());
            local_to_model(skeleton, pose, &mut model, &Affine3A::IDENTITY);
            let world = |j: usize| WorldPos::ORIGIN.delta_f32(frame.to_world(model.translation(j) * m.body_scale));
            JOINTS.iter().map(|n| world(skeleton.find(n).expect(n))).collect()
        });
        let g = &a.asset.graph;
        let param = |n: &str| g.param(n).map_or(0.0, |p| a.instance.params.get(p)[0]);
        let target = |n: &str| g.ik_target(n).and_then(|k| a.drive.ik_targets.get(k).copied().flatten()).map_or_else(|| "-".to_owned(), |t| format!("{:.2}", t.position));
        let f = &a.output.feet;
        let ops = format!(
            "yaw {:.1} goal {:.1} turn {:.2} speed {:.2}, hands L {:.2} R {:.2}, trunk L {:.2} R {:.2}, targets L {} R {}, feet w {:.2} unplanted {} drift {:.2}",
            Mover::yaw_of(m.drawn().rotation).to_degrees(),
            m.loco.motion.facing_goal.to_degrees(),
            param(params::TURN),
            m.measured.length(),
            param(params::HAND_IK_L),
            param(params::HAND_IK_R),
            param(params::HAND_BODY_L),
            param(params::HAND_BODY_R),
            target(ik::HAND_L),
            target(ik::HAND_R),
            f.weight_max,
            f.unplanted,
            f.drift_max
        );
        self.0.push(Frame { at, local, switched: a.instance.switched(), plays: plays(a), ops });
    }

    /// The time of the first join from what `from` names to what `to` names.
    fn join(&self, from: &str, to: &str) -> f32 {
        let at = (1..self.0.len()).find(|f| self.0[*f].switched.is_some() && self.0[f - 1].plays.contains(from) && self.0[*f].plays.contains(to));
        at.and_then(|f| self.0[f].switched).unwrap_or_else(|| panic!("no join {from} -> {to}"))
    }

    /// Speed of joint `j` over the frame that ends at `f`, m/s.
    fn vel(&self, s: usize, j: usize, f: usize) -> Vec3 {
        (self.0[f].at[s][j] - self.0[f - 1].at[s][j]) / DT
    }

    fn acc(&self, s: usize, j: usize, f: usize) -> f32 {
        (self.vel(s, j, f + 1) - self.vel(s, j, f)).length() / DT
    }

    /// The largest over `range` of `of(joint, frame)`: (value, joint, frame).
    fn top(range: std::ops::Range<usize>, of: impl Fn(usize, usize) -> f32) -> (f32, usize, usize) {
        range.flat_map(|f| (0..JOINTS.len()).map(move |j| (j, f))).map(|(j, f)| (of(j, f), j, f)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0, 0))
    }

    /// How far foot `j` goes over the floor while it stands on it, drawn, over the frames `range`, m.
    fn slid(&self, j: usize, range: std::ops::Range<usize>) -> f32 {
        let at = |f: usize| self.0[f].at[2][j];
        let floor = range.clone().map(|f| at(f).y).fold(f32::INFINITY, f32::min) + DOWN;
        range.filter(|f| at(*f).y < floor && at(f - 1).y < floor).map(|f| (at(f) - at(f - 1)).with_y(0.0).length()).sum()
    }

    fn report(&self, what: &str) {
        let n = self.0.len();
        for f in (BEFORE + 2..n.saturating_sub(AFTER + 2)).filter(|f| self.0[*f].switched.is_some()) {
            let dur = self.0[f].switched.expect("filtered");
            // The pose the clips jump by: joints in the world, and each joint's own rotation.
            let (gap, gj, _) = Self::top(f..f + 1, |j, f| self.0[f].at[0][j].distance(self.0[f - 1].at[1][j]));
            let (a, b) = (&self.0[f - 1].local[1], &self.0[f].local[0]);
            let turned = (0..a.len()).map(|j| a.get(j).rotation.angle_between(b.get(j).rotation)).fold(0.0f32, f32::max);
            let next = (f + 1..f + AFTER).find(|g| self.0[*g].switched.is_some()).unwrap_or(f + AFTER);
            println!("measurement: {what} {:6.2} s {} -> {} blend {dur:.2} s: clips {:.1} cm apart at {}, {:.0} deg", f as f32 * DT, self.0[f - 1].plays, self.0[f].plays, gap * 100.0, JOINTS[gj], turned.to_degrees());
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let over = f..next.min(f + (dur / DT) as usize + 1);
            println!("measurement:    feet slide L {:.1} R {:.1} cm in {} frames", self.slid(LEFT_FOOT, over.clone()) * 100.0, self.slid(RIGHT_FOOT, over.clone()) * 100.0, over.len());
            for (s, stage) in STAGES.iter().enumerate() {
                let (before, _, _) = Self::top(f - BEFORE..f, |j, f| self.vel(s, j, f).length());
                let (peak, pj, pf) = Self::top(f..next, |j, f| self.vel(s, j, f).length());
                let (calm, _, _) = Self::top(f - BEFORE..f - 1, |j, f| self.acc(s, j, f));
                let (acc, aj, af) = Self::top(f - 1..next, |j, f| self.acc(s, j, f));
                println!(
                    "measurement:    {stage:8} speed {:4.0} -> {:4.0} cm/s ({} +{}), accel {calm:5.1} -> {acc:6.1} m/s2 ({} +{})",
                    before * 100.0,
                    peak * 100.0,
                    JOINTS[pj],
                    pf - f,
                    JOINTS[aj],
                    (af + 1).saturating_sub(f)
                );
            }
        }
    }

    /// The frames a drawn joint jerks at and the blended pose does not: the ops' own steps.
    fn op_steps(&self, what: &str) {
        for f in 2..self.0.len().saturating_sub(1) {
            let (acc, j, _) = Self::top(f..f + 1, |j, f| self.acc(2, j, f) - self.acc(1, j, f));
            if acc > OP_STEP {
                let moved = |s: usize| self.vel(s, j, f + 1).length() * DT * 100.0;
                println!("measurement: {what} {:6.2} s {} {}: {:.1} cm this frame, {:.1} without the ops; {}", (f + 1) as f32 * DT, self.0[f + 1].plays, JOINTS[j], moved(2), moved(1), self.0[f + 1].ops);
            }
        }
    }

    /// Speed of each joint per frame around frame `f`, drawn and blended.
    fn table(&self, f: usize, joints: &[usize]) {
        for g in f - 6..(f + 30).min(self.0.len() - 1) {
            let cell = |s: usize| joints.iter().map(|j| format!("{:5.1}", self.vel(s, *j, g).length() * 100.0)).collect::<Vec<_>>().join(" ");
            #[allow(clippy::cast_possible_wrap)]
            let at = g as isize - f as isize;
            println!("measurement: {at:+3} blended {} | drawn {} {:.2}", cell(1), cell(2), self.0[g].at[2][LEFT_KNEE] - self.0[g].at[2][LEFT_FOOT]);
        }
    }

    /// Each leg per frame around frame `f`, at each stage: how far it is stretched (1: straight), which way its knee points
    /// (degrees about the leg's line, 0 the body's front, 180 a knee bent backwards) and the ankle in the body's space, cm.
    fn legs(&self, skeleton: &Skeleton, f: usize) {
        for side in ["L", "R"] {
            let joints = ["Thigh", "Calf", "Foot"].map(|n| skeleton.find(&format!("Bip01 {side} {n}")).expect("a leg"));
            for (g, frame) in self.0.iter().enumerate().take(f + 24).skip(f.saturating_sub(12)) {
                let stages = frame.local.each_ref().map(|pose| {
                    let mut m = ModelPose::new(pose.len());
                    local_to_model(skeleton, pose, &mut m, &Affine3A::IDENTITY);
                    let [hip, knee, ankle] = joints.map(|j| m.translation(j));
                    let line = (ankle - hip).normalize();
                    let front = line.cross(Vec3::X).normalize() * -line.y.signum();
                    let stretch = hip.distance(ankle) / (hip.distance(knee) + knee.distance(ankle));
                    let off = knee - hip;
                    format!("{stretch:.3} {:4.0} deg {:.0}", off.dot(line.cross(front)).atan2(off.dot(front)).to_degrees(), ankle * 100.0)
                });
                println!("measurement: {side} {:.2} s {}: {}; {}", g as f32 * DT, frame.plays, stages.join(" | "), frame.ops);
            }
        }
    }
}

fn turn(asset: &Arc<AnimAsset>, deg: f32) -> Trace {
    let mut r = Rig::new(asset, true);
    r.intent(LocomotionIntent { desired_facing: Some(deg.to_radians()), ..LocomotionIntent::IDLE });
    let mut t = Trace::default();
    for _ in 0..260 {
        r.app.update();
        t.sample(&r.app, r.walker);
    }
    t
}

#[test]
#[ignore = "measurement: BG-257 what steps where a turn in place joins the idle"]
fn measure_turn_joins() {
    let Some(asset) = turning_body(SKELETON) else { return };
    for deg in [90.0f32, -90.0, 178.0, -178.0, 120.0] {
        let t = turn(&asset, deg);
        t.report(&format!("turn {deg:+}"));
        if let Some(f) = (1..t.0.len()).rev().find(|f| t.0[*f].switched.is_some()).filter(|_| deg > 0.0 && deg < 100.0) {
            println!("measurement: cm/s per frame: {JOINTS:?}");
            t.table(f, &(0..JOINTS.len()).collect::<Vec<_>>());
        }
    }
}

/// Scene `level-turns`: every angle its people turn by, both ways, on both bodies; a line per join of what the eye gets: how
/// fast the body was as the clip ended, how far the idle is, where, and the top speed and the length of the way there.
#[test]
#[ignore = "measurement: BG-257 the joins with the idle of every turn in level-turns"]
fn measure_scene_turn_joins() {
    for skeleton in [SKELETON, "meshes/base_anim_female.nif"] {
        let Some(asset) = turning_body(skeleton) else { return };
        for deg in [90.0f32, -90.0, 175.0, -175.0, 120.0, -120.0, 140.0, -140.0, 70.0, -70.0] {
            let t = turn(&asset, deg);
            println!("measurement: {skeleton} {deg:+}");
            for f in (BEFORE + 2..t.0.len().saturating_sub(AFTER + 14)).filter(|f| t.0[*f].switched.is_some()) {
                let dur = t.0[f].switched.expect("filtered");
                let (gap, j, _) = Trace::top(f..f + 1, |j, f| t.0[f].at[0][j].distance(t.0[f - 1].at[1][j]));
                let (before, _, _) = Trace::top(f - 6..f, |j, f| t.vel(2, j, f).length());
                let still = (f - 6..f + AFTER).filter(|g| (0..JOINTS.len()).all(|j| t.vel(2, j, *g).length() < 0.06)).count();
                let (peak, pj, pf) = Trace::top(f + 1..f + AFTER + 12, |j, f| t.vel(2, j, f).length());
                let (acc, aj, af) = Trace::top(f - 1..f + AFTER + 12, |j, f| t.acc(2, j, f));
                let part = |j: usize| t.0[f].at[0][j] - t.0[f - 1].at[1][j];
                let cm = |v: Vec3| format!("{:.1}/{:.1}/{:.1}", v.x * 100.0, v.y * 100.0, v.z * 100.0);
                println!(
                    "measurement:    {} -> {} at {:.2} s, {dur:.2} s: {:.1} cm ({}), pelvis {}, head {}, feet {} {}; {:.0} cm/s before, {still} frames still, then {:.0} cm/s ({} +{}), accel {acc:.1} ({} +{})",
                    t.0[f - 1].plays, t.0[f].plays, f as f32 * DT, gap * 100.0, JOINTS[j], cm(part(0)), cm(part(2)), cm(part(LEFT_FOOT)), cm(part(RIGHT_FOOT)), before * 100.0, peak * 100.0, JOINTS[pj], pf - f, JOINTS[aj], (af + 1).saturating_sub(f)
                );
            }
        }
    }
}

/// The cup and chair round of a body of `asset`, with `records` (a record file) over the base mod's: its frames, and when it
/// was asked what.
fn round(asset: Arc<AnimAsset>, records: &str) -> (Trace, Vec<(usize, String)>) {
    round_of(ROUND, asset, records)
}

/// [`round`] of the activity `id`.
fn round_of(id: &str, asset: Arc<AnimAsset>, records: &str) -> (Trace, Vec<(usize, String)>) {
    let (mut app, chair, npc, _) = tavern_laid(records, asset, Vec3::new(-0.5, 0.0, 1.5), id == SHIPPED);
    // The harness's chair is sunk to its middle: its back would be 0.42 m high.
    let at = chair_at(&app, chair);
    app.world_mut().resource_mut::<Physics>().world_mut(&nav_ws()).expect("the room").set_pose(chair, WorldTransform { pos: at.pos.offset(Vec3::Y * 0.5), ..at });
    app.world_mut().resource_mut::<ControllerSettings>().params = crate::walkers::anim_params();
    until(&mut app, 2, |_| false);
    push_from(&mut app, NPC, DirectiveKind::Custom(RecordId::new(id)), DirectiveSource::Schedule);
    let (mut t, mut asks) = (Trace::default(), Vec::new());
    until(&mut app, 120, |app| {
        t.sample(app, npc);
        if let Some(d) = doing(app, npc).filter(|d| asks.last().is_none_or(|(_, l)| l != d)) {
            asks.push((t.0.len(), d));
        }
        !results(app).is_empty()
    });
    for _ in 0..60 {
        app.update();
        t.sample(&app, npc);
    }
    (t, asks)
}

#[test]
#[ignore = "measurement: BG-257 what steps at every join of the cup and chair round"]
fn measure_round_joins() {
    let Some(asset) = turning_body(SKELETON) else { return };
    // `JOINS_RECORDS=<file text>`: records over the base mod's, e.g. another `settle`.
    let (t, asks) = round(Arc::clone(&asset), &std::env::var("JOINS_RECORDS").unwrap_or_default());
    for (f, a) in asks {
        println!("measurement: {:6.2} s asks {a}", f as f32 * DT);
    }
    t.report("round");
    t.op_steps("round");
    // `JOINS_AT=<s>`: the frames around that time.
    if let Some(at) = std::env::var("JOINS_AT").ok().and_then(|v| v.parse::<f32>().ok()) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let f = (at / DT) as usize;
        t.table(f, &(0..JOINTS.len()).collect::<Vec<_>>());
        t.legs(&asset.skeleton, f);
    }
}

/// Whether a use and a seat settle is their records': a mod's patch of one field changes that join and no other.
/// The pick-up's clip plays in the standing round; the seat's joins come from the shipped seated one (whose take, from
/// the seat, is a stand-in with no clip).
#[test]
fn a_mods_patch_changes_how_a_use_and_a_seat_join() {
    let Some(asset) = turning_body(SKELETON) else { return };
    let (blend, pose) = (USE_CLIP_BLEND_S.default_value(), SLOTS_POSE_BLEND_S.default_value());
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    let (standing, seated) = (round(Arc::clone(&asset), "").0, round_of(SHIPPED, Arc::clone(&asset), "").0);
    assert!(standing.join("use.pick_up", "idle") > blend + 0.1, "{}", standing.join("use.pick_up", "idle"));
    // Settled: longer than on time. Since LF-2 C2b the exit starts right after the base's settle-out (a stand-in whose
    // hands reach the seat), and the join measured 0.297 s against 0.25 s on time (above 0.30 s before; cause not traced).
    assert!(seated.join(".loop", ".exit") > pose + 0.02, "{}", seated.join(".loop", ".exit"));
    let patch = r#"[patch(kind: "sf.interact.use", id: "tankard.pick_up", set: { "settle.leave": false }),
        patch(kind: "sf.interact.clip_family", id: "seat", set: { "settle.exit": false })]"#;
    let (patched_standing, patched) = (round(Arc::clone(&asset), patch).0, round_of(SHIPPED, Arc::clone(&asset), patch).0);
    let got = (patched_standing.join("use.pick_up", "idle"), patched.join(".loop", ".exit"));
    assert!(near(got.0, blend) && near(got.1, pose), "{got:?}, not {blend} and {pose}");
    assert!(near(patched.join(".enter", ".loop"), seated.join(".enter", ".loop")), "not patched");

    // A seat left without a clip: the body is moved over the blend, so the pose is on time whatever the record says.
    let mut graph = Arc::clone(&asset.graph);
    Arc::make_mut(&mut graph).slot_clips.retain(|(n, _)| !n.contains(".exit"));
    let bare = Arc::new(AnimAsset::new(asset.skeleton.clone(), graph, asset.clips.clone()).expect("an asset"));
    let t = round_of(SHIPPED, bare, "").0;
    assert!(near(t.join(".loop", ""), pose), "{}", t.join(".loop", ""));
}

/// How near the idle gets to each turn's end pose at any phase of its loop, against its first frame, where it is entered.
#[test]
#[ignore = "measurement: BG-257 what an entry phase nearest the turn's end would save"]
fn measure_idle_entry() {
    let Some(asset) = turning_body(SKELETON) else { return };
    let g = &asset.graph;
    let clip = |name: &str| g.clips.iter().position(|c| c.reference.contains(name)).map(|i| asset.clips[i].clone());
    println!("measurement: {:?}", g.clips.iter().map(|c| &c.reference).filter(|r| r.contains("stand") || r.contains("turn")).collect::<Vec<_>>());
    let model = |pose: &LocalPose| {
        let mut m = ModelPose::new(pose.len());
        local_to_model(&asset.skeleton, pose, &mut m, &Affine3A::IDENTITY);
        JOINTS.map(|n| m.translation(asset.skeleton.find(n).expect(n)))
    };
    let Some(idle) = clip("stand-idle").or_else(|| clip("stand.idle")).or_else(|| clip("stand")) else { return };
    let at = |t: f32| {
        let mut p = LocalPose::rest(&asset.skeleton);
        idle.sample(t, &mut p, None);
        model(&p)
    };
    let gap = |a: &[Vec3; 10], b: &[Vec3; 10]| a.iter().zip(b).map(|(a, b)| a.distance(*b)).fold(0.0f32, f32::max) * 100.0;
    for deg in [90.0f32, -90.0, 178.0, -178.0] {
        let t = turn(&asset, deg);
        let Some(f) = (1..t.0.len()).rev().find(|f| t.0[*f].switched.is_some()) else { continue };
        let end = model(&t.0[f - 1].local[1]);
        let best = (0..100u8).map(|k| f32::from(k) * 0.01 * idle.duration).map(|s| (gap(&at(s), &end), s)).min_by(|a, b| a.0.total_cmp(&b.0)).expect("samples");
        println!("measurement: turn {deg:+}: {:.1} cm from the idle's start, at best {:.1} cm at {:.2} of {:.2} s", gap(&at(0.0), &end), best.0, best.1, idle.duration);
    }
}
