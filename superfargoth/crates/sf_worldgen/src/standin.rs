//! **Stand-in plants** (`docs/specs/worldgen-scatter.md` "As built", world part): a plain trunk and crown for a species
//! that has no model yet. A species row's optional `look` table says shape and colour; a row without one takes its
//! layer's ([`StandinLook::of_layer`]).
//!
//! The mesh is a unit one in the engine frame (Y up, base at the origin): height 1, crown radius 1, so an instance
//! scales it by (crown radius, height, crown radius).
//!
//! **Houses** ([`Shape::Gable`], [`Shape::Block`]; [`crate::buildings`]): the unit house is 1 long (X, along the ridge),
//! 1 across (Z) and 1 high, its walls [`FOUNDATION`] deep under the base so it stands on a slope; `trunk_color` is the
//! walls', `color` the roof's, `crown_from` the eaves. All of it is solid.

use serde::{Deserialize, Serialize};

use crate::scatter_species::{Layer, Species};
use crate::{Error, Result};

/// First segment of a stand-in's model id: `standin/<species>`. A real model later takes the placement by this id.
// tunables: const (format: the id prefix)
pub const PREFIX: &str = "standin/";

/// How far the trunk reaches under the base, share of the height: no gap on a slope.
// tunables: const (geometry of a stand-in mesh)
const FOOT: f32 = 0.05;
/// How far a house's walls reach under its base, share of its height.
// tunables: const (geometry of a stand-in mesh)
const FOUNDATION: f32 = 1.0;
/// Sides of a trunk and of a crown.
// tunables: const (tessellation of a stand-in mesh)
const SIDES: [usize; 2] = [6, 9];
/// Rings of an ellipsoid crown.
// tunables: const (tessellation of a stand-in mesh)
const RINGS: usize = 5;
/// Blades of a tuft.
// tunables: const (tessellation of a stand-in mesh)
const BLADES: usize = 7;

/// Crown shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Cone,
    Ellipsoid,
    /// Blades leaning out from the base.
    Tuft,
    /// A house under a ridge.
    Gable,
    /// A house under a flat roof.
    Block,
    /// A beam or board: no foundation, closed below.
    Box,
}

impl Shape {
    #[must_use]
    pub fn is_house(self) -> bool {
        matches!(self, Self::Gable | Self::Block | Self::Box)
    }
}

/// The `look` table of a species row.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandinLook {
    pub shape: Shape,
    /// sRGB, 0 to 1.
    pub color: [f32; 3],
    #[serde(default = "bark")]
    pub trunk_color: [f32; 3],
    /// Trunk radius over the crown radius; 0: no trunk, and nothing to walk into.
    #[serde(default)]
    pub trunk: f32,
    /// Where the crown starts, share of the height.
    #[serde(default)]
    pub crown_from: f32,
}

fn bark() -> [f32; 3] {
    [0.33, 0.25, 0.18]
}

impl StandinLook {
    /// The look of a species that names none.
    #[must_use]
    pub fn of_layer(layer: Layer) -> Self {
        let (shape, color, trunk, crown_from) = match layer {
            Layer::Canopy => (Shape::Ellipsoid, [0.24, 0.36, 0.17], 0.12, 0.3),
            Layer::Understorey => (Shape::Ellipsoid, [0.31, 0.40, 0.20], 0.0, 0.0),
            Layer::Ground => (Shape::Tuft, [0.45, 0.50, 0.26], 0.0, 0.0),
        };
        Self { shape, color, trunk_color: bark(), trunk, crown_from }
    }

    #[must_use]
    pub fn of(s: &Species) -> Self {
        s.look.unwrap_or_else(|| Self::of_layer(s.layer))
    }

    /// # Errors
    /// A colour or share outside 0 to 1, or a crown without height.
    pub fn check(&self, name: &str) -> Result<()> {
        let unit = |v: f32| (0.0..=1.0).contains(&v);
        let ok = self.color.iter().chain(&self.trunk_color).all(|&v| unit(v)) && unit(self.trunk) && unit(self.crown_from) && self.crown_from < 1.0;
        if ok { Ok(()) } else { Err(Error::Invalid(format!("scatter species: {name:?} look: colours and shares run from 0 to 1, crown_from below 1"))) }
    }
}

/// A triangle mesh, flat shaded, outward faces counter-clockwise.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StandinMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// sRGB per vertex.
    pub colors: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl StandinMesh {
    /// One triangle, turned to face `out`.
    fn tri(&mut self, mut p: [[f32; 3]; 3], out: [f32; 3], color: [f32; 3]) {
        let e = |a: [f32; 3], b: [f32; 3]| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let (u, v) = (e(p[0], p[1]), e(p[0], p[2]));
        let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = n.iter().map(|c| c * c).sum::<f32>().sqrt();
        if len < 1e-9 {
            return;
        }
        if n[0] * out[0] + n[1] * out[1] + n[2] * out[2] < 0.0 {
            p.swap(1, 2);
            n = n.map(|c| -c);
        }
        for q in p {
            self.indices.push(u32::try_from(self.positions.len()).unwrap_or(u32::MAX));
            self.positions.push(q);
            self.normals.push(n.map(|c| c / len));
            self.colors.push(color);
        }
    }

    /// The surface of revolution of `profile` (radius, height), bottom to top.
    fn lathe(&mut self, profile: &[[f32; 2]], sides: usize, color: [f32; 3]) {
        let at = |[r, y]: [f32; 2], k: usize| {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            [r * a.cos(), y, r * a.sin()]
        };
        for w in profile.windows(2) {
            let slope = w[0][0] - w[1][0];
            for k in 0..sides {
                let mid = at([1.0, 0.0], k);
                // Outward of a ring that widens downward leans up, one that widens upward leans down.
                let out = [mid[0] * (w[1][1] - w[0][1]), slope, mid[2] * (w[1][1] - w[0][1])];
                self.tri([at(w[0], k), at(w[1], k), at(w[1], k + 1)], out, color);
                self.tri([at(w[0], k), at(w[1], k + 1), at(w[0], k + 1)], out, color);
            }
        }
    }
}

/// A house: four walls and a roof (closed below by nothing: its foot lies in the ground).
fn house(look: &StandinLook) -> StandinMesh {
    let mut m = StandinMesh::default();
    let beam = look.shape == Shape::Box;
    let (h, foot) = (0.5, if beam { 0.0 } else { -FOUNDATION });
    let ridge = look.shape == Shape::Gable;
    let eaves = if ridge { look.crown_from } else { 1.0 };
    for side in [-1.0f32, 1.0] {
        let z = side * h;
        // Along the ridge.
        m.tri([[-h, foot, z], [h, foot, z], [h, eaves, z]], [0.0, 0.0, side], look.trunk_color);
        m.tri([[-h, foot, z], [h, eaves, z], [-h, eaves, z]], [0.0, 0.0, side], look.trunk_color);
        // The gable ends.
        let x = side * h;
        m.tri([[x, foot, -h], [x, foot, h], [x, eaves, h]], [side, 0.0, 0.0], look.trunk_color);
        m.tri([[x, foot, -h], [x, eaves, h], [x, eaves, -h]], [side, 0.0, 0.0], look.trunk_color);
        if ridge {
            m.tri([[x, eaves, -h], [x, eaves, h], [x, 1.0, 0.0]], [side, 0.0, 0.0], look.trunk_color);
            m.tri([[-h, eaves, z], [h, eaves, z], [h, 1.0, 0.0]], [0.0, 1.0, side], look.color);
            m.tri([[-h, eaves, z], [h, 1.0, 0.0], [-h, 1.0, 0.0]], [0.0, 1.0, side], look.color);
        }
    }
    if !ridge {
        m.tri([[-h, 1.0, -h], [h, 1.0, -h], [h, 1.0, h]], [0.0, 1.0, 0.0], look.color);
        m.tri([[-h, 1.0, -h], [h, 1.0, h], [-h, 1.0, h]], [0.0, 1.0, 0.0], look.color);
    }
    if beam {
        m.tri([[-h, foot, -h], [h, foot, -h], [h, foot, h]], [0.0, -1.0, 0.0], look.trunk_color);
        m.tri([[-h, foot, -h], [h, foot, h], [-h, foot, h]], [0.0, -1.0, 0.0], look.trunk_color);
    }
    m
}

/// The part a body walks into: a plant's trunk, a whole house; `None` for a plant without a trunk.
#[must_use]
pub fn trunk(look: &StandinLook) -> Option<StandinMesh> {
    if look.shape.is_house() {
        return Some(house(look));
    }
    let mut m = StandinMesh::default();
    let top = look.crown_from.midpoint(1.0);
    m.lathe(&[[look.trunk, -FOOT], [look.trunk, top], [0.0, top + FOOT * 0.5]], SIDES[0], look.trunk_color);
    (look.trunk > 0.0).then_some(m)
}

/// The whole stand-in.
#[must_use]
pub fn mesh(look: &StandinLook) -> StandinMesh {
    if look.shape.is_house() {
        return house(look);
    }
    let mut m = trunk(look).unwrap_or_default();
    let from = look.crown_from;
    match look.shape {
        Shape::Cone => m.lathe(&[[0.0, from], [1.0, from], [0.0, 1.0]], SIDES[1], look.color),
        Shape::Ellipsoid => {
            let ring = |k: usize| {
                let a = k as f32 / RINGS as f32 * std::f32::consts::PI;
                [a.sin(), from + (1.0 - from) * (1.0 - a.cos()) / 2.0]
            };
            m.lathe(&(0..=RINGS).map(ring).collect::<Vec<_>>(), SIDES[1], look.color);
        }
        Shape::Tuft => {
            for k in 0..BLADES {
                let a = k as f32 / BLADES as f32 * std::f32::consts::TAU;
                let (c, s) = (a.cos(), a.sin());
                let lean = if k % 2 == 0 { 1.0 } else { 0.55 };
                let tip = [c * lean, if k % 2 == 0 { 0.8 } else { 1.0 }, s * lean];
                let foot = [[-s * 0.12, -FOOT, c * 0.12], [s * 0.12, -FOOT, -c * 0.12]];
                // Both faces: a blade is seen from either side.
                m.tri([foot[0], foot[1], tip], [-c, 1.0, -s], look.color);
                m.tri([foot[0], foot[1], tip], [c, -1.0, s], look.color);
            }
        }
        Shape::Gable | Shape::Block | Shape::Box => {}
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_plant_stands_on_its_base_and_faces_out() {
        for shape in [Shape::Cone, Shape::Ellipsoid, Shape::Tuft] {
            let look = StandinLook { shape, trunk: 0.1, crown_from: 0.2, ..StandinLook::of_layer(Layer::Canopy) };
            let m = mesh(&look);
            assert!(m.indices.len().is_multiple_of(3) && m.indices.len() < 1000 && m.positions.len() == m.normals.len());
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for p in &m.positions {
                for k in 0..3 {
                    (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
                }
            }
            assert!(lo[1] == -FOOT && (hi[1] - 1.0).abs() < 1e-5 && lo[0] >= -1.0001 && hi[0] <= 1.0001, "{shape:?} {lo:?} {hi:?}");
            // Every trunk wall looks away from the axis.
            let t = trunk(&look).unwrap();
            assert!(t.positions.iter().zip(&t.normals).all(|(p, n)| p[0] * n[0] + p[2] * n[2] >= -1e-6));
        }
        assert!(trunk(&StandinLook::of_layer(Layer::Ground)).is_none());
    }

    #[test]
    fn a_unit_beam_is_a_closed_box_on_its_base() {
        let m = mesh(&StandinLook { shape: Shape::Box, crown_from: 0.0, ..StandinLook::of_layer(Layer::Canopy) });
        assert_eq!(m.indices.len(), 3 * 12);
        assert!(m.positions.iter().all(|p| [p[0], p[1] - 0.5, p[2]].iter().all(|c| (c.abs() - 0.5).abs() < 1e-6)));
        assert!(m.positions.iter().zip(&m.normals).all(|(p, n)| p[0] * n[0] + (p[1] - 0.5) * n[1] + p[2] * n[2] > 0.0));
    }

    #[test]
    fn a_unit_house_is_one_long_wide_and_high_and_faces_out() {
        for (shape, triangles) in [(Shape::Gable, 14), (Shape::Block, 10)] {
            let look = StandinLook { shape, crown_from: 0.6, ..StandinLook::of_layer(Layer::Canopy) };
            let m = mesh(&look);
            assert_eq!(m.indices.len(), 3 * triangles);
            assert_eq!(trunk(&look).as_ref(), Some(&m));
            for (p, n) in m.positions.iter().zip(&m.normals) {
                assert!(p[0].abs() <= 0.5 && p[2].abs() <= 0.5 && (-FOUNDATION..=1.0).contains(&p[1]));
                assert!(n[1] > 0.0 || p[0] * n[0] + p[2] * n[2] > 0.0, "{shape:?} {p:?} {n:?}");
            }
        }
    }
}
