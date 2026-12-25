//! What the world keeps of a projectile it stopped (combat-delivery.md "C8a, first slice", "Stick"): whether the thing
//! stays, falls, bounces off or is gone, where its tip then is, and which of many go when there are too many. Pure; the host owns the things
//! and puts them in the world.
//!
//! - **Tip**: the flying sphere touches the surface `radius` off its centre, so what sticks has its tip at that contact point, then
//!   `depth_m` on along the flight. However flat the hit, the tip is in the surface and the thing never floats beside it. What falls
//!   starts with its tip at the sphere's centre: outside what it hit.
//! - **Off the surface** ([`Flung`]): the flight still ends at the touch, once. What bounces leaves with its speed mirrored about the
//!   normal, less what the surface takes: never into it, never faster than it came. It tumbles the way a push on its tip turns it; hit
//!   straight on, where that push turns nothing, nose down. It starts with the whole of its box outside the surface ([`Rest::placed`]).
//! - **Origin** ([`Rest::origin`]): a model is placed by its own origin, `front` behind its tip. The host measures `front`, so where
//!   a model has its origin does not matter.
//! - **Too many** ([`over_cap`]): the first ones go, but none that is still on its way into the world: it would come back from there.

use glam::{Quat, Vec3};
use sf_coords::WorldPos;

use crate::projectile::{End, Ended, Impact, Impacts};

/// A projectile that is still a thing where the world stopped it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    pub tip: WorldPos,
    /// The way it points: its flight direction, unit.
    pub dir: Vec3,
    pub how: Leaves,
}

/// How a [`Rest`] goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leaves {
    /// It is stuck and stays.
    Stuck,
    /// It falls from here.
    Falls,
    /// It bounces off.
    Flung(Flung),
}

/// How a surface sends a projectile away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flung {
    /// m/s.
    pub linear: Vec3,
    /// rad/s.
    pub angular: Vec3,
    /// Off the surface, unit.
    pub normal: Vec3,
    /// How far the tip is from the surface, m.
    pub gap: f32,
}

impl Flung {
    /// What [`Impact::Bounce`] makes of a flight of `radius` that `ended` on the world.
    fn of(ended: &Ended, radius: f32, (off, along, spin): (f32, f32, f32)) -> Self {
        let share = |s: f32| if s.is_nan() { 0.0 } else { s.clamp(0.0, 1.0) };
        let came = ended.dir * ended.speed;
        let into = ended.normal * came.dot(ended.normal);
        let linear = (came - into) * share(along) + ended.normal * into.length() * share(off);
        let push = linear - came;
        let turn = ended.dir.cross(push);
        // tunables: const (numerical guard: below it the axis is rounding)
        let axis = if turn.length() > push.length() * 1e-3 { turn } else { ended.dir.cross(Vec3::NEG_Y) };
        let angular = axis.try_normalize().unwrap_or(Vec3::X) * push.length() * spin;
        let finite = |v: Vec3| if v.is_finite() { v } else { Vec3::ZERO };
        Self { linear: finite(linear), angular: finite(angular), normal: ended.normal, gap: radius }
    }
}

impl Rest {
    /// What `impacts` leave of a flight of `radius` that `ended` on `surface`, with `roll` in 0..1 for [`Impacts::keep`]. `carried`:
    /// what it hit takes along what sticks in it, so that stays also in what moves. `None`: nothing, or something else than the world ended it.
    #[must_use]
    pub fn of(impacts: &Impacts, ended: &Ended, radius: f32, surface: &str, roll: f32, carried: bool) -> Option<Self> {
        if ended.end != End::World {
            return None;
        }
        let (tip, how) = match impacts.on(surface, ended.on_mover && !carried, roll) {
            Impact::Vanish | Impact::Break => return None,
            Impact::Drop => (ended.at, Leaves::Falls),
            Impact::Stick { depth_m } => (ended.at.offset(ended.dir * depth_m - ended.normal * radius), Leaves::Stuck),
            Impact::Bounce { off, along, spin } => (ended.at, Leaves::Flung(Flung::of(ended, radius, (off, along, spin)))),
        };
        Some(Self { tip, dir: ended.dir, how })
    }

    /// Where the origin of a model goes whose tip is `front` m ahead of it.
    #[must_use]
    pub fn origin(&self, front: f32) -> WorldPos {
        self.tip.offset(-self.dir * front)
    }

    /// [`Self::origin`] of a model turned by `rotation` that fills `bounds` (min, max) about its origin; one that bounces off is moved
    /// along the normal until no corner of them is in the surface.
    #[must_use]
    pub fn placed(&self, front: f32, bounds: [Vec3; 2], rotation: Quat) -> WorldPos {
        let origin = self.origin(front);
        let Leaves::Flung(flung) = self.how else { return origin };
        let normal = rotation.inverse() * flung.normal;
        let nearest = (normal * bounds[0]).min(normal * bounds[1]).element_sum();
        let above = self.tip.delta_f32(origin).dot(flung.normal) + nearest + flung.gap;
        origin.offset(flung.normal * (-above).max(0.0))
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
