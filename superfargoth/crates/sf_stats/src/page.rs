//! What a character sheet lists: [`SheetSection`] records (`sf.stats.section`), read against the content's
//! [`StatTable`]. One more section, or one more stat in one, is one more row in a file.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

use crate::{SheetRead, StatIdx, StatTable};

/// The record kind.
pub const SECTION_RECORD: &str = "sf.stats.section";

/// Keeps the stats whose companion counter `<prefix><stat key>` holds `value`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Companion {
    pub prefix: String,
    pub value: f32,
}

/// One section: the stats named in `stats`, then the table's stats of `group`, filtered by `only`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SheetSection {
    /// A key of the game's texts.
    pub title: String,
    /// Column from the left, then the place in it.
    pub column: u8,
    pub order: i32,
    pub stats: Vec<String>,
    pub group: Option<String>,
    pub only: Option<Companion>,
    /// The prefix of the counters (0 to 1) that say how far each stat is to its next point.
    pub progress: Option<String>,
}

impl SheetSection {
    /// The stats it lists on this sheet; a key the table lacks is left out.
    #[must_use]
    pub fn rows(&self, table: &StatTable, sheet: &SheetRead<'_>) -> Vec<StatIdx> {
        let named = self.stats.iter().filter_map(|k| table.find(k));
        let grouped = table.defs().filter(|(_, d)| self.group.as_deref().is_some_and(|g| *d.group == *g)).map(|(i, _)| i);
        named.chain(grouped).filter(|i| self.only.as_ref().is_none_or(|o| self.companion(table, *i, &o.prefix).is_some_and(|c| sheet.base(c).to_bits() == o.value.to_bits()))).collect()
    }

    /// How far `stat` is to its next point.
    #[must_use]
    pub fn progress(&self, table: &StatTable, sheet: &SheetRead<'_>, stat: StatIdx) -> Option<f32> {
        Some(sheet.base(self.companion(table, stat, self.progress.as_deref()?)?).clamp(0.0, 1.0))
    }

    #[allow(clippy::unused_self, reason = "reads as the section's own lookup")]
    fn companion(&self, table: &StatTable, stat: StatIdx, prefix: &str) -> Option<StatIdx> {
        table.find(&format!("{prefix}{}", table.def(stat).key.as_str()))
    }
}

/// Registers [`SECTION_RECORD`].
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<SheetSection>(SECTION_RECORD)
}
