//! Particle effects as data, Bevy-free (`docs/specs/particles.md`): the effect record (kind [`KIND`], one per file by
//! custom), when its particles are born ([`Emission`]), what gives way when too much runs ([`Budget`]) and the loaded
//! set ([`Library`]). `sf_fx_bevy` draws them. No game's effect names live here.

mod budget;
mod def;
mod emission;
mod library;
mod settings;

pub use budget::{Budget, Load};
pub use def::{Blend, EffectDef, EmitterDef, Facing, KIND, Light, MAX_CAPACITY, MAX_KEYS, Shape, Spawn, register_kinds};
pub use emission::Emission;
pub use library::Library;
pub use settings::*;

#[cfg(test)]
mod tests;
