//! What the host binds: the haze's tunables.

use sf_tunables::{AnyDef, Cost, Def, Effect, FeatureSwitch, Group, Source, Unit, def};

/// `heat.enabled`.
pub const HEAT_ENABLED: Def<bool> = def!(bool "heat.enabled" = false)
    .help("Hot air over fires, lava and hot ground bends what is behind it (off until the owner passed its look and its cost)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `heat.strength`.
pub const HEAT_STRENGTH: Def<f32> = def!(float "heat.strength" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Heat haze: how far it bends the picture, times what each record says")
    .source(Source::Guess)
    .group(Group::Effects);

/// `heat.max_sources`.
pub const HEAT_MAX_SOURCES: Def<i64> = def!(int "heat.max_sources" = 8)
    .range(0, 16)
    .unit(Unit::Count)
    .help("Heat haze: the most sources drawn at once (the most visible have a place)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `heat.fade_s`.
pub const HEAT_FADE_S: Def<f32> = def!(float "heat.fade_s" = 0.5)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Heat haze: how long a source takes to go when a more visible one gets its place, and that one to come (0 = at once)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `heat.keep`.
pub const HEAT_KEEP: Def<f32> = def!(float "heat.keep" = 0.25)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Heat haze: another source must be so much more visible to take the place of one that is drawn (0.25 = a quarter)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `heat.min_px`.
pub const HEAT_MIN_PX: Def<f32> = def!(float "heat.min_px" = 4.0)
    .range(0.0, 64.0)
    .unit(Unit::Pixels)
    .help("Heat haze: a source whose radius on screen is smaller is not drawn")
    .source(Source::Guess)
    .group(Group::Effects);

/// `heat.speed`.
pub const HEAT_SPEED: Def<f32> = def!(float "heat.speed" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Heat haze: how fast the shimmer rises (1 = 1.4 cells of its noise a second)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `heat.grain`.
pub const HEAT_GRAIN: Def<f32> = def!(float "heat.grain" = 1.0)
    .range(0.25, 4.0)
    .unit(Unit::Ratio)
    .help("Heat haze: how coarse the shimmer is (1 = five cells across a plume's radius, 0.7 degrees each over a surface)")
    .source(Source::Guess)
    .group(Group::Effects);

/// This crate's tunables.
pub const TUNABLES: &[&dyn AnyDef] =
    &[&HEAT_ENABLED, &HEAT_STRENGTH, &HEAT_MAX_SOURCES, &HEAT_FADE_S, &HEAT_KEEP, &HEAT_MIN_PX, &HEAT_SPEED, &HEAT_GRAIN];

/// The feature switch on [`HEAT_ENABLED`].
pub const HEAT: FeatureSwitch = FeatureSwitch::new(&HEAT_ENABLED).label("Heat haze").effect(Effect::Skips).cost(&[Cost::Gpu("heat_haze")]).at(file!(), line!());
