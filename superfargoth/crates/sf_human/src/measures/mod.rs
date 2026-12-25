//! Sliders a person understands (`docs/specs/human-measures.md`): bodies are measured on the mesh as with a tape ([`Ruler`]), the
//! direction that changes one measure and leaves others alone is solved from many of them ([`fit`]), and the result is a [`Mix`]
//! (`crate::Mix`) by name, which [`evaluate`](crate::evaluate) already knows.
//!
//! What is measured, the sliders and the ready people are records ([`Book`]): one more needs a file.

mod book;
pub(crate) mod fit;
pub(crate) mod ruler;
mod shaping;
pub(crate) mod solve;

#[cfg(test)]
pub(crate) mod tests;

pub use book::{
    Axis, Book, HUMAN_RECORDS, Measure, Pick, Point, Population, Preset, Reading, Slider, Unit,
    apply_default_records, register_kinds,
};
pub(crate) use fit::body;
pub use fit::{FittedMeasure, FittedSlider, Proof, Sliders, fit};
pub use ruler::Ruler;
pub use shaping::{Shaping, Start};
