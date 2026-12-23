//! What a carried thing is made of, by a record ([`ItemSurface`], kind [`KIND`]): the content files don't say, so a class of
//! items (`weapon.longblade`, `potion`) or one item names its surface, and any mod adds, patches or deletes one.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// Record kind of an [`ItemSurface`]; the record id is an item's id, or a class of items.
// content: code (the id of a record format, not of a record)
pub const KIND: &str = "mw.item.surface";

/// The surface of an item or of a class of items.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemSurface {
    /// The surface's name, as `sf.audio.impact` and a level's objects say it.
    pub surface: String,
}

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ItemSurface>(KIND)
}
