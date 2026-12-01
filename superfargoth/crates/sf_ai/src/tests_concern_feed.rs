//! `AI19c` concern feeds: the shipped defaults load, ids in name order, a mod patches and replaces rows,
//! bad rows are refused alone.

// Exact assertions on purpose (values from the data file come back bit for bit).
#![allow(clippy::float_cmp)]

use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::*;

fn db_with_defaults() -> RecordDb {
    let mut db = RecordDb::new();
    register_concern_kinds(&mut db).unwrap();
    let base = db.add_source("sf_ai", &[]);
    let out = apply_default_concerns(&mut db, base).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    db
}

#[test]
fn the_shipped_defaults_load_without_errors() {
    let (feeds, errors) = ConcernFeeds::from_db(&db_with_defaults());
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(feeds, ConcernFeeds::defaults());
    // Kinds in name order.
    let names: Vec<&str> = (0..feeds.kind_count()).map(|i| feeds.name(ConcernKindId(u16::try_from(i).unwrap())).unwrap()).collect();
    assert_eq!(
        names,
        ["attacked", "crowding", "crowding_pressed", "darkened", "fire", "harm", "loitering", "nuisance", "sneaking", "tailing", "tailing_pressed", "trespass", "weapon_drawn"]
    );
    let dark = feeds.kind("darkened").unwrap();
    assert_eq!(
        feeds.feed("change.snuffed").copied(),
        Some(Feed { raise: Some(FeedRaise { kind: dark, severity: 0.3, ttl_s: 600.0 }), resolve: None, owned_only: false, witnessed_only: false })
    );
    assert_eq!(feeds.feed("change.relit").and_then(|f| f.resolve), Some(dark));
    assert!(feeds.feed("change.opened").unwrap().owned_only);
    assert!(feeds.feed("change.landed").unwrap().witnessed_only);
    assert!(feeds.merges_by_room(feeds.kind("fire").unwrap()));
    assert!(!feeds.merges_by_room(dark));
    assert!(feeds.feed("change.switched").is_none());
}

#[test]
fn a_mod_patches_a_row_adds_a_kind_and_bad_rows_are_refused_alone() {
    let mut db = db_with_defaults();
    let m = db.add_source("a mod", &[]);
    let text = r#"[
        patch(kind: "sf.ai.concern_feed", id: "change.snuffed", set: { "severity": 0.5 }),
        define(kind: "sf.ai.concern_kind", id: "mess", value: ()),
        define(kind: "sf.ai.concern_feed", id: "change.dropped", value: (raise: "mess", severity: 0.1, ttl_s: 30.0)),
        define(kind: "sf.ai.concern_feed", id: "change.spilled", value: (raise: "nope", severity: 0.1, ttl_s: 30.0)),
        define(kind: "sf.ai.concern_feed", id: "change.burnt", value: (raise: "harm", severity: 1.5, ttl_s: 30.0)),
    ]"#;
    let out = apply_record_file(&mut db, m, text, RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let (feeds, errors) = ConcernFeeds::from_db(&db);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].contains("change.burnt") && errors[1].contains("change.spilled"), "{errors:?}");
    assert_eq!(feeds.feed("change.snuffed").unwrap().raise.unwrap().severity, 0.5);
    let mess = feeds.kind("mess").unwrap();
    assert_eq!(feeds.feed("change.dropped").unwrap().raise.unwrap().kind, mess);
    assert!(feeds.feed("change.spilled").is_none() && feeds.feed("change.burnt").is_none());
    assert!(feeds.feed("change.destroyed").is_some(), "the other rows load");
}

/// `AI30`: a concern kind's bark concept is data: the shipped trespass and loitering say `bark.intruder`, the rest
/// leave it to the host; a mod gives a kind its own.
#[test]
fn a_concern_kind_carries_the_bark_concept_a_mod_may_change() {
    let feeds = ConcernFeeds::defaults();
    let say = |f: &ConcernFeeds, kind: &str| f.say(f.kind(kind).unwrap()).map(|c| c.as_str().to_owned());
    assert_eq!(say(&feeds, "trespass").as_deref(), Some("bark.intruder"));
    assert_eq!(say(&feeds, "loitering").as_deref(), Some("bark.intruder"));
    for kind in ["crowding", "darkened", "fire", "harm", "nuisance", "weapon_drawn"] {
        assert_eq!(say(&feeds, kind), None, "{kind}");
    }
    let mut db = db_with_defaults();
    let m = db.add_source("a mod", &[]);
    let text = r#"[ patch(kind: "sf.ai.concern_kind", id: "fire", set: { "say": "bark.alarm" }) ]"#;
    let out = apply_record_file(&mut db, m, text, RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let (feeds, errors) = ConcernFeeds::from_db(&db);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(say(&feeds, "fire").as_deref(), Some("bark.alarm"));
    assert!(feeds.merges_by_room(feeds.kind("fire").unwrap()), "the patch keeps the other field");
}
