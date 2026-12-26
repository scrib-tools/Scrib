//! Where a rider is on its mount, and where it gets on and off.

use glam::{Quat, Vec3};
use serde::Deserialize;

use crate::kinds::Mount;

/// A side of the mount.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Back,
}

/// The room between the mount and whoever stands beside it, m.
// tunables: const (clearance of two capsules that must not touch)
const GAP: f32 = 0.1;

impl Side {
    /// Where somebody `radius` wide stands on this side of `mount`, in its frame.
    #[must_use]
    pub fn beside(self, mount: &Mount, radius: f32) -> Vec3 {
        let out = mount.radius + radius + GAP;
        match self {
            Self::Left => Vec3::new(out, 0.0, mount.saddle[2]),
            Self::Right => Vec3::new(-out, 0.0, mount.saddle[2]),
            Self::Back => Vec3::new(0.0, 0.0, -out.max(0.5 * mount.length + radius + GAP)),
        }
    }
}

/// The rider's hips in the world, from the mount's feet and the way it is turned (its lean over uneven ground included).
#[must_use]
pub fn seat(mount: &Mount, feet: Vec3, turned: Quat) -> Vec3 {
    feet + turned * Vec3::from(mount.saddle)
}

/// What a rider holds on to, from its own feet: x to its left, y up, z ahead, m. Left, then right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holds {
    pub hips: Vec3,
    pub hands: [Vec3; 2],
    pub feet: [Vec3; 2],
}

/// The holds of a rider whose feet are `hips_up` under the saddle, its hands `apart` from each other on the reins.
#[must_use]
pub fn holds(mount: &Mount, hips_up: f32, apart: f32) -> Holds {
    let hips = Vec3::Y * hips_up;
    let at = |p: [f32; 3]| hips + Vec3::from(p) - Vec3::from(mount.saddle);
    let (reins, half, foot) = (at(mount.reins), Vec3::X * 0.5 * apart, at(mount.stirrup));
    Holds { hips, hands: [reins + half, reins - half], feet: [foot, foot * Vec3::new(-1.0, 1.0, 1.0)] }
}

/// The side to get off on: the one it got on from, then the other, then behind; the first that is `free`. `None`: it stays on.
#[must_use]
pub fn get_off(from: Side, free: impl Fn(Side) -> bool) -> Option<Side> {
    let other = if from == Side::Left { Side::Right } else { Side::Left };
    [from, other, Side::Right, Side::Back].into_iter().find(|s| free(*s))
}

/// How far `mount` has lowered its back, m, when `share` (0 to 1) of getting on or off is done: down for the first half, up
/// again for the second.
#[must_use]
pub fn knelt(mount: &Mount, share: f32) -> f32 {
    mount.kneel * (1.0 - (2.0 * share.clamp(0.0, 1.0) - 1.0).abs())
}
