//! Generic world map (map.md): layers, places and place kinds as records, fog reveal grids per player,
//! discovery through a bucket grid, pins, the map view-model and the `sf/map` save section. Bevy-free;
//! nothing names a game.
//!
//! Records ([`register_kinds`]; a later definition of an id replaces it, so a mod can change one) are
//! indexed once by [`MapBook`]. [`MapReveal`] is host state and changes only through [`MapCommand`]s.
//! The view-model (`MapView`, tiles, labels, pins) is the map screen's test surface. Out of MAP1 and `MAP3a`: the baked region raster (a [`RegionRaster`] seam), the screen (`MAP3b`), the compass (`MAP4`).

// Fog and bucket geometry converts between metres, cells and counts that are small by construction.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    reason = "grid cells and buckets are small non-negative counts"
)]

mod book;
mod grid;
mod model;
mod params;
mod pins;
mod raster;
mod reveal;
mod save;
mod view;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_view;

pub use book::{BuildIssue, MapBook};
pub use grid::RevealGrid;
pub use model::*;
pub use params::*;
pub use pins::{MapPin, NewPin, PIN_TEXT_MAX, PinBook, PinError, PinId, PinLimits, PinOp};
pub use raster::{NoRaster, RegionRaster};
pub use reveal::{
    DiscoverCause, DiscoverySource, MapCommand, MapCtx, MapError, MapOutcome, MapReveal, PlaceDiscovered, PlaceFilter, PlayerMap,
};
pub use view::{LabelCandidate, MapView, ScreenRect, TILE_PX, TileId, TileSource, VisibleTile, declutter};
pub use save::{LoadReport, MapSave, SAVE_VERSION, SECTION, SaveError, SavedGrid, SavedPlayer};
