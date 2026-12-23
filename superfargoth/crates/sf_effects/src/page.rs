//! How a spell book is laid out: [`BookSection`] records (`sf.effects.book_section`), read against the content's
//! [`SourceTable`], with the items cast by hand beside it. One more group is one more row in a file.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::{SourceClass, SourceTable};

/// The record kind.
pub const BOOK_SECTION_RECORD: &str = "sf.effects.book_section";

/// What casting an item by hand takes from its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemUse {
    /// Some of the charge it holds.
    Charge,
    /// The piece itself.
    Piece,
}

/// One row of a book: a known source, or an item by the app's own key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listed<K> {
    Source(RecordId),
    Item(K),
}

/// One group of a book: the known sources of `classes`, of one `skill` when it names one, and the items of `items`.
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
    /// The items cast by hand that cost this; an item goes to the first section that names its use, after the sources.
    pub items: Vec<ItemUse>,
}

/// The known sources and the items by section, in the sections' order and the book's and the bag's order inside. A
/// source is listed once: by the first section with its skill, else by the first one without a skill. Empty sections are
/// left out.
pub fn arrange<'a, K>(
    sections: impl IntoIterator<Item = &'a BookSection>,
    known: &[RecordId],
    sources: &SourceTable,
    items: impl IntoIterator<Item = (K, ItemUse)>,
) -> Vec<(&'a BookSection, Vec<Listed<K>>)> {
    let mut out: Vec<(&BookSection, Vec<Listed<K>>)> = sections.into_iter().map(|s| (s, Vec::new())).collect();
    out.sort_by_key(|(s, _)| (s.column, s.order));
    for def in known.iter().filter_map(|id| sources.get(id)) {
        let skill = def.skill.as_ref().map(sf_stats::StatKey::as_str);
        let of = |s: &BookSection, named: bool| s.classes.contains(&def.class) && if named { s.skill.is_some() && s.skill.as_deref() == skill } else { s.skill.is_none() };
        let place = out.iter().position(|(s, _)| of(s, true)).or_else(|| out.iter().position(|(s, _)| of(s, false)));
        if let Some(place) = place {
            out[place].1.push(Listed::Source(def.id.clone()));
        }
    }
    for (key, cost) in items {
        if let Some((_, rows)) = out.iter_mut().find(|(s, _)| s.items.contains(&cost)) {
            rows.push(Listed::Item(key));
        }
    }
    out.retain(|(_, rows)| !rows.is_empty());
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
        let section = |title: &str, column, order, class, skill: Option<&str>| BookSection { title: title.into(), column, order, classes: vec![class], skill: skill.map(Into::into), items: vec![] };
        // The rest stands first, and still takes only what no school does; two sections of one school don't list twice.
        let sections = [
            section("fire", 1, 0, SourceClass::Cast, Some("fire")),
            section("fire again", 2, 0, SourceClass::Cast, Some("fire")),
            section("earth", 1, 1, SourceClass::Cast, Some("earth")),
            section("rest", 0, 5, SourceClass::Cast, None),
            section("gifts", 0, 0, SourceClass::Power, None),
        ];
        let known = ["hum", "gift", "lost", "skin", "spark", "mist"].map(RecordId::new);
        assert_eq!(shown(&arrange::<u32>(&sections, &known, &table, [])), [("gifts", "gift".into()), ("rest", "hum mist".into()), ("fire", "spark".into())]);
    }

    fn shown<'a>(listed: &[(&'a BookSection, Vec<Listed<u32>>)]) -> Vec<(&'a str, String)> {
        let row = |r: &Listed<u32>| match r {
            Listed::Source(id) => id.to_string(),
            Listed::Item(key) => format!("#{key}"),
        };
        listed.iter().map(|(s, rows)| (s.title.as_str(), rows.iter().map(row).collect::<Vec<_>>().join(" "))).collect()
    }

    /// The file decides: a group of their own, beside spells, or none.
    #[test]
    fn items_go_where_a_section_names_what_they_cost() {
        let table = SourceTable::new(vec![SourceDef::new("hum", SourceClass::Cast, EffectList::new())]).unwrap();
        let section = |title: &str, order, classes: &[SourceClass], items: &[ItemUse]| BookSection { title: title.into(), order, classes: classes.into(), items: items.into(), ..BookSection::default() };
        let known = [RecordId::new("hum")];
        let bag = [(7, ItemUse::Charge), (3, ItemUse::Piece), (5, ItemUse::Charge)];
        let apart = [section("wands", 1, &[], &[ItemUse::Charge]), section("spells", 0, &[SourceClass::Cast], &[]), section("wands again", 2, &[], &[ItemUse::Charge])];
        assert_eq!(shown(&arrange(&apart, &known, &table, bag)), [("spells", "hum".into()), ("wands", "#7 #5".into())], "used-up items have no section");
        let together = [section("all", 0, &[SourceClass::Cast], &[ItemUse::Piece, ItemUse::Charge])];
        assert_eq!(shown(&arrange(&together, &known, &table, bag)), [("all", "hum #7 #3 #5".into())]);
    }
}
