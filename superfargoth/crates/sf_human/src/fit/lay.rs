//! A garment made for another body, laid onto the model's template: each bone's cloth turned, as long as the bone and as wide as the
//! limb is there. What is left between cloth and skin is the guard's work in [`bind`](super::bind).

use std::collections::HashMap;

use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};
use sf_character::{HumanoidBone, Side};
use sf_model::SkinVertex;

use super::bind::points;
use super::{FitError, Garment, Paint};
use crate::races::{OldBody, OldPart};
use crate::{HumanModel, HumanShape, JointMap, Parts, evaluate};

/// How a garment is laid onto the model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaySettings {
    /// A limb's cloth becomes at least and at most this many times as wide, and as long.
    pub size: (f32, f32),
    /// Joints nearer to each other than this say nothing about a direction: the next one does, m.
    pub short: f32,
    /// Faces that meet at more than this keep a hard edge, degrees.
    pub crease: f32,
}

/// One piece of an old garment, on the joints of its [`OldBody`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OldPiece {
    pub part: OldPart,
    /// It is a plate.
    pub stiff: bool,
    /// The picture on it, by its path; `part` holds the picture itself only for who reads colours.
    pub paint: Option<Paint>,
}

/// `cloth`, which sits on `body`, as a garment of `model`. `made` says all but the mesh: its name, its layer, what it lies over.
pub fn lay(model: &HumanModel, map: &JointMap, parts: &Parts, body: &OldBody, cloth: &[OldPiece], made: Garment, settings: &LaySettings) -> Result<Garment, FitError> {
    let old = |e: crate::races::OldBodyError| FitError::Old { garment: made.name.clone(), what: e.to_string() };
    body.check().map_err(old)?;
    let worn = OldBody { joints: body.joints.clone(), parts: cloth.iter().map(|c| c.part.clone()).collect() };
    worn.check().map_err(old)?;
    let changes = changes(model, map, parts, body, settings).ok_or_else(|| old(crate::races::OldBodyError::Strange))?;

    let mut out = Garment { positions: Vec::new(), normals: Vec::new(), uvs: Vec::new(), triangles: Vec::new(), plates: Vec::new(), paints: Vec::new(), painted: Vec::new(), ..made };
    for (piece, part) in cloth.iter().zip(&worn.parts) {
        let first = u32::try_from(out.positions.len()).unwrap_or(u32::MAX);
        let moved = part.positions.iter().zip(&part.skin).map(|(&p, skin)| {
            let (mut sum, mut weights) = (Vec3::ZERO, 0.0);
            for (&j, &w) in skin.joints.iter().zip(&skin.weights).filter(|(_, w)| **w > 0.0) {
                sum += changes[usize::from(j)].point(p.into()) * w;
                weights += w;
            }
            // Nothing holds it: with the root.
            if weights > 0.0 { sum / weights } else { changes[0].point(p.into()) }
        });
        out.positions.extend(moved.map(|p| p.to_array()));
        out.uvs.extend(if part.uvs.is_empty() { vec![[0.0; 2]; part.positions.len()] } else { part.uvs.clone() });
        out.triangles.extend(part.triangles.iter().map(|t| t.map(|v| v + first)));
        let paint = match &piece.paint {
            Some(paint) => {
                let at = out.paints.iter().position(|p| p == paint).unwrap_or_else(|| {
                    out.paints.push(paint.clone());
                    out.paints.len() - 1
                });
                Some(u16::try_from(at).map_err(|_| FitError::Old { garment: out.name.clone(), what: "it has too many pictures".to_owned() })?)
            }
            None => None,
        };
        out.painted.extend(part.triangles.iter().map(|_| paint));
        if piece.stiff {
            out.plates.push((first..).take(part.positions.len()).collect());
        }
    }
    // Pieces that met still meet, whichever bones they hang on.
    let before: Vec<[f32; 3]> = worn.parts.iter().flat_map(|p| &p.positions).copied().collect();
    let (point, places) = points(&before);
    let mut sums = vec![(Vec3::ZERO, 0.0_f32); places.len()];
    for (&at, &p) in out.positions.iter().zip(&point) {
        sums[p as usize].0 += Vec3::from(at);
        sums[p as usize].1 += 1.0;
    }
    for (at, &p) in out.positions.iter_mut().zip(&point) {
        *at = (sums[p as usize].0 / sums[p as usize].1).to_array();
    }
    out.normals = normals(&out.positions, &out.triangles, &point, settings.crease);
    Ok(out)
}

/// What happens to the cloth of one bone.
#[derive(Clone, Copy, Debug)]
struct Change {
    from: Vec3,
    to: Vec3,
    turn: Mat3,
}

impl Change {
    fn point(&self, p: Vec3) -> Vec3 {
        self.to + self.turn * (p - self.from)
    }
}

/// A known bone, and how much hangs on it.
type Share = (usize, f32);

/// A body as seen by its bones.
struct Seen<'a> {
    /// Where each known bone begins.
    start: HashMap<usize, Vec3>,
    /// Triangles of skin, and for each corner how much of it hangs on which known bone.
    skin: Vec<([Vec3; 3], [&'a [Share]; 3])>,
}

/// For each joint of the old body.
fn changes(model: &HumanModel, map: &JointMap, parts: &Parts, body: &OldBody, settings: &LaySettings) -> Option<Vec<Change>> {
    let to_human = body.to_human(model, map);
    // The bones both have, by the number of the model's joint.
    let mut start_old: HashMap<usize, Vec3> = HashMap::new();
    for (joint, human) in body.joints.iter().zip(&to_human) {
        let own = joint.bone.is_some_and(|b| human.is_some_and(|h| map.bones.iter().any(|(n, m)| *m == b && *n == model.joints[h].name)));
        if let (true, Some(h)) = (own, *human) {
            start_old.entry(h).or_insert_with(|| joint.position.into());
        }
    }
    let first = *start_old.keys().min()?;
    let template = evaluate(model, &HumanShape::default());
    let start_new = start_old.keys().map(|&h| (h, Vec3::from(template.joints[h]))).collect();
    // The nearest known bone above each joint of the model, itself when it is one.
    let mut known: Vec<usize> = Vec::with_capacity(model.joints.len());
    for (j, joint) in model.joints.iter().enumerate() {
        known.push(if start_old.contains_key(&j) { j } else { joint.parent.map_or(first, |p| known[usize::from(p)]) });
    }
    let of_model: Vec<Vec<Share>> = model.skin.iter().map(|s| hangs_on(s, |j| known[j])).collect();
    let of_old: Vec<Vec<Vec<Share>>> = body.parts.iter().map(|p| p.skin.iter().map(|s| hangs_on(s, |j| to_human[j].unwrap_or(first))).collect()).collect();
    let outside = parts.outside(model);
    let new = Seen {
        start: start_new,
        skin: model
            .surfaces
            .iter()
            .flat_map(|s| &s.triangles)
            .map(|t| model.vertices_of(*t))
            .filter(|t| t.iter().all(|&v| outside[v]))
            .map(|t| (t.map(|v| template.positions[v].into()), t.map(|v| &of_model[v][..])))
            .collect(),
    };
    let old = Seen {
        start: start_old,
        skin: body
            .parts
            .iter()
            .zip(&of_old)
            .flat_map(|(p, on)| p.triangles.iter().map(move |t| (t.map(|v| p.positions[v as usize].into()), t.map(|v| &on[v as usize][..]))))
            .collect(),
    };

    let mut bones: Vec<usize> = old.start.keys().copied().collect();
    bones.sort_unstable();
    let above = |j: usize| model.joints[j].parent.map(|p| known[usize::from(p)]).filter(|&p| p != j);
    let side = |j: usize| map.bones.iter().find(|(n, _)| *n == model.joints[j].name).map_or(Side::Center, |(_, b): &(String, HumanoidBone)| b.side());
    let mut found: HashMap<usize, (Change, Vec3)> = HashMap::new();
    for &bone in &bones {
        let parent = above(bone).and_then(|p| found.get(&p)).copied();
        let ends = next(bone, &bones, above, side, [&old, &new], settings.short);
        found.insert(bone, change(bone, ends, parent, above(bone), [&old, &new], settings));
    }
    Some(to_human.iter().map(|h| found[&h.unwrap_or(first)].0).collect())
}

/// Joints as known bones, each once.
fn hangs_on(skin: &SkinVertex, bone: impl Fn(usize) -> usize) -> Vec<Share> {
    let mut out: Vec<Share> = Vec::new();
    for (&j, &w) in skin.joints.iter().zip(&skin.weights).filter(|(_, w)| **w > 0.0) {
        let bone = bone(usize::from(j));
        match out.iter_mut().find(|(b, _)| *b == bone) {
            Some(known) => known.1 += w,
            None => out.push((bone, w)),
        }
    }
    out
}

/// Where `bone` ends on the old and the new body: at the next one down the trunk or limb that is far enough on both. None: a chain ends here.
fn next(bone: usize, bones: &[usize], above: impl Fn(usize) -> Option<usize>, side: impl Fn(usize) -> Side, bodies: [&Seen<'_>; 2], short: f32) -> Option<[Vec3; 2]> {
    let mut at = bone;
    loop {
        let below: Vec<usize> = bones.iter().copied().filter(|&b| above(b) == Some(at)).collect();
        let middle: Vec<usize> = below.iter().copied().filter(|&b| side(b) == Side::Center).collect();
        let on = if middle.is_empty() || side(at) != Side::Center { &below } else { &middle };
        // A trunk that goes on only to both sides, or a hand: the middle of what follows.
        let &follows = on.first()?;
        #[expect(clippy::cast_precision_loss, reason = "a few fingers")]
        let ends = bodies.map(|b| on.iter().map(|j| b.start[j]).sum::<Vec3>() / on.len() as f32);
        if bodies.iter().zip(ends).all(|(b, end)| b.start[&bone].distance(end) >= short) {
            return Some(ends);
        }
        at = follows;
    }
}

/// The change of one bone's cloth, and by how much it grows along the bone and across.
fn change(bone: usize, ends: Option<[Vec3; 2]>, parent: Option<(Change, Vec3)>, above: Option<usize>, bodies: [&Seen<'_>; 2], settings: &LaySettings) -> (Change, Vec3) {
    let start = bodies.map(|b| b.start[&bone]);
    let along = match (ends, above) {
        (Some(ends), _) => [0, 1].map(|i| ends[i] - start[i]),
        // At the end of a chain: on as it came.
        (None, Some(p)) => [0, 1].map(|i| start[i] - bodies[i].start[&p]),
        (None, None) => [Vec3::Y; 2],
    }
    .map(|a| a.normalize_or(Vec3::Y));
    // Which way is forward on both, or up for a bone that points forward.
    let forward = if along[1].dot(Vec3::Z).abs() > 0.7 { Vec3::Y } else { Vec3::Z };
    let frames = along.map(|a| {
        let side = a.cross(forward).normalize_or(a.any_orthonormal_vector());
        Mat3::from_cols(a, side, side.cross(a))
    });
    let shapes = [0, 1].map(|i| shape(bone, bodies[i], start[i], frames[i]));
    let length = match (ends, shapes) {
        (Some(ends), _) => Some(ends[1].distance(start[1]) / ends[0].distance(start[0])),
        // As far as its skin reaches.
        (None, [Some(old), Some(new)]) if old.reach > settings.short && new.reach > settings.short => Some(new.reach / old.reach),
        _ => None,
    };
    let mut size = parent.map_or(Vec3::ONE, |(_, size)| size);
    let mut middles = [Vec3::ZERO; 2];
    if let Some(length) = length {
        size.x = length;
    }
    if let [Some(old), Some(new)] = shapes {
        (size.y, size.z) = (new.spread.y / old.spread.y, new.spread.z / old.spread.z);
        middles = [old.middle, new.middle];
    }
    let size = Vec3::from_array(size.to_array().map(|s| if s.is_finite() { s.clamp(settings.size.0, settings.size.1) } else { 1.0 }));
    let turn = frames[1] * Mat3::from_diagonal(size) * frames[0].transpose();
    (Change { from: start[0] + frames[0] * middles[0], to: start[1] + frames[1] * middles[1], turn }, size)
}

/// The skin of one bone in the bone's own directions: along it, to its side, forward.
#[derive(Clone, Copy)]
struct Limb {
    /// Of the area; nothing along the bone, whose joints say that better.
    middle: Vec3,
    /// How far the skin lies from its middle.
    spread: Vec3,
    /// How far it goes past the joint.
    reach: f32,
}

/// By area, so that a finely cut place counts no more than a coarse one. None: no skin hangs on the bone.
fn shape(bone: usize, body: &Seen<'_>, start: Vec3, frame: Mat3) -> Option<Limb> {
    let (mut area, mut first, mut second, mut reach) = (0.0_f32, Vec3::ZERO, Vec3::ZERO, 0.0_f32);
    for (corners, on) in &body.skin {
        let share: [f32; 3] = on.map(|on| on.iter().find(|(b, _)| *b == bone).map_or(0.0, |(_, w)| *w));
        if share.iter().all(|&s| s == 0.0) {
            continue;
        }
        let p = corners.map(|p| frame.transpose() * (p - start));
        for (p, _) in p.iter().zip(share).filter(|(_, s)| *s > 0.5) {
            reach = reach.max(p.x);
        }
        let weight = (p[1] - p[0]).cross(p[2] - p[0]).length() / 2.0 * share.iter().sum::<f32>() / 3.0;
        let sum = p[0] + p[1] + p[2];
        area += weight;
        first += sum / 3.0 * weight;
        // The mean of the squares over a whole triangle.
        second += (p.iter().map(|p| *p * *p).sum::<Vec3>() + sum * sum) / 12.0 * weight;
    }
    if area <= f32::MIN_POSITIVE {
        return None;
    }
    let middle = first / area;
    let spread = (second / area - middle * middle).max(Vec3::ZERO).map(f32::sqrt);
    (spread.y > 1e-4 && spread.z > 1e-4).then_some(Limb { middle: Vec3::new(0.0, middle.y, middle.z), spread, reach })
}

/// Smooth but where faces meet at more than `crease` degrees. Vertices of one place are one `point`.
fn normals(positions: &[[f32; 3]], triangles: &[[u32; 3]], point: &[u32], crease: f32) -> Vec<[f32; 3]> {
    let faces: Vec<Vec3> = triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| Vec3::from(positions[v as usize]));
            (b - a).cross(c - a)
        })
        .collect();
    let mut own = vec![Vec3::ZERO; positions.len()];
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); positions.len()];
    for (f, t) in triangles.iter().enumerate() {
        for &v in t {
            own[v as usize] += faces[f];
            around[point[v as usize] as usize].push(f);
        }
    }
    let limit = crease.to_radians().cos();
    own.iter()
        .zip(point)
        .map(|(own, &p)| {
            let own = own.normalize_or(Vec3::Y);
            let near = around[p as usize].iter().map(|&f| faces[f]).filter(|f| f.normalize_or_zero().dot(own) >= limit);
            near.sum::<Vec3>().normalize_or(own).to_array()
        })
        .collect()
}

#[cfg(test)]
#[path = "lay_tests.rs"]
mod tests;
