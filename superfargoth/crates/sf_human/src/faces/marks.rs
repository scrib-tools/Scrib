//! What was painted on an old head and is no light: brows, lips, scars, tattoos, as a share of the skin's colour at each vertex of the new one
//! (`docs/specs/human-faces.md`, "Painted marks").

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::old::Solid;
use super::rule::MarksRule;
use super::solve::{Seat, under};
use super::{Fitter, OldHead};
use crate::races::{Tint, light};

// tunables: const (format: this number in the file is the skin's own colour)
const PLAIN: u8 = 128;

/// Painted marks on the skin of one model. Vertices that are not named have the skin's own colour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PaintedMarks {
    /// How many vertices the model has.
    pub vertices: u32,
    /// A vertex of the model and its colour over the skin's: red, green, blue, 128 is 1.
    pub at: Vec<(u32, [u8; 3])>,
}

impl PaintedMarks {
    /// For each vertex its colour over the skin's; `None`: made for another model.
    #[must_use]
    pub fn factors(&self, vertices: usize) -> Option<Vec<[f32; 3]>> {
        if self.vertices as usize != vertices {
            return None;
        }
        let mut out = vec![[1.0; 3]; vertices];
        for (v, share) in &self.at {
            *out.get_mut(*v as usize)? = share.map(|c| f32::from(c) / f32::from(PLAIN));
        }
        Some(out)
    }

    /// The marks on a skin; `None`: made for another model.
    #[must_use]
    pub fn on(&self, skin: &Tint, vertices: usize) -> Option<Tint> {
        let tone = Vec3::from(skin.color);
        let here = |v: usize| tone * skin.shares.get(v).map_or(Vec3::ONE, |s| Vec3::from(*s));
        let tones: Vec<Vec3> = self.factors(vertices)?.into_iter().enumerate().map(|(v, f)| (here(v) * Vec3::from(f)).clamp(Vec3::ZERO, Vec3::ONE)).collect();
        Some(Tint::of(&tones))
    }
}

/// Reads the marks at the skin of the new face. `tone`: the colour of the skin there.
pub(super) fn marks(fitter: &Fitter, old: &OldHead, solid: &Solid, seat: Seat, numbers: &[f64], tone: [f32; 3], notes: &mut Vec<String>) -> Option<PaintedMarks> {
    // tunables: const (maths: black has no logarithm)
    const DARKEST: f32 = 1e-3;
    let rule = &fitter.rule.marks;
    let skin = fitter.skin_of(numbers);
    let picture = old.picture.as_ref().filter(|_| !old.uvs.is_empty())?;
    let log = |c: [f32; 3]| Vec3::from(c.map(|c| c.max(DARKEST).ln()));
    let level = |c: [f32; 3]| light(c).max(DARKEST).ln();

    // What is painted there over the skin, and how much of that is lightness.
    let mut seen: Vec<(usize, Vec3, f32)> = Vec::new();
    for (i, &p) in skin.iter().enumerate() {
        if let Some(hit) = under(solid, seat, p, rule.reach) {
            let texel = picture.linear(solid.uv(&hit));
            seen.push((i, log(texel) - log(tone), level(texel) - level(tone)));
        }
    }
    let shades = shades(&seen, &skin, rule);

    // Painted eyes would lie on real lids.
    let mut eyes = Vec::new();
    for place in &rule.without {
        match place.iter().map(|p| fitter.point(p, numbers)).collect::<Result<Vec<Vec3>, String>>() {
            #[expect(clippy::cast_precision_loss, reason = "a few points")]
            Ok(p) if !p.is_empty() => eyes.push(p.iter().sum::<Vec3>() / p.len() as f32),
            Ok(_) => {}
            Err(why) => notes.push(format!("painted marks: {why}")),
        }
    }
    let vertex = fitter.vertices();
    let mut at = Vec::new();
    for ((i, painted, _), shade) in seen.iter().zip(shades) {
        let eye = eyes.iter().map(|e| (e.distance(skin[*i]) / rule.radius.max(f32::MIN_POSITIVE) - 1.0).clamp(0.0, 1.0)).fold(1.0, f32::min);
        let mark = *painted - Vec3::splat(shade);
        let strong = mark.abs().max_element();
        let kept = ((strong - rule.quiet).max(0.0) * rule.strength).min(rule.most) * eye;
        if kept > 0.0 {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to a byte")]
            let factor = (mark * (kept / strong)).to_array().map(|c| (c.exp() * f32::from(PLAIN)).round().clamp(0.0, 255.0) as u8);
            if factor != [PLAIN; 3] {
                at.push((u32::try_from(vertex[*i]).ok()?, factor));
            }
        }
    }
    Some(PaintedMarks { vertices: u32::try_from(fitter.model.positions.len()).ok()?, at })
}

/// The painted light and shadow at each place: the lightness around it, first of all, then of the lighter part. Without the second round the skin
/// beside a dark brow would turn light.
fn shades(seen: &[(usize, Vec3, f32)], skin: &[Vec3], rule: &MarksRule) -> Vec<f32> {
    let wide = 2.0 * rule.shade.max(f32::MIN_POSITIVE).powi(2);
    let around = |i: usize, counts: &dyn Fn(f32) -> bool| {
        let (mut sum, mut whole) = (0.0, 0.0);
        for (j, _, level) in seen {
            let far = skin[i].distance_squared(skin[*j]);
            // Beyond three sigmas nothing counts.
            if far < wide * 4.5 && counts(*level) {
                let w = (-far / wide).exp();
                sum += w * level;
                whole += w;
            }
        }
        (whole > 0.0).then(|| sum / whole)
    };
    seen.iter()
        .map(|(i, ..)| {
            let all = around(*i, &|_| true).unwrap_or(0.0);
            around(*i, &|level| level >= all).unwrap_or(all)
        })
        .collect()
}
