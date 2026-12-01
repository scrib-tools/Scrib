//! `AI20a` concern rules: the shipped rows answer exactly, `any` covers both knowledges, a missing row is
//! Ignore, a mod row overrides, bad rows are refused alone, the host's relation and the observer's witness
//! knowledge pick the row.

use glam::DVec3;
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerKey};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_world::WorldspaceId;

use crate::*;

fn db_with_defaults() -> RecordDb {
    let mut db = RecordDb::new();
    register_concern_kinds(&mut db).unwrap();
    let base = db.add_source("sf_ai", &[]);
    let out = apply_default_concerns(&mut db, base).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    db
}

fn load(db: &RecordDb) -> (ConcernFeeds, ConcernRules, Vec<String>) {
    let (feeds, fe) = ConcernFeeds::from_db(db);
    assert!(fe.is_empty(), "{fe:?}");
    let (rules, errors) = ConcernRules::from_db(db, &feeds);
    (feeds, rules, errors)
}

#[test]
fn the_shipped_rows_answer_exactly() {
    use ConcernRelation::{Employer, Guard, Kin, Owner, Stranger};
    let (feeds, rules, errors) = load(&db_with_defaults());
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(rules, ConcernRules::defaults());
    assert_eq!(rules.len(), 56);
    let k = |n: &str| feeds.kind(n).unwrap();
    // (kind, relation, culprit known) -> rung, one per distinct answer of the table.
    let cases = [
        ("trespass", Owner, true, Rung::Confront),
        ("trespass", Owner, false, Rung::Investigate),
        ("trespass", Stranger, true, Rung::Glance),
        ("trespass", Guard, false, Rung::Investigate),
        ("harm", Employer, true, Rung::Report),
        ("harm", Stranger, true, Rung::Bark),
        ("harm", Guard, true, Rung::Confront),
        ("darkened", Kin, true, Rung::Tidy),
        ("darkened", Kin, false, Rung::Tidy),
        ("nuisance", Owner, false, Rung::Glance),
        ("fire", Stranger, false, Rung::Flee),
        ("fire", Guard, true, Rung::Investigate),
        ("weapon_drawn", Stranger, true, Rung::Glance),
        ("weapon_drawn", ConcernRelation::Faction, false, Rung::Glance),
        ("weapon_drawn", Guard, true, Rung::Confront),
        ("weapon_drawn", Owner, true, Rung::Ignore),
        ("sneaking", Stranger, false, Rung::Glance),
        ("sneaking", Guard, true, Rung::Investigate),
        ("sneaking", Kin, true, Rung::Ignore),
        ("loitering", Owner, true, Rung::Bark),
        ("loitering", Owner, false, Rung::Ignore),
        ("loitering", Guard, true, Rung::Glance),
        ("loitering", Stranger, true, Rung::Ignore),
    ];
    for (kind, rel, known, want) in cases {
        assert_eq!(rules.rung(k(kind), rel, known), want, "{kind}.{}.{known}", rel.name());
    }
}

#[test]
fn a_missing_row_is_ignore() {
    let (feeds, rules, _) = load(&db_with_defaults());
    // No `trespass.stranger.unknown`, no `darkened.faction.*`, no row for an unloaded kind id.
    assert_eq!(rules.rung(feeds.kind("trespass").unwrap(), ConcernRelation::Stranger, false), Rung::Ignore);
    assert_eq!(rules.rung(feeds.kind("darkened").unwrap(), ConcernRelation::Faction, true), Rung::Ignore);
    assert_eq!(rules.rung(ConcernKindId(999), ConcernRelation::Owner, true), Rung::Ignore);
    assert_eq!(ConcernRules::default().rung(ConcernKindId(0), ConcernRelation::Owner, true), Rung::Ignore);
}

#[test]
fn a_mod_row_overrides_and_bad_rows_are_refused_alone() {
    let mut db = db_with_defaults();
    let m = db.add_source("a mod", &[]);
    let text = r#"[
        define(kind: "sf.ai.concern_rule", id: "trespass.owner.known", value: (rung: Report)),
        define(kind: "sf.ai.concern_kind", id: "mod.mess", value: ()),
        define(kind: "sf.ai.concern_rule", id: "mod.mess.owner.any", value: (rung: Tidy)),
        define(kind: "sf.ai.concern_rule", id: "trespass.stranger.unknown", value: (rung: Glance)),
        define(kind: "sf.ai.concern_rule", id: "nope.owner.any", value: (rung: Flee)),
        define(kind: "sf.ai.concern_rule", id: "harm.boss.any", value: (rung: Flee)),
        define(kind: "sf.ai.concern_rule", id: "harm.owner.maybe", value: (rung: Flee)),
        define(kind: "sf.ai.concern_rule", id: "harm", value: (rung: Flee)),
    ]"#;
    let out = apply_record_file(&mut db, m, text, RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let (feeds, rules, errors) = load(&db);
    assert_eq!(errors.len(), 4, "{errors:?}");
    for bad in ["\"harm\"", "harm.boss.any", "harm.owner.maybe", "nope.owner.any"] {
        assert!(errors.iter().any(|e| e.contains(bad.trim_matches('"'))), "{bad}: {errors:?}");
    }
    let trespass = feeds.kind("trespass").unwrap();
    assert_eq!(rules.rung(trespass, ConcernRelation::Owner, true), Rung::Report, "the mod row wins");
    assert_eq!(rules.rung(trespass, ConcernRelation::Owner, false), Rung::Investigate, "its sibling stays");
    assert_eq!(rules.rung(trespass, ConcernRelation::Stranger, false), Rung::Glance);
    let mess = feeds.kind("mod.mess").unwrap();
    assert_eq!(rules.rung(mess, ConcernRelation::Owner, true), Rung::Tidy, "a dotted kind name splits from the right");
    assert_eq!(rules.rung(feeds.kind("harm").unwrap(), ConcernRelation::Owner, true), Rung::Confront, "the others load");
}

#[test]
fn a_bad_rung_fails_at_record_apply() {
    let mut db = db_with_defaults();
    let m = db.add_source("a mod", &[]);
    let text = r#"[ define(kind: "sf.ai.concern_rule", id: "harm.owner.any", value: (rung: Shout)) ]"#;
    let out = apply_record_file(&mut db, m, text, RecordFormat::Ron).unwrap();
    assert_eq!(out.errors.len(), 1, "{:?}", out.errors);
    let (feeds, rules, _) = load(&db);
    assert_eq!(rules.rung(feeds.kind("harm").unwrap(), ConcernRelation::Owner, true), Rung::Confront, "the shipped row stays");
}

/// A host hook that makes actor 1 the owner and everyone else a stranger.
struct OneOwner;
impl RelationOf for OneOwner {
    fn relation(&self, observer: ActorKey, _: &Concern) -> ConcernRelation {
        if observer == ActorKey(1) { ConcernRelation::Owner } else { ConcernRelation::Stranger }
    }
}

#[test]
fn rung_for_reads_the_host_relation_and_the_witness_list() {
    let feeds = ConcernFeeds::defaults();
    let rules = ConcernRules::defaults();
    let mut board = ConcernBoard::new(ConcernConfig::default());
    let input = ConcernIn {
        kind: feeds.kind("trespass").unwrap(),
        object: None,
        room: None,
        owner: None,
        owner_group: None,
        space: WorldspaceId::new("w"),
        at: WorldPos::from_f64(DVec3::ZERO),
        culprit: Some(PerceptTarget::Player(PlayerKey(1))),
        known_by: vec![ActorKey(1), ActorKey(2)],
        severity: 0.4,
        ttl_s: 300.0,
        merge_by_room: false,
    };
    let RaiseOutcome::New { id, .. } = board.raise(&input, PerceptClock::new(1, 0.5)) else { panic!("added") };
    let c = board.get(id).unwrap();
    assert_eq!(rules.rung_for(ActorKey(1), c, &OneOwner), Rung::Confront, "owner, saw it");
    assert_eq!(rules.rung_for(ActorKey(2), c, &OneOwner), Rung::Glance, "stranger, saw it");
    assert_eq!(rules.rung_for(ActorKey(3), c, &OneOwner), Rung::Ignore, "stranger, did not see it");
}

#[test]
fn the_ladder_orders_cheapest_first() {
    use Rung::{Bark, Confront, Flee, Glance, Ignore, Investigate, Report, Tidy};
    let ladder = [Ignore, Glance, Bark, Investigate, Confront, Report, Tidy, Flee];
    assert!(ladder.windows(2).all(|w| w[0] < w[1]));
}
