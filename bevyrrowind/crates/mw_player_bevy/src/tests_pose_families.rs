//! The pose clip families are data (interaction.md "Using a slot" 6): the player loads and plays the clips of every
//! family the loaded defs name, with each kind's fallback from the builtin mod's `sf.interact.clip_fallback` records,
//! and names the baked pose clips no def can play.

use sf_action::SlotKey;
use sf_interaction_bevy::sf_interaction::data::{ObjectFacts, Problem, register_kinds};
use sf_interaction_bevy::sf_interaction::{SlotKind, TagId};
use sf_interaction_bevy::{InteractionData, Resolved, SeatSet};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use super::*;

/// The builtin mod's interaction records (`bevyrrowind/base/records/`).
static BASE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/interaction.ron"));

/// A mod's throne with its own clip family, and a seat slot naming none.
const THRONE_MOD: &str = r#"[
  define(kind: "sf.interact.def", id: "my_mod/throne", value: (slots: {
    "sit_0": Some((kind: Pose(family: "seat"), verb: "sit", band: 0.6, clips: "seat.throne")),
    "sit_1": Some((kind: Pose(family: "seat"), verb: "sit", band: 0.45)),
  })),
]"#;

/// The builtin mod's records, then each of `mods` as its own source.
fn db(mods: &[&str]) -> RecordDb {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    for (i, text) in std::iter::once(BASE.as_str()).chain(mods.iter().copied()).enumerate() {
        let src = db.add_source(if i == 0 { "mw" } else { "my_mod" }, &[]);
        let outcome = apply_record_file(&mut db, src, text, RecordFormat::Ron).expect("parses");
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    db
}

/// The families of the builtin mod alone.
pub(crate) fn base_families() -> ClipFamilies {
    pose_clip_families(&db(&[]))
}

/// The throne's def as the shell resolves it from the loaded records.
fn throne(db: &RecordDb) -> Arc<sf_interaction_bevy::sf_interaction::data::ResolvedDef> {
    let mut data = InteractionData::default();
    data.rebuild(db, &mw_interaction::data::vocabulary());
    assert!(data.issues().is_empty(), "{:?}", data.issues());
    let facts = ObjectFacts { record: RecordId::new("my_mod/throne"), model: None, class: TagId::of("") };
    let Resolved::Data(def) = data.resolve(&facts, None) else { panic!("the throne's layer applies") };
    def
}

/// What the activation offers a pose slot (`sf_interaction_bevy` `offered_verbs`): its family plays here.
fn offered(sets: &sf_interaction_bevy::SeatClipSets, def: &sf_interaction_bevy::sf_interaction::data::ResolvedDef, key: &str) -> Option<String> {
    let slot = &def.def.slots[def.slot_keys.iter().position(|k| k == key).expect("the slot")];
    assert!(matches!(slot.kind, SlotKind::Pose { .. }));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a seat height in whole cm")]
    let band = (slot.band * 100.0).round() as u16;
    sets.playable(&slot.clips.0, band).then(|| sets.resolve_chain(&slot.clips.0, band)).flatten().and_then(SeatSet::seated).map(|k| {
        ["seat.throne.b60.loop", "seat.chair.b48.loop"].into_iter().find(|n| SlotKey::of(n) == k).expect("a known loop").to_owned()
    })
}

const BAKED: [&str; 5] = ["seat.throne.b60.enter", "seat.throne.b60.loop", "seat.throne.b60.exit", "seat.chair.b48.loop", "traverse.mantle.waist"];

#[test]
fn a_mod_family_with_its_clips_loads_and_is_offered_with_no_code() {
    let db = db(&[THRONE_MOD]);
    let def = throne(&db);
    let families = pose_clip_families(&db);
    let (load, unknown) = pose_clips_to_load(BAKED, &families);
    assert_eq!(load, &BAKED[..4], "the throne's clips load beside the chair's");
    assert!(unknown.is_empty(), "{unknown:?}");
    let sets = pose_clip_sets(load, &families);
    assert_eq!(offered(&sets, &def, "sit_0").as_deref(), Some("seat.throne.b60.loop"), "the throne sits with its own clips");
}

#[test]
fn a_pose_slot_naming_no_family_sits_as_a_chair_as_before() {
    let db = db(&[THRONE_MOD]);
    let def = throne(&db);
    let families = pose_clip_families(&db);
    let sets = pose_clip_sets(pose_clips_to_load(BAKED, &families).0, &families);
    assert_eq!(offered(&sets, &def, "sit_1").as_deref(), Some("seat.chair.b48.loop"), "no family: the seat kind's fallback");
}

#[test]
fn a_fallback_serves_only_its_own_kind() {
    let base = base_families();
    assert_eq!(base.fallbacks().collect::<Vec<_>>(), ["counter.bar", "seat.chair"], "the builtin mod's fallbacks");
    // A mod naming a chair as the beds' fallback is refused: a bed is never lain on with a chair's clips.
    let bad = db(&[r#"[define(kind: "sf.interact.clip_fallback", id: "bed", value: (family: "seat.chair"))]"#]);
    let (families, issues) = mw_interaction::data::clip_families(&bad);
    assert_eq!(issues.iter().map(|i| (i.kind.clone(), i.record.as_str())).collect::<Vec<_>>(), [(Problem::BadValue, "bed")]);
    assert_eq!(families, base);
    let sets = pose_clip_sets(["seat.chair.b48.loop", "counter.bar.loop"], &families);
    assert!(sets.playable("seat.stool", 45) && sets.playable("counter.table", 84), "a stool sits as a chair, a table leans as a bar");
    assert!(!sets.playable("bed.lie", 52) && !sets.playable("lean.wall", 0), "a bed and a wall lean never borrow another kind's");
    // A mod replaces a kind's fallback with a record of the same id.
    let swapped = db(&[r#"[define(kind: "sf.interact.clip_fallback", id: "seat", value: (family: "seat.bench"))]"#]);
    assert_eq!(pose_clip_families(&swapped).fallbacks().collect::<Vec<_>>(), ["counter.bar", "seat.bench"]);
}

#[test]
fn baked_pose_clips_of_no_known_family_are_named_once() {
    // The generator's old names and a style read as part of the family (no band segment).
    let baked = ["seat.chair.b48.loop", "lean.wall.auto.loop", "bed.sit_edge.b52.auto.enter", "lean.counter.b94.auto.loop", "lean.wall.loop", "life.bow"];
    let (load, unknown) = pose_clips_to_load(baked, &base_families());
    assert_eq!(load, ["seat.chair.b48.loop", "lean.wall.loop"]);
    assert_eq!(unknown, ["lean.wall.auto.loop", "bed.sit_edge.b52.auto.enter", "lean.counter.b94.auto.loop"]);
}
