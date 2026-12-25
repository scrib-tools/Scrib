//! The ready-made human, Bevy-free (`docs/specs/parametric-human.md`): one mesh with body, head and hands ([`HumanModel`]), a list of
//! named shapes that move its vertices and joints, and the plain sum that turns weights by name into one person ([`evaluate`]). [`figure`] makes
//! of that person what a renderer draws: skinned meshes, a few expressions left to move.
//!
//! Nothing here knows where a model comes from. The model's own space is the framework's: metres, Y up, facing +Z, the person's left
//! at +X, feet on the ground.

#[cfg(feature = "convert")]
pub mod convert;
mod deltas;
mod evaluate;
pub mod faces;
mod figure;
mod file;
pub mod fit;
mod look;
pub mod measures;
mod model;
mod numbers;
mod parts;
mod pulls;
pub mod races;
mod rig;
pub mod sample;
mod settings;

#[cfg(test)]
mod figure_tests;
#[cfg(test)]
mod pulls_tests;
#[cfg(test)]
mod rig_tests;
#[cfg(test)]
mod rig_twist_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_damage;

pub use deltas::Deltas;
pub use evaluate::{EvaluatedHuman, evaluate};
pub use figure::{FigureError, HumanFigure, figure, figure_model, figure_rigged, figure_wearing};
pub use file::{FileError, MAGIC, VERSION};
pub use look::{HumanLook, LookError, SurfaceLook};
pub use model::{Corner, HumanModel, Joint, Mix, ModelError, Shape, ShapeKind, Surface, Twist, TwistRig, VertexGroup};
pub use parts::{Part, Parts, PartsError};
pub use pulls::{Handle, Pull, PullError};
pub use rig::{HumanRig, JointMap, RigError, TWIST_JOINT, TwistedRig, rig};
pub use settings::*;

/// A person: weights of shapes and mixes by name. The type a character's recipe already carries, so a save survives a new model.
/// A name that comes twice counts once, with its last weight ([`ShapeWeights::get`](sf_character::ShapeWeights::get)).
pub use sf_character::ShapeWeights as HumanShape;
