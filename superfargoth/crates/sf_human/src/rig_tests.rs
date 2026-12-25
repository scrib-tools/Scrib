//! The made-up human on a made-up game's skeleton: other names, other joint axes, other lengths, a root and a weapon bone more, one spine
//! joint fewer.

use glam::{Affine3A, EulerRot, Mat4, Quat, Vec3};
use sf_anim::{LocalPose, ModelPose, Skeleton, SourceJoint, Trs, local_to_model};
use sf_character::{HumanoidBone, RigMap};

use crate::sample::made_up;
use crate::{EvaluatedHuman, HumanModel, HumanRig, HumanShape, JointMap, evaluate, rig};

/// Name, parent, place, bone.
type Bone = (&'static str, Option<usize>, [f32; 3], Option<HumanoidBone>);

pub(crate) fn game() -> (Skeleton, RigMap) {
    use HumanoidBone as B;
    let bones: [Bone; 22] = [
        ("Root", None, [0.0, 0.0, 0.0], None),
        ("Pelvis", Some(0), [0.0, 1.05, 0.0], Some(B::Hips)),
        ("Back", Some(1), [0.0, 1.15, -0.02], Some(B::Spine)),
        ("Ribs", Some(2), [0.0, 1.32, -0.02], Some(B::Chest)),
        ("Nape", Some(3), [0.0, 1.55, 0.0], Some(B::Neck)),
        ("Skull", Some(4), [0.0, 1.66, 0.02], Some(B::Head)),
        ("ClavL", Some(3), [0.04, 1.50, 0.0], Some(B::LeftShoulder)),
        ("ArmL", Some(6), [0.2, 1.50, 0.0], Some(B::LeftUpperArm)),
        ("ForeL", Some(7), [0.26, 1.22, 0.0], Some(B::LeftLowerArm)),
        ("HandL", Some(8), [0.30, 0.96, 0.04], Some(B::LeftHand)),
        ("ClavR", Some(3), [-0.04, 1.50, 0.0], Some(B::RightShoulder)),
        ("ArmR", Some(10), [-0.2, 1.50, 0.0], Some(B::RightUpperArm)),
        ("ForeR", Some(11), [-0.26, 1.22, 0.0], Some(B::RightLowerArm)),
        ("HandR", Some(12), [-0.30, 0.96, 0.04], Some(B::RightHand)),
        ("Weapon", Some(13), [-0.30, 0.90, 0.08], None),
        ("ThighL", Some(1), [0.12, 1.0, 0.0], Some(B::LeftUpperLeg)),
        ("ShinL", Some(15), [0.12, 0.55, 0.01], Some(B::LeftLowerLeg)),
        ("FootL", Some(16), [0.12, 0.10, 0.0], Some(B::LeftFoot)),
        ("ToeL", Some(17), [0.12, 0.02, 0.16], Some(B::LeftToes)),
        ("ThighR", Some(1), [-0.12, 1.0, 0.0], Some(B::RightUpperLeg)),
        ("ShinR", Some(19), [-0.12, 0.55, 0.01], Some(B::RightLowerLeg)),
        ("FootR", Some(20), [-0.12, 0.10, 0.0], Some(B::RightFoot)),
    ];
    let mut model: Vec<Affine3A> = Vec::new();
    let mut joints = Vec::new();
    for (i, &(name, parent, at, _)) in bones.iter().enumerate() {
        // Every joint has axes of its own, as a modelling tool leaves them.
        #[expect(clippy::cast_precision_loss, reason = "two dozen joints")]
        let turn = Quat::from_euler(EulerRot::XYZ, i as f32 * 0.7, i as f32 * 1.3, i as f32 * 0.4);
        let m = Affine3A::from_rotation_translation(turn, at.into());
        joints.push(SourceJoint { name: name.to_owned(), parent, rest: Trs::from_affine(&(parent.map_or(Affine3A::IDENTITY, |p| model[p]).inverse() * m)) });
        model.push(m);
    }
    let (skeleton, _) = Skeleton::new(&joints).expect("a skeleton");
    let named = bones.iter().filter_map(|b| Some((b.0.to_owned(), b.3?))).collect();
    let mut map = RigMap { bones: named, root_motion: "Root".to_owned(), ..RigMap::default() };
    map.auto_align(&skeleton);
    (skeleton, map)
}

/// The file that ships, so that a slip in it fails here.
pub(crate) fn joint_map() -> JointMap {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../base/framework/human/gnm_joints.ron");
    ron::from_str(&std::fs::read_to_string(path).expect("the file of joints")).expect("a map of joints")
}

pub(crate) fn people() -> Vec<(&'static str, HumanShape)> {
    let person = |w: &[(&str, f32)]| HumanShape(w.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect());
    vec![("as made", person(&[])), ("small", person(&[("legs", -0.4)])), ("tall", person(&[("legs", 1.0)])), ("heavy", person(&[("body_000", 1.5)]))]
}

/// Turns the named joints in model space on top of the rest pose, and moves the hips.
pub(crate) fn pose(skeleton: &Skeleton, hips: Vec3, turns: &[(&str, Quat)]) -> LocalPose {
    let rest = skeleton.rest_model();
    let mut local = LocalPose::rest(skeleton);
    for (name, turn) in turns {
        let j = skeleton.find(name).expect("a joint");
        let r = rest[j].to_scale_rotation_translation().1;
        local.set_rotation(j, (local.get(j).rotation * r.inverse() * *turn * r).normalize());
    }
    let j = skeleton.find("Pelvis").expect("hips");
    let by = rest[skeleton.parent(j).expect("a root")].inverse().transform_vector3(hips);
    local.set_translation(j, local.get(j).translation + by);
    local
}

/// Standing, a stride, a crouch, a two-handed grip.
fn clip(skeleton: &Skeleton) -> Vec<(&'static str, LocalPose)> {
    let x = Quat::from_rotation_x;
    let stride = [("ThighL", x(-0.5)), ("ShinL", x(0.25)), ("FootL", x(0.1)), ("ThighR", x(0.35)), ("ShinR", x(0.4)), ("FootR", x(0.2)), ("Back", Quat::from_rotation_y(0.2)), ("ArmL", x(0.6)), ("ArmR", x(-0.6))];
    let crouch = [("ThighL", x(-1.2)), ("ShinL", x(1.9)), ("FootL", x(-0.7)), ("ThighR", x(-1.0)), ("ShinR", x(1.8)), ("FootR", x(-0.8)), ("Back", x(0.4))];
    let grip = [("ArmL", Quat::from_rotation_y(-0.5) * x(-1.0)), ("ArmR", Quat::from_rotation_y(0.5) * x(-0.9)), ("ForeL", x(-0.6)), ("ForeR", x(-0.7))];
    vec![
        ("standing", pose(skeleton, Vec3::ZERO, &[])),
        ("stride", pose(skeleton, Vec3::new(0.01, -0.08, 0.0), &stride)),
        ("crouch", pose(skeleton, Vec3::new(0.0, -0.4, -0.1), &crouch)),
        ("grip", pose(skeleton, Vec3::ZERO, &grip)),
    ]
}

pub(crate) struct Moved {
    pub(crate) clip: ModelPose,
    pub(crate) person: ModelPose,
}

pub(crate) fn moved(skeleton: &Skeleton, rig: &HumanRig, pose: &LocalPose) -> Moved {
    let mut out = Moved { clip: ModelPose::new(skeleton.len()), person: ModelPose::new(skeleton.len()) };
    local_to_model(skeleton, pose, &mut out.clip, &Affine3A::IDENTITY);
    let mut local = pose.clone();
    rig.proportions.apply(skeleton, &mut local, &mut out.person);
    out
}

/// The skinned mesh, in metres of the world.
fn skinned(model: &HumanModel, who: &EvaluatedHuman, rig: &HumanRig, skeleton: &Skeleton, pose: &ModelPose) -> Vec<Vec3> {
    let palette: Vec<Mat4> = rig
        .palette
        .iter()
        .map(|j| Mat4::from(pose.mats[skeleton.find(&j.name).expect("a joint of the skeleton")]) * Mat4::from_cols_array(&j.inverse_bind))
        .collect();
    let at = |(p, s): (&[f32; 3], &sf_model::SkinVertex)| {
        (0..4).map(|i| palette[usize::from(s.joints[i])].transform_point3(Vec3::from(*p)) * s.weights[i]).sum::<Vec3>() * rig.scale
    };
    who.positions.iter().zip(&model.skin).map(at).collect()
}

fn each(mut check: impl FnMut(&str, &HumanModel, &EvaluatedHuman, &HumanRig, &Skeleton, &Moved)) {
    let (model, joints, (skeleton, map)) = (made_up(), joint_map(), game());
    for (who, shape) in people() {
        let person = evaluate(&model, &shape);
        let rig = rig(&model, &person, &joints, &skeleton, &map).expect("a rig");
        for (what, pose) in clip(&skeleton) {
            check(&format!("{who}, {what}"), &model, &person, &rig, &skeleton, &moved(&skeleton, &rig, &pose));
        }
    }
}

#[test]
fn the_soles_stand_as_high_as_in_the_clip() {
    each(|what, model, person, rig, skeleton, m| {
        let mesh = skinned(model, person, rig, skeleton, &m.person);
        for (foot, group) in [("FootL", "left_leg"), ("FootR", "right_leg")] {
            let j = skeleton.find(foot).expect("a foot");
            assert!(m.person.rotation(j).angle_between(m.clip.rotation(j)) < 0.01, "{what}: {foot} turned");
            if what.ends_with("standing") || what.ends_with("grip") {
                let low = model.group(group).iter().map(|&v| mesh[v as usize].y).fold(f32::MAX, f32::min);
                assert!(low.abs() < 0.002, "{what}: the sole of {foot} is {low} m over the ground");
            }
        }
    });
}

#[test]
fn feet_are_where_the_clip_puts_them_beside_the_persons_own_hips() {
    each(|what, _, _, _, skeleton, m| {
        for (foot, hip) in [("FootL", "ThighL"), ("FootR", "ThighR")] {
            let [foot, hip] = [foot, hip].map(|n| skeleton.find(n).expect("a joint"));
            let from = |p: &ModelPose| (p.translation(foot) - p.translation(hip)).with_y(0.0);
            let off = from(&m.person).distance(from(&m.clip));
            assert!(off < 0.005, "{what}: {off} m aside");
        }
    });
}

#[test]
fn arms_and_head_point_as_in_the_clip() {
    each(|what, _, _, _, skeleton, m| {
        for (from, to) in [("ArmL", "ForeL"), ("ForeL", "HandL"), ("ArmR", "ForeR"), ("ForeR", "HandR")] {
            if what.ends_with("grip") {
                continue; // the hands go together there
            }
            let [a, b] = [from, to].map(|n| skeleton.find(n).expect("a joint"));
            let way = |p: &ModelPose| (p.translation(b) - p.translation(a)).normalize();
            let off = way(&m.person).angle_between(way(&m.clip)).to_degrees();
            assert!(off < 0.5, "{what}: {from} points {off} degrees elsewhere");
        }
        let head = skeleton.find("Skull").expect("a head");
        assert!(m.person.rotation(head).angle_between(m.clip.rotation(head)) < 1e-3, "{what}: the head turned");
    });
}

#[test]
fn hands_on_one_grip_stay_as_far_apart_as_in_the_clip() {
    let mut near = 0;
    each(|what, _, _, _, skeleton, m| {
        let [a, b] = ["HandL", "HandR"].map(|n| skeleton.find(n).expect("a hand"));
        let apart = |p: &ModelPose| p.translation(b) - p.translation(a);
        if what.ends_with("grip") && apart(&m.clip).length() < joint_map().hands_together.0 {
            near += 1;
            let off = apart(&m.person).distance(apart(&m.clip));
            assert!(off < 0.003, "{what}: {off} m");
        }
    });
    assert_eq!(near, people().len(), "the grip holds the hands together");
}

#[test]
fn the_mesh_keeps_the_persons_size_and_a_taller_one_stands_taller() {
    let mut tops = Vec::new();
    each(|what, model, person, rig, skeleton, m| {
        if what.ends_with("standing") {
            let mesh = skinned(model, person, rig, skeleton, &m.person);
            let top = |v: &mut dyn Iterator<Item = f32>| v.fold(f32::MIN, f32::max);
            let (now, own) = (top(&mut mesh.iter().map(|p| p.y)), top(&mut person.positions.iter().map(|p| p[1])));
            assert!((now - own).abs() < 0.03, "{what}: {now} m tall, made {own} m");
            tops.push(now);
        }
    });
    assert!(tops[1] < tops[0] && tops[0] < tops[2], "{tops:?}");
}

#[test]
fn a_skeleton_without_a_map_is_an_error() {
    let (model, (skeleton, _)) = (made_up(), game());
    let person = evaluate(&model, &HumanShape::default());
    assert!(rig(&model, &person, &joint_map(), &skeleton, &RigMap::default()).is_err());
}

/// The real model, once the converter has written it: what the map misses, how the fit comes out, what it costs.
#[test]
#[ignore = "measurement: needs target/human/gnm_body.sfhuman"]
fn measure_the_real_model_on_the_made_up_skeleton() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../target/human/gnm_body.sfhuman");
    let model = HumanModel::from_bytes(&std::fs::read(path).expect("the converted model")).expect("a model");
    let (joints, (skeleton, map)) = (joint_map(), game());
    let mapped = |name: &str| joints.bones.iter().any(|(j, _)| j == name);
    println!("joints without a bone: {:?}", model.joints.iter().filter(|j| !mapped(&j.name)).map(|j| &j.name).collect::<Vec<_>>());
    println!("bones without a joint: {:?}", joints.bones.iter().filter(|(j, _)| model.joint(j).is_none()).collect::<Vec<_>>());
    // Four joints a finger: is the last one the tip, or the first one in the palm? The lengths say it.
    for j in model.joints.iter().filter(|j| j.name.starts_with("left_hand_")) {
        let from = j.parent.map_or(Vec3::ZERO, |p| Vec3::from(model.joints[usize::from(p)].position));
        println!("{} {:.1} mm from its parent", j.name, Vec3::from(j.position).distance(from) * 1000.0);
    }
    let person = evaluate(&model, &HumanShape::default());
    let start = std::time::Instant::now();
    let rig = rig(&model, &person, &joints, &skeleton, &map).expect("a rig");
    println!("fit in {:.2} ms, scale {:.3}", start.elapsed().as_secs_f32() * 1000.0, rig.scale);
    for (what, pose) in clip(&skeleton) {
        let start = std::time::Instant::now();
        let m = moved(&skeleton, &rig, &pose);
        let took = start.elapsed().as_secs_f32() * 1e6;
        let mesh = skinned(&model, &person, &rig, &skeleton, &m.person);
        let (low, high) = mesh.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
        println!("{what}: from {low:.3} to {high:.3} m, pose in {took:.0} us");
    }
}
