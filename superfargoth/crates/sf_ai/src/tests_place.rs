//! LF-3: places, their offers and the choice among them, with made-up names only.

use std::collections::BTreeSet;

use glam::DVec3;
use sf_calendar::{Calendar, CalendarView};
use sf_coords::WorldPos;
use sf_ids::GameInstant;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_rpg::rules::{FactKey, FactValue};
use sf_world::{Location, WorldspaceId};

use crate::*;

const MIN: u64 = 60_000;

/// Minute `m` of hour `h`, day 0.
pub(crate) fn at(h: u64, m: u64) -> GameInstant {
    GameInstant((h * 60 + m) * MIN)
}

pub(crate) fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

pub(crate) fn spot(x: f64) -> Location {
    Location::new(WorldspaceId::new("test.reef"), WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)))
}

const RECORDS: &str = r#"[
    define(kind: "sf.ai.offer_group", id: "regatta", value: (on: false)),
    define(kind: "sf.ai.place", id: "net_loft", value: (offers: {
        "mend": (activity: "mend.net", for: ["toil"], weight: 3.0, hours: [("06:00", "12:00"), ("14:00", "18:00")]),
        "tar": (activity: "mend.hull", for: ["toil"], at_once: 1, stay_min: (20.0, 40.0)),
        "steer": (activity: "steer", for: ["toil"], when: ["self.rank >= 3 and not place.flooded = 1"]),
        "race": (activity: "race", for: ["toil", "play"], group: "Regatta"),
        "night_watch": (activity: "watch", for: ["vigil"], hours: [("22:00", "04:00")], group: "undeclared"),
    })),
    define(kind: "sf.ai.place", id: "empty_rock", value: ()),
]"#;

pub(crate) fn kinds_of(text: &str) -> (PlaceKinds, Vec<PlaceIssue>) {
    let mut db = RecordDb::new();
    register_schedule_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let outcome = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    PlaceKinds::from_db(&db)
}

/// The test's world: facts by text, and what the body cannot do.
pub(crate) struct World<'a> {
    pub(crate) kinds: &'a PlaceKinds,
    pub(crate) rank: i64,
    pub(crate) cannot: Vec<(&'static str, No)>,
    /// Minutes on the way to anything.
    pub(crate) way_min: u64,
}

impl OfferWorld for World<'_> {
    fn fact(&mut self, area: &Area, key: FactKey) -> FactValue {
        match self.kinds.facts.text(key) {
            "self.rank" => FactValue::Int(self.rank),
            "place.flooded" => FactValue::Int(i64::from(area.id.as_str() == "loft.low")),
            other => panic!("{other}"),
        }
    }

    fn can(&mut self, _area: &Area, activity: &RecordId) -> Result<(), No> {
        self.cannot.iter().find(|(a, _)| *a == activity.as_str()).map_or(Ok(()), |(_, no)| Err(*no))
    }

    fn way_ms(&mut self, _: &RecordId, _: &RecordId) -> u64 {
        self.way_min * sf_ids::clock::MS_PER_MINUTE
    }
}

struct Reef {
    kinds: PlaceKinds,
    areas: Areas,
    switches: GroupSwitches,
    crowd: Crowd,
    cal: CalendarView,
    rank: i64,
    cannot: Vec<(&'static str, No)>,
}

fn area(name: &str, kind: &str, x: f64) -> Area {
    Area { id: id(name), kind: id(kind), at: spot(x), reach_m: 2.0 }
}

const ME: ActorKey = ActorKey(7);

impl Reef {
    fn new() -> Self {
        let (kinds, issues) = kinds_of(RECORDS);
        assert_eq!(issues, []);
        let mut areas = Areas::default();
        areas.insert(area("loft.high", "net_loft", 5.0));
        areas.insert(area("rock", "empty_rock", 1.0));
        areas.insert(area("unknown", "no_such_kind", 1.0));
        let cal = CalendarView::new(&Calendar::default()).unwrap();
        Self { kinds, areas, switches: GroupSwitches::default(), crowd: Crowd::default(), cal, rank: 1, cannot: Vec::new() }
    }

    fn ask<T>(&self, occasion: &str, what: Option<&str>, now: GameInstant, f: impl FnOnce(Here, &Want, &mut World) -> T) -> T {
        self.ask_as(ME, occasion, what, now, f)
    }

    fn ask_as<T>(&self, actor: ActorKey, occasion: &str, what: Option<&str>, now: GameInstant, f: impl FnOnce(Here, &Want, &mut World) -> T) -> T {
        let here = Here { kinds: &self.kinds, areas: &self.areas, switches: &self.switches, cal: &self.cal };
        let place = spot(0.0);
        let want = Want { actor, place: &place, radius_m: 4.0, occasion, what, now, resting: &[] };
        f(here, &want, &mut World { kinds: &self.kinds, rank: self.rank, cannot: self.cannot.clone(), way_min: 0 })
    }

    /// The offers and why each is shut, in name order.
    fn no(&self, occasion: &str, now: GameInstant) -> Vec<(String, Result<(), No>)> {
        self.ask(occasion, None, now, |h, w, o| survey(h, &self.crowd, w, o).into_iter().map(|s| (s.name.to_owned(), s.open)).collect())
    }

    fn open(&self, occasion: &str, now: GameInstant) -> Vec<String> {
        self.no(occasion, now).into_iter().filter(|(_, o)| o.is_ok()).map(|(n, _)| n).collect()
    }

    fn pick(&self, actor: ActorKey, occasion: &str, now: GameInstant) -> Option<Choice> {
        self.ask_as(actor, occasion, None, now, |h, w, o| choose(h, &self.crowd, w, o))
    }
}

#[test]
fn every_gate_shuts_an_offer_with_its_reason() {
    let mut r = Reef::new();
    let named = |list: &[(&str, Result<(), No>)]| list.iter().map(|(n, o)| ((*n).to_owned(), *o)).collect::<Vec<_>>();
    assert_eq!(
        r.no("toil", at(9, 0)),
        named(&[("mend", Ok(())), ("night_watch", Err(No::Occasion)), ("race", Err(No::Group)), ("steer", Err(No::When)), ("tar", Ok(()))])
    );
    // Hours: two ranges, the end excluded; one that crosses midnight.
    assert_eq!(r.open("toil", at(5, 59)), ["tar"]);
    assert_eq!(r.open("toil", at(12, 0)), ["tar"]);
    assert_eq!(r.open("toil", at(14, 0)), ["mend", "tar"]);
    assert_eq!(r.open("vigil", at(21, 59)), [""; 0]);
    assert_eq!(r.open("vigil", at(22, 0)), ["night_watch"]);
    assert_eq!(r.open("vigil", at(3, 59)), ["night_watch"]);
    assert_eq!(r.open("vigil", at(4, 0)), [""; 0]);
    // Condition: the actor's facts and the place's.
    r.rank = 3;
    assert_eq!(r.open("toil", at(9, 0)), ["mend", "steer", "tar"]);
    // Group: off by its record, switched, and back; one without a record is on and can be switched off.
    r.switches.set("regatta", true);
    assert_eq!(r.open("play", at(9, 0)), ["race"]);
    r.switches.reset("regatta");
    assert_eq!(r.open("play", at(9, 0)), [""; 0]);
    r.switches.set("undeclared", false);
    assert_eq!(r.open("vigil", at(23, 0)), [""; 0]);
    // Room: one at a time, another's place, not one's own, and not past its time.
    r.crowd.join(ActorKey(8), &id("loft.high"), "tar", Some(at(9, 30)));
    assert_eq!(r.no("toil", at(9, 0))[4], ("tar".to_owned(), Err(No::Full)));
    assert!(r.open("toil", at(9, 30)).contains(&"tar".to_owned()));
    r.crowd.leave(ActorKey(8));
    r.crowd.join(ME, &id("loft.high"), "tar", None);
    assert!(r.open("toil", at(9, 0)).contains(&"tar".to_owned()));
    // The body and the things.
    r.cannot = vec![("mend.net", No::NotPlayable), ("mend.hull", No::NotFillable)];
    let no = r.no("toil", at(9, 0));
    assert_eq!((no[0].1, no[4].1), (Err(No::NotPlayable), Err(No::NotFillable)));
}

#[test]
fn only_areas_in_range_offer_and_each_answers_for_itself() {
    let mut r = Reef::new();
    r.rank = 3;
    r.areas.insert(area("loft.low", "net_loft", 5.9));
    r.areas.insert(area("loft.far", "net_loft", 6.1));
    r.areas.insert(Area { at: Location::new(WorldspaceId::new("test.other"), spot(0.0).pos), ..area("loft.elsewhere", "net_loft", 0.0) });
    let steer = r.ask("toil", Some("steer"), at(9, 0), |h, w, o| {
        survey(h, &r.crowd, w, o).into_iter().filter(|s| s.name == "steer").map(|s| (s.area.id.as_str().to_owned(), s.open)).collect::<Vec<_>>()
    });
    assert_eq!(steer, [("loft.high".to_owned(), Ok(())), ("loft.low".to_owned(), Err(No::When))]);
}

#[test]
fn a_kind_of_thing_narrows_the_choice() {
    let r = Reef::new();
    let open = |what: &str| {
        r.ask("toil", Some(what), at(9, 0), |h, w, o| {
            survey(h, &r.crowd, w, o).into_iter().filter(|s| s.open.is_ok()).map(|s| s.name.to_owned()).collect::<Vec<_>>()
        })
    };
    assert_eq!(open("mend"), ["mend", "tar"]);
    assert_eq!(open("mend.hull"), ["tar"]);
    assert_eq!(open("men"), [""; 0], "whole words only");
}

#[test]
fn the_pick_is_weighted_seeded_and_ends_by_its_stay_or_closing_time() {
    let r = Reef::new();
    let now = at(9, 0);
    let one = r.pick(ME, "toil", now);
    assert_eq!(one, r.pick(ME, "toil", GameInstant(now.0 + 1)), "the same actor, the same minute");
    let picks: Vec<Choice> = (0..400).map(|a| r.pick(ActorKey(a), "toil", now).unwrap()).collect();
    let mend = picks.iter().filter(|c| c.offer == "mend").count();
    // Weights 3 to 1.
    assert!((260..=340).contains(&mend), "{mend} of 400");
    for c in &picks {
        let until = c.until.unwrap();
        match c.offer.as_str() {
            "mend" => assert_eq!((c.activity.as_str(), until), ("mend.net", at(12, 0)), "it closes"),
            "tar" => assert!((at(9, 20)..=at(9, 40)).contains(&until), "{until:?}"),
            other => panic!("{other}"),
        }
    }
    let stays: BTreeSet<GameInstant> = picks.iter().filter(|c| c.offer == "tar").filter_map(|c| c.until).collect();
    assert!(stays.len() > 20, "people leave one by one");
    let offers: BTreeSet<String> = (0..20).map(|m| r.pick(ME, "toil", at(9, m)).unwrap().offer).collect();
    assert_eq!(offers.len(), 2, "and at another time another thing");
    assert_eq!(r.pick(ME, "vigil", at(23, 0)).unwrap().until, Some(GameInstant(at(24, 0).0 + at(4, 0).0)), "past midnight");
    assert_eq!(r.pick(ME, "feast", now), None, "nothing fits");
}

#[test]
fn a_bad_offer_is_left_out_with_its_reason() {
    let (kinds, issues) = kinds_of(
        r#"[define(kind: "sf.ai.place", id: "p", value: (offers: {
            "a": (activity: "x", for: []),
            "b": (activity: "x", for: ["toil"], weight: 0.0),
            "c": (activity: "x", for: ["toil"], at_once: 0),
            "d": (activity: "x", for: ["toil"], hours: [("08:00", "08:00")]),
            "e": (activity: "x", for: ["toil"], stay_min: (5.0, 2.0)),
            "f": (activity: "x", for: ["toil"], when: ["nobody.knows = 1"]),
            "g": (activity: "", for: ["toil"]),
            "h": (activity: "x", for: ["toil"]),
        }))]"#,
    );
    let fields: Vec<(&str, &str)> = issues.iter().map(|i| (i.offer.as_str(), i.field)).collect();
    assert_eq!(fields, [("a", "for"), ("b", "weight"), ("c", "at_once"), ("d", "hours"), ("e", "stay_min"), ("f", "when"), ("g", "activity")]);
    assert_eq!(issues[3].to_string(), "place p, offer \"d\", hours: 08:00 to 08:00 is empty");
    assert_eq!(kinds.offers(&id("p")).unwrap().keys().collect::<Vec<_>>(), ["h"]);
}

/// Only `loft.high` has a hull to tar; everybody can mend anywhere.
struct OneHull;

impl OfferWorld for OneHull {
    fn fact(&mut self, _: &Area, _: FactKey) -> FactValue {
        FactValue::Missing
    }

    fn can(&mut self, area: &Area, activity: &RecordId) -> Result<(), No> {
        if activity.as_str() == "mend.hull" && area.id.as_str() != "loft.high" { Err(No::NotFillable) } else { Ok(()) }
    }
}

/// What several areas in range offer counts once: with ten lofts over each other everybody picks the thing it picks with one,
/// in one or another of them.
#[test]
fn the_pick_does_not_depend_on_how_many_areas_overlap() {
    let mut r = Reef::new();
    let pick = |r: &Reef, a: u128| r.ask_as(ActorKey(a), "toil", None, at(9, 0), |h, w, _| choose(h, &r.crowd, w, &mut OneHull)).unwrap();
    let alone: Vec<Choice> = (0..400).map(|a| pick(&r, a)).collect();
    for i in 0..9 {
        r.areas.insert(area(&format!("loft.more_{i}"), "net_loft", 5.0));
    }
    let many: Vec<Choice> = (0..400).map(|a| pick(&r, a)).collect();
    let things = |c: &[Choice]| c.iter().map(|c| (c.offer.clone(), c.until)).collect::<Vec<_>>();
    assert_eq!(things(&alone), things(&many));
    assert!(many.iter().filter(|c| c.offer == "tar").all(|c| c.area == id("loft.high")));
    let lofts: BTreeSet<&RecordId> = many.iter().filter(|c| c.offer == "mend").map(|c| &c.area).collect();
    assert_eq!(lofts.len(), 10, "the areas share it");

    // One area that offers a thing under two names counts both.
    let (kinds, issues) = kinds_of(
        r#"[define(kind: "sf.ai.place", id: "net_loft", value: (offers: {
            "a": (activity: "knot", for: ["toil"]), "b": (activity: "knot", for: ["toil"], weight: 2.0), "c": (activity: "coil", for: ["toil"])}))]"#,
    );
    assert_eq!(issues, []);
    r.kinds = kinds;
    let coil = (0..400).filter(|a| pick(&r, *a).offer == "c").count();
    assert!((70..=130).contains(&coil), "a quarter, not a third or more: {coil} of 400");
}
