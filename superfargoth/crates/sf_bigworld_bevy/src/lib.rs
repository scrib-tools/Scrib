//! Bevy renderer for `sf_bigworld` (spec `superfargoth/docs/specs/big-world-rendering.md`): trees and dense scatter
//! by the million, never as entities.
//!
//! - [`CanopyPlugin`] (BW-7, BW-8): past the last single trees the terrain's own surface draws the forest. The plugin
//!   measures the trees of a [`CanopyForest`] on worker threads, keeps the result around the camera in a clipmap
//!   texture and fills the terrain's [`sf_terrain_bevy::CanopyLayer`]. Off by default (`bigworld.canopy.enabled`).
//! - [`NearTreesPlugin`] (T0): the trees around the camera as meshes, from the same forest, each a slot of its species' GPU
//!   instance batch. Off by default (`bigworld.mesh.enabled`).
//! - [`TreeImpostorsPlugin`] (T1): from there to where the far forest is complete the same trees as cards that show a picture
//!   of them, in clusters of 128. Off by default (`bigworld.impostor.enabled`).
//! - Example `forest_ceiling` (BW-2): a bench of the retained GPU instance batches (`GpuBatchedMesh3d`) the near trees
//!   use.

mod blocks;
mod canopy;
mod crowns;
mod far_trees;
mod impostor;
mod models;
mod near;
mod slots;
mod tiles;
/// Whoever fills instance batches from the processor (the scattered plants of a generated world do too).
pub mod upload;
mod view;
mod wind;

pub use blocks::TreeImpostorBatch;
pub use canopy::{CanopyForest, CanopyPlugin, CanopySettings, CanopyStats, CanopySystems, ForestDensity};
pub use crowns::{ForestSheds, GroundHeight};
pub use far_trees::TreeImpostorsStats;
pub use impostor::{TreeImpostorKey, TreeImpostorMaterial, TreeImpostorParams, TreeImpostorsPlugin, TreeImpostorsSettings};
pub use models::{TreeLod, TreeLodScreen, TreeModel, TreeParts, TreeShape, TreeSkin, TreeStand};
pub use near::{NearTreeBatch, NearTreesPlugin, NearTreesSettings, NearTreesStats};
pub use sf_bigworld;
pub use slots::canopy_slots;
pub use wind::{ATTRIBUTE_TREE_WIND, TreeWind, TreeWindLook, TreeWindParams, TreeWindSettings, WindyTreeMaterial};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_crowns;
#[cfg(test)]
mod tests_far;
#[cfg(test)]
mod tests_gpu;
#[cfg(test)]
mod tests_impostor;
#[cfg(test)]
mod tests_models;
#[cfg(test)]
mod tests_near;
#[cfg(test)]
mod tests_wind;
