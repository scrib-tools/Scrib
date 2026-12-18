//! The network's one surface (RF-6b): a triangle mesh over all its cells, rivers and lakes alike.
//!
//! Vertices are the cells' corners, each shared by every cell it touches, with the water of [`Network::sample`] at that
//! place. A cell beside smaller ones takes their corners into its own outline and is drawn as a fan round its middle, so
//! sizes may jump by any amount without a crack. The dry cells round the water are drawn too, level with it, and the
//! ground cuts the shoreline; where water falls (`falls.rs`) the mesh ends at the lip and begins again below; a vertex no wet cell touches is kept under the ground, so no edge of the mesh can be seen.

use std::collections::{BTreeMap, HashSet};
use std::hash::BuildHasherDefault;

use glam::{DVec2, Vec2, Vec3, Vec3Swizzles};

use super::grid::{Mix, Node};
use super::{Network, NetworkSample};
use crate::body_mesh::BodyAabb;

/// How far under the ground the mesh ends.
const UNDER_M: f64 = 0.05; // tunables: const (maths: more than the ground's mesh and its height function differ by)

/// A corner on the fine lattice and which of the waters round it: where none falls there is only one.
type Corner = (Node, u8);

/// One triangulated water, its XZ around an origin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// XZ, m/s.
    pub current: Vec<[f32; 2]>,
    /// [`NetworkSample::agitation`].
    pub agitation: Vec<f32>,
    pub indices: Vec<u32>,
    pub aabb: BodyAabb,
}

struct Vertex {
    index: u32,
    water: Option<NetworkSample>,
}

impl Network {
    /// The surface over `ground` (the function the network was solved on), around `origin`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::missing_panics_doc)]
    pub fn mesh(&self, ground: &dyn Fn(DVec2) -> Option<f64>, origin: DVec2) -> NetworkMesh {
        let place = |k: Node| DVec2::new(f64::from(k.0), f64::from(k.1)) * self.grid.cell;
        // A cell's corners on the fine lattice, round its edge with up facing the eye.
        let corners = |c: &super::grid::Cell| {
            let size = 1_i32 << c.level;
            let (x, z) = (c.node.0 * size, c.node.1 * size);
            [(x, z), (x, z + size), (x + size, z + size), (x + size, z)]
        };
        let wet = |i: usize| self.water[i].depth > self.film;
        // The fine cell of `c` that touches its corner `k`, and the corner as that cell's water has it.
        let home = |c: &super::grid::Cell, k: Node| {
            let size = 1_i32 << c.level;
            (k.0.min((c.node.0 + 1) * size - 1), k.1.min((c.node.1 + 1) * size - 1))
        };
        let corner = |c: &super::grid::Cell, k: Node| -> Corner {
            let joined = self.joined((k.0 - 1, k.1 - 1), home(c, k));
            (k, joined.iter().position(|j| *j).unwrap_or(0) as u8)
        };

        // Every corner of a wet cell, then every cell that has one of them.
        let mut touched: HashSet<Corner, BuildHasherDefault<Mix>> = HashSet::default();
        for (_, c) in self.grid.cells.iter().enumerate().filter(|(i, _)| wet(*i)) {
            touched.extend(outline(c).map(|k| corner(c, k)));
        }
        let drawn: Vec<usize> = (0..self.grid.cells.len()).filter(|&i| wet(i) || outline(&self.grid.cells[i]).any(|k| touched.contains(&corner(&self.grid.cells[i], k)))).collect();

        let mut vertices: BTreeMap<Corner, Vertex> = BTreeMap::new();
        let mut mesh = NetworkMesh::default();
        for &i in &drawn {
            let c = &self.grid.cells[i];
            for k in corners(c) {
                vertices.entry(corner(c, k)).or_insert_with(|| Vertex { index: mesh.reserve(), water: self.sample_from(place(k), home(c, k)) });
            }
        }
        // A corner no wet cell touches goes on as the water beside it does.
        let mut beyond: BTreeMap<Corner, (NetworkSample, f64)> = BTreeMap::new();
        for &i in &drawn {
            let around = corners(&self.grid.cells[i]).map(|k| corner(&self.grid.cells[i], k));
            let mut known: Vec<NetworkSample> = around.iter().filter_map(|k| vertices[k].water).collect();
            if known.is_empty() {
                // Drawn for a corner on its edge alone: its own water, not nothing (a mean of nothing is NaN).
                known.push(self.water[i]);
            }
            for k in around.iter().filter(|k| vertices[*k].water.is_none()) {
                let (sum, count) = beyond.entry(*k).or_default();
                for w in &known {
                    sum.level += w.level;
                    sum.current += w.current;
                    sum.agitation += w.agitation;
                    *count += 1.0;
                }
            }
        }
        for (k, v) in &vertices {
            let at = place(k.0);
            let water = v.water.unwrap_or_else(|| {
                let (sum, count) = beyond[k];
                let mean = NetworkSample { level: sum.level / count, depth: 0.0, current: sum.current / count, agitation: sum.agitation / count };
                NetworkSample { level: ground(at).map_or(mean.level, |g| mean.level.min(g - UNDER_M)), ..mean }
            });
            mesh.set(v.index, at - origin, &water);
        }
        for &i in &drawn {
            let c = &self.grid.cells[i];
            let ring: Vec<u32> = outline(c).filter_map(|k| vertices.get(&corner(c, k))).map(|v| v.index).collect();
            if let [a, b, c, d] = ring[..] {
                let level = |v: u32| mesh.positions[v as usize][1];
                // The diagonal that bends the surface less.
                if (level(a) - level(c)).abs() <= (level(b) - level(d)).abs() {
                    mesh.indices.extend([a, b, c, a, c, d]);
                } else {
                    mesh.indices.extend([b, c, d, b, d, a]);
                }
            } else {
                let middle = mesh.reserve();
                let water = self.sample(c.centre).unwrap_or(self.water[i]);
                mesh.set(middle, c.centre - origin, &water);
                for (k, &v) in ring.iter().enumerate() {
                    mesh.indices.extend([middle, v, ring[(k + 1) % ring.len()]]);
                }
            }
        }
        let own: Vec<bool> = {
            let mut own = vec![true; mesh.positions.len()];
            for v in vertices.values() {
                own[v.index as usize] = v.water.is_some();
            }
            own
        };
        mesh.finish(&own)
    }
}

/// The fine lattice's points round a cell's edge, up facing the eye.
fn outline(c: &super::grid::Cell) -> impl Iterator<Item = Node> + use<> {
    let size = 1_i32 << c.level;
    let (x, z) = (c.node.0 * size, c.node.1 * size);
    [((x, z), (0, 1)), ((x, z + size), (1, 0)), ((x + size, z + size), (0, -1)), ((x + size, z), (-1, 0))]
        .into_iter()
        .flat_map(move |(from, step)| (0..size).map(move |k| (from.0 + step.0 * k, from.1 + step.1 * k)))
}

impl NetworkMesh {
    fn reserve(&mut self) -> u32 {
        self.positions.push([0.0; 3]);
        self.current.push([0.0; 2]);
        self.agitation.push(0.0);
        u32::try_from(self.positions.len() - 1).unwrap_or(u32::MAX)
    }

    #[allow(clippy::cast_possible_truncation)]
    fn set(&mut self, vertex: u32, at: DVec2, water: &NetworkSample) {
        let i = vertex as usize;
        self.positions[i] = [at.x as f32, water.level as f32, at.y as f32];
        self.current[i] = water.current.as_vec2().to_array();
        self.agitation[i] = water.agitation as f32;
    }

    /// Normals from the triangles that are water at all corners (`own`): the dive under the bank must not tilt the shore.
    fn finish(mut self, own: &[bool]) -> Self {
        let mut slope = vec![Vec3::ZERO; self.positions.len()];
        for t in self.indices.as_chunks::<3>().0 {
            let t = [t[0] as usize, t[1] as usize, t[2] as usize];
            if t.iter().all(|&v| own[v]) {
                let [a, b, c] = t.map(|v| Vec3::from(self.positions[v]));
                let normal = (b - a).cross(c - a);
                for v in t {
                    slope[v] += normal;
                }
            }
        }
        self.normals = slope.iter().map(|n| n.normalize_or(Vec3::Y).to_array()).collect();
        let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
        for p in &self.positions {
            (min, max) = (min.min(Vec3::from(*p)), max.max(Vec3::from(*p)));
        }
        if !self.positions.is_empty() {
            self.aabb = BodyAabb { min, max };
        }
        self
    }

    /// The surface's height at a point around the mesh's origin, by its triangles.
    #[must_use]
    pub fn height_at(&self, p: Vec2) -> Option<f32> {
        self.indices.as_chunks::<3>().0.iter().find_map(|t| {
            let [from, b, c] = t.map(|v| Vec3::from(self.positions[v as usize]));
            let (along, across, p) = (b.xz() - from.xz(), c.xz() - from.xz(), p - from.xz());
            let area = along.perp_dot(across);
            let shares = [p.perp_dot(across) / area, along.perp_dot(p) / area];
            (shares[0].min(shares[1]) >= -1e-5 && shares[0] + shares[1] <= 1.0 + 1e-5).then_some(from.y + shares[0] * (b.y - from.y) + shares[1] * (c.y - from.y))
        })
    }

    /// The highest water it has over each point of a lattice of `step` metres round its origin: what [`Self::height_at`] gives, for
    /// whoever asks everywhere (is it over the ground, does a piece lie alone).
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]
    pub fn raster(&self, step: f64) -> BTreeMap<(i32, i32), f64> {
        let mut out: BTreeMap<(i32, i32), f64> = BTreeMap::new();
        for t in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|v| Vec3::from(self.positions[v as usize]).as_dvec3());
            let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
            let (along, across) = (b - a, c - a);
            let area = along.x * across.z - along.z * across.x;
            for j in (lo.z / step).ceil() as i32..=(hi.z / step).floor() as i32 {
                for i in (lo.x / step).ceil() as i32..=(hi.x / step).floor() as i32 {
                    let (x, z) = (f64::from(i) * step - a.x, f64::from(j) * step - a.z);
                    let (s, t) = ((x * across.z - z * across.x) / area, (along.x * z - along.z * x) / area);
                    if s >= -1e-6 && t >= -1e-6 && s + t <= 1.0 + 1e-6 {
                        let y = a.y + s * along.y + t * across.y;
                        out.entry((i, j)).and_modify(|e| *e = e.max(y)).or_insert(y);
                    }
                }
            }
        }
        out
    }
}

// Here, not in `mod.rs`: that file is part of the solver's digest, and a test there would ask for every kept water again.
#[cfg(test)]
#[path = "steep_tests.rs"]
mod steep_tests;
