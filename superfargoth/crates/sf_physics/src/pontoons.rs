//! Buoyancy pontoons from a body's collider (task BY-2, spec
//! `docs/specs/buoyancy.md` "Pontoons from a body (no bake)").
//!
//! A floating body is a few spheres in its local frame whose volumes sum to
//! the collider's: one at the centre of mass for small bodies, else one per
//! cell of a grid over the collider's local AABB, refined by doubling the
//! longest cell (UE5 Water's pontoons, placed for the author there; here
//! from the shape, once, when a floater attaches). Each cell's inside share
//! and centroid come from a regular lattice of containment tests, and the
//! centres are shifted so their volume-weighted centroid is rapier's centre
//! of mass: no torque at rest.

use glam::Vec3;

use crate::body::{BodyId, BodyKind};
use crate::world::PhysicsWorld;

/// Lattice points per cell axis: 4 x 4 x 4 containment tests per cell.
// tunables: const (maths: the spec's fixed 4x4x4 containment lattice)
const LATTICE: u8 = 4;

/// One buoyancy sphere in the body's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pontoon {
    /// Body-frame centre, meters.
    pub center: Vec3,
    /// Waterline radius, meters: the sphere of `volume`, at least
    /// [`PontoonParams::min_radius`].
    pub radius: f32,
    /// Cubic meters; a body's pontoon volumes sum to its collider's volume.
    pub volume: f32,
}

/// How a body is split into pontoons. Values come from the host's tunables
/// (`buoyancy.pontoon.*`, declared with the buoyancy system).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PontoonParams {
    /// Smallest pontoon radius, meters (`buoyancy.pontoon.min_radius_m`).
    pub min_radius: f32,
    /// A body whose longest local extent is below this gets one pontoon, and
    /// grid cells are split while longer than this, meters
    /// (`buoyancy.pontoon.single_below_m`).
    pub single_below: f32,
    /// Most pontoons per body (`buoyancy.pontoon.max_count`).
    pub max_count: u32,
}

impl Pontoon {
    fn new(center: Vec3, volume: f32, min_radius: f32) -> Self {
        let radius = (3.0 * volume / (4.0 * std::f32::consts::PI)).cbrt().max(min_radius);
        Self { center, radius, volume }
    }
}

/// Grid cell counts per axis: start at 1 x 1 x 1 and double the axis whose
/// cell is longest (ties X, then Y, then Z) while that cell is longer than
/// `single_below` and the doubled total stays within `max_count`.
fn grid(extent: Vec3, single_below: f32, max_count: u32) -> [u8; 3] {
    let mut n = [1_u8; 3];
    loop {
        let cell = |a: usize| extent[a] / f32::from(n[a]);
        let mut axis = 0;
        for a in 1..3 {
            if cell(a) > cell(axis) {
                axis = a;
            }
        }
        let total: u32 = n.iter().map(|&c| u32::from(c)).product();
        if cell(axis) <= single_below || total * 2 > max_count || n[axis] >= 128 {
            return n;
        }
        n[axis] *= 2;
    }
}

impl PhysicsWorld {
    /// The buoyancy pontoons of a dynamic body, in its frame, from its single
    /// collider (a part or a compound). `None` for bodies that are not
    /// dynamic, have a mesh or heightfield collider, or no volume.
    pub fn pontoons(&self, id: BodyId, params: &PontoonParams) -> Option<Vec<Pontoon>> {
        if !matches!(self.kind(id)?, BodyKind::Dynamic { .. }) {
            return None;
        }
        let rb = self.engine.bodies.get(self.live(id)?.handle)?;
        let &[handle] = rb.colliders() else { return None };
        let col = self.engine.colliders.get(handle)?;
        let shape = col.shape();
        if shape.as_trimesh().is_some() || shape.as_heightfield().is_some() {
            return None;
        }
        let volume = shape.mass_properties(1.0).mass();
        if !(volume.is_finite() && volume > 0.0) {
            return None;
        }
        let com = rb.local_center_of_mass();
        // Collider frame to body frame (identity as the world builds bodies today).
        let local = rb.position().inverse() * *col.position();
        let aabb = shape.compute_local_aabb();
        let extent = aabb.maxs - aabb.mins;
        if !extent.is_finite() || extent.max_element() < params.single_below {
            return Some(vec![Pontoon::new(com, volume, params.min_radius)]);
        }

        let n = grid(extent, params.single_below, params.max_count.max(1));
        let cell = extent / Vec3::new(f32::from(n[0]), f32::from(n[1]), f32::from(n[2]));
        let step = cell / f32::from(LATTICE);
        // (inside count, sum of inside points) per non-empty cell.
        let mut cells: Vec<(u32, Vec3)> = Vec::new();
        for cx in 0..n[0] {
            for cy in 0..n[1] {
                for cz in 0..n[2] {
                    let origin = aabb.mins + cell * Vec3::new(f32::from(cx), f32::from(cy), f32::from(cz));
                    let (mut count, mut sum) = (0_u32, Vec3::ZERO);
                    for i in 0..LATTICE {
                        for j in 0..LATTICE {
                            for k in 0..LATTICE {
                                let ijk = Vec3::new(f32::from(i), f32::from(j), f32::from(k)) + 0.5;
                                let pt = origin + step * ijk;
                                if shape.contains_local_point(pt) {
                                    count += 1;
                                    sum += pt;
                                }
                            }
                        }
                    }
                    if count > 0 {
                        cells.push((count, sum));
                    }
                }
            }
        }
        let total: u32 = cells.iter().map(|c| c.0).sum();
        if total == 0 {
            return Some(vec![Pontoon::new(com, volume, params.min_radius)]);
        }
        // Lattice counts are small (64 per cell): exact in f32.
        #[allow(clippy::cast_precision_loss)]
        let part_of = |count: u32| count as f32 / total as f32;
        let centers: Vec<(Vec3, f32)> = cells
            .iter()
            .map(|&(count, sum)| {
                #[allow(clippy::cast_precision_loss)]
                let mean = sum / count as f32;
                (local * mean, volume * part_of(count))
            })
            .collect();
        let centroid = centers.iter().map(|&(c, v)| c * v).sum::<Vec3>() / volume;
        let shift = com - centroid;
        Some(centers.into_iter().map(|(c, v)| Pontoon::new(c + shift, v, params.min_radius)).collect())
    }
}
