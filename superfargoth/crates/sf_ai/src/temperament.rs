//! An individual's temperament (`AI49`; ai.md "Temperament"): how one NPC bends the rung the concern table
//! gave it, so two shopkeepers facing the same trespasser do not answer alike (one flees, one confronts).
//!
//! - [`TEMPERAMENT_KIND`] (`sf.ai.temperament`): a named temperament and its **remap**, rung to rung
//!   (`flee` turns `Confront` into `Flee`); a rung it does not list is kept. The shipped five (`flee`, `freeze`,
//!   `confront`, `fight`, `test`) are rows in [`crate::DEFAULT_CONCERNS`]; a mod adds or patches one by id.
//! - [`TEMPERAMENT_OF_KIND`] (`sf.ai.temperament_of`): who has which, keyed by an opaque host key in the record
//!   id (a role, a record id, anything the host looks up by: the framework never reads it). The host asks
//!   [`Temperaments::pick`] with its keys in priority order (the individual first, then the role) when an actor
//!   spawns, and answers [`crate::RelationOf::temperament`] with the pick.
//! - **Applied** in [`crate::ConcernRules::rung_for`]: the table's rung, then the observer's remap. No
//!   temperament (none picked, or the host answers none, as the Classic rules do) keeps the table's rung.
//! - **Table** ([`Temperaments::from_db`]): names in id order ([`TemperamentId`] is the index); an
//!   `sf.ai.temperament_of` row naming an unknown temperament is refused with an error line and skipped.
//!
//! Later consumers (morale `AI37`, the combat drive `AI15`) read the same pick. Bevy-free, never names a game.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::RecordDb;

use crate::concern_rules::Rung;

/// `sf_records` kind of the named temperaments.
pub const TEMPERAMENT_KIND: &str = "sf.ai.temperament";
/// `sf_records` kind of the host key -> temperament rows.
pub const TEMPERAMENT_OF_KIND: &str = "sf.ai.temperament_of";

/// One rung a temperament replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RungSwap {
    pub from: Rung,
    pub to: Rung,
}

/// An `sf.ai.temperament` record (the name is its id).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemperamentDef {
    #[serde(default)]
    pub remap: Vec<RungSwap>,
}

/// An `sf.ai.temperament_of` record (the host key is its id).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemperamentOfDef {
    pub temperament: String,
}

/// A loaded temperament: its index in [`Temperaments`] (name order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TemperamentId(pub u16);

/// The loaded temperaments and who has which (module docs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Temperaments {
    names: Vec<String>,
    remaps: Vec<BTreeMap<Rung, Rung>>,
    of: BTreeMap<String, TemperamentId>,
}

impl Temperaments {
    /// The temperaments of `db` and their `sf.ai.temperament_of` rows; the second value lists the refused rows.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<String>) {
        let mut t = Self::default();
        let mut defs: Vec<(&str, &TemperamentDef)> = db.iter::<TemperamentDef>().map(|(id, d)| (id.as_str(), d)).collect();
        defs.sort_by_key(|d| d.0);
        for (name, def) in defs.into_iter().take(usize::from(u16::MAX)) {
            t.names.push(name.to_owned());
            t.remaps.push(def.remap.iter().map(|s| (s.from, s.to)).collect());
        }
        let mut errors = Vec::new();
        for (key, def) in db.iter::<TemperamentOfDef>() {
            match t.id(&def.temperament) {
                Some(id) => {
                    t.of.insert(key.as_str().to_owned(), id);
                }
                None => errors.push(format!(
                    "{TEMPERAMENT_OF_KIND} {}: unknown temperament \"{}\"; ignored",
                    key.as_str(),
                    def.temperament
                )),
            }
        }
        (t, errors)
    }

    /// A temperament by name.
    #[must_use]
    pub fn id(&self, name: &str) -> Option<TemperamentId> {
        self.names.binary_search_by(|n| n.as_str().cmp(name)).ok().and_then(|i| u16::try_from(i).ok()).map(TemperamentId)
    }

    /// A temperament's name.
    #[must_use]
    pub fn name(&self, id: TemperamentId) -> Option<&str> {
        self.names.get(usize::from(id.0)).map(String::as_str)
    }

    /// The temperament of the first of `keys` (priority order) that has a row.
    #[must_use]
    pub fn pick<'k>(&self, keys: impl IntoIterator<Item = &'k str>) -> Option<TemperamentId> {
        keys.into_iter().find_map(|k| self.of.get(k).copied())
    }

    /// `rung` as `temperament` answers it (module docs); `None` keeps it.
    #[must_use]
    pub fn apply(&self, temperament: Option<TemperamentId>, rung: Rung) -> Rung {
        temperament.and_then(|t| self.remaps.get(usize::from(t.0))).and_then(|m| m.get(&rung)).copied().unwrap_or(rung)
    }

    /// The number of temperaments loaded.
    #[must_use]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether none is loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The number of host keys with a temperament.
    #[must_use]
    pub fn assigned(&self) -> usize {
        self.of.len()
    }
}
