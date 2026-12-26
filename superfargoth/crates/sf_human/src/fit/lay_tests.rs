use std::sync::Arc;

use glam::Quat;

use super::super::tests::{faults, people};
use super::super::{Wardrobe, bind, wear};
use super::*;
use crate::races::OldJoint;
use crate::sample;

fn map() -> JointMap {
    ron::from_str(&sf_base::FRAMEWORK.read("framework/human/gnm_joints.ron").unwrap()).unwrap()
}

fn model() -> HumanModel {
    let mut m = sample::made_up();
    m.add_parts(&Parts::framework().unwrap());
    m
}

/// Another body: arms held level, a fifth wider and shorter by a sixth.
fn otherwise(model: &HumanModel, p: [f32; 3], joint: usize) -> [f32; 3] {
    let mut p = Vec3::from(p);
    for (arm, turn) in [("left_arm", 0.78), ("right_arm", -0.78)] {
        let root = usize::from(model.joint(arm).unwrap());
        let mut j = Some(joint);
        while let Some(at) = j {
            if at == root {
                let shoulder = Vec3::from(model.joints[root].position);
                p = shoulder + Quat::from_rotation_z(turn) * (p - shoulder);
            }
            j = model.joints[at].parent.map(usize::from);
        }
    }
    (p * Vec3::new(1.2, 0.84, 1.2)).to_array()
}

/// The model's joint is this one of the old body's, which lacks `spine_2`.
fn old_joint(model: &HumanModel, j: u16) -> u16 {
    let gone = model.joint("spine_2").unwrap();
    if j >= gone { j - 1 } else { j }
}

fn old_part(model: &HumanModel, positions: &[[f32; 3]], skin: &[SkinVertex], triangles: Vec<[u32; 3]>) -> OldPart {
    let strongest = |s: &SkinVertex| usize::from(s.joints.iter().zip(s.weights).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0.to_owned());
    OldPart {
        positions: positions.iter().zip(skin).map(|(&p, s)| otherwise(model, p, strongest(s))).collect(),
        skin: skin.iter().map(|s| SkinVertex { joints: s.joints.map(|j| old_joint(model, j)), weights: s.weights }).collect(),
        triangles,
        ..OldPart::default()
    }
}

fn old_body(model: &HumanModel) -> OldBody {
    let map = map();
    let joints = model.joints.iter().enumerate().filter(|(_, j)| j.name != "spine_2");
    OldBody {
        joints: joints
            .map(|(i, j)| OldJoint {
                parent: j.parent.map(|p| old_joint(model, p)),
                bone: map.bones.iter().find(|(n, _)| *n == j.name).map(|(_, b)| *b),
                position: otherwise(model, j.position, i),
            })
            .collect(),
        parts: vec![old_part(model, &model.positions, &model.skin, model.surfaces[0].triangles.iter().map(|t| t.map(|c| model.corners[c as usize].vertex)).collect())],
    }
}

/// A garment of the wardrobe as if it had been made for the old body, laid back; and the one it should be.
fn laid(model: &HumanModel, name: &str, stiff: bool) -> (Garment, Garment, Wardrobe) {
    let wardrobe = Wardrobe::framework().unwrap();
    let want = wardrobe.garment(model, name).unwrap().unwrap();
    let skin = bind(model, &Arc::new(want.clone()), &wardrobe.fit).unwrap().skin;
    let piece = OldPiece { part: old_part(model, &want.positions, &skin, want.triangles.clone()), stiff, paint: None };
    let made = Garment { name: name.to_owned(), over: want.over.clone(), layer: want.layer, ..Garment::default() };
    let got = lay(model, &map(), &Parts::framework().unwrap(), &old_body(model), &[piece], made, &wardrobe.lay).unwrap();
    (got, want, wardrobe)
}

#[test]
fn clothes_of_another_body_land_where_they_belong() {
    let model = model();
    for name in ["shirt", "trousers", "boots", "cuirass", "helmet"] {
        let (got, want, _) = laid(&model, name, false);
        let off = got.positions.iter().zip(&want.positions).map(|(a, b)| Vec3::from(*a).distance(Vec3::from(*b))).fold(0.0, f32::max);
        println!("{name}: {:.1} mm", off * 1e3);
        // A foot's bone runs aslant, and this body is lower but deeper: no turn and size along the bone undoes that wholly.
        let limit = if name == "boots" { 0.025 } else { 0.02 };
        assert!(off < limit, "{name} is off by {off} m");
        assert!(got.normals.iter().all(|n| (Vec3::from(*n).length() - 1.0).abs() < 1e-3));
    }
}

#[test]
fn and_then_fit_every_body() {
    let model = model();
    for (names, stiff) in [(&["shirt", "trousers"][..], false), (&["boots"], false), (&["cuirass"], true)] {
        let pieces: Vec<_> = names.iter().map(|n| laid(&model, n, stiff)).collect();
        let settings = pieces[0].2.fit;
        let bound: Vec<_> = pieces.into_iter().map(|(got, ..)| Arc::new(bind(&model, &Arc::new(got), &settings).unwrap())).collect();
        for (who, shape) in people() {
            let body = evaluate(&model, &shape);
            let worn = wear(&model, &body, &bound, &settings).unwrap();
            assert_eq!(faults(&model, &body, &worn, &settings, |_| Quat::IDENTITY, |_| true), (0, 0), "{names:?} on {who}");
        }
    }
}

/// Two pieces that met at a joint still meet; a box keeps its edges; one of another skeleton is refused.
#[test]
fn seams_edges_and_strangers() {
    let model = model();
    let body = old_body(&model);
    let on = |name: &str| SkinVertex { joints: [old_joint(&model, model.joint(name).unwrap()), 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] };
    let sheet = |joint: &str, z: f32| OldPart {
        positions: vec![[0.2, 0.42, 0.1], [0.3, 0.42, 0.1], [0.2, 0.42 + z, 0.1 + z]],
        skin: vec![on(joint); 3],
        triangles: vec![[0, 1, 2]],
        ..OldPart::default()
    };
    let cloth = [OldPiece { part: sheet("left_leg", 0.1), stiff: true, paint: Some(Paint { picture: "cloth/a.dds".to_owned(), ..Paint::default() }) }, OldPiece { part: sheet("left_knee", -0.1), stiff: false, paint: None }];
    let wardrobe = Wardrobe::framework().unwrap();
    let parts = Parts::framework().unwrap();
    let made = || Garment { name: "breeches".to_owned(), ..Garment::default() };
    let got = lay(&model, &map(), &parts, &body, &cloth, made(), &LaySettings { crease: 30.0, ..wardrobe.lay }).unwrap();
    assert_eq!(got.positions[..2], got.positions[3..5]);
    assert_eq!(got.plates, [vec![0, 1, 2]]);
    assert_eq!(got.uvs.len(), 6);
    assert_eq!((got.paints.len(), &got.painted[..]), (1, &[Some(0), None][..]));
    let mut strange = body.clone();
    strange.joints.iter_mut().for_each(|j| j.bone = None);
    assert!(lay(&model, &map(), &parts, &strange, &cloth, made(), &wardrobe.lay).is_err());
    let mut broken = cloth.clone();
    broken[0].part.skin.pop();
    assert!(lay(&model, &map(), &parts, &body, &broken, made(), &wardrobe.lay).is_err());
}
