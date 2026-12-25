//! The scatter layers' live switches (`scatter.show.*`, `scatter.density`, `scatter.draw.*`): what of a world's
//! scattered rocks and plants is shown, and how far the small ones draw. The bake's own `scatter.*` values are
//! `sf_worldgen`'s.

use sf_tunables::{AnyDef, Def, Lifetime, Source, Unit, def};

pub const SHOW_ROCKS: Def<bool> = def!(bool "scatter.show.rocks" = true)
    .help("Scattered rocks: drawn and solid (off: neither)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const SHOW_CANOPY: Def<bool> = def!(bool "scatter.show.canopy" = true)
    .help("Scattered trees: drawn and solid (off: neither)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const SHOW_UNDERSTOREY: Def<bool> = def!(bool "scatter.show.understorey" = true)
    .help("Scattered bushes and small trees")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const SHOW_GROUND: Def<bool> = def!(bool "scatter.show.ground" = true)
    .help("Scattered ground plants")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const DENSITY: Def<f32> = def!(float "scatter.density" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Share of the scattered rocks and plants that is there (a lower value keeps a subset of a higher one's)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const DRAW_UNDERSTOREY: Def<f32> = def!(float "scatter.draw.understorey_m" = 500.0)
    .range(20.0, 4000.0)
    .unit(Unit::Meters)
    .help("Scattered bushes end here, if streaming and size culling do not end them before")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const DRAW_GROUND: Def<f32> = def!(float "scatter.draw.ground_m" = 120.0)
    .range(10.0, 1000.0)
    .unit(Unit::Meters)
    .help("Scattered ground plants end here, if streaming and size culling do not end them before")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const DRAW_FADE: Def<f32> = def!(float "scatter.draw.fade" = 0.15)
    .range(0.0, 0.5)
    .unit(Unit::Ratio)
    .help("Width of the dithered band past a layer's draw distance, share of the distance (0: a hard edge)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

// spec: none (the same picture for less: how the plants are drawn, not what)
pub const BATCHED: Def<bool> = def!(bool "scatter.batched" = false)
    .help("Plants without a model of their own: one draw for each kind and cell instead of an entity for each plant. Loads faster; the picture is meant to be the same")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const SETTLE_S: Def<f32> = def!(float "scatter.settle_s" = 0.4)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("A live change of a scatter switch reloads the resident cells once it stood still this long (a dragged slider reloads once)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// Every tunable of this crate (the game lists it in its catalog).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &SHOW_ROCKS,
    &SHOW_CANOPY,
    &SHOW_UNDERSTOREY,
    &SHOW_GROUND,
    &DENSITY,
    &DRAW_UNDERSTOREY,
    &DRAW_GROUND,
    &DRAW_FADE,
    &BATCHED,
    &SETTLE_S,
];
