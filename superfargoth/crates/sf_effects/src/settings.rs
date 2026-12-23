//! The tunables of magic made of words (magic.md "Tunables"); those of casting and of triggers come with their systems.

use sf_tunables::{AnyDef, Def, Source, Unit, def};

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

/// This crate's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &WORDS_MAX,
    &WORDS_MAX_THEN,
    &WORDS_REPEAT_SHARE,
    &WORDS_MIN_COST_SHARE,
];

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
