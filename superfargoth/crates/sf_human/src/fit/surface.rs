//! Nearest points and rays on a mesh whose vertices have smooth normals pointing out.

use std::collections::HashMap;

use glam::Vec3;
use parry3d::query::{Ray, RayCast};
use parry3d::shape::{CompositeShapeRef, FeatureId, TriMesh};

pub(super) struct Surface<'a> {
    mesh: TriMesh,
    pub positions: &'a [Vec3],
    pub normals: &'a [Vec3],
    pub triangles: &'a [[u32; 3]],
}

/// A place on a triangle.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub vertices: [u32; 3],
    pub weights: [f32; 3],
    pub distance: f32,
}

impl Place {
    pub fn of(&self, values: &[Vec3]) -> Vec3 {
        self.vertices.iter().zip(self.weights).map(|(&v, w)| values[v as usize] * w).sum()
    }
}

impl<'a> Surface<'a> {
    pub fn new(positions: &'a [Vec3], normals: &'a [Vec3], triangles: &'a [[u32; 3]]) -> Option<Self> {
        if triangles.is_empty() {
            return None;
        }
        let mesh = TriMesh::new(positions.to_vec(), triangles.to_vec()).ok()?;
        Some(Self { mesh, positions, normals, triangles })
    }

    pub fn closest(&self, p: Vec3, reach: f32) -> Option<Place> {
        let (triangle, found) = CompositeShapeRef(&self.mesh).project_local_point(p, reach, false)?;
        let distance = found.point.distance(p);
        (distance <= reach).then(|| self.place(triangle as usize, found.point, distance))
    }

    /// The first triangle a ray meets, from either side.
    pub fn ray(&self, from: Vec3, to: Vec3, reach: f32) -> Option<Place> {
        let hit = self.mesh.cast_local_ray_and_get_normal(&Ray::new(from, to), reach, false)?;
        let FeatureId::Face(face) = hit.feature else { return None };
        // A triangle met from behind is counted past the last.
        let face = face as usize % self.triangles.len();
        Some(self.place(face, from + to * hit.time_of_impact, hit.time_of_impact))
    }

    /// How far `p` lies outside, along the normal at the nearest place.
    pub fn height(&self, p: Vec3, reach: f32) -> Option<(f32, Vec3)> {
        let at = self.closest(p, reach)?;
        let normal = at.of(self.normals).normalize_or_zero();
        let away = p - at.of(self.positions);
        // The distance keeps its size where the nearest place is an edge.
        let height = if away.dot(normal) < 0.0 { -away.length() } else { away.length() };
        Some((height, normal))
    }

    #[allow(clippy::many_single_char_names)]
    fn place(&self, triangle: usize, q: Vec3, distance: f32) -> Place {
        let vertices = self.triangles[triangle];
        let [a, b, c] = vertices.map(|i| self.positions[i as usize]);
        let (ab, ac, aq) = (b - a, c - a, q - a);
        let (d00, d01, d11, d20, d21) = (ab.dot(ab), ab.dot(ac), ac.dot(ac), aq.dot(ab), aq.dot(ac));
        let den = d00 * d11 - d01 * d01;
        let mut weights = [1.0, 0.0, 0.0];
        if den > f32::MIN_POSITIVE {
            let (v, w) = ((d11 * d20 - d01 * d21) / den, (d00 * d21 - d01 * d20) / den);
            weights = [1.0 - v - w, v, w].map(|x: f32| x.clamp(0.0, 1.0));
            let sum: f32 = weights.iter().sum();
            weights = weights.map(|x| x / sum);
        }
        Place { vertices, weights, distance }
    }
}

/// The sum of the triangles' normals at each vertex, unit length.
pub(super) fn smooth_normals(positions: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
    let mut out = vec![Vec3::ZERO; positions.len()];
    for t in triangles {
        let [a, b, c] = t.map(|i| positions[i as usize]);
        for &i in t {
            out[i as usize] += (b - a).cross(c - a);
        }
    }
    out.into_iter().map(|n| n.normalize_or(Vec3::Y)).collect()
}

/// The edges that only one triangle has.
pub(super) fn open_edges(triangles: &[[u32; 3]]) -> Vec<[u32; 2]> {
    let mut edges: HashMap<[u32; 2], u32> = HashMap::new();
    for t in triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edges.entry([a.min(b), a.max(b)]).or_default() += 1;
        }
    }
    edges.into_iter().filter(|(_, n)| *n == 1).map(|(e, _)| e).collect()
}
