//! Cloth a level hangs, and its wind (spec `docs/specs/test-levels.md`, "Cloth and wind"): plain data. What a kind of cloth is, how it
//! moves and what weather there is are the host's.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// A piece of cloth. Seen from its front it hangs from its upper left corner: to the right and down.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelCloth {
    /// Written under it in the world when given.
    #[serde(default)]
    pub name: Option<String>,
    /// The host's kind of cloth, opaque here.
    pub kind: String,
    /// Its upper left corner, metres.
    pub at: Vec3,
    /// Degrees about +y. 0: its front looks toward +z and its width runs toward +x.
    #[serde(default)]
    pub yaw: f32,
    /// sRGB, 0..=1.
    #[serde(default = "white")]
    pub color: Vec3,
    /// Times the size of its kind.
    #[serde(default = "one")]
    pub scale: f32,
}

fn white() -> Vec3 {
    Vec3::ONE
}

fn one() -> f32 {
    1.0
}

impl LevelCloth {
    pub(crate) fn problem(&self) -> Option<&'static str> {
        if self.kind.trim().is_empty() {
            Some("empty kind")
        } else if self.name.as_ref().is_some_and(|n| n.trim().is_empty()) {
            Some("empty name")
        } else if !(self.at.is_finite() && self.yaw.is_finite()) {
            Some("at or yaw not finite")
        } else if !(self.color.cmpge(Vec3::ZERO).all() && self.color.cmple(Vec3::ONE).all()) {
            Some("color outside 0..=1")
        } else if !(self.scale.is_finite() && self.scale > 0.0) {
            Some("scale must be > 0")
        } else {
            None
        }
    }
}

/// The wind of a level, held fast against the host's weather.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelWind {
    /// Mean speed 10 m over the ground, m/s.
    pub speed: f32,
    /// The way it blows, degrees about +y (0 = toward -z, as a spawn's `yaw`).
    pub toward: f32,
    /// How far gusts and lulls go from the mean speed, 0..=1; `None`: the weather's.
    #[serde(default)]
    pub gustiness: Option<f32>,
}

impl LevelWind {
    /// The way a wind `toward` blows, world (x, z), length 1.
    #[must_use]
    pub fn way(toward: f32) -> Vec2 {
        let (sin, cos) = toward.to_radians().sin_cos();
        Vec2::new(-sin, -cos)
    }

    /// [`Self::way`] back: degrees, 0..360; 0 for no way at all.
    #[must_use]
    pub fn toward(way: Vec2) -> f32 {
        if way == Vec2::ZERO { 0.0 } else { (-way.x).atan2(-way.y).to_degrees().rem_euclid(360.0) }
    }

    pub(crate) fn problem(&self) -> Option<&'static str> {
        let gusts = self.gustiness.is_none_or(|g| (0.0..=1.0).contains(&g));
        let fine = self.speed.is_finite() && self.speed >= 0.0 && self.toward.is_finite() && gusts;
        (!fine).then_some("needs a speed >= 0, a finite toward and a gustiness in 0..=1")
    }
}

/// A box with less wind in it: behind a wall, in a tent. It is not seen; objects show why it is calm there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelShelter {
    /// Centre of its footprint at the bottom, metres.
    pub at: Vec3,
    /// Width, height, depth, metres.
    pub size: Vec3,
    /// Degrees about +y.
    #[serde(default)]
    pub yaw: f32,
    /// How much of the wind is left inside, 0..=1.
    pub factor: f32,
    /// Metres outside the box over which the wind comes back.
    #[serde(default = "one")]
    pub edge: f32,
}

impl LevelShelter {
    /// The middle of the box.
    #[must_use]
    pub fn middle(&self) -> Vec3 {
        self.at + Vec3::Y * 0.5 * self.size.y
    }

    pub(crate) fn problem(&self) -> Option<&'static str> {
        let fine = self.at.is_finite()
            && self.size.is_finite()
            && self.size.min_element() > 0.0
            && self.yaw.is_finite()
            && (0.0..=1.0).contains(&self.factor)
            && self.edge.is_finite()
            && self.edge >= 0.0;
        (!fine).then_some("needs a size > 0, a factor in 0..=1, an edge >= 0 and everything finite")
    }
}
