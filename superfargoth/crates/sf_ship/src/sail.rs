//! How a ship sails (`docs/specs/ships.md` "Sail"): from its controls, the wind and its motion to pushes at points of the hull.
//! Pure: the host samples the water and the bed, and applies the pushes. The ship's own frame as in the crate docs, SI units.

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::ShipDef;

/// kg/m3.
const AIR: f32 = 1.2; // tunables: const (the density of air)
const WATER: f32 = 1000.0; // tunables: const (the density of water)
/// How hard a flat plate square to a stream is pushed, over the stream's pressure.
const PLATE: f32 = 1.2; // tunables: const (the drag coefficient of a square plate, a constant of nature)

/// A sail across its mast.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sail {
    /// Where the wind pushes: the higher, the more it leans the ship.
    pub at: Vec3,
    /// All the way down, m2. More than the drawn cloth makes a livelier ship.
    pub area_m2: f32,
    /// How far its yard turns to either side.
    pub swing_deg: f32,
    /// The middle of the yard its cloth hangs from.
    #[serde(default)]
    pub yard: Vec3,
    /// The cloth one sees, m2; 0: none is drawn.
    #[serde(default)]
    pub drawn_m2: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rudder {
    pub at: Vec3,
    pub area_m2: f32,
    /// How far it turns to either side.
    pub swing_deg: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    /// Where its chain leaves the hull.
    pub at: Vec3,
    /// The deepest bed it reaches, m below `at`.
    pub chain_m: f32,
    /// How far the ship drifts before the chain is taut, m.
    pub slack_m: f32,
    /// The strongest pull it holds, N; more drags it along the bed.
    pub holds_n: f32,
}

/// The water's drag on the hull, over that on a drifting box: little ahead, much across, which is what a keel does.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glide {
    pub ahead: f32,
    pub across: f32,
}

impl Default for Glide {
    fn default() -> Self {
        Self { ahead: 1.0, across: 1.0 } // tunables: const (no change: a drifting box; a ship says its own)
    }
}

/// How one sail is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trim {
    /// 0: rolled up, 1: all the way down.
    pub set: f32,
    /// -1 to 1 of the yard's swing; positive turns it as a positive turn about +y.
    pub yard: f32,
}

/// Where a ship's controls stand. Numbers only: a hand, a test or the net may change them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Controls {
    /// One per sail of the ship.
    pub sails: Vec<Trim>,
    /// -1 to 1; positive steers to the right.
    pub wheel: f32,
    /// 0: up, 1: all the way down.
    pub anchor: f32,
}

impl Controls {
    /// Sails rolled up, wheel straight, anchor down where there is one.
    #[must_use]
    pub fn moored(def: &ShipDef) -> Self {
        Self { sails: vec![Trim::default(); def.sails.len()], wheel: 0.0, anchor: if def.anchor.is_some() { 1.0 } else { 0.0 } }
    }
}

/// How the ship moves and what blows, all in the world's axes, m/s and rad/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub rotation: Quat,
    /// Of its centre of mass.
    pub velocity: Vec3,
    pub spin: Vec3,
    /// The centre of mass in the ship's frame.
    pub mass_center: Vec3,
    pub wind: Vec3,
}

impl Motion {
    /// The velocity of a point of the ship.
    #[must_use]
    pub fn at(&self, point: Vec3) -> Vec3 {
        self.velocity + self.spin.cross(self.rotation * (point - self.mass_center))
    }

    /// Where the bow points, level; zero for a ship that stands on end.
    #[must_use]
    pub fn ahead(&self) -> Vec3 {
        (self.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero()
    }
}

/// A force in the world's axes, N, at a point of the ship.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    pub at: Vec3,
    pub force: Vec3,
}

fn unit(value: f32) -> f32 {
    if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 }
}

/// How hard a stream that meets a plate of `area` at `flow` pushes it, along its unit normal.
fn plate(density: f32, area: f32, flow: Vec3, normal: Vec3) -> Vec3 {
    0.5 * density * PLATE * area * flow.length() * flow.dot(normal) * normal
}

impl Sail {
    /// Which way the front of its cloth looks, in the ship's frame.
    #[must_use]
    pub fn normal(&self, trim: Trim) -> Vec3 {
        Quat::from_rotation_y(unit(trim.yard) * self.swing_deg.to_radians()) * Vec3::NEG_Z
    }

    /// What the wind does to it. It pulls ahead by at least the `forgiving` share of what a following wind would.
    #[must_use]
    pub fn push(&self, trim: Trim, motion: &Motion, forgiving: f32) -> Push {
        let area = self.area_m2 * unit(trim.set).max(0.0);
        let apparent = motion.wind - motion.at(self.at);
        let force = plate(AIR, area, apparent, motion.rotation * self.normal(trim));
        if forgiving <= 0.0 {
            return Push { at: self.at, force };
        }
        let ahead = motion.ahead();
        // By the true wind, so that it fades with the ship's own way and never outruns a well set sail.
        let way = motion.velocity.dot(ahead).max(0.0);
        let least = forgiving.min(1.0) * 0.5 * AIR * PLATE * area * (motion.wind.length() - way).max(0.0).powi(2);
        Push { at: self.at, force: force + ahead * (least - force.dot(ahead)).max(0.0) }
    }
}

impl Rudder {
    /// `water`: the water's velocity there; `None`: it is out of the water.
    #[must_use]
    pub fn push(&self, wheel: f32, motion: &Motion, water: Option<Vec3>) -> Push {
        let force = water.map_or(Vec3::ZERO, |water| {
            let ahead = motion.ahead();
            let past = (motion.at(self.at) - water).dot(ahead);
            // Steering to the right pushes the stern to the left; going astern it is the other way round.
            let left = Vec3::Y.cross(ahead);
            let angle = unit(wheel) * self.swing_deg.to_radians();
            left * (0.5 * WATER * PLATE * self.area_m2 * past * past.abs() * angle.sin() * angle.cos())
        });
        Push { at: self.at, force }
    }
}

impl Anchor {
    /// What the chain does to a ship of `mass` whose anchor lies `to` away (from [`Self::at`], the world's axes), and how far the
    /// anchor is dragged after it this tick. The pull is level: a chain's weight does not hold the bow down.
    #[must_use]
    pub fn push(&self, to: Vec3, mass: f32, motion: &Motion, dt: f32) -> (Push, Vec3) {
        let level = to.with_y(0.0);
        let Some(toward) = level.try_normalize() else { return (Push { at: self.at, force: Vec3::ZERO }, Vec3::ZERO) };
        let over = (level.length() - self.slack_m).max(0.0);
        if over <= 0.0 || dt <= 0.0 {
            return (Push { at: self.at, force: Vec3::ZERO }, Vec3::ZERO);
        }
        // A critically damped spring as soft as the chain is slack: taut within about a second.
        let omega = 1.0_f32.min(0.5 / dt);
        let away = -motion.at(self.at).dot(toward);
        let wanted = (mass * omega * (omega * over + 2.0 * away)).max(0.0);
        let force = wanted.min(self.holds_n);
        let dragged = if wanted > self.holds_n { -toward * over.min(away.max(0.0) * dt) } else { Vec3::ZERO };
        (Push { at: self.at, force: toward * force }, dragged)
    }
}
