//! Tones of the skin: read off an old body's pictures, and laid on the new one.

use std::collections::BTreeMap;

use glam::{Vec2, Vec3};

use super::{OldBody, RaceRule, SkinTones};
use crate::{HumanModel, JointMap};

// tunables: const (maths: a triangle is read at up to so many places squared)
const FINEST: u16 = 24;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadTones {
    /// `None`: no picture shows skin.
    pub skin: Option<SkinTones>,
    /// What is lost, by region: how much the lightness of the picture varied in it (one standard deviation of L*, 0 to 100).
    pub painted: BTreeMap<String, f32>,
}

/// How light a linear colour is (Rec. 709).
pub(crate) fn light([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// For each joint of the human, its region: its own, or its nearest ancestor's.
fn regions(human: &HumanModel, rule: &RaceRule) -> Vec<Option<usize>> {
    let mut out: Vec<Option<usize>> = Vec::with_capacity(human.joints.len());
    for joint in &human.joints {
        let own = rule.regions.iter().position(|r| r.joints.contains(&joint.name));
        out.push(own.or_else(|| joint.parent.and_then(|p| out[usize::from(p)])));
    }
    out
}

/// The tones of `old`, which has passed [`OldBody::check`].
#[must_use]
pub fn read_tones(old: &OldBody, human: &HumanModel, map: &JointMap, rule: &RaceRule) -> ReadTones {
    let (to_human, of_joint) = (old.to_human(human, map), regions(human, rule));
    // Each texel with the skin it stands for, in square metres.
    let mut texels: Vec<Vec<([f32; 3], f32)>> = vec![Vec::new(); rule.regions.len()];
    for part in old.parts.iter().filter(|p| !p.cloth && !p.uvs.is_empty()) {
        let Some(picture) = &part.picture else { continue };
        let size = Vec2::new(narrow(picture.width), narrow(picture.height));
        for t in &part.triangles {
            let corners = t.map(|i| i as usize);
            let region = to_human[strongest(&part.skin[corners[0]])].and_then(|j| of_joint[j]);
            let at = corners.map(|i| Vec3::from_array(part.positions[i]));
            let area = (at[1] - at[0]).cross(at[2] - at[0]).length() / 2.0;
            let Some(region) = region.filter(|_| area > 0.0) else { continue };
            let uv = corners.map(|i| Vec2::from_array(part.uvs[i]));
            let across = ((uv[1] - uv[0]) * size).perp_dot((uv[2] - uv[0]) * size).abs().sqrt();
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "between 1 and a few")]
            let steps = across.ceil().clamp(1.0, f32::from(FINEST)) as u16;
            let each = area / f32::from(steps * steps);
            for i in 0..steps {
                // The triangle cut into `steps` squared equal ones, read in the middle of each.
                for j in 0..=2 * (steps - 1 - i) {
                    let (up, half) = (j % 2 == 1, j / 2);
                    let add = if up { 2.0 / 3.0 } else { 1.0 / 3.0 };
                    let (u, v) = ((f32::from(i) + add) / f32::from(steps), (f32::from(half) + add) / f32::from(steps));
                    texels[region].push((picture.linear(uv[0] + (uv[1] - uv[0]) * u + (uv[2] - uv[0]) * v), each));
                }
            }
        }
    }
    let mut colours = BTreeMap::new();
    let mut painted = BTreeMap::new();
    for (region, mut texels) in rule.regions.iter().zip(texels) {
        texels.sort_by(|a, b| light(a.0).total_cmp(&light(b.0)));
        if let Some(colour) = middle(&texels, rule.share) {
            colours.insert(region.name.clone(), colour);
            painted.insert(region.name.clone(), varied(&texels));
        }
    }
    let tone = colours.get(&rule.tone).or_else(|| rule.regions.iter().find_map(|r| colours.get(&r.name))).copied();
    let skin = tone.map(|tone| SkinTones {
        tone,
        spread: 0.0,
        regions: colours.into_iter().map(|(name, c)| (name, std::array::from_fn(|i| c[i] / tone[i].max(1e-3)))).collect(),
    });
    ReadTones { skin, painted }
}

/// The mean of the texels between two shares of the area; they are sorted.
fn middle(texels: &[([f32; 3], f32)], (from, to): (f32, f32)) -> Option<[f32; 3]> {
    let whole: f32 = texels.iter().map(|t| t.1).sum();
    let (from, to) = (from.clamp(0.0, 1.0) * whole, to.clamp(0.0, 1.0) * whole);
    let (mut passed, mut sum, mut counted) = (0.0, Vec3::ZERO, 0.0);
    for (colour, area) in texels {
        let inside = (passed + area).min(to) - passed.max(from);
        if inside > 0.0 {
            sum += Vec3::from_array(*colour) * inside;
            counted += inside;
        }
        passed += area;
    }
    (counted > 0.0).then(|| (sum / counted).to_array())
}

/// One standard deviation of L* (CIE 1976).
fn varied(texels: &[([f32; 3], f32)]) -> f32 {
    let lightness = |c: [f32; 3]| {
        let y = light(c);
        if y > 0.008_856 { 116.0 * y.cbrt() - 16.0 } else { 903.3 * y }
    };
    let whole: f32 = texels.iter().map(|t| t.1).sum();
    let mean = texels.iter().map(|t| lightness(t.0) * t.1).sum::<f32>() / whole;
    (texels.iter().map(|t| (lightness(t.0) - mean).powi(2) * t.1).sum::<f32>() / whole).sqrt()
}

fn strongest(skin: &sf_model::SkinVertex) -> usize {
    let k = (0..4).max_by(|&a, &b| skin.weights[a].total_cmp(&skin.weights[b])).unwrap_or(0);
    usize::from(skin.joints[k])
}

#[expect(clippy::cast_precision_loss, reason = "the side of a picture")]
fn narrow(n: u32) -> f32 {
    n as f32
}

/// How much lighter or darker persons are, from the tones of several: [`SkinTones::spread`].
#[must_use]
pub fn tone_spread(tones: &[[f32; 3]]) -> f32 {
    let logs: Vec<f32> = tones.iter().map(|t| light(*t).max(1e-4).ln()).collect();
    if logs.len() < 2 {
        return 0.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "a few heads")]
    let count = logs.len() as f32;
    let mean = logs.iter().sum::<f32>() / count;
    (logs.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / (count - 1.0)).sqrt()
}

/// For each vertex of the human, its colour over the person's tone. The mix of its joints' regions by their weights: a tone fades where the
/// skin bends, and since body, head and hands are one mesh no edge shows at neck, wrist or ankle.
#[must_use]
pub fn skin_factors(human: &HumanModel, skin: &SkinTones, rule: &RaceRule) -> Vec<[f32; 3]> {
    let of_joint: Vec<Vec3> = regions(human, rule)
        .into_iter()
        .map(|r| r.and_then(|r| skin.regions.get(&rule.regions[r].name)).map_or(Vec3::ONE, |f| Vec3::from_array(*f)))
        .collect();
    let mix = |s: &sf_model::SkinVertex| {
        let whole: f32 = s.weights.iter().sum();
        let sum: Vec3 = (0..4).map(|k| of_joint[usize::from(s.joints[k])] * s.weights[k]).sum();
        if whole > 0.0 { (sum / whole).to_array() } else { [1.0; 3] }
    };
    human.skin.iter().map(mix).collect()
}

/// The skin of one person on a mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tint {
    /// Of the material, linear: the tone where the skin is lightest.
    pub color: [f32; 3],
    /// For each vertex, its share of `color`, 0 to 1: [`EvaluatedHuman::colors`](crate::EvaluatedHuman::colors). Empty: the skin has one tone.
    pub shares: Vec<[f32; 3]>,
}

/// [`skin_factors`] for a renderer, whose colours of vertices end at 1.
#[must_use]
pub fn tint(human: &HumanModel, skin: &SkinTones, rule: &RaceRule) -> Tint {
    if skin.regions.is_empty() {
        return Tint { color: skin.tone, shares: Vec::new() };
    }
    let tones: Vec<Vec3> = skin_factors(human, skin, rule).into_iter().map(|f| (Vec3::from(f) * Vec3::from(skin.tone)).clamp(Vec3::ZERO, Vec3::ONE)).collect();
    Tint::of(&tones)
}

impl Tint {
    /// From the colour of each vertex, 0 to 1.
    pub(crate) fn of(tones: &[Vec3]) -> Self {
        let color = tones.iter().copied().fold(Vec3::ZERO, Vec3::max);
        // A channel that is black everywhere has no shares.
        let whole = color.max(Vec3::splat(f32::MIN_POSITIVE));
        Self { color: color.to_array(), shares: tones.iter().map(|t| (*t / whole).to_array()).collect() }
    }
}
