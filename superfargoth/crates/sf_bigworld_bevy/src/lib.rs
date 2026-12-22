//! Bevy renderer for `sf_bigworld` (spec `superfargoth/docs/specs/big-world-rendering.md`): trees and dense scatter
//! by the million, never as entities.
//!
//! - [`CanopyPlugin`] (BW-7, BW-8): past the last single trees the terrain's own surface draws the forest. The plugin
//!   measures the trees of a [`CanopyForest`] on worker threads, keeps the result around the camera in a clipmap
//!   texture and fills the terrain's [`sf_terrain_bevy::CanopyLayer`]. Off by default (`bigworld.canopy.enabled`).
//! - Example `forest_ceiling` (BW-2): a bench of the retained GPU instance batches (`GpuBatchedMesh3d`) the near tiers
//!   will use. The GPU producer and its plugin arrive in BW-3.

mod canopy;
mod slots;

pub use canopy::{CanopyForest, CanopyPlugin, CanopySettings, CanopyStats, CanopySystems, ForestDensity};
pub use sf_bigworld;
pub use slots::canopy_slots;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_gpu;
