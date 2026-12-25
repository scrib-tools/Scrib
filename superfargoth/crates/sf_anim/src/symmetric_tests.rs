//! Symmetric gait loop tests (`symmetric.rs`, [`ClipRules::symmetric`]): the fixture biped walking with a side bias.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

use glam::{Affine3A, EulerRot, Quat, Vec3};

use crate::fixtures::biped;
use crate::*;

const TAU: f32 = std::f32::consts::TAU;

fn profile() -> RigProfile {
    detect_profile(&biped(), &RigHints::default()).unwrap()
}

/// One stride of `period` frames at 30 Hz: legs and arms swing in antiphase, the chest counter-turns with them, plus a
/// side bias: the chest turned 8 deg to the right, the right arm swinging less, the path 4 deg off to the left and
/// turning 3 deg per loop.
fn biased(period: usize) -> FrameClip {
    let s = biped();
    let joint = |n: &str| s.find(n).unwrap();
    let (mut frames, mut track) = (Vec::new(), Vec::new());
    for f in 0..=period {
        let u = TAU * (f % period) as f32 / period as f32;
        let mut lp = LocalPose::rest(&s);
        let mut turn = |name: &str, q: Quat| {
            let j = joint(name);
            let mut t = lp.get(j);
            t.rotation *= q;
            lp.set(j, t);
        };
        turn("thigh_l", Quat::from_rotation_x(0.5 * u.sin()));
        turn("thigh_r", Quat::from_rotation_x(-0.5 * u.sin()));
        turn("upperarm_l", Quat::from_rotation_x(-0.4 * u.sin()));
        turn("upperarm_r", Quat::from_rotation_x(0.2 * u.sin()));
        turn("chest", Quat::from_rotation_y(0.1 * u.sin() - 8.0f32.to_radians()));
        frames.extend(lp.to_vec());
        let d = 0.05 * f as f32;
        let a = 4.0f32.to_radians();
        track.push([d * a.sin() + 0.01 * u.sin(), 0.0, d * a.cos(), 3.0f32.to_radians() * f as f32 / period as f32]);
    }
    let duration = period as f32 / 30.0;
    FrameClip {
        name: "run".into(),
        rate: 30.0,
        duration,
        frame_count: period + 1,
        frames,
        root_motion: Some(RootMotionTrack { frames: track, attitude: Vec::new() }),
        curves: vec![
            CurveTrack { name: "contact.foot_l".into(), values: (0..=period).map(|f| if f % period < period / 2 { 1.0 } else { 0.0 }).collect() },
            CurveTrack { name: "contact.foot_r".into(), values: vec![0.0; period + 1] },
        ],
        events: Vec::new(),
        markers: Vec::new(),
        loop_range: Some((0.0, duration)),
        meta: ClipMeta::default(),
    }
}

fn model(clip: &FrameClip, f: usize) -> ModelPose {
    let s = biped();
    let j = s.len();
    let mut mp = ModelPose::new(j);
    local_to_model(&s, &LocalPose::from_trs(&clip.frames[f * j..(f + 1) * j]), &mut mp, &Affine3A::IDENTITY);
    mp
}

/// Mean chest yaw over the loop, degrees.
fn chest_yaw(clip: &FrameClip) -> f32 {
    let (s, chest) = (biped(), biped().find("chest").unwrap());
    let rest = s.rest_model()[chest];
    let yaw = |f: usize| (model(clip, f).mats[chest] * rest.inverse()).to_scale_rotation_translation().1.to_euler(EulerRot::YXZ).0;
    let n = clip.frame_count - 1;
    (0..n).map(yaw).sum::<f32>().to_degrees() / n as f32
}

#[test]
fn a_joint_off_a_limb_without_a_counterpart_keeps_its_pose() {
    // As toes and fingers on a rig whose profile pairs only the limb chains: here the feet.
    let (s, mut p) = (biped(), profile());
    let feet = ["foot_l", "foot_r"].map(|n| s.find(n).unwrap());
    p.mirror.retain(|&(a, _)| !feet.contains(&usize::from(a)));
    let before = biased(20);
    let mut c = before.clone();
    symmetric_frame_clip(&s, &p, &mut c).unwrap();
    for f in 0..=20 {
        for k in feet {
            assert_eq!(c.frames[f * s.len() + k], before.frames[f * s.len() + k], "frame {f}, {}", s.name(k));
        }
    }
    assert!(chest_yaw(&c).abs() < 0.01, "the rest is still straightened");
}

#[test]
fn a_biased_stride_comes_out_straight() {
    for period in [20, 21] {
        let before = biased(period);
        let mut c = before.clone();
        symmetric_frame_clip(&biped(), &profile(), &mut c).unwrap();
        assert!((chest_yaw(&before) + 8.0).abs() < 0.5, "the fixture's chest bias: {}", chest_yaw(&before));
        assert!(chest_yaw(&c).abs() < 0.01, "period {period}: chest {} deg", chest_yaw(&c));
        // Straight travel of the take's own length, no turn.
        let end = c.root_motion.as_ref().unwrap().frames[period];
        assert!(end[0].abs() < 1e-3 && end[3].abs() < 1e-5, "period {period}: root ends at {end:?}");
        assert!((end[2] - 0.05 * period as f32).abs() < 0.01 * end[2], "period {period}: travel {} m", end[2]);
        // The seam stays closed.
        let j = biped().len();
        assert_eq!(c.frames[..j], c.frames[period * j..]);
    }
}

#[test]
fn each_step_mirrors_the_other() {
    let mut c = biased(20);
    symmetric_frame_clip(&biped(), &profile(), &mut c).unwrap();
    let s = biped();
    let id = |n: &str| s.find(n).unwrap();
    for f in 0..20 {
        let (a, b) = (model(&c, f), model(&c, (f + 10) % 20));
        for (l, r) in [("foot_l", "foot_r"), ("hand_l", "hand_r")] {
            let flipped = b.translation(id(r)) * Vec3::new(-1.0, 1.0, 1.0);
            let d = a.translation(id(l)).distance(flipped);
            assert!(d < 1e-3, "frame {f}: {l} is {d} m from the mirrored {r}");
        }
    }
    // The contacts are shared out: each foot's curve is the other's, half a loop later.
    let [l, r] = [&c.curves[0].values, &c.curves[1].values];
    for f in 0..20 {
        assert_eq!(l[f], r[(f + 10) % 20], "frame {f}");
    }
}

#[test]
fn a_clip_that_does_not_loop_is_refused() {
    let mut c = biased(20);
    c.loop_range = None;
    let frames = c.frames.clone();
    assert_eq!(symmetric_frame_clip(&biped(), &profile(), &mut c), Err(SymmetricError::NotALoop));
    assert_eq!(c.frames, frames);
    assert_ne!(ClipRules::default().key_bytes(), ClipRules { symmetric: Some(Symmetric::default()), ..ClipRules::default() }.key_bytes());
}
