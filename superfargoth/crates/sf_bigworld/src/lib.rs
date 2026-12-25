//! Bevy-free big-world rendering core (spec `superfargoth/docs/specs/big-world-rendering.md`, slice BW-1): millions
//! of trees and dense scatter that are never entities.
//!
//! The world is cut into square tiles on the ground plane. A deterministic instance source fills a tile on demand,
//! the tile is packed into 16-byte instances for one GPU pool block, and a ring planner keeps the tiles around the
//! viewer resident. Which representation an instance gets (mesh, impostor, tile aggregate) comes from its size on
//! screen. The renderer (`sf_bigworld_bevy`) runs these same functions as the CPU twin of its GPU producer.
//!
//! Frame: metres, x and z on the ground plane, y up. This crate names no game format.

mod bands;
mod canopy;
mod canopy_clip;
pub mod canopy_math;
mod crowns;
mod hash;
mod instance;
mod ring;
mod source;
mod stand_in;
mod tile;
pub mod tunables;
mod variants;
mod wind_paint;

pub use bands::{BandSettings, Bands, SpeciesDims, TierFades, ViewScale};
pub use canopy::{CanopyCell, CanopyPyramid, CanopySpecies, CanopyTile};
pub use canopy_clip::{ClipRect, ClipSettings, CoverClipmap};
pub use crowns::{CROWNS, CrownTexture, TEXELS_PER_CROWN};
pub use instance::{Instance, PackedInstance, PackedTile, TileHeader};
pub use ring::{Ring, RingDelta, RingSettings, ring_radii};
pub use source::{InstanceSource, SyntheticForest, Thinned};
pub use stand_in::{StandInMesh, StandInShape, stand_in};
pub use tile::TileKey;
pub use variants::{Variants, Varied};
pub use wind_paint::{TreeFrame, wind_paint};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bands;
#[cfg(test)]
mod tests_canopy;
#[cfg(test)]
mod tests_canopy_clip;
#[cfg(test)]
mod tests_ring;
#[cfg(test)]
mod tests_stand_in;
