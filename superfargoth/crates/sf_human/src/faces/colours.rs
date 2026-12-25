//! Reads colours off an old head's picture, at the places of the new face.

use std::collections::BTreeMap;

use glam::Vec3;

use super::old::Solid;
use super::solve::{Seat, under};
use super::{Fitter, OldHead};

// tunables: const (maths: so many places are read across each circle)
const ACROSS: i8 = 9;

pub(super) fn colours(
    fitter: &Fitter,
    old: &OldHead,
    solid: &Solid,
    seat: Seat,
    skin: &[Vec3],
    numbers: &[f64],
    notes: &mut Vec<String>,
) -> BTreeMap<String, [f32; 3]> {
    let Some(picture) = old.picture.as_ref().filter(|_| !old.uvs.is_empty()) else {
        notes.push("no colours: the old head has no picture".to_owned());
        return BTreeMap::new();
    };
    let reach = fitter.rule.steps.iter().map(|s| s.reach).fold(0.0, f32::max);
    let mut out = BTreeMap::new();
    for (name, rule) in &fitter.rule.colours {
        let mut texels = Vec::new();
        for place in &rule.at {
            let points: Result<Vec<Vec3>, String> = place.iter().map(|p| fitter.point(p, numbers)).collect();
            let points = match points {
                Ok(p) if !p.is_empty() => p,
                Ok(_) => continue,
                Err(why) => {
                    notes.push(format!("colour {name}: {why}"));
                    continue;
                }
            };
            #[expect(clippy::cast_precision_loss, reason = "a few points")]
            let middle = points.iter().sum::<Vec3>() / points.len() as f32;
            // The middle of two corners of an eye lies inside the head: start from the skin.
            let middle = skin.iter().copied().min_by(|a, b| a.distance_squared(middle).total_cmp(&b.distance_squared(middle))).unwrap_or(middle);
            let Some(hit) = under(solid, seat, middle, reach) else { continue };
            let (u, v) = (seat.turn * hit.normal).any_orthonormal_pair();
            for (i, j) in (0..ACROSS).flat_map(|i| (0..ACROSS).map(move |j| (i, j))) {
                let side = |k: i8| f32::from(2 * k + 1) / f32::from(ACROSS) - 1.0;
                let (a, b) = (side(i), side(j));
                if a * a + b * b <= 1.0
                    && let Some(hit) = under(solid, seat, seat.to_new(hit.point) + (u * a + v * b) * rule.radius, reach)
                {
                    texels.push(picture.linear(solid.uv(&hit)));
                }
            }
        }
        // How light a texel is (Rec. 709).
        let light = |c: &[f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        texels.sort_by(|a, b| light(a).total_cmp(&light(b)));
        if let Some(colour) = middle_of(&texels, rule.share) {
            out.insert(name.clone(), colour);
        } else {
            notes.push(format!("no colour {name}: its places meet no skin of the old head"));
        }
    }
    out
}

/// The mean of the part of a sorted list between two shares; at least one entry.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "shares of a short list")]
fn middle_of(sorted: &[[f32; 3]], (from, to): (f32, f32)) -> Option<[f32; 3]> {
    let last = sorted.len().checked_sub(1)?;
    let from = ((sorted.len() as f32 * from) as usize).min(last);
    let to = ((sorted.len() as f32 * to).ceil() as usize).clamp(from + 1, last + 1);
    let part = &sorted[from..to];
    Some([0, 1, 2].map(|c| part.iter().map(|t| t[c]).sum::<f32>() / part.len() as f32))
}
