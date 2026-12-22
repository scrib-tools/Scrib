//! A near tree without a model (spec `superfargoth/docs/specs/big-world-rendering.md`, tier T0): a trunk and a low-poly
//! crown made from the numbers the far forest is measured with, so a tree keeps its height, width, side area and colour
//! from one tier to the next. A plain triangle mesh, opaque, coloured by its vertices.

use std::f32::consts::{PI, TAU};

use crate::canopy::CanopySpecies;
use crate::tunables;

// tunables: const (layout of the stand-in mesh)
const TRUNK_SIDES: u32 = 8;
// tunables: const (layout of the stand-in mesh)
const CROWN_SIDES: u32 = 10;
// tunables: const (layout of the stand-in mesh: rings of vertices between the crown's two poles)
const CROWN_RINGS: u32 = 4;

/// What a species' numbers do not say of its trunk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandInShape {
    /// Trunk width as a share of the crown's.
    pub trunk_width: f32,
    /// Linear RGB.
    pub trunk_albedo: [f32; 3],
}

impl Default for StandInShape {
    fn default() -> Self {
        Self {
            trunk_width: tunables::STAND_IN_TRUNK_WIDTH.default_value(),
            trunk_albedo: tunables::STAND_IN_TRUNK_ALBEDO.default_value(),
        }
    }
}

/// Triangles, counter-clockwise seen from outside. The foot stands on `y = 0`; metres at scale 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StandInMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Linear RGBA.
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

/// The stand-in of `species`: an ellipsoid crown as wide as the species' and as tall as `rho` says (side area over top
/// area), its top at the tree's height, never reaching below the ground; under it a trunk that goes one trunk width into
/// the ground, for slopes.
#[must_use]
pub fn stand_in(species: &CanopySpecies, shape: &StandInShape) -> StandInMesh {
    let (height, wide) = (species.dims.height_m, 0.5 * species.dims.crown_m);
    let tall = (wide * species.rho).max(0.0).min(0.5 * height);
    let middle = height - tall;
    let mut mesh = StandInMesh::default();
    mesh.trunk(shape, wide * shape.trunk_width, middle);
    mesh.crown(species.albedo, wide, tall, middle);
    mesh
}

/// Cosine and sine of step `i` of `n` around a circle.
#[allow(clippy::cast_precision_loss, reason = "a few sides")]
fn around(i: u32, n: u32) -> [f32; 2] {
    let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
    [c, s]
}

impl StandInMesh {
    fn vertex(&mut self, position: [f32; 3], normal: [f32; 3], [r, g, b]: [f32; 3]) -> u32 {
        let index = u32::try_from(self.positions.len()).expect("a few vertices");
        self.positions.push(position);
        self.normals.push(normal);
        self.colors.push([r, g, b, 1.0]);
        index
    }

    /// Joins the ring of `n` vertices from `low` with the one from `high` over it.
    fn band(&mut self, low: u32, high: u32, n: u32) {
        for i in 0..n {
            let next = (i + 1) % n;
            self.indices.extend([low + i, high + i, low + next, low + next, high + i, high + next]);
        }
    }

    fn trunk(&mut self, shape: &StandInShape, radius: f32, top: f32) {
        let [low, high] = [-2.0 * radius, top].map(|y| {
            let first = self.positions.len();
            for i in 0..TRUNK_SIDES {
                let [x, z] = around(i, TRUNK_SIDES);
                self.vertex([x * radius, y, z * radius], [x, 0.0, z], shape.trunk_albedo);
            }
            u32::try_from(first).expect("a few vertices")
        });
        self.band(low, high, TRUNK_SIDES);
    }

    fn crown(&mut self, albedo: [f32; 3], wide: f32, tall: f32, middle: f32) {
        let bottom = self.vertex([0.0, middle - tall, 0.0], [0.0, -1.0, 0.0], albedo);
        for ring in 1..=CROWN_RINGS {
            #[allow(clippy::cast_precision_loss, reason = "a few rings")]
            let (out, up) = (PI * ring as f32 / (CROWN_RINGS + 1) as f32).sin_cos();
            for i in 0..CROWN_SIDES {
                let [x, z] = around(i, CROWN_SIDES).map(|v| v * out);
                // The unit sphere's point `(x, -up, z)`; an ellipsoid's normal is that over its half axes.
                let n = [x * tall, -up * wide, z * tall];
                let length = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
                self.vertex([x * wide, middle - up * tall, z * wide], n.map(|v| v / length), albedo);
            }
        }
        let top = self.vertex([0.0, middle + tall, 0.0], [0.0, 1.0, 0.0], albedo);
        let ring = |k: u32| bottom + 1 + k * CROWN_SIDES;
        for k in 1..CROWN_RINGS {
            self.band(ring(k - 1), ring(k), CROWN_SIDES);
        }
        for i in 0..CROWN_SIDES {
            let next = (i + 1) % CROWN_SIDES;
            self.indices.extend([bottom, ring(0) + i, ring(0) + next]);
            self.indices.extend([top, ring(CROWN_RINGS - 1) + next, ring(CROWN_RINGS - 1) + i]);
        }
    }
}
