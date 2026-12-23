//! Which moves a body may make on a navmesh link, and how high, as data (`docs/specs/nav.md`, "Links"):
//! `sf.ai.moves_of` rows, each a [`LinkLimits`] under an opaque host key (a record, a role, a kind of
//! body: the framework never reads it). The host asks [`MovesOf::pick`] with its keys in priority order,
//! the individual first. The first key with a row decides alone: rows are not merged.

use std::collections::BTreeMap;

use sf_nav::LinkLimits;
use sf_records::{RecordDb, RecordError};

/// `sf_records` kind of the host key -> moves rows.
pub const MOVES_OF_KIND: &str = "sf.ai.moves_of";

/// Registers [`MOVES_OF_KIND`]. Call once before loading mods.
///
/// # Errors
/// The kind is already registered with another type.
pub fn register_move_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<LinkLimits>(MOVES_OF_KIND)
}

/// The loaded rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MovesOf(BTreeMap<String, LinkLimits>);

impl MovesOf {
    /// The rows of `db`; the second value lists the refused ones.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut rows = BTreeMap::new();
        for (key, limits) in db.iter::<LinkLimits>() {
            if limits.is_valid() {
                rows.insert(key.as_str().to_owned(), *limits);
            } else {
                errors.push(format!("{MOVES_OF_KIND} {}: a limit is negative or no number; ignored", key.as_str()));
            }
        }
        (Self(rows), errors)
    }

    /// The moves of the first of `keys` (priority order) that has a row; none without one.
    #[must_use]
    pub fn pick<'k>(&self, keys: impl IntoIterator<Item = &'k str>) -> LinkLimits {
        keys.into_iter().find_map(|k| self.0.get(k).copied()).unwrap_or(LinkLimits::NONE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_records::{RecordFormat, apply_record_file};

    #[test]
    fn the_first_key_with_a_row_decides_and_a_bad_row_is_refused_alone() {
        let mut db = RecordDb::new();
        register_move_kinds(&mut db).unwrap();
        let m = db.add_source("a mod", &[]);
        let text = r#"[
            define(kind: "sf.ai.moves_of", id: "who:bo", value: (mantle_m: 0.8)),
            define(kind: "sf.ai.moves_of", id: "role:roofer", value: (mantle_m: 2.0, drop_m: 3.0, jump_m: 2.5, vault: true)),
            define(kind: "sf.ai.moves_of", id: "beast", value: ()),
            define(kind: "sf.ai.moves_of", id: "role:odd", value: (drop_m: -1.0)),
        ]"#;
        let out = apply_record_file(&mut db, m, text, RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let (moves, errors) = MovesOf::from_db(&db);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("role:odd"));
        let bo = LinkLimits { mantle_m: 0.8, ..LinkLimits::NONE };
        assert_eq!(moves.pick(["who:bo", "role:roofer"]), bo, "the individual alone, nothing of its role");
        assert!(moves.pick(["who:al", "role:roofer"]).vault);
        assert_eq!(moves.pick(["who:rat", "beast"]), LinkLimits::NONE);
        assert_eq!(moves.pick(["who:al", "role:odd"]), LinkLimits::NONE);
    }
}
