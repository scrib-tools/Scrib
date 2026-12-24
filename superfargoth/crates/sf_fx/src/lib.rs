//! Particle effects as data, Bevy-free (`docs/specs/particles.md`): the effect record (kind [`KIND`], one per file by
//! custom), which of them a spell ([`SpellFx`]), a fall into water ([`WaterFx`]) and a blow on the world ([`SurfaceFx`]) play, when its particles are born ([`Emission`]),
//! what gives way when too much runs ([`Budget`]) and the loaded set ([`Library`]). `sf_fx_bevy` draws them. No game's effect names live here.
//!
//! With the feature `bevy`, also the message gameplay asks with (`FxRequest`): a crate that only asks needs nothing else.

mod budget;
mod def;
mod emission;
mod library;
#[cfg(feature = "bevy")]
mod request;
mod settings;
mod spell;
mod surface;
mod water;

pub use budget::{Budget, Load};
pub use def::{Blend, EffectDef, EmitterDef, Erode, Facing, KIND, Light, MAX_CAPACITY, MAX_COLOR_KEYS, MAX_KEYS, On, Shape, Spawn, register_kinds};
pub use emission::Emission;
pub use library::Library;
#[cfg(feature = "bevy")]
pub use request::{FxKey, FxPlace, FxRequest, FxSource, PlayFx, StandingFx, StandingFxRuns};
pub use settings::*;
pub use spell::{DEFAULT, NOTHING, SPELL_KIND, SpellFx, SpellPart};
pub use surface::{SURFACE_KIND, SurfaceFx};
pub use water::{SplashStep, WATER_KIND, WaterFx, fall_energy_j};

#[cfg(test)]
mod tests;
