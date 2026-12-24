//! What the world keeps of a projectile it stopped (combat-delivery.md "C8a, first slice", "Stick"): whether the thing
//! stays, falls or is gone, where its tip then is, and which of many go when there are too many. Pure; the host owns the things
//! and puts them in the world.
//!
//! - **Tip**: the flying sphere touches the surface `radius` off its centre, so what sticks has its tip at that contact point, then
//!   `depth_m` on along the flight. However flat the hit, the tip is in the surface and the thing never floats beside it. What falls
//!   starts with its tip at the sphere's centre: outside what it hit.
//! - **Origin** ([`Rest::origin`]): a model is placed by its own origin, `front` behind its tip. The host measures `front`, so where
//!   a model has its origin does not matter.
//! - **Too many** ([`over_cap`]): the first ones go, but none that is still on its way into the world: it would come back from there.

use glam::Vec3;
use sf_coords::WorldPos;

use crate::projectile::{End, Ended, Impact, Impacts};

/// A projectile that stays where the world stopped it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    pub tip: WorldPos,
    /// The way it points: its flight direction, unit.
    pub dir: Vec3,
    /// It is stuck; else it falls from here.
    pub stuck: bool,
}

impl Rest {
    /// What `impacts` leave of a flight of `radius` that `ended` on `surface`, with `roll` in 0..1 for [`Impacts::keep`]. `None`:
    /// nothing, or something else than the world ended it.
    #[must_use]
    pub fn of(impacts: &Impacts, ended: &Ended, radius: f32, surface: &str, roll: f32) -> Option<Self> {
        if ended.end != End::World {
            return None;
        }
        let (tip, stuck) = match impacts.on(surface, ended.on_mover, roll) {
            Impact::Vanish | Impact::Break => return None,
            Impact::Drop => (ended.at, false),
            Impact::Stick { depth_m } => (ended.at.offset(ended.dir * depth_m - ended.normal * radius), true),
        };
        Some(Self { tip, dir: ended.dir, stuck })
    }

    /// Where the origin of a model goes whose tip is `front` m ahead of it.
    #[must_use]
    pub fn origin(&self, front: f32) -> WorldPos {
        self.tip.offset(-self.dir * front)
    }
}

/// What [`over_cap`] says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Excess<Id> {
    /// These go now, the first one first.
    pub go: Vec<Id>,
    /// Some more should, but are not in the world yet: ask again.
    pub waits: bool,
}

/// Which of `kept` (a number that grows with each, and the thing) are more than `max`: the lowest numbers, but none that `on_its_way`.
#[must_use]
pub fn over_cap<Id: Copy>(mut kept: Vec<(u64, Id)>, max: usize, on_its_way: impl Fn(Id) -> bool) -> Excess<Id> {
    kept.sort_unstable_by_key(|(n, _)| *n);
    kept.truncate(kept.len().saturating_sub(max));
    let over = kept.len();
    let go: Vec<Id> = kept.into_iter().map(|(_, id)| id).filter(|id| !on_its_way(*id)).collect();
    Excess { waits: go.len() < over, go }
}

#[cfg(test)]
#[path = "stuck_tests.rs"]
mod tests;
