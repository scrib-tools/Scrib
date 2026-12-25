use glam::{Quat, Vec3};

use super::*;
use crate::shape::{HurtLimb, closest_on_segment};

const DEPTH: f32 = 0.08;
const ASIDE: f32 = 0.5;

/// A trunk, an arm stretched out to the right, a leg and a head.
fn zorp() -> Vec<Limb<&'static str>> {
    let limb = |joint, a, b, radius| Limb { joint, a, b, radius };
    vec![
        limb("trunk", Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 1.45, 0.02), 0.14),
        limb("arm", Vec3::new(0.2, 1.4, 0.0), Vec3::new(0.7, 1.35, 0.1), 0.05),
        limb("leg", Vec3::new(0.1, 0.1, 0.0), Vec3::new(0.1, 0.9, 0.0), 0.07),
        limb("head", Vec3::new(0.0, 1.7, 0.0), Vec3::new(0.0, 1.7, 0.0), 0.1),
    ]
}

fn touch(at: Vec3, dir: Vec3, depth_m: f32) -> Touch {
    Touch { at, dir, depth_m }
}

fn off_axis_of(limbs: &[Limb<&'static str>], l: &Lodging<&'static str>) -> (f32, f32) {
    let limb = limbs.iter().find(|m| m.joint == l.joint).expect("a limb of the body");
    (closest_on_segment(limb.a, limb.b, l.tip).distance(l.tip), limb.radius)
}

/// From all around, at every height, steeply up and down, beside the middle and past it altogether.
#[test]
fn the_tip_is_inside_a_limb_and_the_angle_stays() {
    let limbs = zorp();
    let mut struck = std::collections::BTreeSet::new();
    for turn in 0..32_u8 {
        for pitch in [-80.0_f32, -40.0, -5.0, 0.0, 20.0, 60.0, 90.0] {
            for height in 0..19_u8 {
                for aside in [-0.6_f32, -0.24, -0.14, -0.139, -0.05, 0.0, 0.07, 0.24, 0.6] {
                    let rot = Quat::from_rotation_y(f32::from(turn) * std::f32::consts::TAU / 32.0) * Quat::from_rotation_x(pitch.to_radians());
                    let dir = rot * Vec3::NEG_Z;
                    let at = Vec3::Y * f32::from(height) * 0.1 + rot * Vec3::X * aside - dir * 0.3;
                    let l = lodge(&limbs, &touch(at, dir, DEPTH), ASIDE).expect("there are limbs");
                    let (off, radius) = off_axis_of(&limbs, &l);
                    assert!(off < radius, "{} {turn} {pitch} {height} {aside}: {off} of {radius}", l.joint);
                    assert!(l.dir.distance(dir) < 1e-6);
                    // Its depth back along the flight it is in the skin or outside: no deeper than asked.
                    let back = l.tip - dir * DEPTH;
                    let (skin, _) = off_axis_of(&limbs, &Lodging { tip: back, ..l });
                    assert!(skin > radius - 1e-4, "{} {turn} {pitch} {height} {aside}: {skin} of {radius}", l.joint);
                    struck.insert(l.joint);
                }
            }
        }
    }
    assert_eq!(struck.len(), limbs.len(), "{struck:?}");
}

#[test]
fn the_first_limb_on_the_way_takes_it_else_the_one_passed_nearest() {
    let limbs = zorp();
    let of = |at, dir| lodge(&limbs, &touch(at, dir, DEPTH), ASIDE).map(|l| l.joint);
    // Along the arm's side of the body, through arm and trunk: whichever the flight meets first, also behind the point of touch.
    assert_eq!(of(Vec3::new(0.1, 1.38, 0.0), Vec3::NEG_X), Some("arm"));
    assert_eq!(of(Vec3::new(-0.4, 1.38, 0.0), Vec3::X), Some("trunk"));
    // Between the legs' height and the trunk, beside both: 5 cm from the leg.
    assert_eq!(of(Vec3::new(0.22, 0.5, -1.0), Vec3::Z), Some("leg"));
    assert_eq!(of(Vec3::new(0.0, 1.9, -1.0), Vec3::Z), Some("head"));
}

#[test]
fn it_goes_its_depth_in_and_never_past_the_middle() {
    let limbs = [zorp()[0]];
    let at = |depth, x| lodge(&limbs, &touch(Vec3::new(x, 1.2, -1.0), Vec3::Z, depth), ASIDE).expect("the trunk").tip;
    // Straight at the axis, which leans a hair: skin at -0.14.
    assert!((at(0.05, 0.0).z - -0.081).abs() < 2e-3, "{}", at(0.05, 0.0));
    assert!(at(5.0, 0.0).z.abs() < 0.02, "{}", at(5.0, 0.0));
    // Beside the middle by less than the share: where it struck. By more: moved to the share.
    assert!((at(0.05, 0.06).x - 0.06).abs() < 1e-6);
    assert!((at(0.05, 0.13).x - 0.07).abs() < 1e-5 && (at(0.05, -9.0).x - -0.07).abs() < 1e-5);
    let middle = lodge(&limbs, &touch(Vec3::new(9.0, 1.2, -1.0), Vec3::Z, 0.05), 0.0).expect("the trunk").tip;
    assert!(middle.x.abs() < 1e-5, "{middle}");
}

#[test]
fn nothing_that_is_no_number_gets_out() {
    let limbs = zorp();
    let good = touch(Vec3::Y, Vec3::Z, DEPTH);
    for bad in [
        Touch { at: Vec3::NAN, ..good },
        Touch { at: Vec3::splat(f32::MAX), ..good },
        Touch { dir: Vec3::ZERO, ..good },
        Touch { dir: Vec3::NAN, ..good },
        Touch { depth_m: f32::INFINITY, ..good },
        Touch { depth_m: f32::NAN, ..good },
    ] {
        assert!(lodge(&limbs, &bad, ASIDE).is_none_or(|l| l.tip.is_finite() && l.dir.is_finite()), "{bad:?}");
    }
    assert_eq!(lodge::<u8>(&[], &good, ASIDE), None);
    // A broken limb is no limb; the others count.
    let mut some = limbs.clone();
    (some[0].a, some[2].radius, some[3].radius) = (Vec3::NAN, f32::NAN, 0.0);
    assert_eq!(lodge(&some, &good, ASIDE).map(|l| l.joint), Some("arm"));
    assert!(lodge(&some, &good, f32::NAN).is_none_or(|l| l.tip.is_finite()));
    // Along the axis of a limb, and into a ball.
    for l in [lodge(&limbs[..1], &touch(Vec3::Y * 3.0, Vec3::NEG_Y, DEPTH), ASIDE), lodge(&limbs[3..], &touch(Vec3::Y * 3.0, Vec3::NEG_Y, DEPTH), ASIDE)] {
        let l = l.expect("a limb");
        let (off, radius) = off_axis_of(&limbs, &l);
        assert!((off - (radius - DEPTH)).abs() < 2e-3, "{l:?}");
    }
}

/// Root, hips, a helper, chest, hand, a scarf on the chest.
fn joints() -> Vec<BodyJoint<u8>> {
    let j = |joint, y: f32, parent, flesh| BodyJoint { joint, pose: Some(Affine3A::from_translation(Vec3::Y * y)), parent, flesh };
    vec![j(10, 0.0, None, true), j(11, 1.0, Some(0), true), j(12, 1.2, Some(1), false), j(13, 1.4, Some(2), true), j(14, 1.9, Some(3), true), j(15, 1.3, Some(3), false)]
}

#[test]
fn a_rig_without_hurt_shapes_is_flesh_between_its_skinned_joints() {
    let got = limbs(&joints(), None, 1.0, 0.05);
    let limb = |joint, a: f32, b: f32| Limb { joint, a: Vec3::Y * a, b: Vec3::Y * b, radius: 0.05 };
    // No limb from the root, none to the helper or the scarf; the hand, where the chain ends, is a ball.
    assert_eq!(got, [limb(11, 1.0, 1.4), limb(13, 1.4, 1.9), limb(14, 1.9, 1.9)]);
    let mut unknown = joints();
    unknown[3].pose = None;
    assert_eq!(limbs(&unknown, None, 1.0, 0.05), [limb(11, 1.0, 1.9), limb(14, 1.9, 1.9)]);
}

#[test]
fn a_rigs_hurt_shapes_are_its_limbs() {
    let limb = |joint, radius| HurtLimb { joint, a: Vec3::ZERO, b: Vec3::X * 0.2, radius, region: 0 };
    let set = HurtSet { joints: vec![3, 77], limbs: vec![limb(0, 0.1), limb(1, 0.1), limb(5, 0.1)], ..HurtSet::default() };
    let got = limbs(&joints(), Some(&set), 1.5, 0.05);
    assert_eq!(got.len(), 1, "a limb on a joint this skeleton has not is left out");
    assert_eq!((got[0].joint, got[0].a, got[0].b), (13, Vec3::Y * 1.4, Vec3::new(0.2, 1.4, 0.0)));
    assert!((got[0].radius - 0.15).abs() < 1e-6);
    // None of them fits: as without a set.
    let set = HurtSet { joints: vec![77], limbs: vec![limb(0, 0.1)], ..HurtSet::default() };
    assert_eq!(limbs(&joints(), Some(&set), 1.0, 0.05), limbs(&joints(), None, 1.0, 0.05));
}
