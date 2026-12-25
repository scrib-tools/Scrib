//! Who uses cover and how gladly: a style (`sf.ai.cover`, its name is the id) and the host's keys for it (`sf.ai.cover_of`), as
//! `sf.ai.temperament` and `sf.ai.temperament_of` ([`crate::Temperaments`]). No row: no cover. One more style, or one more kind of
//! person who does it, needs a file.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// `sf_records` kind of the styles.
pub const COVER_KIND: &str = "sf.ai.cover";
/// `sf_records` kind of the host key -> style rows.
pub const COVER_OF_KIND: &str = "sf.ai.cover_of";

/// An `sf.ai.cover` record.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverDef {
    /// How likely it uses cover in a fight at all, 0 to 1.
    pub chance: f32,
    /// How long it stays hidden before it comes out, from and to, s.
    pub hidden_s: (f32, f32),
    /// How long it stands outside at most when its shot does not leave, s.
    pub out_s: f32,
    /// A foe nearer than this drives it out, m.
    pub leave_m: f32,
    /// Driven out of this many places, it stays in the open for the rest of the fight.
    pub moves: u32,
}

/// An `sf.ai.cover_of` record (the host key is its id).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverOfDef {
    pub cover: String,
}

/// Registers both kinds ([`crate::register_concern_kinds`] does, for every host).
///
/// # Errors
///
/// A kind of that name is registered as another type.
pub(crate) fn register_cover_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<CoverDef>(COVER_KIND)?;
    db.register_serde::<CoverOfDef>(COVER_OF_KIND)
}

/// A loaded style: its index in [`CoverStyles`] (name order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CoverStyleId(pub u16);

/// The loaded styles and who has which.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverStyles {
    styles: Vec<(String, CoverDef)>,
    of: BTreeMap<String, CoverStyleId>,
}

impl CoverStyles {
    /// The styles of `db` and their `sf.ai.cover_of` rows; the second value lists the refused rows.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut styles: Vec<(String, CoverDef)> = Vec::new();
        for (id, d) in db.iter::<CoverDef>() {
            let ok = (0.0..=1.0).contains(&d.chance) && d.hidden_s.0 >= 0.0 && d.hidden_s.0 <= d.hidden_s.1 && d.out_s > 0.0 && d.leave_m >= 0.0;
            if ok {
                styles.push((id.as_str().to_owned(), *d));
            } else {
                errors.push(format!("{COVER_KIND} {}: chance 0 to 1, hidden_s from <= to, out_s above 0; ignored", id.as_str()));
            }
        }
        styles.sort_by(|a, b| a.0.cmp(&b.0));
        styles.truncate(usize::from(u16::MAX));
        let mut s = Self { styles, of: BTreeMap::new() };
        for (key, def) in db.iter::<CoverOfDef>() {
            if let Some(id) = s.id(&def.cover) {
                s.of.insert(key.as_str().to_owned(), id);
            } else {
                errors.push(format!("{COVER_OF_KIND} {}: unknown style \"{}\"; ignored", key.as_str(), def.cover));
            }
        }
        (s, errors)
    }

    /// A style by name.
    #[must_use]
    pub fn id(&self, name: &str) -> Option<CoverStyleId> {
        self.styles.binary_search_by(|s| s.0.as_str().cmp(name)).ok().and_then(|i| u16::try_from(i).ok()).map(CoverStyleId)
    }

    #[must_use]
    pub fn get(&self, id: CoverStyleId) -> Option<&CoverDef> {
        self.styles.get(usize::from(id.0)).map(|s| &s.1)
    }

    /// The style of the first of `keys` (priority order) that has a row.
    #[must_use]
    pub fn pick<'k>(&self, keys: impl IntoIterator<Item = &'k str>) -> Option<CoverStyleId> {
        keys.into_iter().find_map(|k| self.of.get(k).copied())
    }
}
