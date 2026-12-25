//! How things made in play look and sound: kind `mw.brewing`, one record per kind of thing ([`POTION`], [`SPELL`]). The
//! game's own rows are `base/records/brewing.ron`; a mod adds a look by patching the list.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::alchemy::Look;

pub const BREWING_KIND: &str = "mw.brewing";

/// The record of what a mortar makes.
pub const POTION: &str = "potion";

/// The record of a spell someone made for the player: its `made` sound.
pub const SPELL: &str = "spell";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brewing {
    /// The looks a brew may have; the potion itself decides which ([`crate::alchemy::look_of`]).
    #[serde(default)]
    pub looks: Vec<Look>,
    /// The sound (a `SOUN` id) of a brew that made something.
    #[serde(default)]
    pub made: Option<RecordId>,
    /// The sound of one that only used the ingredients up.
    #[serde(default)]
    pub failed: Option<RecordId>,
}

/// Registers [`BREWING_KIND`] and the kinds of `sf_crafting`: a brew is staged by one of its ways ([`crate::alchemy::WAY`]).
pub fn register_kind(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<Brewing>(BREWING_KIND)?;
    sf_crafting::register_kinds(db)
}
