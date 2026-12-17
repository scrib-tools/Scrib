//! Map bake (map.md "Map bake (MAP2, `sf_map_bake`)"), slice `MAP2a`: the `MapStyle` record, the adapter's
//! [`MapSource`], the `map.bake.*` tunables, the raster maths (hillshade, colour rules, linear box
//! filter), the vector pass (`tiny-skia`) and the four steps `map.index`, `map.px`, `map.tile` and
//! `map.regions`. [`register_steps`] puts them on a `Baker`; [`bake_layer`] bakes one layer and logs
//! the `map: bake ...` line; [`BakedRegions`] is the `sf_map::RegionRaster` over the baked rasters.
//! Bevy-free; nothing here names a game.

// Pixel and metre maths converts between small counts, bytes and floats.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::too_many_arguments,
    reason = "pixel maths over small non-negative counts; Horn's window is named a..i"
)]

mod index;
mod params;
mod raster;
mod regions;
mod source;
mod steps;
mod style;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bake;
mod vector;

pub use index::{
    INDEX_FORMAT, MapIndex, RegionAnchor, authored_image_path, authored_tile_path, index_subject, regions_subject, tile_bytes, tile_subject,
};
pub use params::{BakeParams, MAX_MIB, M_PER_PX, RELIEF_EXAGGERATION, TUNABLES};
pub use raster::hillshade;
pub use regions::{BakedRegions, REGIONS_FORMAT, RegionCells};
pub use source::{Grid, MapSource, RoadPath};
pub use steps::{LayerBake, MAP_INDEX, MAP_PX, MAP_REGIONS, MAP_TILE, MapBake, bake_layer, register_steps};
pub use style::{
    ColorRule, FootprintStyle, MapStyle, PaperStyle, Rgb, RoadStyle, STYLE_KIND, Stroke, WaterStyle,
};
