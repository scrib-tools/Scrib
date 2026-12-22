//! How a spell book is laid out: [`BookSection`] records (`sf.effects.book_section`), read against the content's
//! [`SourceTable`]. One more group is one more row in a file.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::{SourceClass, SourceTable};

/// The record kind.
pub const BOOK_SECTION_RECORD: &str = "sf.effects.book_section";

/// One group of a book: the known sources of `classes`, of one `skill` when it names one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BookSection {
    /// A key of the game's texts.
    pub title: String,
    /// Column from the left, then the place in it.
    pub column: u8,
    pub order: i32,
    pub classes: Vec<SourceClass>,
    /// Only sources of this skill (`SourceDef::skill`); such a section takes its sources before one without a skill.
    pub skill: Option<String>,
}

/// The known sources by section, in the sections' order and the book's order inside. A source is listed once: by the
/// first section with its skill, else by the first one without a skill. Empty sections are left out.
pub fn arrange<'a>(sections: impl IntoIterator<Item = &'a BookSection>, known: &[RecordId], sources: &SourceTable) -> Vec<(&'a BookSection, Vec<RecordId>)> {
    let mut out: Vec<(&BookSection, Vec<RecordId>)> = sections.into_iter().map(|s| (s, Vec::new())).collect();
    out.sort_by_key(|(s, _)| (s.column, s.order));
    for def in known.iter().filter_map(|id| sources.get(id)) {
        let skill = def.skill.as_ref().map(sf_stats::StatKey::as_str);
        let of = |s: &BookSection, named: bool| s.classes.contains(&def.class) && if named { s.skill.is_some() && s.skill.as_deref() == skill } else { s.skill.is_none() };
        let place = out.iter().position(|(s, _)| of(s, true)).or_else(|| out.iter().position(|(s, _)| of(s, false)));
        if let Some(place) = place {
            out[place].1.push(def.id.clone());
        }
    }
    out.retain(|(_, ids)| !ids.is_empty());
    out
}

/// Registers [`BOOK_SECTION_RECORD`].
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<BookSection>(BOOK_SECTION_RECORD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EffectList, SourceDef};

    #[test]
    fn a_source_is_listed_once_and_a_school_section_claims_it_first() {
        let source = |id: &str, class, skill: Option<&str>| SourceDef { skill: skill.map(Into::into), ..SourceDef::new(id, class, EffectList::new()) };
        let table = SourceTable::new(vec![
            source("spark", SourceClass::Cast, Some("fire")),
            source("mist", SourceClass::Cast, Some("water")),
            source("hum", SourceClass::Cast, None),
            source("gift", SourceClass::Power, Some("fire")),
            source("skin", SourceClass::Innate, None),
        ])
        .unwrap();
        let section = |title: &str, column, order, class, skill: Option<&str>| BookSection { title: title.into(), column, order, classes: vec![class], skill: skill.map(Into::into) };
        // The rest stands first, and still takes only what no school does; two sections of one school don't list twice.
        let sections = [
            section("fire", 1, 0, SourceClass::Cast, Some("fire")),
            section("fire again", 2, 0, SourceClass::Cast, Some("fire")),
            section("earth", 1, 1, SourceClass::Cast, Some("earth")),
            section("rest", 0, 5, SourceClass::Cast, None),
            section("gifts", 0, 0, SourceClass::Power, None),
        ];
        let known = ["hum", "gift", "lost", "skin", "spark", "mist"].map(RecordId::new);
        let listed = arrange(&sections, &known, &table);
        let listed: Vec<(&str, Vec<&str>)> = listed.iter().map(|(s, ids)| (s.title.as_str(), ids.iter().map(RecordId::as_str).collect())).collect();
        assert_eq!(listed, [("gifts", vec!["gift"]), ("rest", vec!["hum", "mist"]), ("fire", vec!["spark"])]);
    }
}
