//! `IN48d` the pack's interaction vocabulary: every verb of the code has a label (rows + the builtin
//! mod's verb records), row prompts and priorities as the defs give them, tag names match the code's
//! tags.

use sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction::{BURNING, CHARRED, DOOR_OPEN, LIT, TagId, WET};
use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::activation::verb;
use crate::data::{HAS_KEY, HOLDING_LOCKPICK, HOLDING_PROBE, TAGS, vocabulary};
use crate::{BASH_PRIORITY, CLASS_VERB_PRIORITY, LOCKED, POSE_VERB_PRIORITY, TAKE_PRIORITY, USER_NPC};

/// The builtin mod's verb records (`bevyrrowind/base/records/`).
static BASE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/interaction.ron"));

fn with_base() -> Vocabulary {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mw", &[]);
    let outcome = apply_record_file(&mut db, source, &BASE, RecordFormat::Ron).expect("parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let mut v = vocabulary();
    v.add_records(&db);
    v
}

#[test]
fn every_verb_of_the_code_has_a_label() {
    let v = with_base();
    let missing: Vec<&str> = verb::ALL.iter().copied().filter(|n| v.label(TagId::of(n)).is_none_or(str::is_empty)).collect();
    assert!(missing.is_empty(), "no label: {missing:?}");
}

#[test]
fn the_base_records_add_verbs_and_relabel_none() {
    let code = vocabulary();
    let v = with_base();
    for name in verb::ALL {
        if let Some(c) = code.verb(name) {
            assert_eq!(v.verb(name), Some(c), "{name}: the base data keeps the row's label and priority");
        }
    }
    for name in [verb::PICKPOCKET, verb::BROWSE, verb::PASS, verb::CARRY] {
        assert!(code.verb(name).is_none() && v.verb(name).is_some(), "{name}: from the base data only");
    }
}

#[test]
fn row_verbs_carry_their_prompt_and_the_defs_priority() {
    let v = vocabulary();
    let get = |n: &str| v.verb(n).map(|d| (d.label.as_str(), d.priority));
    assert_eq!(get(verb::OPEN), Some(("Open", CLASS_VERB_PRIORITY)), "the first offered row");
    assert_eq!(get(verb::LIE), Some(("Lie down", POSE_VERB_PRIORITY)));
    assert_eq!(get(verb::SIT), Some(("Sit", POSE_VERB_PRIORITY)));
    assert_eq!(get(verb::TAKE), Some(("Take", TAKE_PRIORITY)));
    assert_eq!(get(verb::BASH), Some(("Bash", BASH_PRIORITY)));
    assert_eq!(get(verb::SNUFF), Some(("Snuff", CLASS_VERB_PRIORITY)));
    assert_eq!(get(verb::BROWSE), None, "not offered yet");
}

#[test]
fn tag_names_are_the_codes_tags() {
    let tags: Vec<TagId> = TAGS.iter().map(|t| TagId::of(t)).collect();
    // `trapped` is the crime host's (`sf_crime::TAG_TRAPPED`), `ridden` the mounts', the tools' are the lock verbs' user tags.
    let [trapped, ridden, pick, probe, key] = ["trapped", "ridden", HOLDING_LOCKPICK, HOLDING_PROBE, HAS_KEY].map(TagId::of);
    assert_eq!(tags, [TagId::of(crate::data::MOVES_FURNITURE), LIT, LOCKED, trapped, BURNING, WET, CHARRED, DOOR_OPEN, ridden, TagId::of(USER_NPC), pick, probe, key]);
    let v = vocabulary();
    assert!(v.materials.contains("wood") && v.materials.len() == 8);
    assert!(v.families.is_empty() && v.clip_families.is_empty(), "families are data, not code");
    let b = with_base();
    assert!(b.families.contains("seat") && b.families.contains("bed") && b.clip_families.contains("counter.bar"));
}

/// A made-up kind of base is one record: its kind becomes a family, its family and measured shapes clip families.
#[test]
fn a_clip_family_record_adds_its_families() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mod", &[]);
    let text = r#"[define(kind: "sf.interact.clip_family", id: "kneel.shrine", value: (measured: {"Pew": "kneel.pew"},
        base: (at: slot, parts: (loop: [(clip: "{slot}")]))))]"#;
    let outcome = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let mut v = vocabulary();
    v.add_records(&db);
    assert!(v.families.contains("kneel"));
    assert!(v.clip_families.contains("kneel.shrine") && v.clip_families.contains("kneel.pew"));
}
