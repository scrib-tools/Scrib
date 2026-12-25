//! Shelter: boxes in which the weather's wind is weaker (a tent, a yard
//! behind walls, a ship's cabin). The scene's, not the weather's: never part
//! of [`crate::WindState`] (saved), a [`crate::WindFrame`] takes them on top.

use glam::{Vec3, Vec4};
use sf_coords::WorldPos;

use crate::field;
use crate::frame::WindShelterGpu;

/// Boxes one frame carries. Every sample walks them all, per vertex on the
/// GPU, so the list stays short: 16 boxes cover a camp or a street, and
/// what is further away than the 16 nearest is too far to see the difference.
pub const MAX_SHELTERS: usize = 16; // tunables: const (capacity)

/// A box that keeps the weather's wind out. Local [`crate::WindSource`]s
/// are not touched (a fan in a tent still blows). Where boxes overlap the
/// calmest one counts, they do not multiply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindShelter {
    pub center: WorldPos,
    /// Turn around +Y in radians, right-handed (as `Quat::from_rotation_y`).
    pub yaw: f32,
    /// Half the box's size along its own axes (m).
    pub half_extents: Vec3,
    /// How much of the weather's wind is left everywhere inside, `[0, 1]`.
    pub factor: f32,
    /// Outside the box the wind comes back smoothly over this distance (m).
    pub edge: f32,
}

impl WindShelter {
    pub(crate) fn upload(&self, origin: WorldPos) -> WindShelterGpu {
        let (sin, cos) = self.yaw.sin_cos();
        WindShelterGpu {
            a: origin.delta_f32(self.center).extend(self.factor.clamp(0.0, 1.0)),
            // The edge is a divisor in the shader: at least a millimeter.
            b: self.half_extents.max(Vec3::ZERO).extend(self.edge.max(1e-3)),
            c: Vec4::new(cos, sin, 0.0, 0.0),
        }
    }
}

/// The boxes a frame around `origin` carries: those that calm anything, and
/// of more than [`MAX_SHELTERS`] the ones whose surface is nearest to
/// `origin` (the calmer first at the same distance), whatever their order in
/// `shelters`.
pub fn nearest_shelters(shelters: &[WindShelter], origin: WorldPos) -> Vec<WindShelter> {
    let mut picked: Vec<WindShelter> = shelters.iter().filter(|s| s.factor < 1.0).copied().collect();
    if picked.len() > MAX_SHELTERS {
        picked.sort_by_cached_key(|s| {
            let distance = field::shelter_distance(&s.upload(origin), Vec3::ZERO);
            // Never negative, so the bits sort as the numbers do.
            (distance.to_bits(), s.factor.max(0.0).to_bits(), s.center.cell.to_array(), s.center.local.to_array().map(f32::to_bits))
        });
        picked.truncate(MAX_SHELTERS);
    }
    picked
}
