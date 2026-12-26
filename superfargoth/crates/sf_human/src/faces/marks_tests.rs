//! Painted marks: the band at the brows comes over, painted shadow and plain skin do not.

use glam::Quat;

use super::tests::{PERSON, book, model, old_head, rule};
use super::*;
use crate::races::Tint;

/// The mean lightness factor of the vertices whose template place `inside` holds: height over the middle of the head, and how far to its left.
fn mean(model: &crate::HumanModel, factors: &[[f32; 3]], inside: impl Fn(f32, f32) -> bool) -> f32 {
    let of: Vec<f32> = model.positions.iter().zip(factors).filter(|(p, _)| p[2] > 0.03 && inside(p[1] - 1.65, p[0])).map(|(_, f)| f[1]).collect();
    assert!(of.len() > 2, "{} places", of.len());
    of.iter().sum::<f32>() / f32::from(u16::try_from(of.len()).unwrap())
}

#[test]
fn painted_brows_come_over_and_painted_shadow_stays() {
    let (model, rule) = (model(), rule());
    let book = book(&model);
    let fitter = Fitter::new(&model, &book, &rule).unwrap();
    let mut old = old_head(16, &PERSON, Quat::IDENTITY);
    // The head's picture gets a slow shadow from top to bottom: a third of the light is lost.
    let picture = old.picture.as_mut().unwrap();
    for (i, texel) in picture.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let down = f32::from(u16::try_from(i / 64).unwrap()) / 64.0;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "darker than a byte")]
        texel[..3].iter_mut().for_each(|c| *c = (f32::from(*c) * (1.0 - 0.17 * down)) as u8);
    }
    let found = fitter.fit(&old, &Marks::default()).unwrap();
    let marks = found.marks.as_ref().expect("the head has a picture");
    let factors = marks.factors(model.positions.len()).unwrap();
    // Texel rows 23 to 27 of 64 are the band, about 5 to 7 cm over the middle, away from the eyes.
    let (brow, chin) = (mean(&model, &factors, |y, x| (0.054..0.066).contains(&y) && x.abs() < 0.012), mean(&model, &factors, |y, x| y < -0.04 && x.abs() < 0.03));
    println!("brow {brow:.2} chin {chin:.2}, {} vertices", marks.at.len());
    assert!(brow < 0.7 && brow > (-rule.marks.most).exp() - 0.01, "{brow}");
    assert!((chin - 1.0).abs() < 0.05, "the slow shadow is no mark: {chin}");
    // The same out of the file.
    assert_eq!(Likeness::from_text(&found.to_text().unwrap()).unwrap().marks, found.marks);
}

#[test]
fn marks_lie_on_a_skin_and_never_on_another_model() {
    let marks = PaintedMarks { vertices: 3, at: vec![(1, [64, 128, 192])] };
    let plain = Tint { color: [0.4, 0.2, 0.2], shares: Vec::new() };
    let on = marks.on(&plain, 3).unwrap();
    let tone = |v: usize| [0, 1, 2].map(|c| on.color[c] * on.shares[v][c]);
    for (v, right) in [(0, [0.4, 0.2, 0.2]), (1, [0.2, 0.2, 0.3])] {
        assert!(tone(v).iter().zip(right).all(|(a, b)| (a - b).abs() < 1e-5), "{:?}", tone(v));
    }
    assert!(on.shares.iter().flatten().all(|s| (0.0..=1.0).contains(s)));
    assert!(marks.on(&plain, 4).is_none());
    assert!(PaintedMarks { vertices: 3, at: vec![(9, [1; 3])] }.on(&plain, 3).is_none());
}
