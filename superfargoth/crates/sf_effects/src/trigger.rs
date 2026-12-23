//! Triggers (magic.md "Triggers"): when this happens, then that. One type for spells and items.

use serde::{Deserialize, Serialize};
use sf_records::RecordId;

use crate::def::EffectKey;
use crate::facts::Conditions;

/// What a trigger waits for. `Cast`, `Lands` and `Ends` are the source's own; the rest happens to who carries it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum When {
    Cast,
    Lands,
    Ends,
    Strikes,
    Struck,
    Kills,
    Dies,
    Worn,
    TakenOff,
    Used,
    /// Seconds.
    Every(f32),
}

/// Whom the released source is for: the body its touch entries strike.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Toward {
    Me,
    Other,
}

/// One "when this happens, then that" of a source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trigger {
    pub on: When,
    /// The carrier's events count only while this effect of the source runs; `None`: while any of it does.
    pub while_running: Option<EffectKey>,
    pub when: Conditions,
    /// 0 to 1.
    pub chance: f32,
    /// Fixed ticks.
    pub cooldown: u32,
    pub to: Toward,
    /// The source of the table it releases.
    pub then: RecordId,
}

impl When {
    /// Whether a content file may wait for it.
    ///
    /// # Errors
    /// Why not, with the field.
    pub(crate) fn check(self) -> Result<(), String> {
        match self {
            Self::Lands | Self::Strikes | Self::Struck => Ok(()),
            Self::Every(seconds) if seconds > 0.0 => Ok(()),
            Self::Every(_) => Err("on: `Every` needs more than 0 seconds".to_owned()),
            other => Err(format!("on: `{other:?}` is not built yet")),
        }
    }
}
