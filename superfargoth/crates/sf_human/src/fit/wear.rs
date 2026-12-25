//! Bound garments on one person.

use std::sync::Arc;

use glam::{Quat, Vec3};
use sf_model::{MeshData, MeshSkin};

use super::bind::vectors;
use super::surface::{Place, Surface, off_edges, open_edges, smooth_normals};
use super::{BoundGarment, FitError, FitSettings, Garment};
use crate::{EvaluatedHuman, HumanModel};

/// What a person has on.
#[derive(Clone, Debug, Default)]
pub struct Worn {
    /// For each vertex of the model: a triangle with only such vertices is hidden skin. Empty: nothing is.
    pub cut: Vec<bool>,
    /// From the inside out.
    pub garments: Vec<WornGarment>,
}

/// A garment on this person; joint weights and all the rest are those of `bound`.
#[derive(Clone, Debug)]
pub struct WornGarment {
    pub bound: Arc<BoundGarment>,
    /// For each vertex of the garment.
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Its triangles that no garment over it hides.
    pub triangles: Vec<[u32; 3]>,
    /// For each of these the number of its paint ([`Garment::painted`]).
    pub painted: Vec<Option<u16>>,
}

/// What lies under a garment, and which of its vertices the garment covers.
pub(super) struct Below<'a> {
    pub surface: &'a Surface<'a>,
    pub under: &'a [bool],
    /// How high over it each point of the garment stays.
    pub floor: Vec<f32>,
}

/// Puts `garments` on `person`, who is one of `model`. Off the frame, once for each change.
pub fn wear(model: &HumanModel, person: &EvaluatedHuman, garments: &[Arc<BoundGarment>], settings: &FitSettings) -> Result<Worn, FitError> {
    let mut order: Vec<&Arc<BoundGarment>> = garments.iter().collect();
    order.sort_by_key(|g| g.garment.layer);
    let mut out = Worn::default();
    if order.is_empty() {
        return Ok(out);
    }
    let (positions, normals) = vectors(person);
    out.cut = vec![false; model.positions.len()];
    let mut inner: Vec<Vec<Vec3>> = Vec::new();
    for (i, bound) in order.iter().enumerate() {
        if bound.cut.len() != positions.len() {
            return Err(FitError::Model(bound.garment.name.clone()));
        }
        for (all, one) in out.cut.iter_mut().zip(&bound.cut) {
            *all |= one;
        }
        let mut points = carry(bound, &positions, &normals, settings);
        for plate in &bound.plates {
            let change = bound.plate(plate, &points);
            for &p in plate {
                points[p as usize] = change.point(bound.rest[p as usize]);
            }
        }
        let floor: Vec<f32> = bound.heights.iter().map(|h| h.clamp(settings.gap, settings.keep.max(settings.gap))).collect();
        // Everything under it at once: lifted off one, it must not sink into the other.
        let mut layers = vec![(&positions, normals.clone(), &bound.body, bound.under.clone(), floor)];
        for (below, places) in order[..i].iter().zip(&inner).filter(|(below, _)| !flattens(bound, below)) {
            let under = below.anchors.iter().map(|a| a.vertices.iter().all(|&v| bound.under[v as usize])).collect();
            layers.push((places, smooth_normals(places, &below.triangles), &below.triangles, under, vec![settings.gap; points.len()]));
        }
        let surfaces: Vec<_> = layers.iter().filter_map(|(p, n, t, under, floor)| Some((Surface::new(p, n, t)?, under, floor))).collect();
        let below: Vec<Below<'_>> = surfaces.iter().map(|(surface, under, floor)| Below { surface, under, floor: (*floor).clone() }).collect();
        guard(&mut points, &bound.triangles, &bound.plates, &below, settings);
        inner.push(points);
    }
    for (i, bound) in order.iter().enumerate() {
        let (under, over) = inner.split_at_mut(i + 1);
        let points = &mut under[i];
        let (flat, usual): (Vec<_>, Vec<_>) = order[i + 1..].iter().zip(over.iter()).partition(|(over, _)| flattens(over, bound));
        let mut hidden: Vec<bool> = bound.anchors.iter().map(|a| usual.iter().any(|(over, _)| a.vertices.iter().all(|&v| over.cut[v as usize]))).collect();
        for (over, places) in flat {
            flatten(points, &mut hidden, bound, &normals, (over, places), settings);
        }
        let seen = |(t, _): &([u32; 3], Option<u16>)| !t.iter().all(|&v| hidden[bound.point[v as usize] as usize]);
        let numbers = bound.garment.painted.iter().copied().chain(std::iter::repeat(None));
        let (triangles, painted) = bound.garment.triangles.iter().copied().zip(numbers).filter(seen).unzip();
        out.garments.push(WornGarment {
            positions: bound.point.iter().map(|&p| points[p as usize].to_array()).collect(),
            normals: turned(bound, points),
            triangles,
            painted,
            bound: Arc::clone(bound),
        });
    }
    Ok(out)
}

fn flattens(over: &BoundGarment, below: &BoundGarment) -> bool {
    !below.garment.kind.is_empty() && over.garment.flattens.contains(&below.garment.kind)
}

/// What gives way: points that would stand out through `over` go just under it, and those well inside its open edges are `hidden`.
/// What hangs out below stays as it is, whatever skin it grows on.
fn flatten(points: &mut [Vec3], hidden: &mut [bool], bound: &BoundGarment, skin: &[Vec3], (over, places): (&Arc<BoundGarment>, &Vec<Vec3>), settings: &FitSettings) {
    let normals = smooth_normals(places, &over.triangles);
    let Some(surface) = Surface::new(places, &normals, &over.triangles) else { return };
    let open = open_edges(&over.triangles);
    for (i, p) in points.iter_mut().enumerate() {
        let out = bound.anchors[i].of(skin).normalize_or(bound.offsets[i].1);
        let faces = |at: &Place| at.of(&normals).dot(out) > 0.0;
        if surface.ray(*p, out, settings.reach).as_ref().is_none_or(|at| !faces(at)) {
            // Outside of it, or not under it at all: then no steel lies between here and the skin.
            let Some(at) = surface.ray(*p, -out, bound.heights[i]).filter(faces) else { continue };
            *p = at.of(places) - out * settings.gap;
        }
        hidden[i] |= off_edges(*p, &open, places, settings.margin);
    }
}

/// Every point where its place on the skin went; loose ones partly where their neighbours went.
fn carry(bound: &BoundGarment, positions: &[Vec3], normals: &[Vec3], settings: &FitSettings) -> Vec<Vec3> {
    let own: Vec<Vec3> = (0..bound.rest.len())
        .map(|i| {
            let (at, (offset, before)) = (&bound.anchors[i], bound.offsets[i]);
            let after = at.of(normals).normalize_or(before);
            at.of(positions) + Quat::from_rotation_arc(before, after) * offset - bound.rest[i]
        })
        .collect();
    let (near, far) = settings.loose;
    let share: Vec<f32> = bound.heights.iter().map(|h| ((h - near) / (far - near).max(f32::EPSILON)).clamp(0.0, 1.0) * settings.follow.clamp(0.0, 1.0)).collect();
    let mut moved = own.clone();
    if share.iter().any(|&s| s > 0.0) {
        for _ in 0..settings.rounds {
            moved = (0..own.len())
                .map(|i| {
                    let around = &bound.neighbours[i];
                    if share[i] == 0.0 || around.is_empty() {
                        return own[i];
                    }
                    #[allow(clippy::cast_precision_loss)]
                    let mean = around.iter().map(|&n| moved[n as usize]).sum::<Vec3>() / around.len() as f32;
                    own[i].lerp(mean, share[i])
                })
                .collect();
        }
    }
    moved.iter().zip(&bound.rest).map(|(m, r)| *r + *m).collect()
}

/// Lifts a garment until nothing of what lies `below` comes through: its points to their height, its triangles off the
/// vertices between them. A plate is lifted as a whole while that helps.
pub(super) fn guard(points: &mut [Vec3], triangles: &[[u32; 3]], plates: &[Vec<u32>], below: &[Below<'_>], settings: &FitSettings) {
    let mut rim = vec![false; points.len()];
    for &p in open_edges(triangles).iter().flatten() {
        rim[p as usize] = true;
    }
    for round in 0..settings.lifts {
        let before = points.to_vec();
        let mut lifted = false;
        for below in below {
            for (p, &floor) in points.iter_mut().zip(&below.floor) {
                if let Some((height, out)) = below.surface.height(*p, settings.reach)
                    && height < floor - SLACK
                {
                    *p += out * (floor - height);
                    lifted = true;
                }
            }
            lifted |= lift_triangles(points, triangles, below, &rim, settings);
        }
        if !lifted {
            return;
        }
        // The last rounds may bend a plate a little: rather that than skin through steel.
        if round + LAST < settings.lifts {
            for plate in plates {
                let change = super::plates::Affine::fit(plate.iter().map(|&p| (before[p as usize], points[p as usize])));
                for &p in plate {
                    points[p as usize] = change.point(before[p as usize]);
                }
            }
        }
    }
}

// tunables: const (numeric: a height this near to the wanted one is that height)
const SLACK: f32 = 1e-5;
// tunables: const (algorithm: rounds at the end that lift points one by one)
const LAST: u32 = 6;

fn lift_triangles(points: &mut [Vec3], triangles: &[[u32; 3]], below: &Below<'_>, rim: &[bool], settings: &FitSettings) -> bool {
    let normals = smooth_normals(points, triangles);
    let mut lifts: Vec<Vec3> = vec![Vec3::ZERO; points.len()];
    let mut lifted = false;
    {
        let Some(cloth) = Surface::new(points, &normals, triangles) else { return false };
        for (v, depth, at) in pokes(below, &cloth, rim, settings.reach) {
            let out = below.surface.normals[v] * (depth + settings.gap);
            let square: f32 = at.weights.iter().map(|w| w * w).sum();
            for (&corner, w) in at.vertices.iter().zip(at.weights) {
                let lift = out * (w / square);
                let old = &mut lifts[corner as usize];
                if lift.length_squared() > old.length_squared() {
                    *old = lift;
                }
            }
            lifted = true;
        }
    }
    for (p, l) in points.iter_mut().zip(lifts) {
        *p += l;
    }
    lifted
}

/// The covered vertices of what lies below that are outside the cloth now, how far, and where they came through. `rim`: the cloth's
/// points on its open edges; what is nearest to those is beside the cloth, not through it.
pub(super) fn pokes(below: &Below<'_>, cloth: &Surface<'_>, rim: &[bool], reach: f32) -> Vec<(usize, f32, Place)> {
    (0..below.under.len())
        .filter(|&v| below.under[v])
        .filter_map(|v| {
            let (p, normal) = (below.surface.positions[v], below.surface.normals[v]);
            let at = cloth.closest(p, reach)?;
            let out = at.of(cloth.normals).normalize_or_zero();
            let through = (p - at.of(cloth.positions)).dot(out) > 0.0 && out.dot(normal) > 0.0;
            let beside = at.vertices.iter().zip(at.weights).all(|(&c, w)| w < 1e-3 || rim[c as usize]);
            if !through || beside || at.distance <= SLACK {
                return None;
            }
            // Nearest is another leg's cloth, and its own is where it should be.
            let covered = cloth.ray(p, normal, reach).is_some_and(|own| own.of(cloth.normals).dot(normal) > 0.0);
            (!covered).then_some((v, at.distance, at))
        })
        .collect()
}

/// The garment's own normals, turned as its surface turned.
fn turned(bound: &BoundGarment, points: &[Vec3]) -> Vec<[f32; 3]> {
    let (before, after) = (smooth_normals(&bound.rest, &bound.triangles), smooth_normals(points, &bound.triangles));
    let garment: &Garment = &bound.garment;
    garment
        .normals
        .iter()
        .zip(&bound.point)
        .map(|(&n, &p)| (Quat::from_rotation_arc(before[p as usize], after[p as usize]) * Vec3::from(n)).normalize_or(Vec3::Y).to_array())
        .collect()
}

impl WornGarment {
    /// What is drawn of it with this paint, or none when nothing is; its weights naming the model's joints, or with `finer` those of its [`TwistRig`](crate::TwistRig).
    pub(crate) fn mesh(&self, paint: Option<u16>, finer: bool) -> Option<MeshData> {
        let mut place: Vec<Option<u32>> = vec![None; self.positions.len()];
        let mut used: Vec<usize> = Vec::new();
        let mut indices = Vec::new();
        for (t, _) in self.triangles.iter().zip(&self.painted).filter(|(_, p)| **p == paint) {
            indices.extend(t.map(|v| {
                *place[v as usize].get_or_insert_with(|| {
                    used.push(v as usize);
                    u32::try_from(used.len() - 1).unwrap_or(u32::MAX)
                })
            }));
        }
        if indices.is_empty() {
            return None;
        }
        let skin = if finer { &self.bound.finer_skin } else { &self.bound.skin };
        let influences = used.iter().map(|&v| &skin[v]).map(|s| s.joints.into_iter().zip(s.weights).filter(|(_, w)| *w > 0.0).collect()).collect();
        Some(MeshData {
            positions: used.iter().map(|&v| self.positions[v]).collect(),
            normals: Some(used.iter().map(|&v| self.normals[v]).collect()),
            uvs: Some(used.iter().map(|&v| self.bound.garment.uvs[v]).collect()),
            skinned: true,
            indices,
            skin: Some(MeshSkin { joints: Vec::new(), influences }),
            ..MeshData::default()
        })
    }
}
