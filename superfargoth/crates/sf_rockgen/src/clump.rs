//! Clump recipe (rockgen.md RG-9f "spatter"): a union of flattened ellipsoid blobs, welded lava clots. Blob `k`
//! is the ellipsoid of semi-axes `(r, r, r·flatten)` around its centre; radii are drawn uniform in [`spread`, 1] × the
//! largest radius that fits the rock's box and sorted large to small. The first blob sits at the origin; each next
//! one leans on a random earlier blob, its centre at the distance where the two overlap by the formations'
//! [`OVERLAP`] of the smaller one's diameter (at least [`MIN_OVERLAP_CELLS`]), then clamped per axis into the
//! box where it fits whole. In the frame where z is divided by `flatten` every blob is a sphere, and the clamp
//! never moves a centre away from the earlier (larger, so already inside the smaller box) blob along any axis:
//! the overlap survives, so the union is one solid and stays inside the rock's box.

use glam::Vec3;

use crate::formations::{MIN_OVERLAP_CELLS, OVERLAP};
use crate::noise::Stream;
use crate::sdf::Piece;

/// What the clump looks like (unit frame; the boulder's tunables in [`crate::BoulderParams`]).
pub(crate) struct ClumpSpec {
    pub blobs: u32,
    pub flatten: f32,
    pub size_spread: f32,
}

/// One blob: centre and semi-axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Blob {
    pub centre: Vec3,
    pub axes: Vec3,
}

impl Blob {
    /// The blob's radius in the frame where z is divided by the flattening (a sphere there).
    fn radius(&self) -> f32 {
        self.axes.x
    }
}

/// The clump's blobs inside the box of half-extents `half` (x ≥ y ≥ z, the unit frame's sorted extents).
pub(crate) fn clump_blobs(spec: &ClumpSpec, half: Vec3, voxel: f32, rng: &mut Stream) -> Vec<Blob> {
    let flatten = spec.flatten.max(f32::MIN_POSITIVE);
    let r_max = half.y.min(half.z / flatten);
    let mut radii: Vec<f32> =
        (0..spec.blobs.max(1)).map(|_| r_max * (spec.size_spread + (1.0 - spec.size_spread) * rng.unit())).collect();
    radii.sort_by(|a, b| b.total_cmp(a));
    let to_world = Vec3::new(1.0, 1.0, flatten);
    let mut blobs: Vec<Blob> = Vec::with_capacity(radii.len());
    for r in radii {
        let axes = Vec3::new(r, r, r * flatten);
        let room = (half - axes).max(Vec3::ZERO);
        let centre = match blobs.len() {
            0 => Vec3::ZERO,
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
            n => {
                let j = ((rng.unit() * n as f32) as usize).min(n - 1);
                let on = blobs[j];
                let overlap = (OVERLAP * 2.0 * r).max(MIN_OVERLAP_CELLS * voxel);
                let dist = (on.radius() + r - overlap).max(0.0);
                let c = on.centre + rng.direction() * to_world * dist;
                c.clamp(-room, room)
            }
        };
        blobs.push(Blob { centre, axes });
    }
    blobs
}

/// The clump's pieces (one ellipsoid each, no planes) and the half-extent of the box that holds them.
pub(crate) fn clump_pieces(blobs: &[Blob]) -> (Vec<Piece>, Vec3) {
    let reach = blobs.iter().fold(Vec3::ZERO, |r, b| r.max(b.centre.abs() + b.axes));
    let pieces = blobs.iter().map(|b| Piece { ellipsoid: Some(b.axes), centre: b.centre, ..Piece::default() }).collect();
    (pieces, reach)
}

/// Scaled distance between two blob centres (z divided by the flattening): below the sum of radii = they overlap.
#[cfg(test)]
pub(crate) fn scaled_distance(a: &Blob, b: &Blob, flatten: f32) -> f32 {
    ((a.centre - b.centre) / Vec3::new(1.0, 1.0, flatten)).length()
}
