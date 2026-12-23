//! Morrowind NPC AI adapter on `sf_ai` (`docs/specs/ai-adapter.md`), Bevy-free.
//!
//! - [`ambient`]: free time (`AI27d`): who shelters from storms, public interiors, and
//!   [`MorrowindAmbientRules`].
//! - [`fast_forward`]: `OpenMW`'s wander fast-forward (`MA7a`): [`allowed_positions`] and
//!   [`MorrowindFastForward`], where a wanderer stands after a skipped span.
//! - [`moves`]: the keys a record's link moves are looked up by.
//! - [`nav`]: door approach points (`MA21`), shared by the game and the route bake.
//! - [`pathgrid`]: PGRD records as per-cell directed graphs in engine space
//!   (meters, Y up), with nearest/within/A* queries.
//! - [`wander`]: the `AI_W` package (distance, duration, Idle2–9 chances),
//!   `OpenMW`'s idle roll, and the wander goal planner.
//! - [`methods`]: [`WanderVocabulary`] and [`WanderDriver`], the HTN wander/idle
//!   method set on `sf_ai` (`MA3`, replacing `PathWalkScaffold`).
//! - [`packages`]: record AI packages (`AI_W`/`AI_T`/`AI_E`/`AI_F`/`AI_A`) as `sf_ai`
//!   directives (`MA2a`).
//! - [`placed`]: where the content places the actors that keep a post.
//! - [`policy`]: `OpenMW`'s `AiSequence` stack rules as [`MorrowindPolicy`] (`MA2b`).
//! - [`settings`]: AI settings considerations: the Fight / aggression rating (`MA4d`) and the Flee
//!   rating and flee decision (`MA4f`), the greeting state machine (`MA4c1`).

pub mod ambient;
pub mod awareness;
pub mod fast_forward;
pub mod lab;
pub mod lamp_rounds;
pub mod methods;
pub mod moves;
pub mod nav;
pub mod night_locks;
pub mod packages;
pub mod pathgrid;
pub mod placed;
pub mod places;
pub mod policy;
pub mod relations;
pub mod schedules;
pub mod settings;
pub mod wander;

pub use ambient::{AmbientIndex, MorrowindAmbientRules, NoShelter, is_public_occupant, quest_veto, shelter_veto};
pub use fast_forward::{MorrowindFastForward, Occupancy, WaterOnly, allowed_positions};
pub use lamp_rounds::{LampRounds, LampRoundsData, ResolvedRound, RoundSkip};
pub use methods::{
    METHOD_WANDER_IDLE, METHOD_WANDER_STAND, METHOD_WANDER_WALK, STATE_HAS_IDLE,
    STATE_HAS_WALK_GOAL, STATE_IDLE_VARIANT, TASK_DO_IDLE, TASK_DO_WALK, TASK_WANDER,
    METHOD_WANDER_FACE, STATE_HAS_FACE, TASK_DO_FACE,
    WanderDriver, WanderKeys, WanderOutput, WanderTuning, WanderVocabulary, wander_library,
};
pub use pathgrid::{CellKey, PathGraph, PathGridError, PathGrids};
pub use policy::{MorrowindPolicy, Options, is_actual_package, options};
pub use schedules::{MorrowindSchedules, ScheduleIndex};
pub use wander::{
    Wander, WanderPlanner, WanderStep, gmst_float, roll_idle, roll_idle_with, walk_speed,
};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ambient;
#[cfg(test)]
mod tests_awareness;
#[cfg(test)]
mod tests_fast_forward;
#[cfg(test)]
mod tests_packages;
#[cfg(test)]
mod tests_policy;
#[cfg(test)]
mod tests_relations;
#[cfg(test)]
mod tests_places;
#[cfg(test)]
mod tests_schedules;
#[cfg(test)]
mod tests_settings;
