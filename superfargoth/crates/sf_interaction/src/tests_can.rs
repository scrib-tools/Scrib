//! LF-3: what a body can play and a place can fill, with made-up names only.

use std::collections::BTreeSet;

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::TagId;
use crate::data::{Vocabulary, register_kinds};
use crate::life::{ClipAsk, LifeTable, NoClip, OfferTable, Playable, Stock, fillable};
use crate::object_use::ObjectUseTable;

const RECORDS: &str = r#"[
    define(kind: "sf.interact.prop_class", id: "gourd", value: (keypoints: { "neck": "centre" })),
    define(kind: "sf.interact.prop_class", id: "horn", value: (keypoints: { "neck": "centre" })),
    define(kind: "sf.interact.use", id: "gourd.sip", value: (grips: { "main": (at: "neck") }, clips: "sip.gourd", held: true)),
    define(kind: "sf.interact.use", id: "horn.sip", value: (grips: { "main": (at: "neck") }, clips: "sip.horn", held: true)),
    define(kind: "sf.interact.use", id: "gourd.lift", value: (grips: { "main": (at: "neck") }, clips: "lift.gourd")),
    define(kind: "sf.interact.use", id: "horn.lift", value: (grips: { "main": (at: "neck") }, clips: "lift.horn")),
    define(kind: "sf.interact.clip_family", id: "perch", value: (base: (at: slot, parts: (loop: [(clip: "perch.idle")])))),
    define(kind: "sf.interact.clip_family", id: "feet", value: (base: (at: spot))),
    define(kind: "sf.interact.activity", id: "sip.perched", value: (
        bases: ["perch"],
        roles: { "cup": prop(any: ["gourd", "horn"], near: "seat", within_m: 1.0), "seat": slot(all: ["perch", "high"]) },
        moves: [(use: "sip", role: "cup"), (rest: (1.0, 2.0))],
    )),
    define(kind: "sf.interact.activity", id: "sip.standing", value: (
        bases: ["feet"],
        roles: { "cup": prop(any: ["gourd"], near: "there", within_m: 1.0), "there": slot(all: ["perch"]) },
        moves: [(use: "sip", role: "cup")],
    )),
    define(kind: "sf.interact.activity", id: "sip.own", value: (roles: { "cup": own(any: ["gourd"]) }, moves: [(use: "sip", role: "cup")])),
    define(kind: "sf.interact.activity", id: "idle", value: (moves: [(rest: (1.0, 2.0))])),
    define(kind: "sf.interact.clip_family", id: "crouch", value: (base: (at: spot, parts: (loop: [(clip: "crouch.idle")])))),
    define(kind: "sf.interact.activity", id: "gaze", value: (
        bases: ["feet"], spot: (before: "well", off_m: 1.0), roles: { "well": landmark(is: "well", within_m: 5.0) },
        moves: [(play: "peer.down"), (play: "peer.up"), (rest: (1.0, 2.0))],
    )),
    define(kind: "sf.interact.activity", id: "hide", value: (bases: ["crouch"], moves: [(rest: (1.0, 2.0))])),
]"#;

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn lib() -> LifeTable {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let outcome = apply_record_file(&mut db, src, RECORDS, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let (uses, issues) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    assert!(issues.is_empty(), "{issues:?}");
    let (lib, issues) = LifeTable::from_db(&db, &uses);
    assert!(issues.is_empty(), "{issues:?}");
    lib
}

fn table(lib: &LifeTable, stand_ins: bool) -> OfferTable {
    // The tall body has everything for the gourd; the small one nothing but its perch.
    let mut has = |body: &str, ask: ClipAsk<'_>| match body {
        "tall" => ["perch.idle", "sip.gourd", "lift.gourd", "sip.horn", "peer.up", "crouch.idle"].contains(&ask.clip),
        _ => ask.clip == "perch.idle",
    };
    OfferTable::build(lib, &["tall", "small"], &["lift"], stand_ins, &mut has)
}

fn row<'a>(t: &'a OfferTable, body: &str, activity: &str) -> &'a Playable {
    t.get(body, &id(activity)).unwrap()
}

fn no_clip(base: &str, mv: &str) -> NoClip {
    NoClip { base: Some(id(base)), mv: Some(id(mv)) }
}

#[test]
fn an_activity_is_playable_with_the_clips_of_its_moves() {
    let lib = lib();
    let t = table(&lib, false);
    let sip = row(&t, "tall", "sip.perched");
    assert!(sip.playable && sip.claims_slot);
    assert_eq!(sip.bases, [id("perch")]);
    // The horn can be sipped but not lifted: only the gourd will do, and what is missing is listed.
    assert_eq!(sip.classes, [vec![id("gourd")], vec![]]);
    assert_eq!(sip.missing, BTreeSet::from([no_clip("perch", "horn.lift")]));
    assert!(!row(&t, "small", "sip.perched").playable);
    assert!(row(&t, "small", "idle").playable, "a rest needs no clip");
    assert!(!row(&t, "small", "sip.own").playable);
    assert!(t.get("winged", &id("idle")).is_none());
    assert_eq!(t.iter().count(), 12);
}

#[test]
fn a_stand_in_covers_a_missing_clip_and_it_stays_listed() {
    let lib = lib();
    let t = table(&lib, true);
    let sip = row(&t, "small", "sip.perched");
    assert!(sip.playable);
    assert_eq!(sip.classes, [vec![id("gourd"), id("horn")], vec![]]);
    let all = ["gourd.lift", "gourd.sip", "horn.lift", "horn.sip"].map(|m| no_clip("perch", m));
    assert_eq!(sip.missing, BTreeSet::from(all));
    // A base on the body's own feet has no loop to miss.
    assert_eq!(row(&t, "small", "sip.standing").missing, BTreeSet::from(["gourd.lift", "gourd.sip"].map(|m| no_clip("feet", m))));
}

#[test]
fn roles_are_filled_from_what_is_free() {
    let lib = lib();
    let t = table(&lib, false);
    let (perch, high) = (TagId::of("perch"), TagId::of("high"));
    let fill = |activity: &str, here: &Stock, own: &Stock| fillable(&lib.activities[&id(activity)], row(&t, "tall", activity), here, own);
    let none = Stock::default();

    let mut here = Stock::default();
    assert_eq!(fill("sip.perched", &here, &none), Err(0), "no cup");
    here.add_thing(&id("horn"), true);
    assert_eq!(fill("sip.perched", &here, &none), Err(0), "not a cup this body can take");
    here.add_thing(&id("gourd"), true);
    assert_eq!(fill("sip.perched", &here, &none), Err(1), "no seat");
    here.add_slot(&[perch], true);
    assert_eq!(fill("sip.perched", &here, &none), Err(1), "no high one");
    here.add_slot(&[perch, high], true);
    assert_eq!(fill("sip.perched", &here, &none), Ok(()));

    // Every seat taken: nobody sits, but standing there needs the place only.
    let mut taken = Stock::default();
    taken.add_thing(&id("gourd"), true);
    taken.add_slot(&[perch, high], false);
    assert_eq!(fill("sip.perched", &taken, &none), Err(1));
    assert_eq!(fill("sip.standing", &taken, &none), Ok(()));

    // What one carries is not what lies there.
    assert_eq!(fill("sip.own", &here, &none), Err(0));
    assert_eq!(fill("sip.own", &none, &here), Ok(()));
}

/// Of the clips played over a base one will do; with none it needs stand-ins, as a base at a spot without its loop does. A
/// landmark is there or not, whoever else is at it.
#[test]
fn one_clip_over_a_base_will_do_and_a_landmark_is_never_taken() {
    let lib = lib();
    let (off, on) = (table(&lib, false), table(&lib, true));
    let gaze = row(&off, "tall", "gaze");
    assert!(gaze.playable && !gaze.claims_slot);
    assert_eq!(gaze.missing, BTreeSet::from([no_clip("feet", "peer.down")]));
    assert!(!row(&off, "small", "gaze").playable && row(&on, "small", "gaze").playable);
    assert!(row(&off, "tall", "hide").playable && !row(&off, "small", "hide").playable && row(&on, "small", "hide").playable);

    let (mut here, none) = (Stock::default(), Stock::default());
    let fill = |here: &Stock| fillable(&lib.activities[&id("gaze")], gaze, here, &none);
    assert_eq!(fill(&here), Err(0), "no well");
    here.landmarks.insert("well".into());
    assert_eq!(fill(&here), Ok(()));
}
