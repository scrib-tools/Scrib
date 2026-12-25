//! A made-up head model whose people are known, and old heads made from them: the right numbers must be found again.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3};
use sf_records::RecordDb;

use super::*;
use crate::measures::{Book, Point};
use crate::{Corner, Deltas, HumanModel, HumanShape, Joint, Shape, ShapeKind, Surface, VertexGroup, evaluate};

pub(super) const NUMBERS: usize = 6;

/// An egg with a nose, `rows` by `rows * 2`, open at the neck; the corners of a denser or thinner one lie on the same face.
type Mesh = (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<[u32; 3]>);

fn egg(rows: u16) -> Mesh {
    let columns = rows * 2;
    let (mut positions, mut uvs, mut triangles) = (Vec::new(), Vec::new(), Vec::new());
    for r in 0..=rows {
        for c in 0..=columns {
            let (v, u) = (f32::from(r) / f32::from(rows), f32::from(c) / f32::from(columns));
            // Down to 0.85 of the way: there is no chin's underside. u = 0.5 looks ahead.
            let (down, round) = (0.02 + v * 0.83 * PI, (u - 0.5) * TAU);
            let side = Vec3::new(down.sin() * round.sin(), down.cos(), down.sin() * round.cos());
            let mut p = side * Vec3::new(0.075, 0.12, 0.095);
            p.z += 0.025 * bump(p, Vec3::new(0.0, -0.01, 0.095), 0.02);
            positions.push((p + Vec3::Y * 1.65).to_array());
            uvs.push([u, v]);
        }
    }
    let at = |r: u16, c: u16| u32::from(r) * (u32::from(columns) + 1) + u32::from(c);
    for (r, c) in (0..rows).flat_map(|r| (0..columns).map(move |c| (r, c))) {
        triangles.push([at(r, c), at(r + 1, c), at(r + 1, c + 1)]);
        triangles.push([at(r, c), at(r + 1, c + 1), at(r, c + 1)]);
    }
    (positions, uvs, triangles)
}

pub(super) fn bump(p: Vec3, at: Vec3, wide: f32) -> f32 {
    (-(p - at).length_squared() / (2.0 * wide * wide)).exp()
}

/// What each number does to a place, about 3 to 6 mm at 1.
pub(super) fn offset(number: usize, p: [f32; 3]) -> Vec3 {
    let p = Vec3::from_array(p) - Vec3::Y * 1.65;
    let ahead = |y, wide| bump(p, Vec3::new(0.0, y, 0.095), wide);
    match number {
        0 => Vec3::Z * 0.006 * ahead(-0.01, 0.02),
        1 => Vec3::X * p.x * 0.06 * (1.0 - p.y / 0.12),
        2 => Vec3::Z * 0.005 * ahead(-0.08, 0.03),
        3 => Vec3::Z * 0.004 * ahead(0.04, 0.03),
        4 => Vec3::X * (p.x * 14.0).tanh() * 0.004 * bump(p.with_x(0.0), Vec3::new(0.0, -0.02, 0.05), 0.04),
        _ => Vec3::Y * p.y * 0.04,
    }
}

pub(super) fn model() -> HumanModel {
    let (positions, uvs, triangles) = egg(36);
    let count = u32::try_from(positions.len()).unwrap();
    let mut m = HumanModel {
        name: "egg".to_owned(),
        skin: vec![sf_model::SkinVertex { joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }; positions.len()],
        joints: vec![Joint { name: "head".to_owned(), parent: None, position: [0.0, 1.6, 0.0], rotation: [0.0, 0.0, 0.0, 1.0] }],
        corners: (0..count).zip(&uvs).map(|(vertex, uv)| Corner { vertex, uv: *uv }).collect(),
        surfaces: vec![Surface { name: "skin".to_owned(), triangles }],
        groups: ["head", "skin"].map(|g| VertexGroup { name: g.to_owned(), vertices: (0..count).collect() }).into(),
        positions,
        ..HumanModel::default()
    };
    for n in 0..NUMBERS {
        let offsets: Vec<[f32; 3]> = m.positions.iter().map(|p| offset(n, *p).to_array()).collect();
        m.shapes.push(Shape { name: format!("face_{n:03}"), kind: ShapeKind::Identity, vertices: Deltas::whole(&offsets, 0.0), joints: Deltas::default() });
    }
    m.check().unwrap();
    m
}

pub(super) fn rule() -> FaceRule {
    let mut db = RecordDb::new();
    register_face_kinds(&mut db).unwrap();
    let source = db.add_source("framework", &[]);
    let done = apply_face_records(&mut db, source).unwrap();
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    // Fewer places than for a real head, so that the tests are quick.
    FaceRule { samples: 500, ..rule_of(&db).unwrap() }
}

/// The points the framework's colours ask for, on the egg.
pub(super) fn book(model: &HumanModel) -> Book {
    let places = [
        ("nose.tip", [0.0, -0.01]), ("nose.root", [0.0, 0.03]), ("chin", [0.0, -0.09]),
        ("cheek.left", [0.045, -0.02]), ("cheek.right", [-0.045, -0.02]), ("nostril.left", [0.03, -0.02]), ("nostril.right", [-0.03, -0.02]),
        ("brow.left", [0.03, 0.05]), ("brow.right", [-0.03, 0.05]), ("lip.above", [0.0, -0.05]), ("lip.below", [0.0, -0.06]),
        ("eye.left.inner", [0.02, 0.02]), ("eye.left.outer", [0.04, 0.02]), ("eye.right.inner", [-0.02, 0.02]), ("eye.right.outer", [-0.04, 0.02]),
    ];
    let nearest = |[x, y]: [f32; 2]| {
        let far = |p: &[f32; 3]| (p[0] - x).powi(2) + (p[1] - 1.65 - y).powi(2) + if p[2] > 0.0 { 0.0 } else { 1.0 };
        (0_u32..).zip(&model.positions).min_by(|a, b| far(a.1).total_cmp(&far(b.1))).unwrap().0
    };
    let point = |at| Point::On { group: "head".to_owned(), at: vec![(nearest(at), 1.0)] };
    Book { points: places.map(|(n, at)| (n.to_owned(), point(at))).into(), ..Book::default() }
}

pub(super) const PERSON: [f32; NUMBERS] = [1.8, -1.2, 1.5, 0.8, -1.4, 0.9];

/// A person as an older game would have them: few triangles, another unit, somewhere else, a picture.
pub(super) fn old_head(rows: u16, numbers: &[f32], turn: Quat) -> OldHead {
    let (positions, uvs, triangles) = egg(rows);
    let to_old = |p: &[f32; 3]| {
        let moved = numbers.iter().enumerate().fold(Vec3::from_array(*p), |q, (n, w)| q + offset(n, *p) * *w);
        (turn * (moved - Vec3::Y * 1.6) * 70.0 + Vec3::new(3.0, 5.0, -2.0)).to_array()
    };
    let (width, height) = (64_u32, 64_u32);
    // Skin, with a dark band at the brows and shadows in one cheek.
    let texel = |x: u32, y: u32| match (x, y) {
        (_, 23..=27) => [40, 25, 15, 255],
        (0..=20, _) => [90, 60, 40, 255],
        _ => [200, 150, 120, 255],
    };
    let rgba = (0..height).flat_map(|y| (0..width).flat_map(move |x| texel(x, y))).collect();
    OldHead { positions: positions.iter().map(to_old).collect(), uvs, triangles, picture: Some(Picture { width, height, rgba }) }
}

/// How far the found face is from the right one: the middle of all skin, in metres, apart from where the head sits.
pub(super) fn off(model: &HumanModel, found: &HumanShape, right: &[f32]) -> f32 {
    let right = HumanShape(right.iter().enumerate().map(|(n, w)| (format!("face_{n:03}"), *w)).collect());
    let (a, b) = (evaluate(model, found), evaluate(model, &right));
    let far: f32 = a.positions.iter().zip(&b.positions).map(|(a, b)| Vec3::from_array(*a).distance(Vec3::from_array(*b))).sum();
    far / f32::from(u16::try_from(a.positions.len()).unwrap())
}

#[test]
fn the_right_numbers_are_found_again_without_any_point() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let found = fitter.fit(&old_head(16, &PERSON, Quat::IDENTITY), &Marks::default()).unwrap();
    println!("{found:?}");
    let (now, average) = (off(&model, &found.person(1.0, 3.0), &PERSON), off(&model, &HumanShape::default(), &PERSON));
    println!("off {:.2} mm, the average face {:.2} mm", now * 1000.0, average * 1000.0);
    assert!(now < 0.001 && now < average / 4.0, "{now} of {average}");
    assert!(found.fits && (found.size - 1.0 / 70.0).abs() < 0.0005, "{found:?}");
    assert!(PERSON.iter().zip(&found.numbers).all(|(a, (_, b))| (a - b).abs() < 0.6), "{found:?}");
}

#[test]
fn few_polygons_say_less_and_stay_nearer_to_the_average() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let fit = |rows| fitter.fit(&old_head(rows, &PERSON, Quat::IDENTITY), &Marks::default()).unwrap();
    let (few, many) = (fit(7), fit(16));
    println!("few {few:?}\nmany {many:?}");
    assert!(few.sure < many.sure && many.sure <= 1.0 && few.sure > 0.0);
    let right = off(&model, &few.person(1.0, 3.0), &PERSON);
    assert!(right < off(&model, &HumanShape::default(), &PERSON), "nearer than the average face: {right}");
}

#[test]
fn points_find_a_head_that_looks_elsewhere() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let turn = Quat::from_rotation_y(2.4) * Quat::from_rotation_x(0.5);
    let old = old_head(16, &PERSON, turn);
    let on = |name: &str| {
        let Point::On { at, .. } = &book.points[name] else { unreachable!() };
        let p = model.positions[at[0].0 as usize];
        let moved = PERSON.iter().enumerate().fold(Vec3::from_array(p), |q, (n, w)| q + offset(n, p) * *w);
        Place::At((turn * (moved - Vec3::Y * 1.6) * 70.0 + Vec3::new(3.0, 5.0, -2.0)).to_array())
    };
    let names = ["nose.tip", "chin", "cheek.left", "cheek.right", "brow.left"];
    let mut marks = Marks(names.map(|n| Mark { point: n.to_owned(), place: on(n), sigma: None }).into());
    marks.0.push(Mark { point: "horn".to_owned(), place: Place::At([0.0; 3]), sigma: None });
    marks.0.push(Mark { point: "head#99999999".to_owned(), place: Place::Picture([0.5, 0.5]), sigma: None });
    let found = fitter.fit(&old, &marks).unwrap();
    println!("{found:?}");
    assert!(off(&model, &found.person(1.0, 3.0), &PERSON) < 0.001, "{found:?}");
    assert_eq!(found.notes.iter().filter(|n| n.contains("left out")).count(), 2, "{:?}", found.notes);
}

#[test]
fn a_pixel_of_a_view_and_a_place_in_the_picture_lead_to_the_same_skin() {
    let old = old_head(16, &[0.0; NUMBERS], Quat::IDENTITY);
    let solid = old::Solid::new(&old);
    // The picture's middle column looks ahead; so does the middle of the front view.
    let by_picture = solid.of_uv(glam::Vec2::new(0.5, 0.5)).unwrap().point;
    let eye = picture::Eye::new(solid.corners.iter().copied(), 0.0, 200);
    let seen = eye.draw(&solid.corners, &solid.triangles);
    let near = seen.iter().flatten().map(|&(t, s)| solid.hit(t, s).point.distance(by_picture)).fold(f32::MAX, f32::min);
    assert!(near < 0.1, "{near} of a head 17 units high");
    let (left, right) = (view(&old, &ViewRule { name: "l".into(), turn: 35.0 }, 64), view(&old, &ViewRule { name: "r".into(), turn: -35.0 }, 64));
    assert!(left.rgb.len() == 64 * 64 * 3 && left != right);
}

#[test]
fn colours_are_read_where_the_new_face_has_them() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let old = old_head(16, &PERSON, Quat::IDENTITY);
    let found = fitter.fit(&old, &Marks::default()).unwrap();
    let is = |name: &str, srgb: [u8; 3]| {
        let near = found.colours[name].iter().zip(srgb).all(|(c, s)| (c - old::to_linear(f32::from(s) / 255.0)).abs() < 0.01);
        assert!(near, "{name}: {:?}", found.colours);
    };
    is("skin", [200, 150, 120]);
    is("brow", [40, 25, 15]);
    assert_eq!(found.colours.len(), rule.colours.len());
    let plain = fitter.fit(&OldHead { picture: None, ..old }, &Marks::default()).unwrap();
    assert!(plain.colours.is_empty() && plain.notes.iter().any(|n| n.contains("no picture")));
}

#[test]
fn a_head_no_human_has_is_said_to_be_one() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let mut old = old_head(16, &[0.0; NUMBERS], Quat::IDENTITY);
    // A snout as long as the head is deep.
    for p in &mut old.positions {
        let at = (Vec3::from_array(*p) - Vec3::new(3.0, 5.0, -2.0)) / 70.0 - Vec3::Y * 0.05;
        p[2] += 70.0 * 0.12 * bump(at.with_z(0.0), Vec3::new(0.0, -0.02, 0.0), 0.04) * if at.z > 0.0 { 1.0 } else { 0.0 };
    }
    let found = fitter.fit(&old, &Marks::default()).unwrap();
    assert!(!found.fits && !found.notes.is_empty(), "{found:?}");
}

#[test]
fn the_file_comes_back_and_stronger_features_stay_human() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let old = old_head(12, &PERSON, Quat::IDENTITY);
    let found = fitter.fit(&old, &Marks::default()).unwrap();
    let again = Likeness::from_text(&found.to_text().unwrap()).unwrap();
    assert!(again.is_for(&fitter.source(&old, &Marks::default())));
    assert!(!again.is_for(&fitter.source(&old_head(13, &PERSON, Quat::IDENTITY), &Marks::default())));
    assert_eq!(again.numbers.len(), NUMBERS);
    assert!(again.person(100.0, rule.farthest).0.iter().all(|(_, w)| w.abs() <= rule.farthest));
    assert!(again.person(0.0, rule.farthest).0.iter().all(|(_, w)| *w == 0.0));
    let page = page(&fitter, &[PageRow { name: "a <b>", old: &old, found: &found }], &[1.0, 1.5], 32, |s| s.rgb[..5].to_vec());
    assert!(page.contains("a &lt;b>") && page.matches("<img").count() == 8);
}

#[test]
fn broken_heads_are_errors() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let good = old_head(6, &PERSON, Quat::IDENTITY);
    let broken = [
        OldHead::default(),
        OldHead { triangles: vec![[0, 1, 999_999]], ..good.clone() },
        OldHead { triangles: vec![[0, 0, 0]], ..good.clone() },
        OldHead { positions: vec![[f32::NAN; 3]; good.positions.len()], ..good.clone() },
        OldHead { picture: Some(Picture { width: 9, height: 9, rgba: vec![0; 3] }), ..good.clone() },
        OldHead { uvs: vec![[0.0; 2]], ..good },
    ];
    assert!(broken.iter().all(|h| fitter.fit(h, &Marks::default()).is_err()));
}

#[test]
fn points_are_read_as_the_detector_script_writes_them() {
    let text = "[\n  (point: \"head#12\", place: View(view: \"front\", at: (10.50, 20.00)), sigma: Some(0.00300)),\n  (point: \"chin\", place: At((1, 2, 3))),\n]\n";
    let marks = Marks::from_text(text).unwrap();
    assert_eq!(marks.0[0].place, Place::View { view: "front".to_owned(), at: [10.5, 20.0] });
    assert_eq!((marks.0[0].sigma, marks.0[1].sigma), (Some(0.003), None));
}
