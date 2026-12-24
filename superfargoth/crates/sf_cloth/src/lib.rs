//! Cloth in the wind, Bevy-free (`docs/specs/cloth.md`): the record of one kind of cloth ([`ClothKind`], kind [`KIND`]) and the
//! loaded set ([`Library`]), its shape in the wind ([`bend()`], stateless, with the shader twin [`WESL`]), a made mesh
//! ([`ClothMesh`]), and the simulation of a cloth near the player that things can push ([`ClothSim`]). `sf_cloth_bevy` draws it. No game's cloth is named here.
//!
//! One kind for one size of cloth is packed once ([`ClothParams::new`]); a vertex then needs only that, how the cloth hangs in the
//! world ([`ClothFrame`]) and its air ([`ClothAir`]).

mod bend;
mod fit;
mod kind;
mod library;
mod mesh;
mod params;
mod settings;
mod sim;

pub use bend::{ClothAir, ClothFrame, bend, surface};
pub use fit::{ClothFit, fit};
pub use kind::{ClothKind, Edge, Held, Hold, KIND, MAX_POINTS, register_kinds};
pub use library::Library;
pub use mesh::{ClothMesh, Reach, reach};
pub use params::{ClothParams, TIME_WRAP_S, quantise_hz};
pub use settings::*;
pub use sim::*;

/// The WGSL (WESL, no imports, no bindings) module: `ClothParams`, `ClothFrame`, `ClothAir`, `cloth_bend`, `cloth_surface`. The CPU
/// twin is [`bend()`] and [`surface`].
pub const WESL: &str = include_str!("shaders/sf_cloth.wesl");

#[cfg(test)]
mod tests;
