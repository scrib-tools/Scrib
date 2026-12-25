//! Where the swell around a shore square hands over to the open sea (`water_common.wesl` `local_swell_shares`, `outer_surf`;
//! storm sea slice 5).
//!
//! The two are different seas, so mixing them by height makes a trough in the sea's height half way (-30 %). On, they share by
//! power. The waves that are too high for the depth there break before the square and trail foam (the outer surf line).

use bevy_ecs::prelude::*;
use sf_tunables::{def, Def, Group, Source};

/// `water.sea_even_join`.
// spec: superfargoth/docs/specs/storm-sea.md
pub const WATER_SEA_EVEN_JOIN: Def<bool> = def!(bool "water.sea_even_join" = true)
    .help("The sea keeps its height between the simulated shore and the open water; off: it sags by up to 30 % in between")
    .source(Source::Reference("docs/reviews/storm-sea-diagnosis-2026-12-21.md, section 5, slice 5"))
    .group(Group::Water);

/// `water.sea_outer_surf`.
pub const WATER_SEA_OUTER_SURF: Def<f32> = def!(float "water.sea_outer_surf" = 1.0)
    .range(0.0, 2.0)
    .help("Foam behind the waves that break before the simulated shore, 0 = none")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.sea_even_join` and `water.sea_outer_surf`, live.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SeaJoinSettings {
    pub even: bool,
    pub outer_surf: f32,
}

impl Default for SeaJoinSettings {
    fn default() -> Self {
        Self { even: WATER_SEA_EVEN_JOIN.default_value(), outer_surf: WATER_SEA_OUTER_SURF.default_value() }
    }
}
