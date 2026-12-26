//! Pulls on a sheet of skin with a flap folded back over it, on both sides of the body.

use std::collections::BTreeMap;

use sf_model::SkinVertex;

use crate::pulls::{Handle, Pull, PullError};
use crate::races::Races;
use crate::{Corner, HumanModel, HumanShape, Joint, ShapeKind, Surface, VertexGroup, evaluate, sample};

// tunables: const (fixture: a strip of skin, 1 cm squares)
const CELL: f32 = 0.01;
const ROWS: u16 = 21;
const COLUMNS: u16 = 7;

/// A strip that goes up for 10 squares and folds back down 1 cm in front of itself: its end is near its start through the air, 20 cm along the skin.
fn folded() -> HumanModel {
    let mut m = HumanModel { name: "fold".into(), joints: vec![Joint { name: "root".into(), parent: None, position: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0] }], ..HumanModel::default() };
    let mut triangles = Vec::new();
    for side in [1.0, -1.0] {
        let first = u32::try_from(m.positions.len()).unwrap();
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let (up, z) = if row <= 10 { (row, 0.0) } else { (20 - row, CELL) };
                m.positions.push([side * (0.05 + f32::from(column) * CELL), f32::from(up) * CELL, z]);
                m.skin.push(SkinVertex { joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] });
            }
        }
        let at = |row: u16, column: u16| first + u32::from(row * COLUMNS + column);
        for row in 0..ROWS - 1 {
            for column in 0..COLUMNS - 1 {
                let quad = [at(row, column), at(row, column + 1), at(row + 1, column + 1), at(row + 1, column)];
                triangles.extend([[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]]);
            }
        }
    }
    let all: Vec<u32> = (0..u32::try_from(m.positions.len()).unwrap()).collect();
    m.corners = all.iter().map(|&vertex| Corner { vertex, uv: [0.0; 2] }).collect();
    m.surfaces = vec![Surface { name: "skin".into(), triangles }];
    m.groups = vec![VertexGroup { name: "flap".into(), vertices: all }];
    m.check().unwrap();
    m
}

fn pull(within: &[&str], pick: [f32; 3], by: [f32; 3], reach: f32) -> Pull {
    Pull { within: within.iter().map(|g| (*g).to_owned()).collect(), handles: vec![Handle { on: Vec::new(), pick, by, reach }], both_sides: true }
}

fn moves(model: &HumanModel, name: &str) -> BTreeMap<usize, [f32; 3]> {
    model.shape(name).unwrap().vertices.iter().filter(|(_, d)| d.iter().any(|c| c.abs() > 1e-6)).collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn the_skin_behind_a_fold_stays_and_both_sides_move_as_in_a_mirror() {
    let mut model = folded();
    let half = model.positions.len() / 2;
    // The free end's outer corner: lowest, in front, outermost.
    let pulls = [("point".to_owned(), pull(&["flap"], [1.0, -1.0, 5.0], [0.02, -0.03, 0.01], 0.05))].into();
    assert!(model.add_pulls(&pulls).is_empty());
    model.check().unwrap();
    assert_eq!(model.shape("point").unwrap().kind, ShapeKind::Extra);
    let moved = moves(&model, "point");
    let grip = usize::from(ROWS * COLUMNS) - 1;
    let tip = moved[&grip];
    assert!(near(tip[0], 0.02) && near(tip[1], -0.03) && near(tip[2], 0.01), "{tip:?}");
    assert!(!moved.contains_key(&usize::from(COLUMNS - 1)), "1 cm through the air, 20 along the skin");
    for (&v, d) in moved.iter().filter(|(v, _)| **v < half) {
        let other = moved[&(v + half)];
        assert!(near(d[0], -other[0]) && near(d[1], other[1]) && near(d[2], other[2]), "{v}: {d:?} {other:?}");
    }
    assert_eq!(moved.keys().filter(|v| **v < half).count() * 2, moved.len());
}

/// A flat sheet: the way over the triangles is as long as the straight one, whichever way they are cut.
#[test]
fn half_way_out_the_skin_follows_by_half() {
    let mut model = folded();
    let mut one = pull(&["flap"], [-1.0, -1.0, 5.0], [0.0, 0.0, 0.1], 0.1);
    one.both_sides = true;
    assert!(model.add_pulls(&[("p".to_owned(), one)].into()).is_empty());
    let moved = moves(&model, "p");
    // The inner corner of the free end is the grip; 3 across and 4 up is 5 cm away.
    let at = |row: u16, column: u16| moved[&usize::from(row * COLUMNS + column)][2];
    assert!(near(at(20, 0), 0.1));
    for (row, column) in [(16, 3), (17, 4), (15, 0)] {
        assert!((at(row, column) - 0.05).abs() < 0.002, "{row} {column}: {}", at(row, column));
    }
}

#[test]
fn only_the_group_moves_and_a_model_without_it_says_so() {
    let mut model = folded();
    model.groups.push(VertexGroup { name: "edge".into(), vertices: vec![0, 1] });
    let pulls = [
        ("nudge".to_owned(), pull(&["snout", "edge"], [1.0, 0.0, 0.0], [0.0, 0.01, 0.0], 0.05)),
        ("snout".to_owned(), pull(&["snout"], [0.0, 0.0, 1.0], [0.0, 0.0, 0.1], 0.05)),
    ]
    .into();
    let left_out = model.add_pulls(&pulls);
    assert_eq!(left_out, [PullError::Nowhere { pull: "snout".into(), groups: vec!["snout".into()] }]);
    assert_eq!(moves(&model, "nudge").into_keys().collect::<Vec<_>>(), [0, 1], "nothing on the other side to pull");
    assert_eq!(model.add_pulls(&pulls)[0], PullError::Taken("nudge".into()), "a shape that is there stays");
}

#[test]
fn numbers_that_cannot_be_are_refused_in_the_file() {
    let read = |handle: &str| ron::from_str::<Pull>(&format!("(within: [\"a\"], handles: [({handle})])"));
    assert!(read("pick: (1, 0, 0), by: (0, 0.1, 0), reach: 0.05").unwrap().both_sides);
    for bad in ["pick: (0, 0, 0), by: (0, 0.1, 0), reach: 0.05", "pick: (1, 0, 0), by: (0, inf, 0), reach: 0.05", "pick: (1, 0, 0), by: (0, 0.1, 0), reach: 0", "pick: (1, 0, 0), by: (0, 0.1, 0), reach: NaN"] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_handle_takes_hold_in_its_own_groups_and_the_skin_beyond_follows() {
    let mut model = folded();
    model.groups.push(VertexGroup { name: "spot".into(), vertices: vec![24] });
    let mut one = pull(&["flap"], [0.0, 0.0, 1.0], [0.0, 0.0, 0.1], 0.03);
    one.handles[0].on = vec!["wart".into(), "spot".into()];
    assert!(model.add_pulls(&[("p".to_owned(), one)].into()).is_empty());
    let moved = moves(&model, "p");
    assert!(near(moved[&24][2], 0.1) && moved.contains_key(&25) && moved.contains_key(&31));
}

/// The framework's own: each does something to a body, and none reaches below the neck.
#[test]
fn the_frameworks_pulls_change_a_head() {
    let races = Races::framework().unwrap();
    assert!(!races.pulls.is_empty());
    let mut model = sample::made_up();
    assert_eq!(model.add_pulls(&races.pulls), []);
    model.check().unwrap();
    let plain = evaluate(&model, &HumanShape::default());
    for name in races.pulls.keys() {
        let person = evaluate(&model, &HumanShape(vec![(name.clone(), 1.0)]));
        let same = |v: usize| (0..3).all(|c| near(plain.positions[v][c], person.positions[v][c]));
        let moved: Vec<usize> = (0..plain.positions.len()).filter(|&v| !same(v)).collect();
        assert!(!moved.is_empty() && moved.iter().all(|&v| plain.positions[v][1] > 1.45), "{name}: {moved:?}");
        assert_eq!(plain.joints, person.joints);
    }
}
