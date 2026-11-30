//! Key-pose sequence tests (`pose_seq.rs`, AN36): exact at keys, eases, `Step`, the root arc, the cooked clip.
#![allow(clippy::float_cmp)]

use glam::{EulerRot, Quat, Vec3};

use crate::fixtures::biped;
use crate::*;

fn rest_key(at: f32, ease: Ease) -> PoseKey {
    PoseKey { at, ease, pose: KeyPose::default() }
}

fn key(at: f32, ease: Ease, joints: &[(&str, [f32; 3])]) -> PoseKey {
    PoseKey { at, ease, pose: KeyPose { from: PoseBase::Rest, joints: joints.iter().map(|&(j, e)| (j.to_owned(), e)).collect() } }
}

/// A backstep-like sequence at 30 Hz: rest, a raised right arm and leant spine at 0.2 s (in-out), back to rest at
/// 0.5 s (overshoot); the root steps 0.6 m back with a lift at 0.2 s.
fn seq() -> PoseSeq {
    PoseSeq {
        name: "backstep".into(),
        rate: 30.0,
        keys: vec![rest_key(0.0, Ease::Linear), key(0.2, Ease::InOut, &[("upperarm_r", [0.0, 0.0, 60.0]), ("spine", [20.0, 0.0, 0.0])]), rest_key(0.5, Ease::Overshoot)],
        root: vec![
            RootKey { at: 0.0, pos: [0.0, 0.0, 0.0], yaw: 0.0 },
            RootKey { at: 0.2, pos: [0.0, 0.1, -0.4], yaw: 10.0 },
            RootKey { at: 0.5, pos: [0.0, 0.0, -0.6], yaw: 0.0 },
        ],
        events: vec![SeqEvent { at: 0.2, end: None, name: "apex".into() }],
    }
}

fn no_base(_: &str, _: f32) -> Option<Vec<Trs>> {
    None
}

fn offset(skel: &Skeleton, joint: &str, [x, y, z]: [f32; 3]) -> Quat {
    let i = skel.find(joint).unwrap();
    (skel.rest()[i].rotation * Quat::from_euler(EulerRot::XYZ, x.to_radians(), y.to_radians(), z.to_radians())).normalize()
}

fn frame(f: &FrameClip, j: usize, frame: usize) -> &[Trs] {
    &f.frames[frame * j..(frame + 1) * j]
}

#[test]
fn exact_at_keys() {
    let skel = biped();
    let f = seq().frames(&skel, &no_base).unwrap();
    let j = skel.len();
    assert_eq!((f.frame_count, f.duration), (16, 0.5));
    assert!((f.rate - 30.0).abs() < 1e-4);
    // Frame 0 and 15: rest; frame 6 (0.2 s): the key pose, bit for bit.
    assert_eq!(frame(&f, j, 0), skel.rest());
    assert_eq!(frame(&f, j, 15), skel.rest());
    let k = frame(&f, j, 6);
    assert_eq!(k[skel.find("upperarm_r").unwrap()].rotation, offset(&skel, "upperarm_r", [0.0, 0.0, 60.0]));
    assert_eq!(k[skel.find("spine").unwrap()].rotation, offset(&skel, "spine", [20.0, 0.0, 0.0]));
    assert_eq!(k[skel.find("upperarm_l").unwrap()], skel.rest()[skel.find("upperarm_l").unwrap()]);
    // The root at its keys, relative to frame 0.
    let rm = &f.root_motion.as_ref().unwrap().frames;
    assert_eq!(rm[0], [0.0; 4]);
    let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
    assert!(near(rm[6], [0.0, 0.1, -0.4, 10f32.to_radians()]), "{:?}", rm[6]);
    assert!(near(rm[15], [0.0, 0.0, -0.6, 0.0]), "{:?}", rm[15]);
    // The root-motion joint stays at rest; events carried; it drives.
    assert_eq!(frame(&f, j, 6)[skel.root_motion_joint().unwrap()], skel.rest()[skel.root_motion_joint().unwrap()]);
    assert_eq!(f.events, vec![clip_event(0.2, "apex")]);
    assert_eq!(f.meta.root_motion_mode, RootMotionMode::Drive);
}

fn clip_event(t: f32, name: &str) -> Event {
    Event::point(t, name)
}

#[test]
fn eases_at_fixed_fractions() {
    assert_eq!(Ease::Linear.apply(0.25), 0.25);
    assert_eq!(Ease::In.apply(0.5), 0.125);
    assert_eq!(Ease::Out.apply(0.5), 0.875);
    assert_eq!(Ease::InOut.apply(0.25), 0.0625);
    assert_eq!(Ease::InOut.apply(0.75), 0.9375);
    assert_eq!(Ease::Smooth.apply(0.25), 0.156_25);
    assert!((Ease::Overshoot.apply(0.8) - 1.046_45).abs() < 1e-4, "past the key");
    assert!((Ease::Overshoot.apply(1.0) - 1.0).abs() < 1e-6);
    assert_eq!((Ease::Step.apply(0.99), Ease::Step.apply(1.0)), (0.0, 1.0));
    for e in [Ease::Linear, Ease::In, Ease::Out, Ease::InOut, Ease::Smooth, Ease::Overshoot] {
        assert!(e.apply(0.0).abs() < 1e-6, "{e:?}");
    }
    // A frame between keys: frame 3 = 0.1 s, half way to the 0.2 s key at InOut = 0.5.
    let skel = biped();
    let f = seq().frames(&skel, &no_base).unwrap();
    let i = skel.find("upperarm_r").unwrap();
    let want = skel.rest()[i].rotation.slerp(offset(&skel, "upperarm_r", [0.0, 0.0, 60.0]), Ease::InOut.apply(0.5));
    assert!(angle_between(frame(&f, skel.len(), 3)[i].rotation, want) < 1e-4);
}

#[test]
fn step_holds_the_previous_pose_to_the_key() {
    let skel = biped();
    let mut s = seq();
    s.keys[1].ease = Ease::Step;
    let f = s.frames(&skel, &no_base).unwrap();
    let i = skel.find("upperarm_r").unwrap();
    for n in 0..6 {
        assert_eq!(frame(&f, skel.len(), n)[i], skel.rest()[i], "frame {n}");
    }
    assert_eq!(frame(&f, skel.len(), 6)[i].rotation, offset(&skel, "upperarm_r", [0.0, 0.0, 60.0]));
}

#[test]
fn the_root_starts_and_stops_at_rest() {
    let f = seq().frames(&biped(), &no_base).unwrap();
    let rm = &f.root_motion.unwrap().frames;
    let z = |n: usize| rm[n][2];
    // Zero velocity at the ends: the travel grows quadratically off frame 0 and into frame 15 (two frames cover
    // ~4x one frame's travel; a linear root gives 2x).
    assert!(z(2) / z(1) > 3.0, "start {} {}", z(1), z(2));
    assert!((z(15) - z(13)) / (z(15) - z(14)) > 3.0, "end {} {} {}", z(13), z(14), z(15));
    // In place without root keys.
    let mut s = seq();
    s.root.clear();
    let f = s.frames(&biped(), &no_base).unwrap();
    assert!(f.root_motion.is_none());
    assert_eq!(f.meta.root_motion_mode, RootMotionMode::Ignore);
}

#[test]
fn the_cooked_clip_holds_the_keys() {
    let skel = biped();
    let clip = cook_frames(&skel, &seq().frames(&skel, &no_base).unwrap(), &CookSettings::default()).unwrap();
    let mut pose = LocalPose::new(skel.len());
    clip.sample(0.2, &mut pose, None);
    let i = skel.find("upperarm_r").unwrap();
    assert!(angle_between(pose.get(i).rotation, offset(&skel, "upperarm_r", [0.0, 0.0, 60.0])) < 1e-3);
    let (p, yaw) = clip.root_at(0.2);
    assert!(p.distance(Vec3::new(0.0, 0.1, -0.4)) < 1e-4 && (yaw - 10f32.to_radians()).abs() < 1e-4, "{p} {yaw}");
    assert_eq!(clip.duration, 0.5);
}

#[test]
fn a_clip_base_and_bad_sequences() {
    let skel = biped();
    // A base read off another clip: the arm already raised 30 deg there, the key adds 60 more.
    let i = skel.find("upperarm_r").unwrap();
    let raised = offset(&skel, "upperarm_r", [0.0, 0.0, 30.0]);
    let base = |clip: &str, at: f32| {
        (clip == "Shield" && at == 0.333).then(|| {
            let mut p = skel.rest().to_vec();
            p[i].rotation = raised;
            p
        })
    };
    let mut s = seq();
    s.keys[1].pose.from = PoseBase::Clip { clip: "Shield".into(), at: 0.333 };
    let f = s.frames(&skel, &base).unwrap();
    let want = (raised * Quat::from_euler(EulerRot::XYZ, 0.0, 0.0, 60f32.to_radians())).normalize();
    assert_eq!(frame(&f, skel.len(), 6)[i].rotation, want);

    let err = |s: PoseSeq| s.frames(&skel, &no_base).unwrap_err();
    let mut s = seq();
    s.keys.clear();
    assert_eq!(err(s), PoseSeqError::NoKeys("backstep".into()));
    let mut s = seq();
    s.keys[0].at = 0.1;
    assert_eq!(err(s), PoseSeqError::Order("backstep".into()));
    let mut s = seq();
    s.keys[1].pose.joints.push(("tail".into(), [0.0; 3]));
    assert_eq!(err(s), PoseSeqError::Joint("backstep".into(), "tail".into()));
    let mut s = seq();
    s.keys[1].pose.from = PoseBase::Clip { clip: "Missing".into(), at: 0.0 };
    assert_eq!(err(s), PoseSeqError::Base("backstep".into(), "Missing".into(), 0.0));
    let mut s = seq();
    s.root[1].pos[0] = f32::NAN;
    assert_eq!(err(s), PoseSeqError::NotFinite("backstep".into()));
}
