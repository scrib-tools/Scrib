//! Particle effects as data, Bevy-free (`docs/specs/particles.md`): the effect record (kind [`KIND`], one per file by
//! custom), which of them a spell ([`SpellFx`]), a fall into water ([`WaterFx`]), a leg in it ([`Wade`]), what is under it ([`Below`]) and a blow on the world ([`SurfaceFx`]) play, what a tree sheds ([`Shed`]), which one stands in for a model's own emitter ([`StandIns`]), when its particles are born ([`Emission`]),
//! what gives way when too much runs ([`Budget`]) and the loaded set ([`Library`]). `sf_fx_bevy` draws them. No game's effect names live here.
//!
//! With the feature `bevy`, also the message gameplay asks with (`FxRequest`): a crate that only asks needs nothing else.

mod below;
mod budget;
#[cfg(feature = "bevy")]
mod crowns;
mod def;
mod emission;
mod library;
#[cfg(feature = "bevy")]
mod request;
mod settings;
mod shed;
mod spell;
mod stand_in;
mod surface;
mod wade;
mod water;

pub use below::{Below, BreathFx, DiveCue, DiveKind, Diver, DiverNow, DriftStep, Plume, Plunge, Trail};
pub use budget::{Budget, Load};
#[cfg(feature = "bevy")]
pub use crowns::{Crown, SheddingCrowns};
pub use def::{Blend, Coronet, CoronetSettings, EffectDef, EmitterDef, Erode, Facing, FlameSettings, Flipbook, KIND, Light, MAX_CAPACITY, MAX_COLOR_KEYS, MAX_KEYS, On, Shape, Spawn, Sway, VOLUME_STEPS, Volume, register_kinds};
pub use emission::Emission;
pub use library::Library;
#[cfg(feature = "bevy")]
pub use request::{FxKey, FxPlace, FxRequest, FxSource, PlayFx, StandingFx, StandingFxRuns};
pub use settings::*;
pub use shed::{SHED_KIND, Shed, ShedKind, Sheds};
pub use spell::{DEFAULT, NOTHING, SPELL_KIND, SpellFx, SpellPart};
pub use stand_in::{STAND_IN_KIND, StandIn, StandInFx, StandInStep, StandIns};
pub use surface::{SURFACE_KIND, SurfaceFx};
pub use wade::{Drip, Push, SpeedStep, Wade, WadeCue, WadingLimb};
pub use water::{SplashStep, WATER_KIND, WaterFx, fall_energy_j};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_damage;
