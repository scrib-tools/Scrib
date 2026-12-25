//! Nearest points and rays on a mesh whose vertices have smooth normals pointing out.

use std::collections::HashMap;

use glam::Vec3;
use parry3d::query::Ray;
use parry3d::shape::{CompositeShapeRef, TriMesh};

pub(super) struct Surface<'a> {
    mesh: TriMesh,
    pub positions: &'a [Vec3],
    pub normals: &'a [Vec3],
    pub triangles: &'a [[u32; 3]],
}

// tunables: const (numeric: how far beside an edge a ray is tried again, m)
const BESIDE: f32 = 1e-5;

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

    /// The first triangle a ray meets, from either side; `to` has length 1.
    pub fn ray(&self, from: Vec3, to: Vec3, reach: f32) -> Option<Place> {
        // The hit itself does not say which triangle it is: its feature is only the side.
        let cast = |from: Vec3| CompositeShapeRef(&self.mesh).cast_local_ray_and_get_normal(&Ray::new(from, to), reach, false);
        let (triangle, hit) = cast(from).or_else(|| {
            // One that runs along an edge can miss both its triangles.
            let (x, y) = to.any_orthonormal_pair();
            [(0.8, 0.6), (-0.6, -0.8)].into_iter().find_map(|(a, b)| cast(from + (x * a + y * b) * BESIDE))
        })?;
        Some(self.place(triangle as usize, from + to * hit.time_of_impact, hit.time_of_impact))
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

/// Whether `p` is farther than `margin` from each of these edges.
pub(super) fn off_edges(p: Vec3, edges: &[[u32; 2]], positions: &[Vec3], margin: f32) -> bool {
    edges.iter().all(|&[a, b]| {
        let (a, b) = (positions[a as usize], positions[b as usize]);
        let along = ((p - a).dot(b - a) / (b - a).length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
        p.distance(a + (b - a) * along) > margin
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of four triangles around its middle: rays name the triangle they meet, and none slips through between two.
    #[test]
    fn a_ray_names_its_triangle_and_meets_edges() {
        let positions = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.5, 0.5]].map(|[x, y]| Vec3::new(x, y, 0.0));
        let triangles = [[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]];
        let normals = [Vec3::Z; 5];
        let surface = Surface::new(&positions, &normals, &triangles).unwrap();
        for (x, y, triangle) in [(0.5, 0.1, 0), (0.9, 0.5, 1), (0.5, 0.9, 2), (0.1, 0.5, 3)] {
            for z in [1.0, -1.0] {
                let at = surface.ray(Vec3::new(x, y, z), Vec3::new(0.0, 0.0, -z), 2.0).unwrap();
                assert_eq!(at.vertices, triangles[triangle]);
                assert!(at.of(&positions).distance(Vec3::new(x, y, 0.0)) < 1e-5);
            }
        }
        for (x, y) in [(0.5, 0.5), (0.25, 0.25), (0.75, 0.25)] {
            assert!(surface.ray(Vec3::new(x, y, 1.0), Vec3::NEG_Z, 2.0).is_some(), "{x} {y}");
        }
    }
}
