//! `AI49` temperaments: the shipped five remap exactly, picks follow the host's key order, a row naming an unknown
//! temperament is refused alone, and `rung_for` bends the table's rung by the observer's temperament (none keeps it).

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

#[test]
fn the_shipped_temperaments_remap_exactly() {
    use Rung::{Bark, Confront, Flee, Glance, Ignore, Investigate, Report, Tidy};
    let (t, errors) = Temperaments::from_db(&db_with_defaults());
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(t.len(), 5);
    let names: Vec<&str> = (0..5).map(|i| t.name(TemperamentId(i)).unwrap()).collect();
    assert_eq!(names, ["confront", "fight", "flee", "freeze", "test"]);
    // Each temperament's answer to every rung of the ladder, cheapest first.
    let ladder = [Ignore, Glance, Bark, Investigate, Confront, Report, Tidy, Flee];
    let want = [
        ("confront", [Ignore, Glance, Bark, Investigate, Confront, Report, Tidy, Flee]),
        ("fight", [Ignore, Glance, Confront, Investigate, Confront, Report, Tidy, Flee]),
        ("flee", [Ignore, Glance, Bark, Investigate, Flee, Report, Tidy, Flee]),
        ("freeze", [Ignore, Glance, Glance, Glance, Glance, Report, Tidy, Flee]),
        ("test", [Ignore, Bark, Bark, Investigate, Confront, Report, Tidy, Flee]),
    ];
    for (name, answers) in want {
        let id = t.id(name).unwrap();
        let got: Vec<Rung> = ladder.iter().map(|&r| t.apply(Some(id), r)).collect();
        assert_eq!(got, answers, "{name}");
    }
    // No temperament keeps every rung.
    assert!(ladder.iter().all(|&r| t.apply(None, r) == r));
    assert_eq!(t.assigned(), 0, "the framework ships no assignments");
}

#[test]
fn picks_follow_the_key_order_and_unknown_temperaments_are_refused() {
    let mut db = db_with_defaults();
    let m = db.add_source("a mod", &[]);
    let text = r#"[
        define(kind: "sf.ai.temperament", id: "skittish", value: (remap: [(from: Glance, to: Flee)])),
        define(kind: "sf.ai.temperament_of", id: "role:guard", value: (temperament: "fight")),
        define(kind: "sf.ai.temperament_of", id: "role:scholar", value: (temperament: "flee")),
        define(kind: "sf.ai.temperament_of", id: "who:bob", value: (temperament: "skittish")),
        define(kind: "sf.ai.temperament_of", id: "role:bard", value: (temperament: "brave")),
    ]"#;
    let out = apply_record_file(&mut db, m, text, RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let (t, errors) = Temperaments::from_db(&db);
    assert_eq!(errors, ["sf.ai.temperament_of role:bard: unknown temperament \"brave\"; ignored"]);
    assert_eq!(t.assigned(), 3);
    let name = |id: Option<TemperamentId>| id.and_then(|i| t.name(i));
    // The individual wins over the role; a missing individual falls to the role; nothing matches: none.
    assert_eq!(name(t.pick(["who:bob", "role:guard"])), Some("skittish"));
    assert_eq!(name(t.pick(["who:ann", "role:guard"])), Some("fight"));
    assert_eq!(name(t.pick(["who:ann", "role:bard"])), None);
    assert_eq!(t.apply(t.id("skittish"), Rung::Glance), Rung::Flee, "a mod's own temperament loads");
}

/// Actor 1 owns everything; actor 1 is `flee`, actor 2 `fight`, actor 3 has none.
struct Tempered(Temperaments);
impl RelationOf for Tempered {
    fn relation(&self, observer: ActorKey, _: &Concern) -> ConcernRelation {
        if observer == ActorKey(1) { ConcernRelation::Owner } else { ConcernRelation::Stranger }
    }

    fn temperament(&self, observer: ActorKey) -> Option<TemperamentId> {
        match observer.0 {
            1 => self.0.id("flee"),
            2 => self.0.id("test"),
            _ => None,
        }
    }
}

#[test]
fn rung_for_bends_the_table_rung_by_the_observers_temperament() {
    let feeds = ConcernFeeds::defaults();
    let rules = ConcernRules::defaults();
    let host = Tempered(rules.temperaments().clone());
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
        known_by: vec![ActorKey(1), ActorKey(2), ActorKey(3)],
        severity: 0.4,
        ttl_s: 300.0,
        merge_by_room: false,
    };
    let RaiseOutcome::New { id, .. } = board.raise(&input, PerceptClock::new(1, 0.5)) else { panic!("added") };
    let c = board.get(id).unwrap();
    // The table: owner who saw it Confront, stranger who saw it Glance.
    assert_eq!(rules.rung_for(ActorKey(1), c, &host), Rung::Flee, "a fleeing owner gets away");
    assert_eq!(rules.rung_for(ActorKey(2), c, &host), Rung::Bark, "a testing stranger calls out");
    assert_eq!(rules.rung_for(ActorKey(3), c, &host), Rung::Glance, "no temperament: the table's rung");
}

/// `AI50`: the shipped crowding and tailing ladder of the NPC it is about (the concern's owner), first stage then
/// pressed, per temperament; anyone else ignores it.
#[test]
fn personal_space_ladder_per_temperament() {
    use ConcernRelation::{Owner, Stranger};
    use Rung::{Bark, Confront, Flee, Glance, Ignore};
    let feeds = ConcernFeeds::defaults();
    let rules = ConcernRules::defaults();
    let t = rules.temperaments();
    let want = [
        (None, [Bark, Confront]),
        (Some("confront"), [Bark, Confront]),
        (Some("fight"), [Confront, Confront]),
        (Some("test"), [Bark, Confront]),
        (Some("freeze"), [Glance, Glance]),
        (Some("flee"), [Bark, Flee]),
    ];
    for pair in [["crowding", "crowding_pressed"], ["tailing", "tailing_pressed"]] {
        for (name, ladder) in want {
            let id = name.map(|n| t.id(n).unwrap());
            for known in [true, false] {
                let got = pair.map(|k| t.apply(id, rules.rung(feeds.kind(k).unwrap(), Owner, known)));
                assert_eq!(got, ladder, "{pair:?} {name:?} known {known}");
                let stranger = pair.map(|k| t.apply(id, rules.rung(feeds.kind(k).unwrap(), Stranger, known)));
                assert_eq!(stranger, [Ignore, Ignore], "{pair:?} {name:?}: only the NPC it is about answers");
            }
        }
    }
}
