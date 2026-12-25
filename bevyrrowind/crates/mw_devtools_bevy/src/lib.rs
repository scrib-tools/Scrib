//! The game's dev tools (app-split.md slice 11): live A/B switches and the F3 perf panel ([`live_ab`],
//! [`perf_panel`], the Ctrl+F3 Features panel ([`features_panel`]) and its flip delta probe
//! ([`switch_probe`]), linked in every interactive run), the dev console's game commands ([`console`]), BRP agent tools ([`remote`],
//! `remote` feature), the GPU pipeline watch behind the screenshot gate ([`pipeline_watch`]) and
//! readiness checks shared with the viewers ([`ready`]), and the viewers' benchmark and `--off` settings
//! ([`perf`], slice 12a). One crate because `live_ab`, `console` and `remote`
//! import each other (app-split.md cycle 4).

pub mod console;
pub mod live_ab;
pub mod live_switches;
pub mod part_switches;
pub mod perf;
pub mod pipeline_watch;
pub mod ready;
pub mod scene_ab;
#[cfg(test)]
mod look_reach_tests;
#[cfg(test)]
mod panel_host_tests;
#[cfg(test)]
mod terrain_blend_kit_tests;
pub mod camera_pose;
#[cfg(feature = "remote")]
pub mod remote;

// The panels are the engine's; the old paths keep working.
pub use sf_devpanel_bevy::{features_panel, perf_panel, switch_probe};
