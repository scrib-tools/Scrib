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

use std::collections::BTreeSet;

use sf_interaction::TagId;
pub use sf_interaction::data::register_kinds;
use sf_interaction::data::{Bindings, ClipFamilies, DataIssue, DefData, ObjectFacts, VerbData, Vocabulary};
use sf_records::{RecordDb, RecordId};

use crate::activation::{Availability, DefaultAction, ROWS, verb};
use crate::bash::BASH_PRIORITY;
use crate::defs::{CLASS_VERB_PRIORITY, POSE_VERB_PRIORITY};
use crate::light::TAKE_PRIORITY;
use crate::material::Material;

/// The filter tags the pack's code sets: state tags, then user tags.
pub const TAGS: [&str; 13] = [
    MOVES_FURNITURE,
    "lit", "locked", "trapped", "burning", "wet", "charred", "door.open", "ridden", crate::defs::USER_NPC, HOLDING_LOCKPICK, HOLDING_PROBE, HAS_KEY,
];
/// User tags: the player holds a lockpick (`LOCK`) or a probe (`PROB`) in the right hand (`mw_crime_bevy::locks` sets them).
pub const HOLDING_LOCKPICK: &str = "holding.lockpick";
pub const HOLDING_PROBE: &str = "holding.probe";
/// The crime host's user tag (`sf_crime::TAG_HAS_KEY`): the key of the lock in focus is in the bag.
pub const HAS_KEY: &str = "has.key";
/// User tag: this user may move furniture (the player while `mw.rules.interaction.move_furniture` is on); the `move` verb
/// requires it.
pub const MOVES_FURNITURE: &str = "moves.furniture";
/// Take a piece of furniture up or by its edge and move it (`mw_interaction_bevy::furniture_carry`; its record and the
/// pieces that have it: `base/records/object_use.ron`).
pub const VERB_MOVE: &str = "move";
/// The verbs crime runs as lock sessions (their records: `base/records/interaction.ron`).
pub const VERB_PICK: &str = "pick";
pub const VERB_PROBE: &str = "probe";

/// The clip families a host loads and plays, from the record db: the census furniture defs' (the records' `measured`
/// shapes), every one an
/// `sf.interact.def` record names, and each kind's fallback (`sf.interact.clip_fallback` records: the builtin mod's
/// `seat` -> `seat.chair`, `counter` -> `counter.bar`). The issues are the fallbacks skipped (not of their kind).
#[must_use]
pub fn clip_families(db: &RecordDb) -> (ClipFamilies, Vec<DataIssue>) {
    ClipFamilies::from_db(db, &vocabulary())
}

/// Each census furniture shape's clip family (`crate::defs::Shape`; the records' `measured` maps), for the bake.
#[must_use]
pub fn measured_families(db: &RecordDb) -> std::collections::BTreeMap<String, String> {
    sf_interaction::data::measured_families(db)
}

/// Which of `records` (id, class, model path) have a def layer that names a prop class, lowercase ids: a static of
/// these is movable furniture. The layer is the one the running game takes: a def of the record's own id, else its
/// binding's.
pub fn with_prop_class<'a>(db: &RecordDb, records: impl Iterator<Item = (&'a RecordId, &'a str, Option<String>)>) -> BTreeSet<String> {
    records_where(db, records, |own, _| own.is_some_and(|l| l.prop_class.is_some()))
}

/// Which of `records` (as [`with_prop_class`]) have a motion in a def layer, added ones (`adds: true`) included: a use
/// moves an object of these. A name one layer gives and a later one takes away counts too: such an object only stays out
/// of a merge it could have been in.
pub fn with_motions<'a>(db: &RecordDb, records: impl Iterator<Item = (&'a RecordId, &'a str, Option<String>)>) -> BTreeSet<String> {
    records_where(db, records, |own, added| own.into_iter().chain(added.iter().copied()).any(|l| l.motions.values().any(Option::is_some)))
}

/// The lowercase ids of the `records` whose own (or bound) def layer and added ones pass `test`.
fn records_where<'a>(
    db: &RecordDb,
    records: impl Iterator<Item = (&'a RecordId, &'a str, Option<String>)>,
    test: impl Fn(Option<&DefData>, &[&DefData]) -> bool,
) -> BTreeSet<String> {
    let (bindings, _issues) = Bindings::from_db(db);
    let passes = |id: &RecordId, class: &str, model: Option<String>| {
        let facts = ObjectFacts { record: id.clone(), model, class: TagId::of(class) };
        let own = db.get::<DefData>(id).or_else(|| bindings.resolve(&facts).and_then(|def| db.get::<DefData>(def)));
        let added: Vec<&DefData> = bindings.added(&facts).filter_map(|def| db.get::<DefData>(def)).collect();
        test(own, &added)
    };
    records.filter_map(|(id, class, model)| passes(id, class, model).then(|| id.as_str().to_ascii_lowercase())).collect()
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
    v.owned.extend(["locked", "trapped", crate::defs::USER_NPC, HOLDING_LOCKPICK, HOLDING_PROBE, HAS_KEY].map(TagId::of));
    v.materials.extend(Material::ALL.iter().map(|m| m.name().to_owned()));
    v
}
