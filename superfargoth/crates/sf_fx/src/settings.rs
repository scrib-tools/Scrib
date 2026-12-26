//! What the host binds: the particle effects' tunables.

use sf_tunables::{AnyDef, Def, Group, Source, Unit, def};

/// `fx.enabled`.
pub const FX_ENABLED: Def<bool> = def!(bool "fx.enabled" = true)
    .help("Particle effects from the effect files: all of them. Who may ask has a switch each: fx.hits, fx.spells, fx.water, fx.wading, fx.below, fx.uses (.enabled)")
    .source(Source::Owner("2026-12-24: a player must know when a blow hit"))
    .group(Group::Effects);

/// `fx.hits.enabled`.
pub const FX_HITS: Def<bool> = def!(bool "fx.hits.enabled" = true)
    .help("Particle effects: blows, on a body, a guard, a wall and what can break")
    .source(Source::Owner("2026-12-24: a player must know when a blow hit"))
    .group(Group::Effects);

/// `fx.spells.enabled`.
pub const FX_SPELLS: Def<bool> = def!(bool "fx.spells.enabled" = false)
    .help("Particle effects: spells, their cast, trail, burst and hit (off until the owner passed their look and their cost)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.water.enabled`.
pub const FX_WATER: Def<bool> = def!(bool "fx.water.enabled" = false)
    .help("Particle effects: splashes of what falls into water (off until the owner passed their look and their cost)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.wading.enabled`.
pub const FX_WADING: Def<bool> = def!(bool "fx.wading.enabled" = false)
    .help("Particle effects: what legs do to the water they walk through (off until the owner passed their look and their cost)")
    .source(Source::Guess)
    .group(Group::Effects);

// spec: superfargoth/docs/specs/water-below-life.md
/// `fx.below.enabled`.
pub const FX_BELOW: Def<bool> = def!(bool "fx.below.enabled" = false)
    .help("Particle effects: specks and bubbles under water (off until the owner passed their look and their cost)")
    .source(Source::Reference("off until the owner passed its look and its cost (CONTRIBUTING.md)"))
    .group(Group::Effects);

/// `fx.uses.enabled`.
pub const FX_USES: Def<bool> = def!(bool "fx.uses.enabled" = false)
    .help("Particle effects: what an object shows when it is used (off until the owner passed their look and their cost)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.amount`.
pub const FX_AMOUNT: Def<f32> = def!(float "fx.amount" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Particle effects: how many particles, times what each file says")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.distance_scale`.
pub const FX_DISTANCE_SCALE: Def<f32> = def!(float "fx.distance_scale" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Particle effects: how far away they still start, times what each file says")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.max_instances`.
pub const FX_MAX_INSTANCES: Def<i64> = def!(int "fx.max_instances" = 64)
    .range(0, 1024)
    .unit(Unit::Count)
    .help("Particle effects: the most emitters at once (past it the smallest and farthest go)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.max_particles`.
pub const FX_MAX_PARTICLES: Def<i64> = def!(int "fx.max_particles" = 20000)
    .range(0, 1_000_000)
    .unit(Unit::Count)
    .help("Particle effects: the most particles at once (past it the smallest and farthest effects go)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.anchor_reach_m`.
pub const FX_ANCHOR_REACH_M: Def<f32> = def!(float "fx.anchor_reach_m" = 500.0)
    .range(10.0, 4000.0)
    .unit(Unit::Meters)
    .help("Particle effects: how far one that follows something goes before it counts from a new place (exactness against a new instance)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.sky_fill`.
pub const FX_SKY_FILL: Def<f32> = def!(float "fx.sky_fill" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Particle effects: how much of the sun's light also reaches lit smoke and dust from all round (their shaded side)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.share_m`.
pub const FX_SHARE_M: Def<f32> = def!(float "fx.share_m" = 12.0)
    .range(0.0, 100.0)
    .unit(Unit::Meters)
    .help("Standing particle effects: the same ones in a cube of this size share an instance (0 = each its own; larger = fewer, sorted more coarsely against glass and water)")
    .source(Source::Guess)
    .group(Group::Effects);

// spec: superfargoth/docs/specs/particles.md
/// `fx.flame.volume`.
pub const FX_FLAME_VOLUME: Def<bool> = def!(bool "fx.flame.volume" = false)
    .help("Standing flames with depth: each looked through step by step, no two alike (off: the sheet of pictures; off until the owner passed their look and their cost)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.flame.steps`.
pub const FX_FLAME_STEPS: Def<f32> = def!(float "fx.flame.steps" = 1.0)
    .range(0.1, 2.0)
    .unit(Unit::Ratio)
    .help("Flames with depth: in how many steps a pixel looks through one, times what each file says (fewer: cheaper, grainier)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.flame.bright`.
pub const FX_FLAME_BRIGHT: Def<f32> = def!(float "fx.flame.bright" = 1.0)
    .range(0.0, 8.0)
    .unit(Unit::Ratio)
    .help("Flames with depth: how bright, times what each file says")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.coronet.size`.
pub const FX_CORONET_SIZE: Def<f32> = def!(float "fx.coronet.size" = 1.0)
    .range(0.1, 5.0)
    .unit(Unit::Ratio)
    .help("Splashes of single drops: how large their crowns of water are, times what each file says")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.coronet.opacity`.
pub const FX_CORONET_OPACITY: Def<f32> = def!(float "fx.coronet.opacity" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Splashes of single drops: how clearly their crowns of water show, times what each file says")
    .source(Source::Guess)
    .group(Group::Effects);

// spec: superfargoth/docs/specs/fall-leaves.md
/// `fx.leaves.enabled`.
pub const FX_LEAVES: Def<bool> = def!(bool "fx.leaves.enabled" = false)
    .help("Leaves and needles come loose from the trees near you, more in a gust; needs fx.enabled")
    .source(Source::Reference("off until the owner passed its look and its cost (CONTRIBUTING.md)"))
    .group(Group::Effects);

/// `fx.leaves.seasons`.
pub const FX_LEAVES_SEASONS: Def<bool> = def!(bool "fx.leaves.seasons" = true)
    .help("Falling leaves: the calendar's season counts, as each kind of tree says (off: the same all year)")
    .source(Source::Owner("2026-12-25: yes season should count"))
    .group(Group::Effects);

/// `fx.leaves.amount`.
pub const FX_LEAVES_AMOUNT: Def<f32> = def!(float "fx.leaves.amount" = 1.0)
    .range(0.0, 8.0)
    .unit(Unit::Ratio)
    .help("Falling leaves: how many, times what each kind of tree says")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.leaves.reach_m`.
pub const FX_LEAVES_REACH_M: Def<f32> = def!(float "fx.leaves.reach_m" = 40.0)
    .range(5.0, 200.0)
    .unit(Unit::Meters)
    .help("Falling leaves: how far away a tree still sheds")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.leaves.max_crowns`.
pub const FX_LEAVES_MAX_CROWNS: Def<i64> = def!(int "fx.leaves.max_crowns" = 16)
    .range(0, 64)
    .unit(Unit::Count)
    .help("Falling leaves: the most trees that shed at once, the nearest first")
    .source(Source::Guess)
    .group(Group::Effects);

/// `fx.leaves.max`.
pub const FX_LEAVES_MAX: Def<i64> = def!(int "fx.leaves.max" = 1500)
    .range(0, 20_000)
    .unit(Unit::Count)
    .help("Falling leaves: the most in the air and on the ground at once (past it every tree sheds less)")
    .source(Source::Guess)
    .group(Group::Effects);

/// This crate's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&FX_ENABLED, &FX_HITS, &FX_SPELLS, &FX_WATER, &FX_WADING, &FX_BELOW, &FX_USES, &FX_LEAVES, &FX_LEAVES_SEASONS, &FX_LEAVES_AMOUNT, &FX_LEAVES_REACH_M, &FX_LEAVES_MAX_CROWNS, &FX_LEAVES_MAX, &FX_AMOUNT, &FX_DISTANCE_SCALE, &FX_MAX_INSTANCES, &FX_MAX_PARTICLES, &FX_ANCHOR_REACH_M, &FX_SKY_FILL, &FX_SHARE_M, &FX_FLAME_VOLUME, &FX_FLAME_STEPS, &FX_FLAME_BRIGHT, &FX_CORONET_SIZE, &FX_CORONET_OPACITY];
