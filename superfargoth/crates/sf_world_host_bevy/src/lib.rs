//! The host of a generated world: what any game does to stand in a folder that `scrib-worldgen world` baked.
//!
//! [`WorldFolder`] opens the folder: its terrain, its start and an index of its bare ground, so its cells stream and its
//! colliders with them. [`sync_origin`] keeps the terrain, the sky and the temporal history on the floating origin.
//! [`add_live_filter`] keeps the erosion filter's tunables live. What stands on the ground (rocks, plants, towns) is the game's.

mod filter;
mod folder;
mod origin;

pub use filter::{TUNABLES, WORLDGEN_FILTER, WORLDGEN_OCTAVES, WORLDGEN_SHARP, WorldgenTiles, add_live_filter, summary};
pub use folder::{EYE_M, FILE, WorldFolder, ground_index, start_view};
pub use origin::{add_origin, sea_level, sync_origin};
