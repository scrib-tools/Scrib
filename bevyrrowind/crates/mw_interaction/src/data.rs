//! The pack's interaction vocabulary (`IN48d`; interaction-adapter.md "Defs from data (IN48)"): the
//! names `sf.interact.*` record files may use, which the shell validates them against.
//!
//! - **Verbs**: every offered activation row's verb with its prompt as label (the first offered row
//!   of a verb wins: `open` is "Open"), at the priority the code defs give it (pose verbs
//!   [`POSE_VERB_PRIORITY`], `take` [`TAKE_PRIORITY`], `bash` [`BASH_PRIORITY`], every other class
//!   verb [`CLASS_VERB_PRIORITY`]). The verbs no offered row names (`search`, `pickpocket`, `browse`,
//!   `pass`) are the builtin mod's `sf.interact.verb` records (`bevyrrowind/base/records/interaction.ron`),
//!   so a mod relabels any verb the same way.
//! - **Tags** (filters): the state tags the code sets (`lit`, `locked`, `burning`, `wet`, `charred`,
//!   `door.open`) and the user tag `npc` ([`TAGS`]).
//! - **Materials**: the eight [`Material`] names. **Families**: `seat`, `bed`, `counter`, `lean`
//!   ([`FAMILIES`]); **clip families**: the code furniture defs' ([`CLIP_FAMILIES`]); data defs may add any of a
//!   known family's kind, and [`clip_families`] gathers what a host loads.

use sf_interaction::data::{ClipFamilies, DataIssue, VerbData, Vocabulary};

use crate::activation::{Availability, DefaultAction, ROWS, verb};
use crate::bash::BASH_PRIORITY;
use crate::defs::{CLASS_VERB_PRIORITY, POSE_VERB_PRIORITY};
use crate::light::TAKE_PRIORITY;
use crate::material::Material;

/// The filter tags the pack's code sets: state tags, then user tags.
pub const TAGS: [&str; 7] = ["lit", "locked", "burning", "wet", "charred", "door.open", crate::defs::USER_NPC];

/// The pose and surface families of the furniture defs (`crate::defs`) and of the wall lean spot (the base data's
/// `mw/lean_wall`, interaction.md "Wall lean spots").
pub const FAMILIES: [&str; 4] = ["seat", "bed", "counter", "lean"];

/// The clip families the code furniture defs name (`crate::defs`: seats, the bed's lie and edge, the table and
/// counter leans). Not a closed list: a data def may name any family of a known kind (`seat.throne`, the base data's
/// `lean.wall`), and the host loads the clips of every family the loaded defs name ([`clip_families`]; interaction.md
/// "Using a slot" 6).
pub const CLIP_FAMILIES: [&str; 8] =
    ["seat.floor", "seat.bench", "seat.chair", "seat.stool", "seat.bed_edge", "bed.lie", "counter.table", "counter.bar"];

/// The clip families a host loads and plays, from the record db: the code defs' ([`CLIP_FAMILIES`]), every one an
/// `sf.interact.def` record names, and each kind's fallback (`sf.interact.clip_fallback` records: the builtin mod's
/// `seat` -> `seat.chair`, `counter` -> `counter.bar`). The issues are the fallbacks skipped (not of their kind).
#[must_use]
pub fn clip_families(db: &sf_records::RecordDb) -> (ClipFamilies, Vec<DataIssue>) {
    ClipFamilies::from_db(db, &vocabulary())
}

/// The priority the code defs give `verb` of a row with `action`.
fn priority(name: &str, action: DefaultAction) -> i16 {
    match (name, action) {
        (verb::TAKE, _) => TAKE_PRIORITY,
        (verb::BASH, _) => BASH_PRIORITY,
        (_, DefaultAction::Pose) => POSE_VERB_PRIORITY,
        _ => CLASS_VERB_PRIORITY,
    }
}

/// The pack's base vocabulary (module docs); the shell adds the `sf.interact.verb` records.
#[must_use]
pub fn vocabulary() -> Vocabulary {
    let mut v = Vocabulary::default();
    for row in ROWS.iter().filter(|r| r.available == Availability::Offered) {
        if v.verb(row.verb).is_none() {
            v.add_verb(row.verb, VerbData { label: row.prompt.to_owned(), priority: priority(row.verb, row.action), runs: None });
        }
    }
    v.tags.extend(TAGS.iter().map(|t| (*t).to_owned()));
    v.materials.extend(Material::ALL.iter().map(|m| m.name().to_owned()));
    v.families.extend(FAMILIES.iter().map(|f| (*f).to_owned()));
    v.clip_families.extend(CLIP_FAMILIES.iter().map(|f| (*f).to_owned()));
    v
}
