//! The tunables of the world's reactions (magic.md "The world reacts").

use bevy_ecs::prelude::*;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

/// `magic.world.enabled`.
pub const ENABLED: Def<bool> = def!(bool "magic.world.enabled" = false)
    .help("Things, bodies and patches of ground react to what strikes them (fire lights, water puts out, frost makes slippery); off: nothing does")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `magic.world.touch_m`.
pub const TOUCH_M: Def<f32> = def!(float "magic.world.touch_m" = 0.35)
    .range(0.0, 3.0)
    .unit(Unit::Meters)
    .help("How far from where a spell strikes a thing or a puddle still reacts, when the spell has no area of its own")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `magic.world.patches_max`.
pub const PATCHES_MAX: Def<i64> = def!(int "magic.world.patches_max" = 32)
    .range(0, 256)
    .unit(Unit::Count)
    .help("The most patches of ground that carry a state (ice, water); past it the oldest goes")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `magic.world.turf_cell_m`.
pub const TURF_CELL_M: Def<f32> = def!(float "magic.world.turf_cell_m" = 1.5)
    .range(0.5, 8.0)
    .unit(Unit::Meters)
    .help("How wide a piece of grass is that catches fire at once; smaller looks finer and burns less ground before the ceiling")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `magic.world.turf_cells_max`.
pub const TURF_CELLS_MAX: Def<i64> = def!(int "magic.world.turf_cells_max" = 150)
    .range(0, 2000)
    .unit(Unit::Count)
    .help("The most pieces of grass that burn or are scorched; with that many, no more catch and the fire ends. 0: grass does not burn")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `magic.world.rain_every_s`.
pub const RAIN_EVERY_S: Def<f32> = def!(float "magic.world.rain_every_s" = 1.0)
    .range(0.1, 30.0)
    .unit(Unit::Seconds)
    .help("While it rains: how often what stands under the open sky is made wet")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `magic.world.sky_m`.
pub const SKY_M: Def<f32> = def!(float "magic.world.sky_m" = 60.0)
    .range(1.0, 500.0)
    .unit(Unit::Meters)
    .help("How high a roof still keeps the rain off a thing, a body or a patch")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This crate's tunables, for the game's catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &TOUCH_M, &PATCHES_MAX, &TURF_CELL_M, &TURF_CELLS_MAX, &RAIN_EVERY_S, &SKY_M];

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ReactionSettings {
    pub enabled: bool,
    pub touch_m: f32,
    pub patches_max: i64,
    pub turf_cell_m: f32,
    pub turf_cells_max: i64,
    pub rain_every_s: f32,
    pub sky_m: f32,
}

impl Default for ReactionSettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            touch_m: TOUCH_M.default_value(),
            patches_max: PATCHES_MAX.default_value(),
            turf_cell_m: TURF_CELL_M.default_value(),
            turf_cells_max: TURF_CELLS_MAX.default_value(),
            rain_every_s: RAIN_EVERY_S.default_value(),
            sky_m: SKY_M.default_value(),
        }
    }
}
