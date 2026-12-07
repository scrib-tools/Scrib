//! The pack's interaction vocabulary (`IN48d`; interaction-adapter.md "Defs from data (IN48)"): the
//! names `sf.interact.*` record files may use, which the shell validates them against.
//!
//! - **Verbs**: every offered activation row's verb with its prompt as label (the first offered row
//!   of a verb wins: `open` is "Open"), at the priority the code defs give it (pose verbs
//!   [`POSE_VERB_PRIORITY`], `take` [`TAKE_PRIORITY`], `bash` [`BASH_PRIORITY`], every other class
//!   verb [`CLASS_VERB_PRIORITY`]). The verbs no offered row names (`search`, `pickpocket`, `browse`,
//!   `pass`) are the builtin mod's `sf.interact.verb` records (`mw_mods/data/records/interaction.ron`),
//!   so a mod relabels any verb the same way.
//! - **Tags** (filters): the state tags the code sets (`lit`, `locked`, `burning`, `wet`, `charred`,
//!   `door.open`) and the user tag `npc` ([`TAGS`]).
//! - **Materials**: the eight [`Material`] names. **Families**: `seat`, `bed`, `counter`, `lean`
//!   ([`FAMILIES`]); **clip families**: the furniture defs' and the wall lean's ([`CLIP_FAMILIES`]).

use sf_interaction::data::{VerbData, Vocabulary};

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

/// The clip families of the furniture defs (`crate::defs`: seats, the bed's lie and edge, the
/// table and counter leans) and of the wall lean spot: the pose clips a host loads
/// (`mw_player_bevy::is_pose_clip`; interaction.md "Using a slot" 6).
pub const CLIP_FAMILIES: [&str; 9] =
    ["seat.floor", "seat.bench", "seat.chair", "seat.stool", "seat.bed_edge", "bed.lie", "counter.table", "counter.bar", "lean.wall"];

/// The fallback clip family of each kind (interaction.md "Using a slot" 6): a family of the same kind (first segment)
/// with no clips plays this one's (`seat.throne` sits as a chair, a `counter.table` station leans as a bar's); a
/// kind without one here has no fallback (a bed is never lain on with a chair's clips).
pub const FALLBACK_CLIP_FAMILIES: [&str; 2] = ["seat.chair", "counter.bar"];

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
