use glam::Vec3;

use crate::sample::made_up;
use crate::{Deltas, FileError, HumanModel, HumanShape, Mix, ModelError, Shape, ShapeKind, evaluate};

fn person(weights: &[(&str, f32)]) -> HumanShape {
    HumanShape(weights.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect())
}

fn top(points: &[[f32; 3]]) -> f32 {
    points.iter().fold(f32::MIN, |m, p| m.max(p[1]))
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn the_made_up_human_is_whole_and_stands_as_the_framework_asks() {
    let m = made_up();
    m.check().unwrap();
    let at = |j: &str| m.joints[usize::from(m.joint(j).unwrap())].position;
    assert!(at("head")[1] > at("hips")[1], "Y up");
    assert!(at("left_toe_base")[2] > at("left_foot")[2], "facing +Z");
    assert!(at("left_hand")[0] > 0.0 && at("right_hand")[0] < 0.0, "its left at +X");
    for (i, &j) in m.mirror.iter().enumerate() {
        assert_eq!(m.mirror[j as usize] as usize, i, "the mirror of the mirror");
    }
}

#[test]
fn with_no_weights_the_template_comes_back_with_normals_that_point_outward() {
    let m = made_up();
    let e = evaluate(&m, &HumanShape::default());
    assert_eq!(e.positions, m.positions);
    assert_eq!(e.joints, m.joints.iter().map(|j| j.position).collect::<Vec<_>>());
    assert!(e.ignored.is_empty());
    for g in &m.groups {
        let of = |i: u32| Vec3::from_array(e.positions[i as usize]);
        let count: f32 = g.vertices.iter().map(|_| 1.0).sum();
        let middle = g.vertices.iter().map(|&i| of(i)).sum::<Vec3>() / count;
        for &i in &g.vertices {
            let n = Vec3::from_array(e.normals[i as usize]);
            assert!((n.length() - 1.0).abs() < 1e-5);
            // Across the tube only: a bent leg's middle is not in the middle of each ring.
            if g.name == "head" || g.name == "torso" {
                assert!(n.dot(of(i) - middle) > 0.0, "{} vertex {i} looks inward", g.name);
            }
        }
    }
}

#[test]
fn a_shape_moves_vertices_and_joints_together_and_twice_the_weight_twice_as_far() {
    let m = made_up();
    let rest = evaluate(&m, &person(&[]));
    for w in [0.5, 1.0, -0.5] {
        let e = evaluate(&m, &person(&[("skel_left_knee", w)]));
        assert!(close(top(&e.positions), top(&rest.positions) + 0.2 * w));
        let head = usize::from(m.joint("head").unwrap());
        assert!(close(e.joints[head][1], rest.joints[head][1] + 0.2 * w));
    }
}

#[test]
fn a_mix_sets_its_shapes_and_adds_to_what_is_set() {
    let m = made_up();
    let both = evaluate(&m, &person(&[("skel_left_knee", 0.5), ("skel_right_knee", 0.5)]));
    assert_eq!(evaluate(&m, &person(&[("legs", 0.5)])), both);
    let more = evaluate(&m, &person(&[("legs", 0.25), ("skel_left_knee", 0.25), ("skel_right_knee", 0.25)]));
    assert_eq!(more, both);
}

#[test]
fn unknown_names_and_weights_that_are_no_numbers_are_left_out_and_told() {
    let m = made_up();
    let e = evaluate(&m, &person(&[("gone in the new model", 1.0), ("body_000", f32::NAN)]));
    assert_eq!(e.ignored, ["gone in the new model", "body_000"]);
    assert_eq!(e.positions, m.positions);
}

#[test]
fn the_last_weight_of_a_name_counts_as_in_the_key() {
    let m = made_up();
    let twice = person(&[("body_000", 3.0), ("body_000", 1.0)]);
    let once = person(&[("body_000", 1.0)]);
    assert_eq!(evaluate(&m, &twice), evaluate(&m, &once));
    assert_eq!(twice.key(), once.key());
}

#[test]
fn a_shape_from_beside_the_model_works_like_its_own() {
    let mut m = made_up();
    let crown = u32::try_from((0..m.positions.len()).max_by(|&a, &b| m.positions[a][1].total_cmp(&m.positions[b][1])).unwrap()).unwrap();
    let horn = Shape {
        name: "horn".to_owned(),
        kind: ShapeKind::Extra,
        vertices: Deltas::sparse([(crown, [0.0, 0.3, 0.0])]),
        joints: Deltas::default(),
    };
    m.add_shape(horn.clone()).unwrap();
    m.add_shape(horn).unwrap();
    m.check().unwrap();
    assert!(close(top(&evaluate(&m, &person(&[("horn", 1.0)])).positions), 2.04));

    let stranger = Shape { name: "stranger".to_owned(), kind: ShapeKind::Extra, vertices: Deltas::sparse([(9999, [1.0; 3])]), joints: Deltas::default() };
    assert_eq!(m.add_shape(stranger), Err(ModelError::Shape("stranger".to_owned())));
    let lost = Mix { name: "lost".to_owned(), parts: vec![("nowhere".to_owned(), 1.0)] };
    assert!(matches!(m.add_mix(lost), Err(ModelError::Part { .. })));
    m.add_mix(Mix { name: "devil".to_owned(), parts: vec![("horn".to_owned(), 0.5)] }).unwrap();
    assert!(close(top(&evaluate(&m, &person(&[("devil", 1.0)])).positions), 1.89));
}

#[test]
fn deltas_keep_their_offsets_and_leave_out_what_stands_still() {
    let mut offsets = vec![[0.0; 3]; 100];
    offsets[7] = [0.1, -0.05, 0.000_01];
    offsets[42] = [-0.02, 0.0, 0.03];
    let few = Deltas::whole(&offsets, 1e-6);
    assert_eq!(few.len(), 2);
    let mut to = vec![[0.0; 3]; 100];
    few.add_to(&mut to, 2.0);
    for (a, b) in to.iter().flatten().zip(offsets.iter().flatten()) {
        assert!((a - 2.0 * b).abs() < 4e-6, "{a} for {b}");
    }
    let all = Deltas::whole(&vec![[0.01; 3]; 100], 1e-6);
    assert_eq!(all.len(), 100);
    let twice = Deltas::sparse([(3, [0.1, 0.0, 0.0]), (1, [0.0, 0.1, 0.0]), (3, [0.1, 0.0, 0.0])]);
    let named: Vec<_> = twice.iter().collect();
    assert_eq!(named.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [1, 3]);
    assert!(close(named[1].1[0], 0.2));
}

#[test]
fn the_file_brings_the_same_model_back() {
    let m = made_up();
    assert_eq!(HumanModel::from_bytes(&m.to_bytes().unwrap()).unwrap(), m);
}

#[test]
fn a_broken_file_is_an_error_and_never_a_panic() {
    let good = made_up().to_bytes().unwrap();
    assert!(matches!(HumanModel::from_bytes(b"nothing"), Err(FileError::Magic)));
    let mut newer = good.clone();
    newer[8] = 200;
    assert!(matches!(HumanModel::from_bytes(&newer), Err(FileError::Version { found: 200 })));
    for cut in (0..good.len()).step_by(13) {
        assert!(HumanModel::from_bytes(&good[..cut]).is_err(), "cut at {cut}");
    }
    // A flipped byte may still be a model (another number): then it can be evaluated.
    let all = person(&[("skel_left_knee", 1.0), ("body_000", 1.0), ("face_000", 1.0), ("mouth_open", 1.0), ("legs", 1.0)]);
    for at in 12..good.len() {
        for bit in [1, 0x80] {
            let mut bad = good.clone();
            bad[at] ^= bit;
            if let Ok(m) = HumanModel::from_bytes(&bad) {
                let _ = evaluate(&m, &all);
            }
        }
    }
}
