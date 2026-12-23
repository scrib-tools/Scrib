//! The tunables of magic made of words (magic.md "Tunables").

use sf_tunables::{AnyDef, Def, Source, Unit, def};

/// `magic.words.enabled`: read by whoever offers a spell and casts it.
pub const WORDS_ENABLED: Def<bool> = def!(bool "magic.words.enabled" = false)
    .help("Spells made of words are offered and cast (off until the owner passed them)")
    .source(Source::Guess);

/// `magic.words.max`.
pub const WORDS_MAX: Def<i64> = def!(int "magic.words.max" = 8)
    .range(2, 32)
    .unit(Unit::Count)
    .help("Spells made of words: the most words in one spell")
    .source(Source::Guess);

/// `magic.words.max_then`.
pub const WORDS_MAX_THEN: Def<i64> = def!(int "magic.words.max_then" = 1)
    .range(0, 3)
    .unit(Unit::Count)
    .help("Spells made of words: how deep a spell may release another (the sentence behind a `then` word)")
    .source(Source::Guess);

/// `magic.words.repeat_share`.
pub const WORDS_REPEAT_SHARE: Def<f32> = def!(float "magic.words.repeat_share" = 0.7)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Spells made of words: how strong each repeat of a word is against the one before it, at full price")
    .source(Source::Guess);

/// `magic.words.min_cost_share`.
pub const WORDS_MIN_COST_SHARE: Def<f32> = def!(float "magic.words.min_cost_share" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Spells made of words: the least a part costs, as a share of its price without changes")
    .source(Source::Guess);

/// `magic.trigger.max_depth`.
pub const TRIGGER_MAX_DEPTH: Def<i64> = def!(int "magic.trigger.max_depth" = 3)
    .range(0, 8)
    .unit(Unit::Count)
    .help("Triggers of spells and items: how many releases may lead to each other (0: no trigger fires)")
    .source(Source::Guess);

/// `magic.trigger.max_per_tick`.
pub const TRIGGER_MAX_PER_TICK: Def<i64> = def!(int "magic.trigger.max_per_tick" = 64)
    .range(1, 1024)
    .unit(Unit::Count)
    .help("Triggers of spells and items: the most releases in one fixed tick, for the whole world; the rest are dropped and logged")
    .source(Source::Guess);

/// This crate's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &WORDS_ENABLED,
    &WORDS_MAX,
    &WORDS_MAX_THEN,
    &WORDS_REPEAT_SHARE,
    &WORDS_MIN_COST_SHARE,
    &TRIGGER_MAX_DEPTH,
    &TRIGGER_MAX_PER_TICK,
];

/// What [`crate::fire`] keeps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerLimits {
    /// Releases that led to each other.
    pub max_depth: u8,
    /// Releases of one tick, for the whole world.
    pub max_per_tick: usize,
}

impl Default for TriggerLimits {
    fn default() -> Self {
        Self { max_depth: depth(TRIGGER_MAX_DEPTH.default_value()), max_per_tick: count(TRIGGER_MAX_PER_TICK.default_value()) }
    }
}

impl TriggerLimits {
    /// With `v` of [`TRIGGER_MAX_DEPTH`].
    #[must_use]
    pub fn deep(self, v: i64) -> Self {
        Self { max_depth: depth(v), ..self }
    }
}

fn depth(v: i64) -> u8 {
    u8::try_from(v).unwrap_or_default()
}

/// What [`crate::compile`] keeps to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Words in one spell.
    pub max: usize,
    /// Nested released sentences.
    pub max_then: usize,
    pub repeat_share: f32,
    pub min_cost_share: f32,
    /// Seconds of one fixed tick: cooldowns become ticks.
    pub dt: f32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max: count(WORDS_MAX.default_value()),
            max_then: count(WORDS_MAX_THEN.default_value()),
            repeat_share: WORDS_REPEAT_SHARE.default_value(),
            min_cost_share: WORDS_MIN_COST_SHARE.default_value(),
            dt: 1.0 / 60.0, // tunables: const (the engine's fixed tick; a host with another says so)
        }
    }
}

/// A count tunable's value.
#[must_use]
pub fn count(v: i64) -> usize {
    usize::try_from(v).unwrap_or(0)
}
