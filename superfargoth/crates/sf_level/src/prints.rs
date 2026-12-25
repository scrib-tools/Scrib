//! Prints that lie in a level's snow or ash from the start (spec `docs/specs/test-levels.md`, "Part 2", `prints`): a line of steps
//! somebody took before anyone came. The shapes are the host's records; their ids are opaque here.

use glam::Vec2;
use serde::{Deserialize, Serialize};

/// The most steps one line has.
// tunables: const (format: a slip of the pen, not a budget)
const MAX_STEPS: f32 = 1000.0;

/// A line of steps, left and right in turn, the left foot first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelPrints {
    /// The host's record id of the print's shape.
    pub shape: String,
    /// The middle of the line (x, z) at its first step.
    pub from: Vec2,
    /// Where it goes: the toes point there.
    pub to: Vec2,
    /// From one foot to the other's next, metres along the line.
    #[serde(default = "step")]
    pub step: f32,
    /// Between the middles of the left feet and the right feet, metres.
    #[serde(default = "apart")]
    pub apart: f32,
    /// Times the shape's own size.
    #[serde(default = "size")]
    pub size: f32,
}

// tunables: const (format default: a grown person's walk; the level file sets its own)
fn step() -> f32 {
    0.7
}

// tunables: const (format default: a grown person's walk; the level file sets its own)
fn apart() -> f32 {
    0.2
}

// tunables: const (format default; the level file sets its own)
fn size() -> f32 {
    1.0
}

/// One foot of a [`LevelPrints`] line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelStep {
    /// The middle of the print (x, z).
    pub at: Vec2,
    /// Where the toes point (x, z), length 1.
    pub forward: Vec2,
    pub left: bool,
}

impl LevelPrints {
    /// Every foot of the line, in the order they came down.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    pub fn steps(&self) -> impl Iterator<Item = LevelStep> + use<> {
        let way = self.to - self.from;
        let (forward, count) = (way.normalize_or_zero(), (way.length() / self.step + 1e-3).floor() as u32 + 1);
        // x east, z south: with the toes to the south the left is east.
        let to_left = Vec2::new(forward.y, -forward.x) * (0.5 * self.apart);
        let (from, step) = (self.from, self.step);
        (0..count).map(move |i| {
            let left = i % 2 == 0;
            LevelStep { at: from + forward * (step * i as f32) + if left { to_left } else { -to_left }, forward, left }
        })
    }

    pub(crate) fn problem(&self) -> Option<&'static str> {
        let good = |v: f32| v.is_finite() && v > 0.0;
        if self.shape.trim().is_empty() {
            Some("empty shape")
        } else if !(self.from.is_finite() && self.to.is_finite() && self.from.distance(self.to) > 1e-3) {
            Some("from and to must be finite and apart")
        } else if !(good(self.step) && good(self.size) && self.apart.is_finite() && self.apart >= 0.0) {
            Some("step and size must be > 0, apart 0 or more")
        } else if self.from.distance(self.to) > MAX_STEPS * self.step {
            Some("more than 1000 steps")
        } else {
            None
        }
    }
}
