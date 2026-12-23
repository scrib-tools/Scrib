//! How a spell is cast (magic.md "Casting"): a field of the spell's data, never one rule for all.

use serde::{Deserialize, Serialize};

/// The way a spell leaves the hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Casting {
    /// On the tick of the press.
    #[default]
    Instant,
    /// That many seconds after the press, held or not.
    WindUp {
        seconds: f32,
        #[serde(default = "stagger")]
        breaks: Breaks,
    },
    /// After `wind_up_s`, and again every `every_s` while the button is held, for `longest_s` at most.
    Held {
        #[serde(default)]
        wind_up_s: f32,
        every_s: f32,
        longest_s: f32,
        #[serde(default)]
        breaks: Breaks,
    },
}

/// What breaks a cast under way, beside death, silence and travel, which always do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Breaks {
    /// Any landed, unguarded harm.
    #[default]
    Hit,
    /// Only a hit that forces a reaction.
    Stagger,
    Never,
}

pub(crate) fn stagger() -> Breaks {
    Breaks::Stagger
}
