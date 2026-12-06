//! Switches on how the water's screen passes run (water.md "Water pass, refraction, reflections";
//! cost only, the picture is the same): the velocity redraw's hardware depth test. In the crate's
//! `TUNABLES`; the host binds them live.

use bevy_ecs::prelude::*;
use sf_tunables::{def, Def, Group, Lifetime, Scope, Source};

/// `water.velocity.depth_test`: [`WaterPassSettings::velocity_depth_test`].
pub const WATER_VELOCITY_DEPTH_TEST: Def<bool> = def!(bool "water.velocity.depth_test" = true)
    .help("Water motion vectors: the redraw tests the scene depth in hardware (read-only), so water hidden behind the scene is never shaded; off = every water fragment is shaded and rejected in the shader. Same picture")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// The passes' switches (main world, bound live by the host; the render world gets a copy each
/// frame).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaterPassSettings {
    /// [`WATER_VELOCITY_DEPTH_TEST`].
    pub velocity_depth_test: bool,
}

impl Default for WaterPassSettings {
    fn default() -> Self {
        Self { velocity_depth_test: WATER_VELOCITY_DEPTH_TEST.default_value() }
    }
}
