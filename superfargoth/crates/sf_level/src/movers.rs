//! Things a level sends on a straight way when asked (spec `docs/specs/test-levels.md`, "Movers"): plain data. How one is asked for, what
//! it is drawn with and what it pushes on its way are the host's.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::Material;

/// One thing and its way. It is there only while it is on it, and stops for nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelMover {
    /// What the host offers it as; one of a kind in the level.
    pub name: String,
    /// Where its middle starts, metres.
    pub from: Vec3,
    /// Where its middle ends, metres.
    pub to: Vec3,
    /// m/s.
    pub speed: f32,
    pub shape: MoverShape,
    /// How firmly it pushes what gives way, above 0, at most 1.
    #[serde(default = "firm")]
    pub firmness: f32,
    #[serde(default)]
    pub material: Material,
}

/// The shape of a [`LevelMover`], metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum MoverShape {
    Ball { radius: f32 },
    /// Round at both ends; `length` from tip to tip.
    Capsule {
        radius: f32,
        length: f32,
        #[serde(default)]
        points: Points,
    },
}

/// Which way the length of a capsule points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Points {
    /// Along its way, as a thrown shaft.
    #[default]
    Along,
    /// Up, as someone who walks.
    Upright,
}

fn firm() -> f32 {
    1.0
}

impl LevelMover {
    /// Where its middle is after `seconds`; it stays at the end.
    #[must_use]
    pub fn at(&self, seconds: f32) -> Vec3 {
        let way = self.to - self.from;
        self.from + way * (seconds * self.speed / way.length()).clamp(0.0, 1.0)
    }

    /// How long its way takes, seconds.
    #[must_use]
    pub fn seconds(&self) -> f32 {
        self.from.distance(self.to) / self.speed
    }

    /// The ends of its middle line, from its middle; alike for a ball.
    #[must_use]
    pub fn ends(&self) -> [Vec3; 2] {
        match self.shape {
            MoverShape::Ball { .. } => [Vec3::ZERO; 2],
            MoverShape::Capsule { radius, length, points } => {
                let half = 0.5 * length - radius;
                let axis = match points {
                    Points::Along => (self.to - self.from).normalize_or_zero(),
                    Points::Upright => Vec3::Y,
                };
                [-half * axis, half * axis]
            }
        }
    }

    #[must_use]
    pub fn radius(&self) -> f32 {
        match self.shape {
            MoverShape::Ball { radius } | MoverShape::Capsule { radius, .. } => radius,
        }
    }

    pub(crate) fn problem(&self) -> Option<&'static str> {
        let above_0 = |v: f32| v.is_finite() && v > 0.0;
        if self.name.trim().is_empty() {
            Some("empty name")
        } else if !(self.from.is_finite() && self.to.is_finite()) {
            Some("from or to not finite")
        } else if self.from.distance(self.to) < 1e-3 {
            Some("from and to are the same place")
        } else if !above_0(self.speed) {
            Some("speed must be > 0")
        } else if !above_0(self.radius()) {
            Some("radius must be > 0")
        } else if matches!(self.shape, MoverShape::Capsule { radius, length, .. } if !(length.is_finite() && length >= 2.0 * radius)) {
            Some("length, from tip to tip, must be at least twice the radius")
        } else if !(self.firmness > 0.0 && self.firmness <= 1.0) {
            Some("firmness must be above 0 and at most 1")
        } else {
            None
        }
    }
}
