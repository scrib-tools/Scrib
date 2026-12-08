//! Pose match tests (`pose_match.rs`): the fixture biped steps, and starts and ends in the pose of made-up clips it joins; its
//! planted feet stay where they stand; a take too far from them, or with nothing to hide the way in, is refused; with no clip to
//! join nothing changes; and the bake does it, whichever product the name is on a body.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::sync::{Arc, RwLock};

use glam::{Quat, Vec3};
use sf_bake::{BakeError, Baker, Digest, Input, Inputs, ProductKey, Store};

use crate::fixtures::biped;
use crate::foot_lock_tests::{ANKLE, Root, clip, feet_of, still_root};
use crate::steps::{self, AnimBake, AnimImporters, AnimRules, ClipSpec, REJECTED};
use crate::*;

// tunables: const (test fixture)
const LIMITS: PoseLimits = PoseLimits { max_gap_m: 0.15, max_left_m: 0.01, max_slide_m: 0.005, max_residual_m: 0.01, share: 0.25, max_share: 0.6 };
const STAND: [Vec3; 2] = [Vec3::new(0.1, ANKLE, 0.0), Vec3::new(-0.1, ANKLE, 0.0)];

fn profile() -> RigProfile {
    detect_profile(&biped(), &RigHints::default()).unwrap()
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Turns a quarter on the spot over 2 s.
fn quarter(t: f32) -> (Vec3, f32) {
    (Vec3::ZERO, FRAC_PI_2 * smooth((t - 0.2) / 1.6))
}

/// 2 s of a body under `root` whose left foot steps at 0.5 s and right foot at 1.1 s, from under it to under it.
fn steps_of(root: Root) -> FrameClip {
    clip(2.0, false, root, move |side, t| {
        let from = [0.5, 1.1][side];
        let w = smooth((t - from) / 0.4);
        let turned = Quat::from_rotation_y(root(2.0).1) * STAND[side];
        STAND[side].lerp(turned, w) + Vec3::Y * (0.12 * (w * (1.0 - w) * 4.0))
    })
}

/// The pose of a body that stands `by` off the fixture's, its trunk and head leaning.
fn stance(by: Vec3) -> Vec<Trs> {
    let s = biped();
    let mut pose = clip(0.1, false, still_root, |side, _| STAND[side]).frames[..s.len()].to_vec();
    pose[s.find("hips").unwrap()].translation += by;
    pose[s.find("chest").unwrap()].rotation = Quat::from_rotation_x(0.08);
    pose
}

fn frame(c: &FrameClip, f: usize) -> &[Trs] {
    let n = biped().len();
    &c.frames[f * n..(f + 1) * n]
}

fn run(c: &mut FrameClip, rule: &PoseMatch, poses: &MatchPoses) -> PoseMatchStats {
    match_frame_clip(&biped(), &profile(), c, rule, poses, &FootLock::default()).unwrap()
}

/// How far foot `side` goes over the ground while it stands, over the frames `range`.
fn slide(c: &FrameClip, side: usize, range: std::ops::Range<usize>) -> f32 {
    let feet = feet_of(c);
    range.map(|f| (feet[f + 1][side] - feet[f][side]).with_y(0.0).length()).sum()
}

#[test]
fn a_clip_starts_and_ends_in_the_poses_it_joins_and_no_planted_foot_slides() {
    let s = biped();
    for root in [still_root as Root, quarter] {
        let before = steps_of(root);
        let mut c = before.clone();
        let poses = MatchPoses { start: Some(stance(Vec3::new(0.01, 0.0, -0.02))), end: Some(stance(Vec3::new(-0.05, 0.0, 0.03))) };
        let stats = run(&mut c, &PoseMatch { start: Some("perch".into()), end: Some("nest".into()), limits: PoseLimits { max_share: 10.0, ..LIMITS } }, &poses);
        let last = c.frame_count - 1;
        let (start, end) = (stats.start.unwrap(), stats.end.unwrap());
        assert!(start.0 > 0.02 && end.0 > 0.055, "{stats}");
        assert!(start.1 < 2e-3 && end.1 < 2e-3, "{stats}");
        assert!(pose_gap(&s, &profile(), frame(&c, 0), poses.start.as_ref().unwrap()) < 2e-3);
        assert!(pose_gap(&s, &profile(), frame(&c, last), poses.end.as_ref().unwrap()) < 2e-3);
        // Stances at 30 Hz: the left foot's step is frames 15-27, the right one's 33-45.
        for (side, stands) in [(0, [0..14, 29..last]), (1, [0..32, 47..last])] {
            for range in stands {
                assert!(slide(&c, side, range.clone()) < slide(&before, side, range.clone()) + 1e-3, "foot {side} slides over {range:?}");
            }
        }
        assert_eq!(c.root_motion, before.root_motion, "the root track stays");
        assert!(stats.max_residual_m < 1e-3 && stats.max_slide_m == 0.0, "{stats}");
    }
}

#[test]
fn the_body_is_moved_while_it_moves_and_not_while_it_rests() {
    // Rests for a second, then a turn, then a second of rest: the correction is all in the turn.
    let root: Root = |t| (Vec3::ZERO, FRAC_PI_2 * smooth(t - 1.0));
    let feet = |side: usize, t: f32| {
        let w = smooth((t - [1.1, 1.5][side]) / 0.35);
        STAND[side].lerp(Quat::from_rotation_y(FRAC_PI_2) * STAND[side], w) + Vec3::Y * (0.12 * (w * (1.0 - w) * 4.0))
    };
    let mut c = clip(3.0, false, root, feet);
    let hips = biped().find("hips").unwrap();
    let poses = MatchPoses { start: None, end: Some(stance(Vec3::new(0.03, 0.0, 0.0))) };
    run(&mut c, &PoseMatch { start: None, end: Some("nest".into()), limits: LIMITS }, &poses);
    let at = |f: usize| frame(&c, f)[hips].translation;
    assert!(at(0).distance(at(28)) < 1e-3, "the rest before: {}", at(0).distance(at(28)));
    assert!(at(62).distance(at(90)) < 1e-3, "the rest after: {}", at(62).distance(at(90)));
    assert!((at(90) - at(0)).length() > 0.029);
}

#[test]
fn a_take_too_far_from_the_clip_it_joins_is_refused() {
    let rule = PoseMatch { start: Some("perch".into()), end: Some("nest".into()), limits: PoseLimits { max_share: 10.0, ..LIMITS } };
    let verdict = |c: &FrameClip, by: Vec3, rule: &PoseMatch| run(&mut c.clone(), rule, &MatchPoses { start: None, end: Some(stance(by)) }).rejection(rule);
    let c = steps_of(quarter);
    assert_eq!(verdict(&c, Vec3::X * 0.05, &rule), None);
    let why = verdict(&c, Vec3::X * 0.2, &rule).expect("refused");
    assert!(why.contains("ends") && why.contains("nest"), "{why}");
    assert_eq!(verdict(&c, Vec3::X * 0.2, &PoseMatch { limits: PoseLimits { max_gap_m: 0.3, max_residual_m: 1.0, ..rule.limits }, ..rule.clone() }), None, "the limit is data");
    // A body that hardly moves has nothing to hide 5 cm in.
    let still = clip(2.0, false, still_root, |side, _| STAND[side]);
    let why = verdict(&still, Vec3::X * 0.05, &PoseMatch { limits: PoseLimits { max_share: 0.6, max_left_m: 1.0, ..rule.limits }, ..rule }).expect("refused");
    assert!(why.contains("moves too little"), "{why}");
}

#[test]
fn a_foot_that_never_steps_slides_no_further_than_allowed() {
    let mut c = clip(2.0, false, still_root, |side, _| STAND[side]);
    let there = clip(0.1, false, still_root, |side, _| STAND[side] + Vec3::X * 0.04).frames[..biped().len()].to_vec();
    let rule = PoseMatch { end: Some("nest".into()), limits: PoseLimits { max_share: f32::INFINITY, ..LIMITS }, start: None };
    let before = feet_of(&c);
    let stats = run(&mut c, &rule, &MatchPoses { start: None, end: Some(there) });
    let after = feet_of(&c);
    for side in 0..2 {
        let slid = after[60][side].distance(after[0][side]) - before[60][side].distance(before[0][side]);
        assert!(slid < rule.limits.max_slide_m + 1e-4, "{slid}");
    }
    let why = stats.rejection(&rule).expect("4 cm of foot can't be closed");
    assert!(why.contains("never steps"), "{why}");
}

#[test]
fn a_clip_that_joins_nothing_is_left_alone() {
    let before = steps_of(quarter);
    let mut c = before.clone();
    let rule = PoseMatch { start: Some("gone".into()), end: None, limits: LIMITS };
    let stats = run(&mut c, &rule, &MatchPoses::default());
    assert_eq!(c, before, "bit for bit");
    assert_eq!(stats, PoseMatchStats::default());
    assert_eq!(stats.rejection(&rule), None);
}

// --- The bake path -------------------------------------------------------------------

/// Two takes of the fixture biped: `sway` (the body leans and comes back) and `still.<cm>` (stands that far to the left).
struct PerchImporter;

impl AnimImporter for PerchImporter {
    fn extensions(&self) -> &[&str] {
        &["perch"]
    }
    fn version(&self) -> u32 {
        1
    }
    fn import(&self, path: &str, bytes: &[u8]) -> Result<AnimSource, ImportError> {
        let s = biped();
        let joints = (0..s.len()).map(|i| SourceJoint { name: s.name(i).to_owned(), parent: s.parent(i), rest: s.rest()[i] }).collect();
        let cm: f32 = std::str::from_utf8(bytes).unwrap().parse().map_err(|_| ImportError { path: path.into(), message: "not a number".into() })?;
        let keys = |v: &dyn Fn(f32) -> Quat| Curve { times: (0..=60u8).map(|f| f32::from(f) / 30.0).collect(), values: (0..=60u8).map(|f| v(f32::from(f) / 30.0)).collect(), interpolation: Interpolation::Linear };
        let (hips, rest) = (s.find("hips").unwrap(), s.rest());
        let there = Curve { times: vec![0.0], values: vec![rest[hips].translation + Vec3::X * cm * 0.01], interpolation: Interpolation::Linear };
        let wave = |joint: &str| SourceTrack { joint: joint.into(), rotation: Some(keys(&|t| Quat::from_rotation_x(1.4 * (FRAC_PI_2 * 2.0 * t).sin()))), ..SourceTrack::default() };
        let of = |name: &str, tracks| SourceClip { name: name.into(), duration: 2.0, tracks, curves: Vec::new(), events: Vec::new(), markers: Vec::new() };
        let stand = SourceTrack { joint: "hips".into(), translation: Some(there), ..SourceTrack::default() };
        Ok(AnimSource { skeleton: Some(joints), clips: vec![of("still", vec![stand]), of("sway", vec![wave("upperarm_l"), wave("upperarm_r"), wave("chest")])], root_motion: Some("root".into()) })
    }
}

#[derive(Default)]
struct Files(RwLock<HashMap<String, Vec<u8>>>);

impl Inputs for Files {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        Ok(self.0.read().unwrap().get(path).map(|b| Digest::of(b)))
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.0.read().unwrap().get(path).cloned().ok_or_else(|| BakeError::MissingInput(Input::File(path.into())))
    }
    fn record_fingerprint(&self, _kind: &str, _id: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

const BODY: &str = "body.perch";

fn product(file: &str, clip: &str) -> ProductKey {
    ProductKey::new(steps::ANIM_RETARGET, steps::retarget_subject(BODY, &steps::anim_subject(file, file, clip)))
}

/// `hop` joins `perch` at both ends; `perch` is the far file's clip where that builds, else the near one's. `lost` joins a
/// name nothing builds for.
struct PerchRules;

impl AnimRules for PerchRules {
    fn skeleton(&self, _path: &str) -> SkeletonRules {
        SkeletonRules { root_motion_joint: Some("root".into()), ..SkeletonRules::default() }
    }
    fn clip(&self, _file: &str, clip: &str, _skeleton: &str) -> ClipSpec {
        let joins = |name: &str| ClipRules { pose_match: Some(PoseMatch { start: Some(name.into()), end: Some(name.into()), limits: LIMITS }), ..ClipRules::default() };
        match clip {
            "hop" => ClipSpec { source: "sway".into(), rules: joins("perch") },
            "lost" => ClipSpec { source: "sway".into(), rules: joins("nowhere") },
            "plain" => ClipSpec::named("sway"),
            _ => ClipSpec::named(clip),
        }
    }
    fn rig(&self, _path: &str) -> Option<RetargetRig> {
        let c = |name: &str, joints: &[&str]| RetargetChain { name: name.into(), joints: joints.iter().map(|&j| j.to_owned()).collect(), ik: false, solver: None };
        let chains = vec![
            c("hips", &["hips"]),
            c("spine", &["spine", "chest"]),
            c("leg_l", &["thigh_l", "shin_l", "foot_l"]),
            c("leg_r", &["thigh_r", "shin_r", "foot_r"]),
            c("arm_l", &["upperarm_l", "forearm_l", "hand_l"]),
            c("arm_r", &["upperarm_r", "forearm_r", "hand_r"]),
        ];
        Some(RetargetRig { chains, retarget_pose: Vec::new(), hips: Some("hips".into()) })
    }
    fn retargeted(&self, _file: &str, _clip: &str, _skeleton: &str) -> bool {
        true
    }
    fn pose_products(&self, name: &str, _skeleton: &str) -> Vec<ProductKey> {
        match name {
            "perch" => vec![product("first.perch", "still"), product("second.perch", "still")],
            _ => vec![product("missing.perch", "still")],
        }
    }
}

#[test]
fn the_bake_matches_the_clip_the_name_is_on_that_body_and_rebuilds_with_it() {
    let files = Arc::new(Files::default());
    let write = |path: &str, text: &str| files.0.write().unwrap().insert(path.into(), text.as_bytes().to_vec());
    for (p, cm) in [(BODY, "0"), ("take.perch", "0"), ("first.perch", "not a clip"), ("second.perch", "1")] {
        write(p, cm);
    }
    let dir = tempfile::tempdir().unwrap();
    let bake = |key: &ProductKey| {
        let steps = AnimBake::new(AnimImporters::new().with(Arc::new(PerchImporter)), Arc::new(PerchRules), CookSettings::default());
        let mut baker = Baker::new(Store::open(dir.path()).unwrap(), files.clone());
        steps.register(&mut baker);
        baker.product(key).map(|d| baker.store().get(&d).unwrap()).map_err(|e| e.to_string())
    };
    let hop = product("take.perch", "hop");
    let hips_x = |bytes: &[u8]| {
        let c = Clip::from_bytes(bytes).unwrap();
        let mut p = LocalPose::new(c.joint_count());
        let hips = biped().find("hips").unwrap();
        [0.0, c.duration].map(|t| {
            c.sample(t, &mut p, None);
            p.get(hips).translation.x * 100.0
        })
    };
    // The name's first product does not build on this body: its second is what plays there.
    let at = hips_x(&bake(&hop).unwrap());
    assert!(at.iter().all(|x| (x - 1.0).abs() < 0.05), "{at:?}");
    // The clip it joins changes: so does it, through the key.
    write("second.perch", "2");
    let at = hips_x(&bake(&hop).unwrap());
    assert!(at.iter().all(|x| (x - 2.0).abs() < 0.05), "{at:?}");
    // The first one builds now, too far away: refused, by its verdict.
    write("first.perch", "40");
    let why = bake(&hop).unwrap_err();
    assert!(why.contains(REJECTED) && why.contains("perch"), "{why}");
    // Nothing builds for the name: the clip is the one without the rule.
    let same = |clip: &str| {
        let mut c = Clip::from_bytes(&bake(&product("take.perch", clip)).unwrap()).unwrap();
        c.name.clear();
        c.to_bytes()
    };
    assert_eq!(same("lost"), same("plain"));
}
