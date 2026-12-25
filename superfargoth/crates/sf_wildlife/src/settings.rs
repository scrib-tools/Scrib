//! What the host binds: the wildlife's tunables.

use sf_tunables::{AnyDef, Cost, Def, Effect, FeatureSwitch, Group, Source, Unit, def};

/// `wildlife.enabled`.
pub const WILDLIFE_ENABLED: Def<bool> = def!(bool "wildlife.enabled" = false)
    .help("Wild animals of a world live near the player (off until the owner passed their look and their cost)")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.wake_m`.
pub const WILDLIFE_WAKE_M: Def<f32> = def!(float "wildlife.wake_m" = 250.0)
    .range(20.0, 1000.0)
    .unit(Unit::Meters)
    .help("Wild animals: a herd is there once its home is this near")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.sleep_m`.
pub const WILDLIFE_SLEEP_M: Def<f32> = def!(float "wildlife.sleep_m" = 320.0)
    .range(20.0, 1500.0)
    .unit(Unit::Meters)
    .help("Wild animals: a herd is gone once it and its home are this far (never less than wildlife.wake_m)")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.max_animals`.
pub const WILDLIFE_MAX_ANIMALS: Def<i64> = def!(int "wildlife.max_animals" = 60)
    .range(0, 500)
    .unit(Unit::Count)
    .help("Wild animals: the most at once; the nearest herds have a place, a herd comes whole or not at all")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.think_s`.
pub const WILDLIFE_THINK_S: Def<f32> = def!(float "wildlife.think_s" = 0.5)
    .range(0.05, 5.0)
    .unit(Unit::Seconds)
    .help("Wild animals: how often a herd decides anew, and how often the host looks which herds are near")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.drink_s`.
pub const WILDLIFE_DRINK_S: Def<f32> = def!(float "wildlife.drink_s" = 12.0)
    .range(0.0, 120.0)
    .unit(Unit::Seconds)
    .help("Wild animals: how long a herd stays at the water")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.graze_s`.
pub const WILDLIFE_GRAZE_S: Def<f32> = def!(float "wildlife.graze_s" = 60.0)
    .range(0.0, 300.0)
    .unit(Unit::Seconds)
    .help("Wild animals: the longest stand between two walks (0 A.D. feeds up to 60 s: specs/wildlife.md)")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.turn_rps`.
pub const WILDLIFE_TURN_RPS: Def<f32> = def!(float "wildlife.turn_rps" = 3.0)
    .range(0.1, 20.0)
    .help("Wild animals: how fast one turns, radians a second")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.straggle_s`.
pub const WILDLIFE_STRAGGLE_S: Def<f32> = def!(float "wildlife.straggle_s" = 6.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Wild animals: when a herd wanders on, its last member sets out this long after the first")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.warn_s`.
pub const WILDLIFE_WARN_S: Def<f32> = def!(float "wildlife.warn_s" = 4.0)
    .range(0.5, 30.0)
    .unit(Unit::Seconds)
    .help("Wild animals: how long a big one warns whoever stays too near before it charges; it never charges without")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.grudge_s`.
pub const WILDLIFE_GRUDGE_S: Def<f32> = def!(float "wildlife.grudge_s" = 20.0)
    .range(0.0, 300.0)
    .unit(Unit::Seconds)
    .help("Wild animals: how long a herd that was struck fights back or runs")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.eat_s`.
pub const WILDLIFE_EAT_S: Def<f32> = def!(float "wildlife.eat_s" = 20.0)
    .range(0.0, 300.0)
    .unit(Unit::Seconds)
    .help("Wild animals: how long a hunter stays at what it killed")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.carcass_s`.
pub const WILDLIFE_CARCASS_S: Def<f32> = def!(float "wildlife.carcass_s" = 120.0)
    .range(1.0, 3600.0)
    .unit(Unit::Seconds)
    .help("Wild animals: how long a dead one lies there")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.regrow_days`.
pub const WILDLIFE_REGROW_DAYS: Def<f32> = def!(float "wildlife.regrow_days" = 3.0)
    .range(0.0, 60.0)
    .help("Wild animals: days of the world until a herd has back one that was killed (the owner's answer, 2026-12-25)")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.rear_deg`.
pub const WILDLIFE_REAR_DEG: Def<f32> = def!(float "wildlife.rear_deg" = 24.0)
    .range(0.0, 60.0)
    .unit(Unit::Degrees)
    .help("Wild animals, the plain stand-in: how high one that warns rears up")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.rear_s`.
pub const WILDLIFE_REAR_S: Def<f32> = def!(float "wildlife.rear_s" = 1.0)
    .range(0.2, 5.0)
    .unit(Unit::Seconds)
    .help("Wild animals, the plain stand-in: from one rearing of one that warns to the next")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.stride`.
pub const WILDLIFE_STRIDE: Def<f32> = def!(float "wildlife.stride" = 1.2)
    .range(0.2, 5.0)
    .unit(Unit::Ratio)
    .help("Wild animals, the plain stand-in: metres walked for one swing of the legs and back, times its height")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.swing_deg`.
pub const WILDLIFE_SWING_DEG: Def<f32> = def!(float "wildlife.swing_deg" = 28.0)
    .range(0.0, 80.0)
    .unit(Unit::Degrees)
    .help("Wild animals, the plain stand-in: how far a leg swings to each side")
    .source(Source::Guess)
    .group(Group::Characters);

/// `wildlife.settle_s`.
pub const WILDLIFE_SETTLE_S: Def<f32> = def!(float "wildlife.settle_s" = 0.25)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("Wild animals, the plain stand-in: how long the legs take to begin and to end their swing")
    .source(Source::Guess)
    .group(Group::Characters);

/// Every tunable here (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &WILDLIFE_ENABLED,
    &WILDLIFE_WAKE_M,
    &WILDLIFE_SLEEP_M,
    &WILDLIFE_MAX_ANIMALS,
    &WILDLIFE_THINK_S,
    &WILDLIFE_DRINK_S,
    &WILDLIFE_GRAZE_S,
    &WILDLIFE_TURN_RPS,
    &WILDLIFE_STRAGGLE_S,
    &WILDLIFE_WARN_S,
    &WILDLIFE_GRUDGE_S,
    &WILDLIFE_EAT_S,
    &WILDLIFE_CARCASS_S,
    &WILDLIFE_REGROW_DAYS,
    &WILDLIFE_REAR_DEG,
    &WILDLIFE_REAR_S,
    &WILDLIFE_STRIDE,
    &WILDLIFE_SWING_DEG,
    &WILDLIFE_SETTLE_S,
];

/// The feature switch on [`WILDLIFE_ENABLED`].
// spec: superfargoth/docs/specs/wildlife.md
pub const WILDLIFE: FeatureSwitch =
    FeatureSwitch::new(&WILDLIFE_ENABLED).label("Wild animals").effect(Effect::Skips).cost(&[Cost::Cpu("sf_wildlife_bevy::step"), Cost::Cpu("sf_wildlife_bevy::stand_in::draw")]).at(file!(), line!());
