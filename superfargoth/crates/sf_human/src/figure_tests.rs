use std::collections::HashMap;

use glam::{Mat4, Vec3};
use sf_character::AssembledMesh;

use crate::sample::made_up;
use crate::{Deltas, EvaluatedHuman, HumanFigure, HumanLook, HumanModel, HumanShape, LookError, Mix, Shape, ShapeKind, SurfaceLook, evaluate, figure};

fn person(weights: &[(&str, f32)]) -> HumanShape {
    HumanShape(weights.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect())
}

fn look(live: &[&str]) -> HumanLook {
    HumanLook { live: live.iter().map(|n| (*n).to_owned()).collect(), ..HumanLook::default() }
}

/// The made-up human whose left foot can stamp: only its lowest ring moves, so the leg above is cut in two.
fn stamping() -> HumanModel {
    let mut m = made_up();
    let sole: Vec<_> = (0..).zip(&m.positions).filter(|(_, p)| p[0] > 0.0 && p[1] < 0.04).map(|(i, _)| (i, [0.0, -0.03, 0.05])).collect();
    assert_eq!(sole.len(), 4);
    m.add_shape(Shape { name: "stamp".to_owned(), kind: ShapeKind::Expression, vertices: Deltas::sparse(sole), joints: Deltas::default() }).unwrap();
    m
}

fn triangles(mesh: &AssembledMesh) -> usize {
    mesh.indices.len() / 3
}

/// Positions and normals as drawn: joints at the person's places, unturned.
fn drawn(model: &HumanModel, who: &EvaluatedHuman, figure: &HumanFigure, mesh: &AssembledMesh) -> Vec<(Vec3, Vec3)> {
    let palette: Vec<Mat4> = figure
        .outfit
        .joints
        .iter()
        .map(|j| Mat4::from_translation(who.joints[usize::from(model.joint(&j.name).unwrap())].into()) * Mat4::from_cols_array(&j.inverse_bind))
        .collect();
    let at = |(v, s): (&sf_model::Vertex, &sf_model::SkinVertex)| {
        let sum = |f: &dyn Fn(&Mat4) -> Vec3| (0..4).map(|i| f(&palette[usize::from(s.joints[i])]) * s.weights[i]).sum::<Vec3>();
        (sum(&|m| m.transform_point3(v.position.into())), sum(&|m| m.transform_vector3(v.normal.into())))
    };
    mesh.vertices.iter().zip(&mesh.skin).map(at).collect()
}

/// Each triangle by its corners' places in tenths of a millimetre, from its smallest corner on; how often.
fn shape_of(triangles: impl Iterator<Item = [Vec3; 3]>) -> HashMap<[[i32; 3]; 3], usize> {
    #[expect(clippy::cast_possible_truncation, reason = "a person is a few metres")]
    let step = |p: Vec3| (p * 1e4).round().to_array().map(|c| c as i32);
    let mut out = HashMap::new();
    for t in triangles {
        let mut t = t.map(step);
        let first = (0..3).min_by_key(|&i| t[i]).unwrap();
        t.rotate_left(first);
        *out.entry(t).or_default() += 1;
    }
    out
}

fn wanted(model: &HumanModel, who: &EvaluatedHuman) -> HashMap<[[i32; 3]; 3], usize> {
    shape_of(model.surfaces.iter().flat_map(|s| &s.triangles).map(|t| model.vertices_of(*t).map(|v| Vec3::from(who.positions[v]))))
}

#[test]
fn a_surface_is_a_still_part_and_a_live_one_with_every_triangle_once() {
    let m = made_up();
    let f = figure(&m, &evaluate(&m, &HumanShape::default()), &look(&["mouth_open"])).unwrap();
    assert!(f.ignored.is_empty());
    let names: Vec<_> = f.outfit.joints.iter().map(|j| j.name.as_str()).collect();
    assert_eq!(names, m.joints.iter().map(|j| j.name.as_str()).collect::<Vec<_>>(), "in the model's order");
    assert_eq!((f.outfit.merged.len(), f.outfit.morphed.len()), (1, 1));
    let (still, live) = (&f.outfit.merged[0], &f.outfit.morphed[0]);
    // Two bands of four sides and two caps: the head, which touches nothing else.
    assert_eq!((triangles(live), live.vertices.len()), (20, 15));
    assert_eq!(triangles(still) + triangles(live), m.surfaces[0].triangles.len());
    assert!(still.morph_targets.is_empty());
    assert_eq!(live.morph_targets.iter().map(|t| (t.name.as_str(), t.default_weight)).collect::<Vec<_>>(), [("mouth_open", 0.0)]);
    assert_eq!([&still.material.name, &live.material.name], ["skin", "skin"]);
}

#[test]
fn unposed_it_is_the_evaluated_person_whatever_the_weights() {
    let m = stamping();
    for shape in [person(&[]), person(&[("legs", 0.7), ("body_000", 1.0), ("face_000", 0.5)])] {
        let who = evaluate(&m, &shape);
        let f = figure(&m, &who, &look(&["mouth_open", "stamp"])).unwrap();
        let mut found = Vec::new();
        for mesh in f.outfit.meshes() {
            let points = drawn(&m, &who, &f, mesh);
            found.extend(mesh.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| points[i as usize].0)));
            for (at, normal) in points {
                let same = |v: usize| at.distance(who.positions[v].into()) < 1e-5 && normal.distance(who.normals[v].into()) < 1e-5;
                assert!((0..who.positions.len()).any(same), "a point at {at} looking to {normal} is none of the person's");
            }
        }
        assert_eq!(shape_of(found.into_iter()), wanted(&m, &who));
    }
}

#[test]
fn a_live_expression_at_full_weight_is_what_evaluating_it_gives() {
    let m = stamping();
    for (name, body) in [("mouth_open", 0.0), ("stamp", 1.0)] {
        let rest = evaluate(&m, &person(&[("body_000", body)]));
        let goal = evaluate(&m, &person(&[("body_000", body), (name, 1.0)]));
        let f = figure(&m, &rest, &look(&["mouth_open", "stamp"])).unwrap();
        let mut found = Vec::new();
        for mesh in f.outfit.meshes() {
            let mut points = drawn(&m, &rest, &f, mesh);
            if let Some(t) = mesh.morph_targets.iter().position(|t| t.name == name) {
                let block = &mesh.morphs[t * points.len()..(t + 1) * points.len()];
                points.iter_mut().zip(block).for_each(|(p, d)| *p = (p.0 + Vec3::from(d.position), p.1 + Vec3::from(d.normal)));
            }
            for (at, normal) in &points {
                let same = |v: usize| at.distance(goal.positions[v].into()) < 1e-5 && normal.distance(goal.normals[v].into()) < 1e-4;
                assert!((0..goal.positions.len()).any(same), "{name}: a point at {at} looking to {normal} is none of the goal's");
            }
            found.extend(mesh.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| points[i as usize].0)));
        }
        assert_eq!(shape_of(found.into_iter()), wanted(&m, &goal), "{name}");
    }
}

#[test]
#[expect(clippy::float_cmp, reason = "the two sides of the cut are copies, and still is exactly still")]
fn nothing_moves_or_turns_where_the_live_part_meets_the_still_one() {
    let m = stamping();
    let who = evaluate(&m, &person(&[("body_000", 0.5)]));
    let f = figure(&m, &who, &look(&["stamp"])).unwrap();
    let (still, live) = (&f.outfit.merged[0], &f.outfit.morphed[0]);
    // The band that moves, the one above it and the sole.
    assert_eq!(triangles(live), 8 + 8 + 2);
    let (mut met, mut turned) = (0, 0);
    for (v, d) in live.vertices.iter().zip(&live.morphs) {
        let still = still.vertices.iter().filter(|s| s.position == v.position).collect::<Vec<_>>();
        if still.is_empty() {
            turned += usize::from(d.position == [0.0; 3] && d.normal != [0.0; 3]);
        } else {
            met += 1;
            assert!(still.iter().all(|s| s.normal == v.normal), "one normal on both sides of the cut");
            assert_eq!((d.position, d.normal), ([0.0; 3], [0.0; 3]));
        }
    }
    assert!(met >= 4, "the knee's ring is in both parts");
    assert!(turned >= 4, "the ankle's ring stays and its normals turn");
}

#[test]
fn a_live_name_may_be_a_mix_and_one_that_is_no_expression_is_told() {
    let mut m = stamping();
    m.add_mix(Mix { name: "tantrum".to_owned(), parts: vec![("stamp".to_owned(), 0.5), ("mouth_open".to_owned(), 1.0)] }).unwrap();
    let who = evaluate(&m, &HumanShape::default());
    let f = figure(&m, &who, &look(&["wink", "tantrum", "body_000", "legs", "wink", "tantrum"])).unwrap();
    assert_eq!(f.ignored, ["wink", "body_000", "legs"]);
    assert_eq!(f.outfit.morphed.len(), 1);
    let live = &f.outfit.morphed[0];
    assert_eq!(live.morph_targets.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["tantrum"]);
    let farthest = |up: bool| {
        let moved = live.vertices.iter().zip(&live.morphs).filter(|(v, _)| (v.position[1] > 1.0) == up);
        moved.map(|(_, d)| Vec3::from(d.position).length()).fold(0.0, f32::max)
    };
    assert!((farthest(true) - 0.02).abs() < 1e-4, "the mouth by its whole offset");
    assert!((farthest(false) - 0.5 * Vec3::new(0.0, 0.03, 0.05).length()).abs() < 1e-4, "the foot by half");
    // With nothing live there is no part to move.
    let f = figure(&m, &who, &look(&["wink"])).unwrap();
    assert!(f.outfit.morphed.is_empty() && f.ignored == ["wink"]);
}

#[test]
fn a_weight_of_the_person_moves_mesh_and_joints() {
    let m = made_up();
    let made = |shape: &HumanShape| figure(&m, &evaluate(&m, shape), &look(&["mouth_open"])).unwrap().outfit;
    let (rest, tall) = (made(&person(&[])), made(&person(&[("legs", 1.0)])));
    // Each thigh lifts what stands above both knees.
    let top = |o: &sf_character::AssembledOutfit| o.bind_bounds().unwrap().1[1];
    assert!((top(&tall) - top(&rest) - 0.4).abs() < 1e-4);
    let height = |o: &sf_character::AssembledOutfit| -o.joints[usize::from(m.joint("head").unwrap())].inverse_bind[13];
    assert!((height(&tall) - height(&rest) - 0.4).abs() < 1e-4);
    let feet = m.joint("left_foot").unwrap();
    assert_eq!(tall.joints[usize::from(feet)], rest.joints[usize::from(feet)]);
}

#[test]
fn a_person_of_another_model_and_a_model_without_surfaces_are_errors() {
    let m = made_up();
    let mut who = evaluate(&m, &HumanShape::default());
    who.joints.pop();
    assert!(figure(&m, &who, &HumanLook::default()).is_err());
    let bare = HumanModel::default();
    assert!(figure(&bare, &evaluate(&bare, &HumanShape::default()), &HumanLook::default()).is_err());
}

#[test]
fn the_frameworks_look_reads_and_a_wrong_number_is_told() {
    let shipped = HumanLook::framework().unwrap();
    let m = made_up();
    let f = figure(&m, &evaluate(&m, &HumanShape::default()), &shipped).unwrap();
    assert!(!f.outfit.morphed.is_empty(), "the made-up human has a live expression");
    let skin = shipped.surface("skin");
    assert_ne!(skin, shipped.surface("a surface without a row"));
    assert_eq!(f.outfit.merged[0].material.base_color[..3], skin.color);
    let of = |roughness: &str| format!("(live: [], surfaces: [(\"horn\", (color: (0.1, 0.2, 0.3), roughness: {roughness}))], other: (color: (0.5, 0.5, 0.5), roughness: 0.5))");
    let one_more = HumanLook::parse(&of("0.2")).unwrap();
    assert_eq!(one_more.surface("horn"), SurfaceLook { color: [0.1, 0.2, 0.3], roughness: 0.2, ..SurfaceLook::default() });
    assert!(matches!(HumanLook::parse(&of("7.0")), Err(LookError::Number(name)) if name == "horn"));
}

/// Only a surface that takes the person's tone has their colours, in its still and its live part, and each at its own place.
#[test]
fn a_persons_colours_lie_on_the_toned_surface_alone() {
    let m = made_up();
    let mut who = evaluate(&m, &HumanShape::default());
    // Darker from the feet up.
    who.colors = who.positions.iter().map(|p| [1.0 - p[1] / 2.0, 1.0, 0.5]).collect();
    let toned = |toned| HumanLook { surfaces: vec![("skin".to_owned(), SurfaceLook { toned, ..SurfaceLook::default() })], ..look(&["mouth_open"]) };
    let f = figure(&m, &who, &toned(true)).unwrap();
    assert!(f.outfit.has_colors && !f.outfit.morphed.is_empty());
    for mesh in f.outfit.meshes() {
        for ((at, _), v) in drawn(&m, &who, &f, mesh).iter().zip(&mesh.vertices) {
            let wanted = [1.0 - at.y / 2.0, 1.0, 0.5];
            assert!((0..3).all(|c| (f32::from(v.color[c]) / 255.0 - wanted[c]).abs() < 0.004), "{:?} at {at}", v.color);
        }
    }
    assert!(!figure(&m, &who, &toned(false)).unwrap().outfit.has_colors);
    who.colors.pop();
    assert!(figure(&m, &who, &toned(true)).is_err(), "one colour short");
}
