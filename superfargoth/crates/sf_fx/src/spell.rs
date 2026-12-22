//! Which effects a spell plays: record kind [`SPELL_KIND`], one record per magic effect by its key, and [`DEFAULT`] for every
//! field a magic effect has nothing of its own for.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

/// Record kind of a magic effect's looks; the record id is the magic effect's key.
pub const SPELL_KIND: &str = "sf.fx.spell";
/// The record that answers where a magic effect has none, or leaves the field out; the only one of [`crate::WATER_KIND`].
pub const DEFAULT: &str = "default"; // content: code (format word)
/// In place of an effect's id: nothing plays, the default neither. A word and not an absent value, so that a patch and a TOML
/// file can say it too.
pub const NOTHING: &str = "none"; // content: code (format word)

/// The effects of one magic effect (record [`SPELL_KIND`]): ids of `sf.fx.effect` records. A field left out: the [`DEFAULT`]
/// record's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellFx {
    /// Where the spell leaves its caster.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast: Option<RecordId>,
    /// Behind what flies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trail: Option<RecordId>,
    /// Where what flies strikes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub burst: Option<RecordId>,
    /// On whoever it takes hold of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit: Option<RecordId>,
}

/// A moment of a spell: a field of [`SpellFx`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpellPart {
    Cast,
    Trail,
    Burst,
    Hit,
}

impl SpellFx {
    /// What this record says of `part`.
    #[must_use]
    pub fn get(&self, part: SpellPart) -> Option<&RecordId> {
        match part {
            SpellPart::Cast => self.cast.as_ref(),
            SpellPart::Trail => self.trail.as_ref(),
            SpellPart::Burst => self.burst.as_ref(),
            SpellPart::Hit => self.hit.as_ref(),
        }
    }

    /// The effect the magic effect `key` plays at `part`: its own record's, else the default's. `None`: nothing plays.
    #[must_use]
    pub fn effect<'a>(db: &'a RecordDb, key: &RecordId, part: SpellPart) -> Option<&'a RecordId> {
        let of = |id: &RecordId| db.get::<Self>(id).and_then(|r| r.get(part));
        of(key).or_else(|| of(&RecordId::new(DEFAULT))).filter(|id| id.as_str() != NOTHING)
    }
}
