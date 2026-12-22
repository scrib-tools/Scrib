//! The pack's interaction vocabulary (`IN48d`; interaction-adapter.md "Defs from data (IN48)"): the
//! names `sf.interact.*` record files may use, which the shell validates them against.
//!
//! - **Verbs**: every offered activation row's verb with its prompt as label (the first offered row
//!   of a verb wins: `open` is "Open"), at the priority the code defs give it (pose verbs
//!   [`POSE_VERB_PRIORITY`], `take` [`TAKE_PRIORITY`], `bash` [`BASH_PRIORITY`], every other class
//!   verb [`CLASS_VERB_PRIORITY`]). The verbs no offered row names (`pickpocket`, `browse`,
//!   `pass`, `carry`) are the builtin mod's `sf.interact.verb` records (`bevyrrowind/base/records/interaction.ron`),
//!   so a mod relabels any verb the same way.
//! - **Tags** (filters): the state tags the code sets (`lit`, `locked`, `burning`, `wet`, `charred`,
//!   `door.open`) and the user tag `npc` ([`TAGS`]).
//! - **Materials**: the eight [`Material`] names. **Families** and **clip families** are data: the
//!   `sf.interact.clip_family` records (`Vocabulary::add_records`: each record's kind, its family, the families its
//!   `measured` shapes give the census furniture defs); data defs may add any of a known family's kind, and
//!   [`clip_families`] gathers what a host loads.

use sf_interaction::data::{ClipFamilies, DataIssue, VerbData, Vocabulary};

use crate::activation::{Availability, DefaultAction, ROWS, verb};
use crate::bash::BASH_PRIORITY;
use crate::defs::{CLASS_VERB_PRIORITY, POSE_VERB_PRIORITY};
use crate::light::TAKE_PRIORITY;
use crate::material::Material;

/// The filter tags the pack's code sets: state tags, then user tags.
pub const TAGS: [&str; 11] = [
    "lit", "locked", "trapped", "burning", "wet", "charred", "door.open", crate::defs::USER_NPC, HOLDING_LOCKPICK, HOLDING_PROBE, HAS_KEY,
];
/// User tags: the player holds a lockpick (`LOCK`) or a probe (`PROB`) in the right hand (`mw_crime_bevy::locks` sets them).
pub const HOLDING_LOCKPICK: &str = "holding.lockpick";
pub const HOLDING_PROBE: &str = "holding.probe";
/// The crime host's user tag (`sf_crime::TAG_HAS_KEY`): the key of the lock in focus is in the bag.
pub const HAS_KEY: &str = "has.key";
/// The verbs crime runs as lock sessions (their records: `base/records/interaction.ron`).
pub const VERB_PICK: &str = "pick";
pub const VERB_PROBE: &str = "probe";

/// The clip families a host loads and plays, from the record db: the census furniture defs' (the records' `measured`
/// shapes), every one an
/// `sf.interact.def` record names, and each kind's fallback (`sf.interact.clip_fallback` records: the builtin mod's
/// `seat` -> `seat.chair`, `counter` -> `counter.bar`). The issues are the fallbacks skipped (not of their kind).
#[must_use]
pub fn clip_families(db: &sf_records::RecordDb) -> (ClipFamilies, Vec<DataIssue>) {
    ClipFamilies::from_db(db, &vocabulary())
}

/// Each census furniture shape's clip family (`crate::defs::Shape`; the records' `measured` maps), for the bake.
#[must_use]
pub fn measured_families(db: &sf_records::RecordDb) -> std::collections::BTreeMap<String, String> {
    sf_interaction::data::measured_families(db)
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
    // Kept by crime and by the users themselves: an outcome may test them, never set them.
    v.owned.extend(["locked", "trapped", crate::defs::USER_NPC, HOLDING_LOCKPICK, HOLDING_PROBE, HAS_KEY].map(sf_interaction::TagId::of));
    v.materials.extend(Material::ALL.iter().map(|m| m.name().to_owned()));
    v
}
