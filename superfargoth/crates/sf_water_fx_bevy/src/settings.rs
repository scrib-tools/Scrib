//! What the host binds: the spray's tunables and [`WaterSpraySettings`].

use bevy_ecs::prelude::*;
use sf_tunables::{AnyDef, Def, Group, Source, Unit, def};

/// `water.fall.spray`.
pub const WATER_FALL_SPRAY: Def<bool> = def!(bool "water.fall.spray" = true)
    .help("Waterfalls: droplets and mist (none on water quality Low)")
    .source(Source::Owner("2026-12-16: waterfalls with GPU particles"))
    .group(Group::Water);

/// `water.fall.spray.amount`.
pub const WATER_FALL_SPRAY_AMOUNT: Def<f32> = def!(float "water.fall.spray.amount" = 1.0)
    .range(0.0, 6.0)
    .unit(Unit::Ratio)
    .help("Waterfalls: how many droplets and wisps of mist (more water and a longer fall make more by themselves)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.spray.size`.
pub const WATER_FALL_SPRAY_SIZE: Def<f32> = def!(float "water.fall.spray.size" = 1.0)
    .range(0.2, 4.0)
    .unit(Unit::Ratio)
    .help("Waterfalls: how big the droplets and the wisps of mist are")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.mist_life_s`.
pub const WATER_FALL_MIST_LIFE_S: Def<f32> = def!(float "water.fall.mist_life_s" = 5.0)
    .range(0.5, 20.0)
    .unit(Unit::Seconds)
    .help("Waterfalls: seconds a wisp of mist lasts (the wind carries it farther)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.mist_height`.
pub const WATER_FALL_MIST_HEIGHT: Def<f32> = def!(float "water.fall.mist_height" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Waterfalls: how high the mist stands over the foot (1 = about half the fall)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.mist_opacity`.
pub const WATER_FALL_MIST_OPACITY: Def<f32> = def!(float "water.fall.mist_opacity" = 0.1)
    .range(0.0, 0.6)
    .unit(Unit::Ratio)
    .help("Waterfalls: how thick the mist is (the opacity of one wisp's middle; many lie over each other)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.shade_reach_m`.
pub const WATER_FALL_SHADE_REACH_M: Def<f32> = def!(float "water.fall.shade_reach_m" = 600.0)
    .range(0.0, 4000.0)
    .unit(Unit::Meters)
    .help("Waterfalls: how far toward the sun the ground is searched for what shades the spray, in metres (0 = never shaded)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.shade_steps`.
pub const WATER_FALL_SHADE_STEPS: Def<i64> = def!(int "water.fall.shade_steps" = 40)
    .range(4, 200)
    .unit(Unit::Count)
    .help("Waterfalls: how many places of the ground are looked at on that way, closer together near the fall")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.spray.reach_m`.
pub const WATER_FALL_SPRAY_REACH_M: Def<f32> = def!(float "water.fall.spray.reach_m" = 150.0)
    .range(10.0, 1000.0)
    .unit(Unit::Meters)
    .help("Waterfalls: how far away droplets and mist are still drawn, in metres")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.spray.cap`.
pub const WATER_FALL_SPRAY_CAP: Def<i64> = def!(int "water.fall.spray.cap" = 12000)
    .range(0, 70000)
    .unit(Unit::Count)
    .help("Waterfalls: the most droplets and wisps alive at once, all falls together (past it every fall gets fewer)")
    .source(Source::Guess)
    .group(Group::Water);

/// This crate's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &WATER_FALL_SPRAY,
    &WATER_FALL_SPRAY_AMOUNT,
    &WATER_FALL_SPRAY_SIZE,
    &WATER_FALL_MIST_LIFE_S,
    &WATER_FALL_MIST_HEIGHT,
    &WATER_FALL_MIST_OPACITY,
    &WATER_FALL_SHADE_REACH_M,
    &WATER_FALL_SHADE_STEPS,
    &WATER_FALL_SPRAY_REACH_M,
    &WATER_FALL_SPRAY_CAP,
];

/// The falls' spray (bound from [`TUNABLES`] by the host; live both ways).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterSpraySettings {
    pub on: bool,
    pub amount: f32,
    pub size: f32,
    pub mist_life_s: f32,
    pub mist_height: f32,
    pub mist_opacity: f32,
    pub shade_reach_m: f32,
    pub shade_steps: i64,
    pub reach_m: f32,
    pub cap: i64,
}

impl Default for WaterSpraySettings {
    fn default() -> Self {
        Self {
            on: WATER_FALL_SPRAY.default_value(),
            amount: WATER_FALL_SPRAY_AMOUNT.default_value(),
            size: WATER_FALL_SPRAY_SIZE.default_value(),
            mist_life_s: WATER_FALL_MIST_LIFE_S.default_value(),
            mist_height: WATER_FALL_MIST_HEIGHT.default_value(),
            mist_opacity: WATER_FALL_MIST_OPACITY.default_value(),
            shade_reach_m: WATER_FALL_SHADE_REACH_M.default_value(),
            shade_steps: WATER_FALL_SHADE_STEPS.default_value(),
            reach_m: WATER_FALL_SPRAY_REACH_M.default_value(),
            cap: WATER_FALL_SPRAY_CAP.default_value(),
        }
    }
}
