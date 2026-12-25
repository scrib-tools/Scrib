//! The game's environment layer (app-split.md slice 6): the sea and interior water (`water`),
//! the weather records, CLI, live control (`weather`) and hot reload (`weather_reload`), Masser, Secunda and the sun disk
//! (`night_sky`), and the view's render settings (`render`: ray tracing, upscaling, shadows).

mod below;
pub mod breath;
pub mod emitters;
pub mod float;
pub mod look;
pub mod night_sky;
pub mod quality_tunables;
pub mod reactive_bodies;
pub mod render;
pub mod shadow_tunables;
pub mod swim;
pub mod terrain_blend;
pub mod terrain_shading;
mod wading;
pub mod water;
pub mod water_fx;
pub mod water_network;
pub mod weather;
pub mod weather_reload;
pub mod world_climates;
pub mod worldgen_water;
#[cfg(test)]
mod counts;
#[cfg(test)]
mod fog_parity_tests;
#[cfg(test)]
mod light_budget_tests;
#[cfg(test)]
mod deck_gaps_tests;
#[cfg(test)]
#[path = "tunables_tests.rs"]
mod tunables_tests;
#[cfg(test)]
mod ground_shapes_tests;
