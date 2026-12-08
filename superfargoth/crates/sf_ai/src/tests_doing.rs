//! LF-3: a `Do` window from its edge to its end: the directive carries the choice, chooses again when it is over, rests
//! what failed, falls back to a stay, ends with the window, and comes back from a save. Made-up names only.

use sf_calendar::{Calendar, CalendarView};
use sf_ids::GameInstant;
use sf_records::RecordId;

use crate::schedule::resolve;
use crate::tests_place::{World, at, id, kinds_of, spot};
use crate::*;

const RECORDS: &str = r#"[
    define(kind: "sf.ai.place", id: "net_loft", value: (offers: {
        "mend": (activity: "mend", for: ["toil"], weight: 1000.0),
        "coil": (activity: "coil", for: ["toil"], group: "ropes"),
        "doze": (activity: "doze", for: ["lull"], stay_min: (10.0, 10.0), at_once: 1),
    })),
]"#;

/// `ai.slots.repick_s`, game seconds.
const REPICK_S: f32 = 30.0;
const ME: ActorKey = ActorKey(7);

struct Reef {
    kinds: PlaceKinds,
    areas: Areas,
    switches: GroupSwitches,
    crowd: Crowd,
    cal: CalendarView,
    sched: ResolvedSchedule,
    stack: DirectiveStack,
    cannot: Vec<(&'static str, No)>,
    way_min: u64,
}

fn seconds(t: GameInstant, s: u64) -> GameInstant {
    GameInstant(t.0 + s * 1000)
}

impl Reef {
    /// Toil 08:00 to 12:00, a lull to 13:00, both at the loft, for an actor that stands there at 08:00.
    fn new() -> Self {
        let (kinds, issues) = kinds_of(RECORDS);
        assert_eq!(issues, []);
        let mut areas = Areas::default();
        areas.insert(Area { id: id("loft"), kind: id("net_loft"), at: spot(2.0), reach_m: 2.0 });
        let cal = CalendarView::new(&Calendar::default()).unwrap();
        let window = |from, to, occasion: &str| WindowDef {
            days: None,
            from: DayMinute::hm(from, 0),
            to: DayMinute::hm(to, 0),
            place: PlaceRef::At(spot(0.0)),
            occasion: Some(occasion.to_owned()),
            act: WindowAct::Do { radius_m: 5.0, what: None },
        };
        let def = ScheduleDef { windows: vec![window(8, 12, "toil"), window(12, 13, "lull")] };
        let sched = resolve(id("day"), &def, &cal, |_| Some(spot(0.0))).unwrap().unwrap();
        let stack = DirectiveStack::new(ME, GameTime::from_instant(at(7, 0)));
        Self { kinds, areas, switches: GroupSwitches::default(), crowd: Crowd::default(), cal, sched, stack, cannot: Vec::new(), way_min: 0 }
    }

    fn edge(&mut self, now: GameInstant) -> Vec<DirectiveDone> {
        let mut ev = Vec::new();
        reconcile(&mut self.stack, Some(&self.sched), &self.cal, now, &ModernPolicy, &mut ev);
        ev
    }

    /// The walk to the place is over.
    fn arrive(&mut self, now: GameInstant) {
        let top = self.stack.top().unwrap();
        assert_eq!(top.spec.kind.name(), "go_to");
        let walk = top.id;
        self.stack.finish(walk, GameTime::from_instant(now), &ModernPolicy, &mut Vec::new());
    }

    fn step(&mut self, now: GameInstant) -> DoStep {
        self.step_with(now, None)
    }

    fn step_with(&mut self, now: GameInstant, report: Option<&DoReport>) -> DoStep {
        let here = Here { kinds: &self.kinds, areas: &self.areas, switches: &self.switches, cal: &self.cal };
        let mut world = World { kinds: &self.kinds, rank: 0, cannot: self.cannot.clone(), way_min: self.way_min };
        step_do(&mut self.stack, here, &mut self.crowd, &mut world, now, REPICK_S, report)
    }

    fn report(&mut self, now: GameInstant, failed: bool) -> DoStep {
        self.says(now, if failed { DoSays::Failed } else { DoSays::Done })
    }

    fn says(&mut self, now: GameInstant, says: DoSays) -> DoStep {
        let report = DoReport { directive: self.stack.serving().unwrap().id, activity: self.at().unwrap(), says };
        self.step_with(now, Some(&report))
    }

    fn at(&self) -> Option<RecordId> {
        doing_of(&self.stack).map(|d| d.activity.clone())
    }
}

/// What began, and what ended and why.
fn brief(s: &DoStep) -> (Option<&str>, Option<(&str, DoStop)>) {
    (s.began.as_ref().map(|d| d.activity.as_str()), s.ended.as_ref().map(|(d, why)| (d.activity.as_str(), *why)))
}

#[test]
fn a_window_chooses_once_the_actor_is_there_and_ends_with_it() {
    let mut r = Reef::new();
    let nothing = DoStep::default();
    assert_eq!(r.step(at(7, 0)), nothing, "no window");
    assert_eq!(r.edge(at(8, 0)), []);
    assert_eq!(r.stack.iter().map(|d| d.spec.kind.name()).collect::<Vec<_>>(), ["go_to", "do"]);
    assert_eq!(r.step(at(8, 0)), nothing, "on its way");
    r.arrive(at(8, 5));
    assert_eq!(brief(&r.step(at(8, 5))), (Some("mend"), None));
    let doing = doing_of(&r.stack).unwrap().clone();
    assert_eq!(doing, Doing { area: id("loft"), offer: "mend".into(), activity: id("mend"), since: at(8, 5), until: Some(at(12, 0)) });
    assert_eq!(r.crowd.others(ActorKey(1), &id("loft"), "mend", at(9, 0)), 1);
    // Nothing happens between, and an edge walked again changes nothing.
    assert_eq!(r.step(at(9, 0)), nothing);
    assert_eq!(r.edge(at(9, 0)), []);
    assert_eq!(doing_of(&r.stack), Some(&doing));
    assert!(format_directives(&r.stack).contains("do toil: mend (mend of loft) until"), "{}", format_directives(&r.stack));

    // The window's end ends the directive, and what it was at with it.
    let ends: Vec<DirectiveEnd> = r.edge(at(12, 0)).iter().map(|e| e.end).collect();
    assert_eq!(ends, [DirectiveEnd::Expired]);
    assert_eq!(r.at(), None);
    assert_eq!(r.step(at(12, 0)), nothing, "on its way to the next");
    assert_eq!(r.crowd, Crowd::default(), "and it left the room");
    r.arrive(at(12, 1));
    assert_eq!(brief(&r.step(at(12, 1))), (Some("doze"), None));
    r.edge(at(13, 0));
    assert!(r.stack.is_empty());
}

#[test]
fn done_leads_to_another_pick_and_a_failure_rests_first() {
    let mut r = Reef::new();
    r.edge(at(8, 0));
    r.arrive(at(8, 0));
    r.step(at(8, 0));
    // Done: at once the next pick, any of them.
    let s = r.report(at(9, 0), false);
    assert_eq!(brief(&s), (Some("mend"), Some(("mend", DoStop::Done))));
    // Failed: not the same before `repick_s`, whatever its weight.
    let failed_at = at(9, 10);
    assert_eq!(brief(&r.report(failed_at, true)), (Some("coil"), Some(("mend", DoStop::Failed))));
    assert_eq!(brief(&r.report(seconds(failed_at, 29), true)), (None, Some(("coil", DoStop::Failed))), "the other is still resting");
    assert_eq!(r.stack.serving().unwrap().spec.kind.stay_near(), Some((&spot(0.0), 5.0)), "a stay meanwhile");
    assert_eq!(r.step(seconds(failed_at, 58)), DoStep::default());
    let s = r.step(seconds(failed_at, 59));
    assert_eq!(brief(&s), (Some("mend"), None));
    // Done sooner than `repick_s`: there was nothing to do, so it rests as a failure does.
    assert_eq!(brief(&r.report(seconds(failed_at, 60), false)), (Some("coil"), Some(("mend", DoStop::Done))));
    // A report about something else says nothing.
    let stale = DoReport { directive: r.stack.serving().unwrap().id, activity: id("mend"), says: DoSays::Failed };
    assert_eq!(r.step_with(seconds(failed_at, 61), Some(&stale)), DoStep::default());
    assert_eq!(r.at(), Some(id("coil")));
}

#[test]
fn nothing_fitting_is_a_stay_that_looks_again() {
    let mut r = Reef::new();
    r.cannot = vec![("mend", No::NotPlayable), ("coil", No::NotFillable)];
    r.edge(at(8, 0));
    r.arrive(at(8, 0));
    assert_eq!(r.step(at(8, 0)), DoStep::default());
    let kind = r.stack.serving().unwrap().spec.kind.clone();
    assert_eq!((kind.name(), kind.stay_near()), ("do", Some((&spot(0.0), 5.0))));
    r.cannot.clear();
    assert_eq!(r.step(seconds(at(8, 0), 29)), DoStep::default(), "not every tick");
    assert_eq!(brief(&r.step(seconds(at(8, 0), 30))), (Some("mend"), None));
}

#[test]
fn a_stay_runs_out_and_a_group_switched_off_ends_it() {
    let mut r = Reef::new();
    r.edge(at(12, 0));
    r.arrive(at(12, 0));
    assert_eq!(brief(&r.step(at(12, 0))), (Some("doze"), None));
    assert_eq!(doing_of(&r.stack).unwrap().until, Some(at(12, 10)));
    // Its stay is over and the only thing there is the same again: it goes on, the body is not disturbed.
    assert_eq!(r.step(at(12, 10)), DoStep::default());
    let d = doing_of(&r.stack).unwrap();
    assert_eq!((d.since, d.until), (at(12, 0), Some(at(12, 20))));
    // Someone else came in the meantime: the room is theirs.
    r.crowd.join(ActorKey(1), &id("loft"), "doze", None);
    assert_eq!(brief(&r.step(at(12, 20))), (None, Some(("doze", DoStop::Stayed))));

    let mut r = Reef::new();
    r.cannot = vec![("mend", No::NotFillable)];
    r.edge(at(8, 0));
    r.arrive(at(8, 0));
    assert_eq!(brief(&r.step(at(8, 0))), (Some("coil"), None));
    r.cannot.clear();
    r.switches.set("ropes", false);
    assert_eq!(brief(&r.step(at(8, 1))), (Some("mend"), Some(("coil", DoStop::Closed))));
}

#[test]
fn a_stay_is_counted_from_when_the_body_is_in_place() {
    let mut r = Reef::new();
    r.way_min = 20;
    let until = |r: &Reef| doing_of(&r.stack).unwrap().until;
    r.edge(at(12, 0));
    r.arrive(at(12, 0));
    assert_eq!(brief(&r.step(at(12, 0))), (Some("doze"), None));
    assert_eq!(until(&r), Some(at(12, 30)), "the longest way, then its ten minutes");
    assert_eq!(r.step(at(12, 12)), DoStep::default(), "on its way, longer than it means to stay");
    assert_eq!(r.says(at(12, 12), DoSays::InPlace { at: at(12, 12) }), DoStep::default());
    assert_eq!((until(&r), doing_of(&r.stack).unwrap().since), (Some(at(12, 22)), at(12, 0)));
    assert_eq!(r.crowd, Crowd::of_stacks([&r.stack]), "the room is taken as long");
    // Saved on its way, or there: the same actor means to stay as long.
    let bytes = postcard::to_stdvec(&AiSave::from_stacks([&r.stack])).unwrap();
    let mut loaded = Reef::new();
    loaded.stack = postcard::from_bytes::<AiSave>(&bytes).unwrap().into_stacks().unwrap().remove(0);
    assert_eq!(loaded.says(at(12, 15), DoSays::InPlace { at: at(12, 15) }), DoStep::default());
    assert_eq!(until(&loaded), Some(at(12, 25)));
    // It goes on there without another way to it.
    assert_eq!(r.step(at(12, 22)), DoStep::default());
    assert_eq!(until(&r), Some(at(12, 32)));
    // The window's end comes first.
    assert_eq!(r.says(at(12, 55), DoSays::InPlace { at: at(12, 55) }), DoStep::default());
    assert_eq!(until(&r), Some(at(13, 0)));

    // One without a stay lasts to the window's end, however long the way.
    let mut r = Reef::new();
    r.way_min = 20;
    r.edge(at(8, 0));
    r.arrive(at(8, 0));
    r.step(at(8, 0));
    r.says(at(8, 10), DoSays::InPlace { at: at(8, 10) });
    assert_eq!(until(&r), Some(at(12, 0)));
}

#[test]
fn a_reaction_above_it_leaves_the_choice_for_after() {
    let mut r = Reef::new();
    r.edge(at(8, 0));
    r.arrive(at(8, 0));
    r.step(at(8, 0));
    let look = DirectiveSpec::new(DirectiveKind::Investigate(spot(30.0)), DirectiveSource::Reaction).limit(Limit::For { minutes: 5 });
    r.stack.push(look, GameTime::from_instant(at(8, 30)), &ModernPolicy, &mut Vec::new());
    assert_eq!(r.step(at(8, 31)), DoStep::default());
    assert_eq!(r.at(), Some(id("mend")));
    r.edge(at(8, 40));
    assert_eq!(r.step(at(8, 40)), DoStep::default());
    assert_eq!(r.stack.serving().unwrap().spec.kind.name(), "do");
}

#[test]
fn a_loaded_actor_goes_on_and_decides_the_same() {
    let mut live = Reef::new();
    live.edge(at(8, 0));
    live.arrive(at(8, 0));
    live.step(at(8, 0));
    live.report(at(9, 0), true);
    let bytes = postcard::to_stdvec(&AiSave::from_stacks([&live.stack])).unwrap();
    let mut loaded = Reef::new();
    loaded.stack = postcard::from_bytes::<AiSave>(&bytes).unwrap().into_stacks().unwrap().remove(0);
    loaded.crowd = Crowd::of_stacks([&loaded.stack]);
    assert_eq!((&loaded.stack, &loaded.crowd), (&live.stack, &live.crowd));
    // Before the game has named its areas, what it is at stands.
    let areas = std::mem::take(&mut loaded.areas);
    assert_eq!(loaded.step(seconds(at(9, 0), 1)), DoStep::default());
    loaded.areas = areas;
    for r in [&mut live, &mut loaded] {
        assert_eq!(brief(&r.report(seconds(at(9, 0), 10), false)), (None, Some(("coil", DoStop::Done))));
    }
    assert_eq!(live.step(at(9, 1)), loaded.step(at(9, 1)));
    assert_eq!(live.stack, loaded.stack);
    assert_eq!(live.at(), Some(id("mend")));
}

#[test]
fn out_of_view_it_is_its_stay_and_keeps_its_choice() {
    struct Nowhere;
    impl LogicalEnv for Nowhere {
        fn route(&self, _: ActorKey, _: &sf_world::Location, _: &sf_world::Location) -> Option<RouteRef> {
            None
        }
        fn point_on(&self, _: ActorKey, route: &RouteRef, _: f32) -> sf_world::Location {
            route.to.clone()
        }
        fn placement(&self, _: sf_world::PlacementId) -> Option<sf_world::Location> {
            None
        }
        fn actor_position(&self, _: ActorKey, _: GameInstant) -> Option<sf_world::Location> {
            None
        }
    }
    let mut r = Reef::new();
    r.edge(at(8, 0));
    r.arrive(at(8, 0));
    r.step(at(8, 0));
    let kind = &r.stack.serving().unwrap().spec.kind;
    let from = |x: f64| LogicalTransitions::new().transition(&TransitionInput { actor: ME, kind, pos: &spot(x), env: &Nowhere });
    assert_eq!(from(4.0), Transition::Activity(ActivityRef::Wait));
    assert_eq!(from(9.0), Transition::Travel { to: spot(0.0), arrive: Arrival::Activity(ActivityRef::Wait) });
    let before = r.stack.clone();
    let rules = Only(r.sched.clone());
    let env = ScheduledEnv { inner: &Nowhere, rules: &rules, cal: &r.cal };
    assert_eq!(env.next_window_edge(ME, at(8, 0)), Some(at(12, 0)));
    env.on_window_edge(ME, GameTime::from_instant(at(10, 0)), &spot(0.0), &mut r.stack, &ModernPolicy, &mut Vec::new());
    assert_eq!(doing_of(&r.stack), doing_of(&before));
    env.on_window_edge(ME, GameTime::from_instant(at(12, 0)), &spot(0.0), &mut r.stack, &ModernPolicy, &mut Vec::new());
    assert_eq!(doing_of(&r.stack), None, "the window's end is the same out of view");
}

struct Only(ResolvedSchedule);

impl ScheduleRules for Only {
    fn schedule_of(&self, _: ActorKey) -> Option<&ResolvedSchedule> {
        Some(&self.0)
    }
}
