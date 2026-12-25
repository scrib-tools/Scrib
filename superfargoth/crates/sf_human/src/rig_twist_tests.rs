//! Turned wrists, ankles and upper arms on a human with finer joints for its limbs.

use glam::{Affine3A, Mat4, Quat, Vec3};
use sf_anim::{ModelPose, Skeleton};
use sf_model::{CookedJoint, SkinVertex};

use crate::rig_tests::{game, joint_map, moved, people, pose};
use crate::sample::made_up;
use crate::{EvaluatedHuman, HumanModel, HumanRig, TWIST_JOINT, Twist, TwistRig, TwistedRig, evaluate, rig};

const SHARES: [f32; 3] = [0.25, 0.5, 0.75];

/// The made-up human with a ring of skin a quarter, half and three quarters down each forearm, and finer joints as a real model has them.
fn twistable() -> HumanModel {
    let mut m = made_up();
    let number = |m: &HumanModel, n: &str| m.joint(n).expect("a joint");
    let mut rig = TwistRig {
        joints: (0..m.joints.len())
            .map(|j| Twist { name: m.joints[j].name.clone(), follows: u16::try_from(j).unwrap(), driver: None, share: 0.0 })
            .collect(),
        skin: m.skin.clone(),
    };
    for side in ["left", "right"] {
        let [arm, elbow, hand] = ["arm", "elbow", "hand"].map(|n| number(&m, &format!("{side}_{n}")));
        // The upper arm's own row takes its twist back.
        let row = &mut rig.joints[usize::from(arm)];
        (row.driver, row.share) = (Some(arm), 0.0);
        for (follows, driver, name) in [(arm, arm, "arm"), (elbow, hand, "elbow")] {
            for (i, share) in SHARES.into_iter().enumerate() {
                rig.joints.push(Twist { name: format!("{side}_{name}_twist_{}", i + 1), follows, driver: Some(driver), share });
            }
        }
        let [from, to] = [elbow, hand].map(|j| Vec3::from(m.joints[usize::from(j)].position));
        let across = (to - from).normalize().cross(Vec3::Z);
        for (i, share) in SHARES.into_iter().enumerate() {
            let helper = u16::try_from(rig.joints.len() - SHARES.len() + i).unwrap();
            let mut vertices = Vec::new();
            for out in [across, Vec3::Z, -across, -Vec3::Z] {
                vertices.push(u32::try_from(m.positions.len()).unwrap());
                m.positions.push((from.lerp(to, share) + out * 0.04).to_array());
                m.skin.push(SkinVertex { joints: [elbow, hand, 0, 0], weights: [1.0 - share, share, 0.0, 0.0] });
                rig.skin.push(SkinVertex { joints: [helper, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] });
            }
            m.groups.push(crate::VertexGroup { name: format!("{side}_ring_{i}"), vertices });
        }
    }
    m.mirror.clear();
    m.shapes.clear();
    m.mixes.clear();
    // The people's shapes belong to the mesh without rings: only their joints matter here.
    for s in made_up().shapes {
        let vertices = crate::Deltas::whole(&vec![[0.0; 3]; m.positions.len()], 0.0);
        m.shapes.push(crate::Shape { vertices, ..s });
    }
    m.mixes = made_up().mixes;
    m.twists = Some(rig);
    m.check().expect("a sound model");
    m
}

fn matrix(joint: &CookedJoint, at: Affine3A) -> Mat4 {
    Mat4::from(at) * Mat4::from_cols_array(&joint.inverse_bind)
}

/// What moves each row of the finer rig: the skeleton's joints, and the added ones as children of theirs.
fn finer(rig: &TwistedRig, skeleton: &Skeleton, pose: &ModelPose) -> Vec<Mat4> {
    let place = |j: &CookedJoint| match rig.joints.iter().find(|(n, _)| *n == j.name) {
        Some((_, t)) => pose.mats[t.parent] * Affine3A::from_quat(t.rotation(pose)),
        None => pose.mats[skeleton.find(&j.name).expect("a joint of the skeleton")],
    };
    rig.palette.iter().map(|j| matrix(j, place(j))).collect()
}

fn plain(rig: &HumanRig, skeleton: &Skeleton, pose: &ModelPose) -> Vec<Mat4> {
    rig.palette.iter().map(|j| matrix(j, pose.mats[skeleton.find(&j.name).expect("a joint of the skeleton")])).collect()
}

/// The narrowest a ring of skin gets, against how wide it was made.
fn width(model: &HumanModel, person: &EvaluatedHuman, group: &str, skin: &[SkinVertex], palette: &[Mat4]) -> f32 {
    let ring: Vec<usize> = model.group(group).iter().map(|&v| v as usize).collect();
    let at = |v: usize| (0..4).map(|i| palette[usize::from(skin[v].joints[i])].transform_point3(Vec3::from(person.positions[v])) * skin[v].weights[i]).sum::<Vec3>();
    let across = |a: usize, b: usize| at(ring[a]).distance(at(ring[b])) / Vec3::from(person.positions[ring[a]]).distance(Vec3::from(person.positions[ring[b]]));
    across(0, 2).min(across(1, 3))
}

/// The hand, turned about its own forearm.
fn turned_wrist(skeleton: &Skeleton, degrees: f32) -> sf_anim::LocalPose {
    let rest = skeleton.rest_model();
    let at = |n: &str| Vec3::from(rest[skeleton.find(n).expect("a joint")].translation);
    let axis = (at("HandL") - at("ForeL")).normalize();
    pose(skeleton, Vec3::ZERO, &[("HandL", Quat::from_axis_angle(axis, degrees.to_radians())), ("ArmL", Quat::from_rotation_x(0.4))])
}

#[test]
fn a_turned_wrist_turns_the_forearm_and_does_not_wring_it() {
    let (model, (skeleton, map)) = (twistable(), game());
    let person = evaluate(&model, &people()[0].1);
    let rig = rig(&model, &person, &joint_map(), &skeleton, &map).expect("a rig");
    let twisted = rig.twisted.as_ref().expect("finer joints");
    let m = moved(&skeleton, &rig, &turned_wrist(&skeleton, 150.0)).person;
    let (coarse, fine) = (plain(&rig, &skeleton, &m), finer(twisted, &skeleton, &m));
    let skin = &model.twists.as_ref().unwrap().skin;
    // The entity carries the body's size.
    let wrung = width(&model, &person, "left_ring_1", &model.skin, &coarse) * rig.scale;
    assert!(wrung < 0.6, "the plain joints wring it, else this test shows nothing: {wrung}");
    for ring in ["left_ring_0", "left_ring_1", "left_ring_2"] {
        let kept = width(&model, &person, ring, skin, &fine) * rig.scale;
        assert!((kept - 1.0).abs() < 0.001, "{ring}: {kept}");
    }
}

/// The formula of the model's makers (GNM 69a73d4e, `gnm_deformation_rig.py`, `deformation_joint_transforms_world`), said again in the
/// model's own axes: turn about the limb at the followed joint, then move with that joint.
#[test]
fn each_finer_joint_moves_as_its_makers_say() {
    let (model, (skeleton, map)) = (twistable(), game());
    for (who, shape) in people() {
        let person = evaluate(&model, &shape);
        let rig = rig(&model, &person, &joint_map(), &skeleton, &map).expect("a rig");
        let twisted = rig.twisted.as_ref().expect("finer joints");
        let m = moved(&skeleton, &rig, &turned_wrist(&skeleton, 70.0)).person;
        let (coarse, fine) = (plain(&rig, &skeleton, &m), finer(twisted, &skeleton, &m));
        let mut turned = 0;
        for (t, fine) in model.twists.as_ref().unwrap().joints.iter().zip(&fine) {
            let c = usize::from(t.follows);
            let mut want = coarse[c];
            if let Some(k) = t.driver.map(usize::from) {
                let turn = |j: usize| coarse[j].to_scale_rotation_translation().1;
                let local = turn(usize::from(model.joints[k].parent.unwrap())).inverse() * turn(k);
                let next = model.joints.iter().position(|j| j.parent == Some(t.follows)).unwrap();
                let (at, to) = (Vec3::from(person.joints[c]), Vec3::from(person.joints[next]));
                let axis = (to - at).normalize();
                let twist = 2.0 * local.xyz().dot(axis).atan2(local.w);
                let twist = if twist > std::f32::consts::PI { twist - std::f32::consts::TAU } else if twist < -std::f32::consts::PI { twist + std::f32::consts::TAU } else { twist };
                let share = if k == c { t.share - 1.0 } else { t.share };
                turned += usize::from((share * twist).abs() > 0.1);
                want *= Mat4::from_translation(at) * Mat4::from_axis_angle(axis, share * twist) * Mat4::from_translation(-at);
            }
            for p in [Vec3::ZERO, Vec3::new(0.3, 1.0, 0.1)] {
                let off = want.transform_point3(p).distance(fine.transform_point3(p));
                assert!(off < 1e-3, "{who}, {}: {off} m elsewhere", t.name);
            }
        }
        assert!(turned >= 3, "{who}: the forearm's joints turn, {turned}");
    }
}

#[test]
fn only_joints_with_a_driver_are_added_and_no_twist_changes_nothing() {
    let (model, (skeleton, map)) = (twistable(), game());
    let person = evaluate(&model, &people()[0].1);
    let twisted = rig(&model, &person, &joint_map(), &skeleton, &map).expect("a rig").twisted.expect("finer joints");
    // Three to a part of the arm and the upper arm's own row, on both sides.
    assert_eq!(twisted.joints.len(), 14);
    assert_eq!(twisted.palette.len(), model.twists.as_ref().unwrap().joints.len());
    assert!(twisted.joints.iter().all(|(n, _)| n.starts_with(TWIST_JOINT) && skeleton.find(n).is_none()));
    let without = rig(&made_up(), &evaluate(&made_up(), &people()[0].1), &joint_map(), &skeleton, &map).expect("a rig");
    assert!(without.twisted.is_none());
}
