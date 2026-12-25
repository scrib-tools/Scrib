//! A head fitted elsewhere: this model's own numbers are found from it, whatever the old head could not say.

use glam::{Quat, Vec3};

use super::tests::{NUMBERS, PERSON, book, bump, model, off, offset, old_head, rule};
use super::*;
use crate::HumanModel;

/// The right person as another program would write it: its own unit, turned, somewhere else.
fn fitted(model: &HumanModel, numbers: &[f32]) -> FittedHead {
    let turn = Quat::from_rotation_z(2.9) * Quat::from_rotation_y(-1.1);
    let place = |p: &[f32; 3]| {
        let moved = numbers.iter().enumerate().fold(Vec3::from_array(*p), |q, (n, w)| q + offset(n, *p) * *w);
        (turn * moved * 8.0 + Vec3::new(-1.0, 20.0, 4.0)).to_array()
    };
    FittedHead(model.group("head").iter().map(|&v| place(&model.positions[v as usize])).collect())
}

#[test]
fn a_fitted_head_gives_the_person_that_a_coarse_old_head_could_not() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    // So few polygons that the nose falls between them.
    let old = old_head(7, &PERSON, Quat::IDENTITY);
    let alone = fitter.fit(&old, &Marks::default()).unwrap();
    let found = fitter.follow_head(&old, &Marks::default(), &fitted(&model, &PERSON)).unwrap();
    println!("{found:?}");
    let (with, without) = (off(&model, &found.shown(), &PERSON), off(&model, &alone.shown(), &PERSON));
    println!("off {:.2} mm, without the fitted head {:.2} mm", with * 1000.0, without * 1000.0);
    assert!(with < 0.0005 && with < without / 2.0, "{with} {without}");
    assert!(found.gap.unwrap() < 0.0005 && alone.gap.is_none(), "{found:?}");
    // Size and colours are the old head's, not the fitted one's.
    assert!((found.size - 1.0 / 70.0).abs() < 0.001, "{}", found.size);
    assert!(found.fits && found.colours.len() == rule.colours.len(), "{found:?}");
}

#[test]
fn what_the_body_cannot_make_is_told_as_a_gap() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let old = old_head(12, &[0.0; NUMBERS], Quat::IDENTITY);
    let mut other = fitted(&model, &[0.0; NUMBERS]);
    let plain = fitter.follow_head(&old, &Marks::default(), &other).unwrap();
    for (p, &v) in other.0.iter_mut().zip(model.group("head")) {
        // The whole face pushed out along the fitted head's own depth.
        let at = Vec3::from_array(model.positions[v as usize]) - Vec3::Y * 1.65;
        p[0] += 8.0 * 0.03 * bump(at, Vec3::new(0.0, 0.05, 0.0), 0.08);
    }
    let told = fitter.follow_head(&old, &Marks::default(), &other).unwrap();
    assert!(told.gap.unwrap() > plain.gap.unwrap() + 0.0005, "{:?} {:?}", told.gap, plain.gap);
}

#[test]
fn a_head_of_another_model_is_refused_and_a_new_one_makes_the_file_old() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let (old, marks) = (old_head(7, &PERSON, Quat::IDENTITY), Marks::default());
    let good = fitted(&model, &PERSON);
    let short = FittedHead(good.0[1..].to_vec());
    assert!(matches!(fitter.follow_head(&old, &marks, &short), Err(FitError::Fitted { .. })));
    assert!(matches!(fitter.follow_head(&old, &marks, &FittedHead::default()), Err(FitError::Fitted { .. })));
    let found = Likeness::from_text(&fitter.follow_head(&old, &marks, &good).unwrap().to_text().unwrap()).unwrap();
    assert!(found.is_for(&fitter.source_of(&old, &marks, Some(&good))));
    assert!(!found.is_for(&fitter.source(&old, &marks)));
    assert!(!found.is_for(&fitter.source_of(&old, &marks, Some(&fitted(&model, &[0.0; NUMBERS])))));
}

#[test]
fn only_the_vertices_of_an_obj_are_read() {
    let text = "# a head\no head\nv 1 2.5 -3e-1\nvn 0 0 1\nvt 0 1\n  v 4 5 6 1.0\nf 1 2 2\n";
    assert_eq!(FittedHead::from_obj(text).unwrap().0, [[1.0, 2.5, -0.3], [4.0, 5.0, 6.0]]);
    assert_eq!(FittedHead::from_obj("v 1 2 3\nv 1 2").unwrap_err().line, 2);
    assert!(FittedHead::from_obj("v 1 2 NaN").is_err());
}
