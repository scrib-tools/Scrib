//! The developer panels of any game on the framework (`superfargoth/docs/specs/feature-switches.md`, wiki
//! `docs/wiki/engine/app-and-dev-tools.md`): the perf panel ([`perf_panel`]), the Features panel over every registered
//! switch ([`features_panel`]) with the cost of a flip ([`switch_probe`]), the console's `ab` / `sweep`
//! ([`console_ab`]), the timed A/B of a benchmark run ([`flip_ab`]) and what a run was told to change ([`run_tunables`]).
//!
//! What only the game knows, it hands in:
//! - [`MeasuredCamera`] on the camera whose moves spoil a measurement;
//! - [`RunPlace`]: the names a result is filed under (scene, upscaler);
//! - `sf_scenekit_bevy::ControlsPause`: how an open panel suspends the player's controls;
//! - the keys: a game with its own writes [`perf_panel::PerfPanel`] and [`features_panel::FeaturesPanel`], another adds
//!   [`keys::PanelKeysPlugin`].

use bevy_ecs::prelude::*;

pub mod console_ab;
pub mod console_ab_model;
pub mod features_panel;
pub mod features_panel_model;
pub mod flip_ab;
pub mod keys;
pub mod machine;
pub mod perf_panel;
pub mod perf_panel_model;
pub mod run_tunables;
pub mod switch_probe;
pub mod switch_probe_model;

/// The camera a measurement watches: one that moves marks the result `moved` or stops the run.
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct MeasuredCamera;

/// Where a run measures, in the game's words; without it the ledger line leaves both open.
#[derive(Resource, Clone, Copy)]
pub struct RunPlace {
    /// The scene or level being shown.
    pub scene: fn(&World) -> Option<String>,
    /// The temporal resolve running (`TAA`, `DLSS quality`...).
    pub upscaler: fn(&World) -> Option<String>,
}

/// `dev` / `release`: what this build's numbers are worth.
pub fn build_label() -> &'static str {
    if cfg!(debug_assertions) { "dev" } else { "release" }
}
