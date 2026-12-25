use std::sync::Arc;

use glam::{Quat, Vec3};

use super::bind::vectors;
use super::surface::{Surface, open_edges, smooth_normals};
use super::wear::{Below, pokes};
use super::*;
use crate::{Corner, Deltas, EvaluatedHuman, HumanModel, HumanShape, VertexGroup, evaluate, sample};

/// The made-up human with every triangle in four, twice: skin much finer than its clothes.
fn fine(m: HumanModel) -> HumanModel {
    finer(m, 2)
}

pub(super) fn finer(mut m: HumanModel, times: u32) -> HumanModel {
    for _ in 0..times {
        let mut middle = std::collections::HashMap::new();
        let mut corners = std::collections::HashMap::new();
        let mut pairs: Vec<[usize; 2]> = Vec::new();
        let old = m.positions.len();
        for s in &mut m.surfaces {
            let mut out = Vec::new();
            for t in &s.triangles {
                let half = [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]].map(|[a, b]| {
                    *corners.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        let (a, b) = (m.corners[a as usize], m.corners[b as usize]);
                        let key = (a.vertex.min(b.vertex), a.vertex.max(b.vertex));
                        let vertex = *middle.entry(key).or_insert_with(|| {
                            pairs.push([key.0 as usize, key.1 as usize]);
                            u32::try_from(old + pairs.len() - 1).unwrap()
                        });
                        m.corners.push(Corner { vertex, uv: [f32::midpoint(a.uv[0], b.uv[0]), f32::midpoint(a.uv[1], b.uv[1])] });
                        u32::try_from(m.corners.len() - 1).unwrap()
                    })
                });
                out.extend([[t[0], half[0], half[2]], [half[0], t[1], half[1]], [half[2], half[1], t[2]], half]);
            }
            s.triangles = out;
        }
        for &[a, b] in &pairs {
            m.positions.push(std::array::from_fn(|c| f32::midpoint(m.positions[a][c], m.positions[b][c])));
            // Half of each; these two never hang on more than two joints together.
            let mut joints: Vec<(u16, f32)> = Vec::new();
            for s in [m.skin[a], m.skin[b]] {
                for (j, w) in s.joints.into_iter().zip(s.weights).filter(|(_, w)| *w > 0.0) {
                    match joints.iter_mut().find(|(k, _)| *k == j) {
                        Some(known) => known.1 += w / 2.0,
                        None => joints.push((j, w / 2.0)),
                    }
                }
            }
            joints.resize(4, (0, 0.0));
            m.skin.push(sf_model::SkinVertex { joints: std::array::from_fn(|k| joints[k].0), weights: std::array::from_fn(|k| joints[k].1) });
        }
        for g in &mut m.groups {
            let more: Vec<u32> = (old..).zip(&pairs).filter(|(_, p)| p.iter().all(|&v| g.vertices.contains(&u32::try_from(v).unwrap()))).map(|(v, _)| u32::try_from(v).unwrap()).collect();
            g.vertices.extend(more);
        }
        for s in &mut m.shapes {
            let mut moved = vec![[0.0; 3]; old];
            s.vertices.add_to(&mut moved, 1.0);
            for &[a, b] in &pairs {
                moved.push(std::array::from_fn(|c| f32::midpoint(moved[a][c], moved[b][c])));
            }
            s.vertices = Deltas::whole(&moved, 0.0);
        }
        m.mirror = Vec::new();
    }
    m.check().unwrap();
    m
}

fn person(shape: &[(&str, f32)]) -> HumanShape {
    HumanShape(shape.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect())
}

/// Thin, as made, heavy, tall, tall and heavy.
pub(super) fn people() -> Vec<(&'static str, HumanShape)> {
    vec![
        ("thin", person(&[("body_000", -1.2)])),
        ("as made", HumanShape::default()),
        ("heavy", person(&[("body_000", 2.5)])),
        ("tall", person(&[("legs", 1.0)])),
        ("tall and heavy", person(&[("legs", 0.7), ("body_000", 2.0), ("face_000", 1.0)])),
    ]
}

pub(super) fn dressed(cloth: &HumanModel, model: &HumanModel, names: &[&str]) -> (Vec<Arc<BoundGarment>>, FitSettings) {
    let wardrobe = Wardrobe::framework().unwrap();
    let parts = crate::Parts::framework().unwrap();
    let parted = |m: &HumanModel| {
        let mut m = m.clone();
        m.add_parts(&parts);
        m
    };
    let (cloth, model) = (&parted(cloth), &parted(model));
    let bound = names.iter().map(|n| Arc::new(bind(model, &Arc::new(wardrobe.garment(cloth, n).unwrap().unwrap()), &wardrobe.fit).unwrap()));
    (bound.collect(), wardrobe.fit)
}

/// Seen skin outside a garment that covers it, and garment points inside the skin; at rest or with `turn` of each joint.
/// Counted on the skin that `at` picks by its place before the pose.
pub(super) fn faults(model: &HumanModel, body: &EvaluatedHuman, worn: &Worn, settings: &FitSettings, turn: impl Fn(&str) -> Quat, at: impl Fn(Vec3) -> bool) -> (usize, usize) {
    let mut place: Vec<(Quat, Vec3)> = Vec::new();
    for (j, joint) in model.joints.iter().enumerate() {
        let at = Vec3::from(body.joints[j]);
        let (r, t) = joint.parent.map_or((Quat::IDENTITY, at), |p| {
            let (r, t) = place[usize::from(p)];
            (r, t + r * (at - Vec3::from(body.joints[usize::from(p)])))
        });
        place.push((r * turn(&joint.name), t));
    }
    let pose = |p: Vec3, s: &sf_model::SkinVertex| -> Vec3 {
        s.joints.iter().zip(s.weights).map(|(&j, w)| (place[usize::from(j)].1 + place[usize::from(j)].0 * (p - Vec3::from(body.joints[usize::from(j)]))) * w).sum()
    };
    let (positions, _) = vectors(body);
    let skin: Vec<Vec3> = positions.iter().zip(&model.skin).map(|(&p, s)| pose(p, s)).collect();
    let (mut through, mut inside) = (0, 0);
    for g in &worn.garments {
        let normals = smooth_normals(&skin, &g.bound.body);
        let below = Surface::new(&skin, &normals, &g.bound.body).unwrap();
        let mut points = vec![Vec3::ZERO; g.bound.rest.len()];
        for (v, &p) in g.bound.point.iter().enumerate() {
            points[p as usize] = pose(g.positions[v].into(), &g.bound.skin[v]);
        }
        let mut rim = vec![false; points.len()];
        for &p in open_edges(&g.bound.triangles).iter().flatten() {
            rim[p as usize] = true;
        }
        let cloth_normals = smooth_normals(&points, &g.bound.triangles);
        let cloth = Surface::new(&points, &cloth_normals, &g.bound.triangles).unwrap();
        through += pokes(&Below { surface: &below, under: &g.bound.under, floor: Vec::new() }, &cloth, &rim, settings.reach).iter().filter(|(v, ..)| !worn.cut[*v] && at(positions[*v])).count();
        inside += points.iter().filter(|&&p| below.height(p, settings.reach).is_some_and(|(h, _)| h < 0.0)).count();
    }
    (through, inside)
}

#[test]
fn nothing_pokes_through_on_any_body() {
    let coarse = sample::made_up();
    for model in [coarse.clone(), fine(coarse.clone())] {
        for names in [&["shirt", "trousers", "hair"][..], &["cuirass"], &["shirt", "cuirass", "trousers"]] {
            let (bound, settings) = dressed(&coarse, &model, names);
            for (who, shape) in people() {
                let body = evaluate(&model, &shape);
                let worn = wear(&model, &body, &bound, &settings).unwrap();
                assert_eq!(faults(&model, &body, &worn, &settings, |_| Quat::IDENTITY, |_| true), (0, 0), "{names:?} on {who}, {} vertices", model.positions.len());
                assert!(worn.garments.iter().flat_map(|g| &g.positions).flatten().all(|c| c.is_finite()));
            }
        }
    }
}

/// Also on a figure of square tubes, where a cloth's edges face no side of the body.
#[test]
fn trousers_hang_on_the_joints_under_them() {
    let model = sample::made_up();
    let (bound, _) = dressed(&model, &model, &["trousers"]);
    for (p, s) in bound[0].garment.positions.iter().zip(&bound[0].skin) {
        for (&j, _) in s.joints.iter().zip(s.weights).filter(|(_, w)| *w > 0.0) {
            let joint = &model.joints[usize::from(j)];
            assert!(p[1] < 0.6 || !joint.name.contains("foot"), "{p:?} hangs on {}", joint.name);
        }
    }
}

#[test]
fn clothes_bend_with_the_limbs() {
    // Cloth as fine as the skin: a coarse one bends in straight pieces, and no fit can help that.
    let model = fine(sample::made_up());
    let (bound, settings) = dressed(&model, &model, &["shirt", "trousers"]);
    let bend = |joint: &str| match joint {
        "left_elbow" => Quat::from_rotation_x(-0.8),
        "right_knee" => Quat::from_rotation_x(0.8),
        _ => Quat::IDENTITY,
    };
    for (who, shape) in people() {
        let body = evaluate(&model, &shape);
        let worn = wear(&model, &body, &bound, &settings).unwrap();
        // Around the bent joints: at hip and shoulder the made-up limbs stick in the trunk and in each other.
        let joints = ["left_elbow", "right_knee"].map(|j| Vec3::from(body.joints[usize::from(model.joint(j).unwrap())]));
        let at = |p: Vec3| joints.iter().any(|j| p.distance(*j) < 0.22);
        assert_eq!(faults(&model, &body, &worn, &settings, bend, at).0, 0, "{who}");
    }
}

/// Over a shirt, on every body: no point of the cuirass is inside the shirt.
#[test]
fn what_is_worn_over_lies_outside() {
    let model = sample::made_up();
    let (bound, settings) = dressed(&model, &model, &["cuirass", "shirt"]);
    for (who, shape) in people() {
        let worn = wear(&model, &evaluate(&model, &shape), &bound, &settings).unwrap();
        let [shirt, cuirass] = &worn.garments[..] else { panic!("two garments") };
        assert_eq!((shirt.bound.garment.name.as_str(), cuirass.bound.garment.name.as_str()), ("shirt", "cuirass"));
        let positions: Vec<Vec3> = shirt.positions.iter().map(|&p| p.into()).collect();
        let normals: Vec<Vec3> = shirt.normals.iter().map(|&p| p.into()).collect();
        let surface = Surface::new(&positions, &normals, &shirt.bound.garment.triangles).unwrap();
        for p in &cuirass.positions {
            assert!(surface.height((*p).into(), settings.reach).is_none_or(|(h, _)| h > 0.0), "{who}");
        }
    }
}

/// A flat square on the chest stays flat on a heavy body when it is a plate, and grows with it.
#[test]
fn a_plate_stays_flat_and_grows() {
    let model = fine(sample::made_up());
    let mut positions = Vec::new();
    for y in [1.0, 1.1, 1.2_f32] {
        positions.extend([-0.12, 0.0, 0.12_f32].map(|x| [x, y, 0.15]));
    }
    let triangles = [0_u32, 1, 3, 4].iter().flat_map(|&i| [[i, i + 1, i + 4], [i, i + 4, i + 3]]).collect();
    let garment = Arc::new(Garment {
        name: "badge".to_owned(),
        normals: vec![[0.0, 0.0, 1.0]; 9],
        uvs: vec![[0.0; 2]; 9],
        positions,
        triangles,
        look: SurfaceLook::default(),
        over: vec!["torso".to_owned()],
        layer: 1,
        plates: vec![(0..9).collect()],
        ..Garment::default()
    });
    let settings = Wardrobe::framework().unwrap().fit;
    let bound = Arc::new(bind(&model, &garment, &settings).unwrap());
    assert!(bound.skin.iter().all(|s| *s == bound.skin[0]), "one joint moves it");
    let worn = wear(&model, &evaluate(&model, &person(&[("body_000", 2.0)])), &[bound], &settings).unwrap();
    let p: Vec<Vec3> = worn.garments[0].positions.iter().map(|&p| p.into()).collect();
    let normal = (p[2] - p[0]).cross(p[6] - p[0]).normalize();
    assert!(p.iter().all(|q| (*q - p[0]).dot(normal).abs() < 1e-3), "{p:?}");
    assert!(p[2].x - p[0].x > 0.26, "{p:?}");
}

#[test]
fn hidden_skin_goes_and_what_shows_stays() {
    let model = fine(sample::made_up());
    let (bound, settings) = dressed(&sample::made_up(), &model, &["shirt"]);
    let body = evaluate(&model, &HumanShape::default());
    let worn = wear(&model, &body, &bound, &settings).unwrap();
    assert!(worn.cut.iter().filter(|c| **c).count() > 50);
    assert!(["head", "left_leg", "right_leg"].iter().flat_map(|g| model.group(g)).all(|&v| !worn.cut[v as usize]));
    let count = |f: &crate::HumanFigure, name: &str| f.outfit.meshes().filter(|m| m.material.name == name).map(|m| m.indices.len() / 3).sum::<usize>();
    let look = crate::HumanLook::framework().unwrap();
    let naked = crate::figure(&model, &body, &look).unwrap();
    let figure = crate::figure_wearing(&model, &body, &look, &worn).unwrap();
    assert!(count(&figure, "skin") < count(&naked, "skin"));
    assert_eq!(count(&figure, "shirt"), worn.garments[0].triangles.len());
    assert_eq!(naked.outfit.joints, figure.outfit.joints, "one palette, so a game's skeleton fits it dressed too");
}

/// The owner's pick: a helmet sits on the head, not on the hair; hair shows where it hangs out, and nowhere through the steel.
#[test]
fn hair_hangs_out_from_under_a_helmet() {
    let model = fine(sample::made_up());
    let (bound, settings) = dressed(&model, &model, &["long_hair", "helmet"]);
    for (who, shape) in people() {
        let body = evaluate(&model, &shape);
        let alone = wear(&model, &body, &bound[1..], &settings).unwrap();
        let worn = wear(&model, &body, &bound, &settings).unwrap();
        let [hair, helmet] = &worn.garments[..] else { panic!("two garments") };
        assert_eq!(helmet.positions, alone.garments[0].positions, "{who}: the hair lifts nothing");
        let low = |g: &WornGarment, v: u32| g.positions[v as usize][1];
        let rim = helmet.triangles.iter().flatten().map(|&v| low(helmet, v)).fold(f32::MAX, f32::min);
        assert!(hair.triangles.len() < hair.bound.garment.triangles.len(), "{who}: what is covered is gone");
        assert!(hair.triangles.iter().any(|t| t.iter().all(|&v| low(hair, v) < rim)), "{who}: the rest hangs out");
        let places: Vec<Vec3> = helmet.positions.iter().map(|&p| p.into()).collect();
        let normals: Vec<Vec3> = helmet.normals.iter().map(|&p| p.into()).collect();
        let steel = Surface::new(&places, &normals, &helmet.bound.garment.triangles).unwrap();
        // The rim is not level to the millimetre.
        for p in hair.triangles.iter().flatten().map(|&v| Vec3::from(hair.positions[v as usize])).filter(|p| p.y > rim + 0.005) {
            assert!(steel.height(p, settings.reach).is_none_or(|(h, _)| h < 0.0), "{who}: {p} stands out");
        }
    }
}

#[test]
fn a_broken_garment_is_refused() {
    let model = sample::made_up();
    let wardrobe = Wardrobe::framework().unwrap();
    let good = wardrobe.garment(&model, "shirt").unwrap().unwrap();
    let refused = |change: &dyn Fn(&mut Garment)| {
        let mut g = good.clone();
        change(&mut g);
        bind(&model, &Arc::new(g), &wardrobe.fit).is_err()
    };
    assert!(refused(&|g| g.triangles.clear()));
    assert!(refused(&|g| g.triangles[0][0] = 9999));
    assert!(refused(&|g| g.positions[0][1] = f32::NAN));
    assert!(refused(&|g| g.over = vec!["wings".to_owned()]));
    let bound = Arc::new(bind(&model, &Arc::new(good.clone()), &wardrobe.fit).unwrap());
    let mut other = model.clone();
    other.positions.push([0.0; 3]);
    other.skin.push(other.skin[0]);
    other.groups.push(VertexGroup { name: "more".to_owned(), vertices: vec![] });
    assert!(wear(&other, &evaluate(&other, &HumanShape::default()), &[bound], &wardrobe.fit).is_err());
}
