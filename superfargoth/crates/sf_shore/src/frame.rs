//! Where the simulated square lies on a level (ours; Swash's square is fixed at the origin with the open sea towards
//! -Z, `src/app/contracts.ts:1-6` at `3ff9796`). The solver keeps Swash's frame: [`ShoreFrame`] maps world (x, z) into
//! it with one rotation and a translation, and [`ShorePlacement`] measures the depths Swash fixes as constants
//! (`SHELF_DEPTH`, `FAR_DEPTH`) from the level's own bed.

use glam::Vec2;

/// The square's local frame: centre `at`, local +Z towards the beach (against `seaward`), side `size`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoreFrame {
    /// Middle of the square, world (x, z).
    pub at: Vec2,
    /// Side, m.
    pub size: f32,
    /// Local +X in world (x, z), unit.
    pub ex: Vec2,
    /// Local +Z in world (x, z), unit: from the open sea onto the beach.
    pub ez: Vec2,
}

impl ShoreFrame {
    /// The frame of a square at `at`, `size` wide, whose open sea lies towards `seaward` (world, any length but 0).
    pub fn new(at: Vec2, size: f32, seaward: Vec2) -> Self {
        let ez = -seaward.normalize_or(Vec2::NEG_Y);
        // A rotation about Y, never a mirror: local X = (ez.y, -ez.x).
        Self { at, size, ex: Vec2::new(ez.y, -ez.x), ez }
    }

    /// World (x, z) to local.
    pub fn to_local(&self, world: Vec2) -> Vec2 {
        let d = world - self.at;
        Vec2::new(d.dot(self.ex), d.dot(self.ez))
    }

    /// Local to world (x, z).
    pub fn to_world(&self, local: Vec2) -> Vec2 {
        self.at + self.ex * local.x + self.ez * local.y
    }

    /// A world direction in the local frame.
    pub fn dir_to_local(&self, dir: Vec2) -> Vec2 {
        Vec2::new(dir.dot(self.ex), dir.dot(self.ez))
    }
}

/// Depths measured from the level's bed (`shore-sim.md` "Local frame and placement").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShorePlacement {
    /// Mean depth under the still sea along the seaward rim, m (in place of Swash `SHELF_DEPTH`).
    pub shelf: f32,
    /// Depth 150 m seaward of the rim's middle, at least `shelf` (in place of Swash `FAR_DEPTH`).
    pub far: f32,
}

/// Samples along the seaward rim. // tunables: const (a measurement grid, not a trade-off)
const RIM_SAMPLES: usize = 64;
/// Shallowest rim depth the swell is built for, m: a dry rim still gets finite wavenumbers.
// tunables: const (a guard against a division by zero in the dispersion relation, not a look)
const MIN_SHELF: f32 = 0.25;

impl ShorePlacement {
    /// Measures the depths of `frame` from `bed(world x, z)`, heights relative to the still sea.
    pub fn measure(frame: &ShoreFrame, bed: impl Fn(Vec2) -> f32) -> Self {
        let half = 0.5 * frame.size;
        let mut sum = 0.0;
        for i in 0..RIM_SAMPLES {
            let x = -half + frame.size * (i as f32 + 0.5) / RIM_SAMPLES as f32;
            sum += (-bed(frame.to_world(Vec2::new(x, -half)))).max(0.0);
        }
        let shelf = (sum / RIM_SAMPLES as f32).max(MIN_SHELF);
        let far = (-bed(frame.to_world(Vec2::new(0.0, -half - crate::sea::FAR_RAMP)))).max(shelf);
        Self { shelf, far }
    }
}
