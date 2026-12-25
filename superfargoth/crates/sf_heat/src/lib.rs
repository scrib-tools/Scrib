//! Heat haze, Bevy-free (`docs/specs/heat-haze.md`): the sources of hot air as records (kind [`KIND`]), which of them are worth
//! drawing and what the shader needs to know of each ([`choose`]), and how much hot air a look goes through ([`layer`]).
//! `sf_heat_bevy` draws them. Nothing here knows a game's names.
//!
//! The plume is ported from `bevy_elements` (<https://github.com/bevy-coven/bevy_elements>, commit `2502eac`, `src/heat_haze/mod.rs` and
//! `haze.wesl`, MIT OR Apache-2.0). Changed: what a plume looks like is a record; the most visible sources are taken instead of the
//! first eight, they keep their place from frame to frame and fade before they leave; everything is relative to the eye. The layer is
//! our own.

mod choose;
mod def;
pub mod layer;
mod settings;

pub use choose::{Candidate, Choice, Drawn, Held, MAX_SOURCES, PLUME_END, Steady, View, choose};
pub use def::{HeatDef, KIND, Library, register_kinds};
pub use settings::*;

#[cfg(test)]
mod tests;
