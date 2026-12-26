//! A garment tied to the model's template: where each point lies on the skin, which joints move it, which skin it hides.

use std::collections::HashMap;
use std::sync::Arc;

use glam::Vec3;
use sf_character::{SkinSurface, TransferSettings, transfer_weights};
use sf_model::SkinVertex;

use super::plates::Affine;
use super::surface::{Place, Surface, off_edges, open_edges, smooth_normals};
use super::wear::{Below, guard};
use super::{FitError, FitSettings, Garment};
use crate::{EvaluatedHuman, HumanModel, HumanShape, evaluate};

#[derive(Clone, Debug)]
pub struct BoundGarment {
    pub garment: Arc<Garment>,
    /// For each vertex of the garment, naming the model's joints.
    pub skin: Vec<SkinVertex>,
    /// The same, naming the joints of the model's [`TwistRig`](crate::TwistRig); empty for a model without one.
    pub finer_skin: Vec<SkinVertex>,
    /// For each vertex of the model: skin a triangle of which is hidden when it has only such vertices.
    pub cut: Vec<bool>,
    /// For each vertex of the model: it lay under the garment.
    pub(super) under: Vec<bool>,
    /// Vertices at one place are one point; for each vertex its point.
    pub(super) point: Vec<u32>,
    pub(super) triangles: Vec<[u32; 3]>,
    /// On the template, guarded.
    pub(super) rest: Vec<Vec3>,
    pub(super) anchors: Vec<Place>,
    /// From the anchor, and the skin's normal there.
    pub(super) offsets: Vec<(Vec3, Vec3)>,
    /// Over the skin.
    pub(super) heights: Vec<f32>,
    /// Each point's neighbours along the edges.
    pub(super) neighbours: Vec<Vec<u32>>,
    /// Points of each plate.
    pub(super) plates: Vec<Vec<u32>>,
    pub(super) body: Vec<[u32; 3]>,
}

/// Ties `garment` to `model`. Seconds for a dense one on a full model; once, for all people.
pub fn bind(model: &HumanModel, garment: &Arc<Garment>, settings: &FitSettings) -> Result<BoundGarment, FitError> {
    check(garment)?;
    let body_triangles = over(model, garment)?;
    let template = evaluate(model, &HumanShape::default());
    let (positions, normals) = vectors(&template);
    let empty = || FitError::Empty(garment.name.clone());
    let body = Surface::new(&positions, &normals, &body_triangles).ok_or_else(empty)?;

    let (point, mut rest) = points(&garment.positions);
    let triangles: Vec<[u32; 3]> = garment.triangles.iter().map(|t| t.map(|v| point[v as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
    let mut plates: Vec<Vec<u32>> = garment.plates.iter().map(|p| p.iter().map(|&v| point[v as usize]).collect()).collect();
    for p in &mut plates {
        p.sort_unstable();
        p.dedup();
    }
    // One that was made with skin in it is put right first; the skin under it is then known.
    let floor = vec![settings.gap; rest.len()];
    let near = under(&rest, &triangles, &body, settings.reach.max(settings.cover)).ok_or_else(empty)?;
    guard(&mut rest, &triangles, &plates, &[Below { surface: &body, under: &near, floor }], settings);

    let anchors: Vec<Place> = rest.iter().map(|&p| body.closest(p, f32::MAX).ok_or_else(empty)).collect::<Result<_, _>>()?;
    let offsets: Vec<(Vec3, Vec3)> = anchors.iter().zip(&rest).map(|(a, &p)| (p - a.of(&positions), a.of(&normals).normalize_or(Vec3::Y))).collect();
    let heights = offsets.iter().map(|(o, _)| o.length()).collect();
    let under = under(&rest, &triangles, &body, settings.cover).ok_or_else(empty)?;
    let cut = cut(model, &under, &rest, &triangles, &positions, settings);
    let skin_of = |of: &[SkinVertex]| skin(of, &template, body_triangles.clone(), &rest, &triangles, &plates, &point, &near_skin(of, &anchors, &normals, &rest, &triangles, settings));
    let (skin, finer_skin) = (skin_of(&model.skin), model.twists.as_ref().map(|t| skin_of(&t.skin)).unwrap_or_default());
    let neighbours = neighbours(rest.len(), &triangles);
    Ok(BoundGarment { garment: Arc::clone(garment), skin, finer_skin, cut, under, point, triangles, rest, anchors, offsets, heights, neighbours, plates, body: body_triangles })
}

pub(super) fn vectors(person: &EvaluatedHuman) -> (Vec<Vec3>, Vec<Vec3>) {
    (person.positions.iter().map(|&p| p.into()).collect(), person.normals.iter().map(|&n| n.into()).collect())
}

pub(super) fn check(g: &Garment) -> Result<(), FitError> {
    let vertices = g.positions.len();
    let broken = |what| Err(FitError::Broken { garment: g.name.clone(), what, vertices });
    if g.triangles.is_empty() {
        return Err(FitError::Empty(g.name.clone()));
    }
    if g.normals.len() != vertices || g.uvs.len() != vertices {
        return broken("normals or texture places");
    }
    if !g.positions.iter().chain(&g.normals).flatten().chain(g.uvs.iter().flatten()).all(|c| c.is_finite()) {
        return broken("numbers that are none");
    }
    let known = |p: &Option<u16>| p.is_none_or(|p| usize::from(p) < g.paints.len());
    if !(g.painted.is_empty() || g.painted.len() == g.triangles.len()) || !g.painted.iter().all(known) {
        return broken("pictures");
    }
    if g.triangles.iter().flatten().chain(g.plates.iter().flatten()).any(|&v| v as usize >= vertices) {
        return broken("triangles or plates");
    }
    Ok(())
}

/// The model's triangles the garment lies on.
fn over(model: &HumanModel, garment: &Garment) -> Result<Vec<[u32; 3]>, FitError> {
    let mut on = vec![garment.over.is_empty(); model.positions.len()];
    for group in &garment.over {
        let vertices = model.group(group);
        if vertices.is_empty() {
            return Err(FitError::Group { garment: garment.name.clone(), group: group.clone() });
        }
        for &v in vertices {
            on[v as usize] = true;
        }
    }
    let all = model.surfaces.iter().flat_map(|s| &s.triangles).map(|t| model.vertices_of(*t));
    Ok(all.map(|t| t.map(|v| u32::try_from(v).unwrap_or(u32::MAX))).filter(|t| t.iter().all(|&v| on[v as usize])).collect())
}

/// Vertices at the same place, to a hundredth of a millimetre.
pub(super) fn points(positions: &[[f32; 3]]) -> (Vec<u32>, Vec<Vec3>) {
    let (mut known, mut places) = (HashMap::<[i64; 3], u32>::new(), Vec::new());
    let point = positions.iter().map(|&p| {
        #[allow(clippy::cast_possible_truncation)]
        let cell = p.map(|c| (f64::from(c) * 1e5).round() as i64);
        *known.entry(cell).or_insert_with(|| {
            places.push(Vec3::from(p));
            u32::try_from(places.len() - 1).unwrap_or(u32::MAX)
        })
    });
    (point.collect(), places)
}

fn neighbours(points: usize, triangles: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let mut out = vec![Vec::new(); points];
    for t in triangles {
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            out[t[a] as usize].push(t[b]);
            out[t[b] as usize].push(t[a]);
        }
    }
    for n in &mut out {
        n.sort_unstable();
        n.dedup();
    }
    out
}

/// The body's vertices with the garment outside of them, no farther than `reach`, or just inside where it was made too tight.
fn under(rest: &[Vec3], triangles: &[[u32; 3]], body: &Surface<'_>, reach: f32) -> Option<Vec<bool>> {
    let normals = smooth_normals(rest, triangles);
    let cloth = Surface::new(rest, &normals, triangles)?;
    let mut out = vec![false; body.positions.len()];
    for &v in body.triangles.iter().flatten() {
        let v = v as usize;
        if !out[v] {
            out[v] = cloth.ray(body.positions[v], body.normals[v], reach).is_some_and(|at| at.of(&normals).dot(body.normals[v]) > 0.0);
        }
    }
    Some(out)
}

/// Skin that nobody sees: under the garment, away from its open edges, and with nothing but such skin around it.
fn cut(model: &HumanModel, under: &[bool], rest: &[Vec3], triangles: &[[u32; 3]], body: &[Vec3], settings: &FitSettings) -> Vec<bool> {
    let open = open_edges(triangles);
    let mut out: Vec<bool> = under.iter().zip(body).map(|(&under, &p)| under && off_edges(p, &open, rest, settings.margin)).collect();
    let inner = out.clone();
    for t in model.surfaces.iter().flat_map(|s| &s.triangles).map(|t| model.vertices_of(*t)) {
        if t.iter().any(|&v| !inner[v]) {
            for v in t {
                out[v] = false;
            }
        }
    }
    out
}

/// For each point close to the skin and facing as it does: the joints of that very place. The transfer judges by flat faces, and on a
/// blocky limb takes every edge for unsure and fills it from far away, a hip from an ankle.
fn near_skin(of: &[SkinVertex], anchors: &[Place], normals: &[Vec3], rest: &[Vec3], triangles: &[[u32; 3]], settings: &FitSettings) -> Vec<Option<SkinVertex>> {
    let limit = TransferSettings::default().max_angle.to_radians().cos();
    let cloth = smooth_normals(rest, triangles);
    let place = |(at, cloth): (&Place, &Vec3)| {
        if at.distance > settings.loose.0 || at.of(normals).normalize_or_zero().dot(*cloth) < limit {
            return None;
        }
        let mut sums: Vec<(u16, f32)> = Vec::new();
        for (&v, share) in at.vertices.iter().zip(at.weights) {
            let on = &of[v as usize];
            for (&j, w) in on.joints.iter().zip(on.weights).filter(|(_, w)| *w > 0.0) {
                match sums.iter_mut().find(|(k, _)| *k == j) {
                    Some(known) => known.1 += w * share,
                    None => sums.push((j, w * share)),
                }
            }
        }
        sums.sort_by(|a, b| b.1.total_cmp(&a.1));
        sums.resize(4, (0, 0.0));
        let all: f32 = sums.iter().map(|s| s.1).sum();
        (all > 0.0).then(|| SkinVertex { joints: std::array::from_fn(|i| sums[i].0), weights: std::array::from_fn(|i| sums[i].1 / all) })
    };
    anchors.iter().zip(&cloth).map(place).collect()
}

#[expect(clippy::too_many_arguments, reason = "what `bind` has at hand")]
fn skin(of: &[SkinVertex], template: &EvaluatedHuman, body: Vec<[u32; 3]>, rest: &[Vec3], triangles: &[[u32; 3]], plates: &[Vec<u32>], point: &[u32], near: &[Option<SkinVertex>]) -> Vec<SkinVertex> {
    let (positions, normals) = vectors(template);
    let body = SkinSurface { positions, normals, triangles: body, skin: of.to_vec() };
    let mut cloth = [SkinSurface {
        positions: rest.to_vec(),
        normals: smooth_normals(rest, triangles),
        triangles: triangles.to_vec(),
        // Where nothing matches: with the root.
        skin: vec![SkinVertex { joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }; rest.len()],
    }];
    transfer_weights(&[body], &mut cloth, &TransferSettings { max_distance: f32::MAX, ..TransferSettings::default() });
    let [mut cloth] = cloth;
    for (skin, near) in cloth.skin.iter_mut().zip(near) {
        if let Some(near) = near {
            *skin = *near;
        }
    }
    for plate in plates {
        let mut sums: HashMap<u16, f32> = HashMap::new();
        for s in plate.iter().map(|&p| &cloth.skin[p as usize]) {
            for (&j, w) in s.joints.iter().zip(s.weights) {
                *sums.entry(j).or_default() += w;
            }
        }
        // Stiff: it moves with one joint, the one that moves most of it.
        if let Some((&joint, _)) = sums.iter().max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0))) {
            for &p in plate {
                cloth.skin[p as usize] = SkinVertex { joints: [joint, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] };
            }
        }
    }
    point.iter().map(|&p| cloth.skin[p as usize]).collect()
}

impl BoundGarment {
    /// The points of a plate, on the template and where they are now, as one change.
    pub(super) fn plate(&self, plate: &[u32], now: &[Vec3]) -> Affine {
        Affine::fit(plate.iter().map(|&p| (self.rest[p as usize], now[p as usize])))
    }
}
