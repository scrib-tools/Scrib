//! When one in a fight or on a search says something (call-outs.md): suspects, loses, finds again, gives up, is hurt, sees a friend
//! fall, brings a foe down. Each call-out is a record ([`CalloutDef`]); [`Watch`] turns one person's awareness of one target into the
//! states the records name. Words, gaps between speakers and the cap are the bark queue's (`sf_rpg::barks`). Bevy-free.

use serde::{Deserialize, Serialize};
use sf_ids::ActorKey;
use sf_records::RecordId;
use sf_rpg::barks::BarkUrgency;

use crate::perception::{AwarenessBand, PerceptTarget};
use crate::sight::{actor_hash, mix64};

/// Record kind of a [`CalloutDef`].
pub const CALLOUT_KIND: &str = "sf.ai.callout";

/// What makes one speak.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CallOn {
    /// Someone it is hostile to raised its suspicion and was not seen for certain yet.
    Suspects,
    /// Seen for certain, now searched for.
    Loses,
    /// Seen for certain again after [`Self::Loses`].
    Finds,
    /// Suspicion or search ended without finding anybody.
    GivesUp,
    /// A blow took health and left it alive.
    Hurt,
    /// Someone died who fought the same foe.
    FriendDown,
    /// It brought down whom it was hostile to.
    FoeDown,
}

/// One call-out. One more is one more record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalloutDef {
    pub on: CallOn,
    /// The concept the dialogue rules answer with a line (`bark.lost`).
    pub say: RecordId,
    pub urgency: BarkUrgency,
    /// Seconds the state must have lasted; a glimpse lost and found at once says nothing. Not for the last three.
    #[serde(default)]
    pub after_s: f32,
    /// Seconds before the same person says this one again.
    #[serde(default)]
    pub again_s: f32,
    /// 0 to 1.
    #[serde(default = "always")]
    pub chance: f32,
    /// `Hurt`: only the blow that takes health below this share of the full one.
    #[serde(default)]
    pub below: Option<f32>,
    /// `FriendDown`: how far away one still says it, metres.
    #[serde(default = "near")]
    pub within_m: f32,
}

fn always() -> f32 {
    1.0
}

fn near() -> f32 {
    // tunables: const (a record's own default, the record says another)
    20.0
}

impl CalloutDef {
    /// # Errors
    /// A number that cannot be meant; the message names the field.
    pub fn check(&self) -> Result<(), String> {
        let least = |name: &str, v: f32| if v.is_finite() && v >= 0.0 { Ok(()) } else { Err(format!("{name} = {v} (must be finite and >= 0)")) };
        least("after_s", self.after_s)?;
        least("again_s", self.again_s)?;
        least("within_m", self.within_m)?;
        if !(0.0..=1.0).contains(&self.chance) {
            return Err(format!("chance = {} (must be 0 to 1)", self.chance));
        }
        match self.below {
            Some(b) if self.on != CallOn::Hurt => Err(format!("below = {b} is only for Hurt")),
            Some(b) if !(b > 0.0 && b <= 1.0) => Err(format!("below = {b} (must be over 0, at most 1)")),
            _ => Ok(()),
        }
    }

    /// Whether a blow that took health from `before` to `after` (shares of the full one) is one for this call-out.
    #[must_use]
    pub fn hurts(&self, before: f32, after: f32) -> bool {
        self.on == CallOn::Hurt && after > 0.0 && after < before && self.below.is_none_or(|b| before >= b && after < b)
    }

    /// The roll of `chance`: the same for the same `actor`, call-out (`index`) and `tick`.
    #[must_use]
    pub fn rolls(&self, actor: ActorKey, index: usize, tick: u64) -> bool {
        let hash = mix64(actor_hash(actor) ^ mix64(tick ^ mix64(index as u64 + 1)));
        #[allow(clippy::cast_precision_loss)] // 24 bits
        let roll = (hash >> 40) as f32 / (1u64 << 24) as f32;
        roll < self.chance
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mood {
    #[default]
    Calm,
    Suspects,
    /// Seen for certain; `true`: again.
    Sees(bool),
    Lost,
    GaveUp,
}

/// One person's awareness of one target, as the call-outs see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    pub target: PerceptTarget,
    mood: Mood,
    since: u64,
}

impl Watch {
    #[must_use]
    pub fn new(target: PerceptTarget, now: u64) -> Self {
        Self { target, mood: Mood::Calm, since: now }
    }

    /// The awareness of the target at `now`. `true`: the state changed.
    pub fn step(&mut self, band: AwarenessBand, now: u64) -> bool {
        use AwarenessBand as B;
        let next = match (self.mood, band) {
            (Mood::Lost, B::Alerted) => Mood::Sees(true),
            (Mood::Sees(again), B::Alerted) => Mood::Sees(again),
            (_, B::Alerted) => Mood::Sees(false),
            // Certain a tick ago and now nothing at all: it was made to forget, it did not give up.
            (Mood::Sees(_), B::Unaware) => Mood::Calm,
            (Mood::Sees(_) | Mood::Lost, B::Curious | B::Suspicious | B::Searching) => Mood::Lost,
            (Mood::Lost | Mood::Suspects | Mood::GaveUp, B::Unaware) => Mood::GaveUp,
            (Mood::Suspects, _) | (_, B::Suspicious | B::Searching) => Mood::Suspects,
            (mood, B::Curious | B::Unaware) => mood,
        };
        let changed = next != self.mood;
        if changed {
            (self.mood, self.since) = (next, now);
        }
        changed
    }

    /// What it would say now, and since which tick.
    #[must_use]
    pub fn call(&self) -> Option<(CallOn, u64)> {
        let on = match self.mood {
            Mood::Calm | Mood::Sees(false) => return None,
            Mood::Suspects => CallOn::Suspects,
            Mood::Sees(true) => CallOn::Finds,
            Mood::Lost => CallOn::Loses,
            Mood::GaveUp => CallOn::GivesUp,
        };
        Some((on, self.since))
    }
}
