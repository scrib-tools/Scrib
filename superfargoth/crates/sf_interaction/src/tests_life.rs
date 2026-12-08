//! LF-1: activity model 2 (`docs/roadmaps/life.md` section 3), with made-up names only.

use std::collections::{BTreeMap, BTreeSet};

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_rpg::rules::FactValue;

use crate::data::{DataIssue, Vocabulary, register_kinds};
use crate::life::{Find, StandSpot};
use crate::life::{
    Bound, Cause, Effect, Fired, Job, JobEvent, JobId, Leave, LifeTable, Need, Out, Props, Report, Runner, Seen, Thing,
    WantBase, WantRider, Wanted, Why,
};
use crate::object_use::ObjectUseTable;
use crate::performer::{Channels, Strength};

const RECORDS: &str = r#"
    define(kind: "sf.interact.prop_class", id: "gourd", value: (keypoints: { "neck": "centre" })),
    define(kind: "sf.interact.prop_class", id: "pipe", value: (keypoints: { "stem": "centre" })),
    define(kind: "sf.interact.prop_class", id: "loom", value: (keypoints: { "bar": "centre" })),
    define(kind: "sf.interact.use", id: "gourd.sniff", value: (grips: { "main": (at: "neck") }, clips: "use.sniff.gourd")),
    define(kind: "sf.interact.use", id: "gourd.sip", value: (
        grips: { "main": (at: "neck") }, clips: "use.sip.gourd",
        channels: [hand_r, mouth], held: true, length_s: 2.0,
        marks: { "swallow": (at_s: 1.0, safe: true) },
        effects: [add(at: "swallow", quantity: "portion", by: -1.0), host(at: "swallow", name: "slurp")],
        parts: (loop: [(clip: "sip.calm"), (clip: "sip.greedy", when: ["self.thirst > 5"], weight: 3.0)], exit: [(clip: "sip.wipe")]),
    )),
    define(kind: "sf.interact.use", id: "pipe.puff", value: (
        hands: left, grips: { "main": (at: "stem") }, clips: "use.puff.pipe",
        channels: [hand_l, mouth], held: true,
        marks: { "draw": (at_s: 0.5, safe: true) },
        effects: [add(at: "draw", quantity: "tobacco", by: -1.0)],
    )),
    define(kind: "sf.interact.use", id: "pipe.tap", value: (hands: left, grips: { "main": (at: "stem") }, clips: "use.tap.pipe")),
    define(kind: "sf.interact.use", id: "pipe.twirl", value: (hands: left, grips: { "main": (at: "stem") }, clips: "use.twirl.pipe")),
    define(kind: "sf.interact.use", id: "loom.weave", value: (
        hands: both, grips: { "left": (at: "bar"), "right": (at: "bar") }, clips: "use.weave.loom",
        marks: { "beat": (at_s: 1.0) },
        effects: [add(at: "beat", quantity: "woven", by: 1.0), add(at: "beat", quantity: "tangle", by: 1.0)],
        on_leave: "loom.tidy",
    )),
    define(kind: "sf.interact.use", id: "loom.snag", value: (hands: both, grips: { "left": (at: "bar"), "right": (at: "bar") }, clips: "use.snag.loom")),
    define(kind: "sf.interact.use", id: "loom.tidy", value: (
        hands: both, grips: { "left": (at: "bar"), "right": (at: "bar") }, clips: "use.tidy.loom",
        marks: { "done": (at_s: 0.5) }, effects: [set(at: "done", quantity: "tangle", to: 0.0)],
    )),
    define(kind: "sf.interact.clip_family", id: "perch", value: (base: (at: slot, parts: (
        loop: [(clip: "perch.idle")], enter: [(clip: "perch.in")], exit: [(clip: "perch.out")], fast_exit: [(clip: "perch.jump")],
    )))),
    define(kind: "sf.interact.clip_family", id: "stroll", value: (base: (at: moving, parts: (loop: [(clip: "stroll.loop")])))),
    define(kind: "sf.interact.clip_family", id: "post", value: (base: (at: spot, parts: (loop: [(clip: "post.idle")])))),
    define(kind: "sf.interact.activity", id: "drain", value: (
        roles: { "cup": own(any: ["gourd"]) }, start: { "cup": { "portion": 3.0 } },
        goal: ["prop.cup.portion <= 0"], moves: [(use: "sip", role: "cup")],
    )),
    define(kind: "sf.interact.activity", id: "smoke", value: (
        roles: { "pipe": own(any: ["pipe"]) }, start: { "pipe": { "tobacco": 20.0 } }, moves: [(use: "puff", role: "pipe")],
    )),
    define(kind: "sf.interact.activity", id: "sniff", value: (roles: { "cup": own(any: ["gourd"]) }, moves: [(use: "sniff", role: "cup")])),
    define(kind: "sf.interact.activity", id: "fiddle", value: (
        roles: { "pipe": own(any: ["pipe"]) },
        moves: [(use: "tap", role: "pipe"), (use: "twirl", role: "pipe", weight: 2.0), (rest: (0.1, 0.3))],
    )),
    define(kind: "sf.interact.activity", id: "weave", value: (
        roles: { "frame": prop(any: ["loom"], near: "frame", within_m: 1.0) },
        goal: ["prop.frame.woven >= 2"],
        moves: [(use: "weave", role: "frame"), (use: "snag", role: "frame", weight: 50.0)],
    )),
    define(kind: "sf.interact.activity", id: "await", value: (
        bases: ["perch"], goal: ["other.near = 0 or place.closing = 1"], moves: [(rest: (1.0, 2.0))],
    )),
"#;

fn compile(text: &str) -> (LifeTable, Vec<DataIssue>, Vec<sf_records::FileError>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let outcome = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
    let (uses, issues) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    assert!(issues.is_empty(), "{issues:?}");
    let (table, issues) = LifeTable::from_db(&db, &uses);
    (table, issues, outcome.errors)
}

fn lib() -> LifeTable {
    let (table, issues, errors) = compile(&format!("[{RECORDS}]"));
    assert!(errors.is_empty() && issues.is_empty(), "{errors:?} {issues:?}");
    table
}

fn own(id: u64, class: &str) -> Bound {
    Bound { thing: Thing(id), class: RecordId::new(class) }
}

fn rider(activity: &str, need: Need, roles: &[(&str, Bound)]) -> WantRider {
    WantRider { activity: RecordId::new(activity), need, roles: roles.iter().map(|(n, b)| ((*n).to_owned(), b.clone())).collect() }
}

fn wanted(base: Option<(&str, Option<Bound>)>, riders: Vec<WantRider>) -> Wanted {
    Wanted { base: base.map(|(b, slot)| WantBase { base: RecordId::new(b), slot }), riders, leave: Leave::Polite }
}

const GOURD: u64 = 1;
const PIPE: u64 = 2;
const LOOM: u64 = 3;

fn drain(base: Option<&str>) -> Wanted {
    wanted(base.map(|b| (b, None)), vec![rider("drain", Need::Must, &[("cup", own(GOURD, "gourd"))])])
}

/// A host that takes 2 ticks for a job, 4 for a move (its marks at 2), and keeps what is in the hands.
#[derive(Default)]
struct Sim {
    now: u64,
    running: Vec<(JobId, Job, u32)>,
    events: Vec<(JobId, JobEvent)>,
    held: BTreeSet<u64>,
    log: Vec<Job>,
    fired: Vec<Fired>,
    facts: BTreeMap<String, FactValue>,
    fail: Vec<&'static str>,
    most_plays: usize,
}

impl Sim {
    fn tick(&mut self, runner: &mut Runner, lib: &LifeTable, wanted: &Wanted, props: &mut Props, cut: Option<(Strength, Channels)>) -> Out {
        let events = std::mem::take(&mut self.events);
        let facts = &self.facts;
        let seen = Seen { now_ms: self.now, events: &events, cut };
        let out = runner.tick(lib, wanted, &seen, props, &mut |k| facts.get(lib.facts.text(k)).cloned().unwrap_or_default());
        self.running.retain(|(id, _, _)| !out.stops.contains(id));
        for (id, job) in &out.jobs {
            self.log.push(job.clone());
            match job {
                Job::Abort { .. } => {
                    self.running.clear();
                    self.held.clear();
                }
                Job::Drop { thing } => {
                    self.held.remove(&thing.thing.0);
                }
                _ => self.running.push((*id, job.clone(), 0)),
            }
        }
        self.fired.extend(out.fired.iter().cloned());
        self.most_plays = self.most_plays.max(self.running.iter().filter(|(_, j, _)| matches!(j, Job::Play { .. })).count());
        let mut done = Vec::new();
        for (id, job, age) in &mut self.running {
            *age += 1;
            let event = match job {
                Job::Play { use_id, .. } => {
                    if *age == 2 {
                        self.events.extend(lib.moves[use_id].marks.iter().map(|m| (*id, JobEvent::Mark(m.name.clone()))));
                    }
                    (*age == 4).then(|| {
                        if self.fail.contains(&use_id.as_str()) { JobEvent::Failed("snagged".into()) } else { JobEvent::Done }
                    })
                }
                Job::Take { thing, .. } if *age == 2 => {
                    self.held.insert(thing.thing.0);
                    Some(JobEvent::Done)
                }
                Job::Return { thing, .. } if *age == 2 => {
                    self.held.remove(&thing.thing.0);
                    Some(JobEvent::Done)
                }
                _ => (*age == 2).then_some(JobEvent::Done),
            };
            if let Some(event) = event {
                self.events.push((*id, event));
                done.push(*id);
            }
        }
        self.running.retain(|(id, _, _)| !done.contains(id));
        self.now += 100;
        out
    }

    fn plays(&self) -> Vec<&str> {
        self.log.iter().filter_map(|j| if let Job::Play { use_id, .. } = j { Some(use_id.as_str()) } else { None }).collect()
    }

    fn adds(&self, quantity: &str) -> usize {
        self.fired.iter().filter(|f| matches!(&f.effect, Effect::Add { quantity: q, .. } if q == quantity)).count()
    }
}

fn report(out: &Out, activity: &str) -> Option<Report> {
    out.riders.iter().find(|(id, _)| id.as_str() == activity).map(|(_, r)| r.clone())
}

fn over(r: Option<&Report>) -> bool {
    matches!(r, Some(Report::Done | Report::Failed(_) | Report::Unwound))
}

/// Ticks until `activity` ends (or `max` ticks), the last output.
fn run(sim: &mut Sim, runner: &mut Runner, lib: &LifeTable, wanted: &Wanted, props: &mut Props, activity: &str, max: u32) -> Out {
    let mut out = Out::default();
    for _ in 0..max {
        out = sim.tick(runner, lib, wanted, props, None);
        if over(report(&out, activity).as_ref()) {
            break;
        }
    }
    out
}

#[test]
fn a_goal_read_off_a_thing_ends_the_rider() {
    let lib = lib();
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    let want = drain(Some("post"));
    let out = run(&mut sim, &mut runner, &lib, &want, &mut props, "drain", 200);
    assert_eq!(report(&out, "drain"), Some(Report::Done));
    assert_eq!(out.base, Some(Report::Running), "a rider that is done does not leave the base");
    assert_eq!(props.get(Thing(GOURD), "portion"), Some(0.0));
    assert_eq!(sim.adds("portion"), 3);
    let slurps = sim.fired.iter().filter(|f| matches!(&f.effect, Effect::Host { name, .. } if name == "slurp")).count();
    assert_eq!(slurps, 3, "a host effect is carried through");
    assert!(sim.fired.iter().all(|f| f.cause == Cause::Mark));
    assert_eq!(sim.plays(), ["gourd.sip"; 3]);
    let kinds: Vec<&str> = sim.log.iter().map(|j| match j {
        Job::Enter { .. } => "enter",
        Job::Take { own: true, .. } => "draw",
        Job::Play { .. } => "play",
        Job::Return { own: true, .. } => "stow",
        _ => "other",
    }).collect();
    assert_eq!(kinds, ["enter", "draw", "play", "play", "play", "stow"]);
    for job in &sim.log {
        if let Job::Play { hold, exit, .. } = job {
            assert_eq!((hold.as_str(), exit.as_deref()), ("sip.calm", Some("sip.wipe")), "self.thirst is missing: the calm sip");
        }
    }
    assert!(sim.held.is_empty());
}

#[test]
fn a_parts_alternative_follows_its_criteria() {
    let lib = lib();
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    sim.facts.insert("self.thirst".into(), FactValue::Int(9));
    run(&mut sim, &mut runner, &lib, &drain(None), &mut props, "drain", 200);
    let holds: BTreeSet<&str> = sim.log.iter().filter_map(|j| if let Job::Play { hold, .. } = j { Some(hold.as_str()) } else { None }).collect();
    assert!(holds.contains("sip.greedy"), "{holds:?}");
}

/// The uninterrupted run, in ticks.
fn ticks_to_drain(lib: &LifeTable) -> u32 {
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    let want = drain(Some("post"));
    for t in 1..400 {
        if report(&sim.tick(&mut runner, lib, &want, &mut props, None), "drain") == Some(Report::Done) {
            return t;
        }
    }
    panic!("never done");
}

#[test]
fn a_goal_cut_by_every_strength_at_every_tick_continues_in_a_new_run() {
    let lib = lib();
    let want = drain(Some("post"));
    let all = Channels::POSE.and(Channels::HANDS).and(Channels::MOUTH);
    let n = ticks_to_drain(&lib);
    for strength in [Strength::Borrow, Strength::Displace, Strength::Abort] {
        let (mut restarts, mut paused) = (0, 0);
        for k in 0..n {
            let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
            let mut runs = 1;
            let mut done = false;
            for t in 0..600 {
                let cut = match strength {
                    Strength::Borrow => (k..k + 5).contains(&t).then_some((strength, all)),
                    _ => (t == k).then_some((strength, all)),
                };
                let out = sim.tick(&mut runner, &lib, &want, &mut props, cut);
                match report(&out, "drain") {
                    Some(Report::Done) => {
                        done = true;
                        break;
                    }
                    Some(Report::Unwound) => {
                        // Let the way out finish (the base left), then the brain wants it again: a new run reads the gourd.
                        for _ in 0..40 {
                            if sim.running.is_empty() {
                                break;
                            }
                            sim.tick(&mut runner, &lib, &want, &mut props, None);
                        }
                        assert!(sim.running.is_empty(), "{strength:?} at {k}: the way out never ends");
                        sim.events.clear();
                        runner = Runner::new(7, 30.0);
                        runs += 1;
                    }
                    Some(Report::Failed(why)) => panic!("{strength:?} at {k}: failed {why:?}"),
                    Some(Report::Paused(_)) => paused += 1,
                    _ => {}
                }
            }
            assert!(done, "{strength:?} at {k}: never done");
            assert_eq!(props.get(Thing(GOURD), "portion"), Some(0.0), "{strength:?} at {k}");
            assert_eq!(sim.adds("portion"), 3, "{strength:?} at {k}: each swallow once");
            assert!(runs <= 2, "{strength:?} at {k}: {runs} runs");
            if strength == Strength::Borrow {
                assert_eq!(runs, 1, "a borrow never ends the run");
            }
            assert!(sim.held.is_empty(), "{strength:?} at {k}: hands empty at the end");
            restarts += runs - 1;
        }
        match strength {
            Strength::Borrow => assert!(paused > 0, "a borrow pauses"),
            _ => assert!(restarts > n / 2, "{strength:?}: {restarts} of {n} cuts needed a new run"),
        }
    }
}

#[test]
fn riders_on_one_channel_take_turns() {
    let lib = lib();
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    let want = wanted(
        Some(("post", None)),
        vec![rider("drain", Need::Must, &[("cup", own(GOURD, "gourd"))]), rider("smoke", Need::Must, &[("pipe", own(PIPE, "pipe"))])],
    );
    for _ in 0..80 {
        sim.tick(&mut runner, &lib, &want, &mut props, None);
    }
    assert_eq!(sim.most_plays, 1, "both moves need the mouth: never at once");
    let plays = sim.plays();
    assert_eq!(&plays[..6], ["gourd.sip", "pipe.puff", "gourd.sip", "pipe.puff", "gourd.sip", "pipe.puff"], "{plays:?}");
    assert!(plays[6..].iter().all(|p| *p == "pipe.puff"), "the gourd is empty: the pipe alone");
}

#[test]
fn a_may_rider_whose_channels_do_not_fit_is_dropped() {
    let lib = lib();
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    let want = wanted(
        None,
        vec![rider("drain", Need::Must, &[("cup", own(GOURD, "gourd"))]), rider("sniff", Need::May, &[("cup", own(9, "gourd"))])],
    );
    let out = sim.tick(&mut runner, &lib, &want, &mut props, None);
    assert_eq!(report(&out, "sniff"), Some(Report::Failed(Why::Channels)), "a sniff takes the right hand the sip needs");
    assert_eq!(report(&out, "drain"), Some(Report::Running));
    let out = run(&mut sim, &mut runner, &lib, &want, &mut props, "drain", 200);
    assert_eq!(report(&out, "drain"), Some(Report::Done));
    assert!(!sim.plays().contains(&"gourd.sniff"));
}

#[test]
fn a_failed_move_is_left_out_and_the_activity_goes_on() {
    let lib = lib();
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    sim.fail.push("loom.snag");
    let want = wanted(Some(("post", None)), vec![rider("weave", Need::Must, &[("frame", own(LOOM, "loom"))])]);
    let out = run(&mut sim, &mut runner, &lib, &want, &mut props, "weave", 300);
    assert_eq!(report(&out, "weave"), Some(Report::Done));
    let plays = sim.plays();
    assert_eq!(plays.iter().filter(|p| **p == "loom.snag").count(), 1, "{plays:?}");
    assert_eq!(props.get(Thing(LOOM), "woven"), Some(2.0));
    assert_eq!(&plays[plays.len() - 2..], ["loom.tidy", "loom.tidy"], "the undos, newest first");
    assert_eq!(props.get(Thing(LOOM), "tangle"), Some(0.0), "a set effect");
    assert!(sim.fired.iter().any(|f| matches!(f.effect, Effect::Set { .. })));
    assert!(!sim.log.iter().any(|j| matches!(j, Job::Take { .. })), "a move without `held` plays on the thing where it is");
}

#[test]
fn a_rider_whose_uses_all_failed_fails_though_it_could_rest() {
    let lib = lib();
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    sim.fail.extend(["pipe.tap", "pipe.twirl"]);
    let want = wanted(None, vec![rider("fiddle", Need::Must, &[("pipe", own(PIPE, "pipe"))])]);
    let out = run(&mut sim, &mut runner, &lib, &want, &mut props, "fiddle", 300);
    assert_eq!(report(&out, "fiddle"), Some(Report::Failed(Why::NoMove)), "its goal could never come by resting");
    let ponder = wanted(Some(("perch", None)), vec![rider("await", Need::Must, &[])]);
    let (mut sim, mut runner) = (Sim::default(), Runner::new(7, 30.0));
    let out = run(&mut sim, &mut runner, &lib, &ponder, &mut props, "await", 40);
    assert_eq!(report(&out, "await"), Some(Report::Running), "an activity of rests alone goes on");
}

#[test]
fn own_things_are_drawn_and_stowed_and_keep_their_state() {
    let lib = lib();
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    let want = drain(None);
    while sim.adds("portion") < 1 {
        sim.tick(&mut runner, &lib, &want, &mut props, None);
    }
    // The brain withdraws it after the first swallow: the gourd is stowed, its state stays on it.
    let gone = wanted(None, Vec::new());
    for _ in 0..10 {
        sim.tick(&mut runner, &lib, &gone, &mut props, None);
    }
    assert!(sim.held.is_empty());
    assert!(sim.log.iter().any(|j| matches!(j, Job::Return { own: true, .. })));
    assert_eq!(props.get(Thing(GOURD), "portion"), Some(2.0));
    let out = run(&mut sim, &mut runner, &lib, &want, &mut props, "drain", 200);
    assert_eq!(report(&out, "drain"), Some(Report::Done));
    assert_eq!(sim.adds("portion"), 3, "two more, not three: the start value is not given again");
}

#[test]
fn a_rider_runs_over_a_moving_base() {
    let lib = lib();
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    let out = run(&mut sim, &mut runner, &lib, &drain(Some("stroll")), &mut props, "drain", 200);
    assert_eq!(report(&out, "drain"), Some(Report::Done));
    assert_eq!(out.base, Some(Report::Running), "still walking");
    assert!(matches!(&sim.log[0], Job::Enter { base, slot: None, hold, .. } if base.as_str() == "stroll" && hold == "stroll.loop"));
}

#[test]
fn a_goal_can_be_the_partners_or_the_places_state() {
    let lib = lib();
    for fact in ["other.near", "place.closing"] {
        let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
        sim.facts.insert("other.near".into(), FactValue::Int(1));
        let bench = own(50, "bench");
        let want = wanted(Some(("perch", Some(bench.clone()))), vec![rider("await", Need::Must, &[])]);
        let first = sim.tick(&mut runner, &lib, &want, &mut props, None);
        assert_eq!(report(&first, "await"), Some(Report::Seeking), "not seated yet");
        assert!(matches!(&first.jobs[0].1, Job::Enter { slot: Some(s), enter: Some(e), .. } if *s == bench && e == "perch.in"));
        for t in 0..30 {
            let out = sim.tick(&mut runner, &lib, &want, &mut props, None);
            if t > 3 {
                assert_eq!(report(&out, "await"), Some(Report::Running));
            }
        }
        sim.facts.insert(fact.into(), if fact == "other.near" { FactValue::Int(0) } else { FactValue::Int(1) });
        let out = sim.tick(&mut runner, &lib, &want, &mut props, None);
        assert_eq!(report(&out, "await"), Some(Report::Done), "{fact}");
    }
    // It rides on perches only.
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(7, 30.0), Props::default());
    let want = wanted(Some(("post", None)), vec![rider("await", Need::Must, &[])]);
    let out = sim.tick(&mut runner, &lib, &want, &mut props, None);
    assert_eq!(report(&out, "await"), Some(Report::Failed(Why::Base)));
}

#[test]
fn choices_are_the_actors_own_and_replay_the_same() {
    let lib = lib();
    let picks = |seed: u64| {
        let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(seed, 30.0), Props::default());
        let want = wanted(None, vec![rider("fiddle", Need::Must, &[("pipe", own(PIPE, "pipe"))])]);
        for _ in 0..300 {
            sim.tick(&mut runner, &lib, &want, &mut props, None);
        }
        sim.plays().into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let (a, b) = (picks(1), picks(2));
    assert!(a.len() > 20, "{a:?}");
    assert_eq!(a, picks(1), "a replay is the same");
    assert_ne!(a, b, "two actors differ");
    assert!(a.iter().any(|p| p == "pipe.tap") && a.iter().any(|p| p == "pipe.twirl"));
}

#[test]
fn a_word_the_form_does_not_know_is_refused_with_its_line() {
    let text = format!("[{RECORDS}\n    define(kind: \"sf.interact.activity\", id: \"bad\", value: (\n        moves: [(use: \"sip\", role: \"cup\", wieght: 2.0)],\n    )),\n]");
    let line = u32::try_from(text.lines().position(|l| l.contains("wieght")).unwrap() + 1).unwrap();
    let (table, _, errors) = compile(&text);
    assert!(errors.iter().any(|e| e.line == line && e.message.contains("wieght")), "line {line}: {errors:?}");
    assert!(!table.activities.contains_key(&RecordId::new("bad")));

    let text = format!("[{RECORDS}\n    define(kind: \"sf.interact.use\", id: \"pipe.knock\", value: (hands: left, grips: {{ \"main\": (at: \"stem\") }},\n        parts: (loop: [(clp: \"knock\")]))),\n]");
    let line = u32::try_from(text.lines().position(|l| l.contains("clp")).unwrap() + 1).unwrap();
    let (_, _, errors) = compile(&text);
    assert!(errors.iter().any(|e| e.line == line && e.message.contains("clp")), "line {line}: {errors:?}");

    // A fact key nobody answers, and a quantity no role has: issues, the record skipped.
    let text = format!(
        "[{RECORDS} define(kind: \"sf.interact.activity\", id: \"typo\", value: (roles: {{ \"cup\": own(any: [\"gourd\"]) }}, \
         goal: [\"prop.cup.portoin <= 0\"], moves: [(use: \"sip\", role: \"cup\", when: [\"wrld.hour > 3\"])]))]"
    );
    let (table, issues, errors) = compile(&text);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(!table.activities.contains_key(&RecordId::new("typo")));
    let fields: Vec<&str> = issues.iter().map(|i| i.field.as_str()).collect();
    assert_eq!(fields, ["moves[0].when[0]", "goal"], "{issues:?}");
}

#[test]
fn an_existing_use_is_a_move_unchanged() {
    let lib = lib();
    let sniff = &lib.moves[&RecordId::new("gourd.sniff")];
    assert_eq!(sniff.channels, Channels::HAND_R, "the hand it grips with");
    assert_eq!(sniff.parts.loop_.len(), 1);
    assert_eq!(sniff.parts.loop_[0].clip, "use.sniff.gourd", "its clips are the loop");
    assert!(!sniff.held && sniff.marks.is_empty() && sniff.effects.is_empty() && sniff.undo.is_none());
    let weave = &lib.moves[&RecordId::new("loom.weave")];
    assert_eq!(weave.undo, Some(RecordId::new("loom.tidy")), "on_leave is the undo");
    assert_eq!(weave.channels, Channels::HANDS);
}

/// A base's fields and parts under made-up names: what the body is in is the record, and a host picks among the
/// alternatives it has a clip for, `{slot}` read as the slot's own clip family.
#[test]
fn a_base_record_says_what_the_body_is_in() {
    let (table, issues, errors) = compile(
        r#"[define(kind: "sf.interact.clip_family", id: "perch", value: (base: (at: slot, sleeps: true, hips_on_top: true,
            parts: (loop: [(clip: "{slot}.doze"), (clip: "perch.wobble", weight: 9.0)], enter: [(clip: "{slot}")]))))]"#,
    );
    assert!(issues.is_empty() && errors.is_empty(), "{issues:?} {errors:?}");
    let base = &table.bases[&RecordId::new("perch")];
    assert!(base.sleeps && base.hips_on_top);
    let mut missing = |_| FactValue::Missing;
    // The body has only the slot's own clip: the heavier alternative is not playable, so it is never picked.
    let mut has = |clip: &str| crate::life::slot_clip(clip, "perch.branch") == "perch.branch.doze";
    for roll in [0.0, 0.5, 0.99] {
        let got = base.parts.pick_where(crate::life::Part::Loop, &mut missing, roll, &mut has).map(|c| crate::life::slot_clip(c, "perch.branch"));
        assert_eq!(got.as_deref(), Some("perch.branch.doze"), "roll {roll}");
    }
    assert_eq!(base.parts.pick(crate::life::Part::Loop, &mut missing, 0.99), Some("perch.wobble"), "unfiltered, by weight");
    assert_eq!(base.parts.pick_where(crate::life::Part::Exit, &mut missing, 0.0, &mut |_| true), None, "no exit part");
}

/// A base that settles, under made-up names: its ways in and out are uses of the slot's own object by name, picked among
/// those the host can run; a way out with no way in is refused.
#[test]
fn a_base_settles_in_and_out_by_uses_of_its_object() {
    let (table, issues, errors) = compile(
        r#"[define(kind: "sf.interact.clip_family", id: "roost", value: (base: (at: slot, parts: (loop: [(clip: "{slot}")]),
            settle_in: [(use: "hunker"), (use: "fluff", weight: 9.0)], settle_out: [(use: "unhunker")])))]"#,
    );
    assert!(issues.is_empty() && errors.is_empty(), "{issues:?} {errors:?}");
    let base = &table.bases[&RecordId::new("roost")];
    assert!(base.settles());
    let mut missing = |_| FactValue::Missing;
    let way_in = |roll, usable: &mut dyn FnMut(&str) -> bool| base.settle(crate::life::Settle::In, &mut |_| FactValue::Missing, roll, usable).map(str::to_owned);
    assert_eq!(way_in(0.99, &mut |_| true).as_deref(), Some("fluff"), "by weight");
    assert_eq!(way_in(0.99, &mut |u| u == "hunker").as_deref(), Some("hunker"), "only what the object has");
    assert_eq!(way_in(0.5, &mut |_| false), None, "nothing to run: no settle");
    assert_eq!(base.settle(crate::life::Settle::Out, &mut missing, 0.0, &mut |_| true), Some("unhunker"));
    let (table, issues, _) = compile(
        r#"[define(kind: "sf.interact.clip_family", id: "roost", value: (base: (at: slot, parts: (loop: [(clip: "{slot}")]),
            settle_out: [(use: "unhunker")])))]"#,
    );
    assert!(!table.bases.contains_key(&RecordId::new("roost")) && issues.iter().any(|i| i.field == "base.settle_out"), "{issues:?}");
}

/// A base on the body's own feet needs no parts; an activity says where it stands; a base in a slot still needs a loop.
#[test]
fn a_spot_is_before_a_role_and_its_base_needs_no_parts() {
    let activity = |id: &str, bases: &str, spot: &str| {
        format!(
            r#"define(kind: "sf.interact.activity", id: "{id}", value: (bases: ["{bases}"], spot: ({spot}),
                roles: {{ "frame": prop(any: ["loom"], within_m: 3.0), "nook": slot(all: ["nook"]), "cup": own(any: ["gourd"]) }},
                moves: [(rest: (1.0, 2.0))])),"#
        )
    };
    let base = |id: &str, at: &str| format!(r#"define(kind: "sf.interact.clip_family", id: "{id}", value: (base: (at: {at}))),"#);
    let texts = [
        base("loiter", "spot"),
        base("dais", "slot"),
        activity("ok", "loiter", r#"before: "frame", off_m: 0.6"#),
        activity("ok_reach", "loiter", r#"before: "frame""#),
        activity("no_role", "loiter", r#"before: "nobody", off_m: 0.6"#),
        activity("own", "loiter", r#"before: "cup", off_m: 0.6"#),
        activity("slot_reach", "loiter", r#"before: "nook""#),
        activity("no_distance", "loiter", r#"before: "frame", off_m: 0.0"#),
        activity("sits", "perch", r#"before: "frame", off_m: 0.6"#),
    ];
    let (table, issues, errors) = compile(&format!("[{RECORDS}{}]", texts.concat()));
    assert!(errors.is_empty(), "{errors:?}");
    let ok = &table.activities[&RecordId::new("ok")];
    let frame = ok.roles.iter().position(|r| r.name == "frame").unwrap();
    assert_eq!(ok.spot, Some(StandSpot::Before { role: frame, off_m: Some(0.6) }));
    assert_eq!(ok.roles[frame].find, Find::Near { role: None, within_m: 3.0 }, "near the actor");
    assert_eq!(table.activities[&RecordId::new("ok_reach")].spot, Some(StandSpot::Before { role: frame, off_m: None }));
    let bad: Vec<(&str, &str)> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str())).collect();
    let want = [("dais", "base.parts.loop"), ("no_role", "spot.before"), ("own", "spot.before"), ("slot_reach", "spot.off_m"), ("no_distance", "spot.off_m"), ("sits", "spot")];
    assert_eq!(bad, want, "{issues:?}");

    // The runner brings the body to it and the rider runs over it, as over any base.
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(1, 10.0), Props::default());
    let bound = [("frame", own(LOOM, "loom")), ("nook", own(9, "nook")), ("cup", own(GOURD, "gourd"))];
    let w = wanted(Some(("loiter", None)), vec![rider("ok", Need::Must, &bound)]);
    let out = (0..8).map(|_| sim.tick(&mut runner, &table, &w, &mut props, None)).last().unwrap();
    assert_eq!(out.base, Some(Report::Running));
    assert!(matches!(sim.log.as_slice(), [Job::Enter { hold, .. }] if hold.is_empty()), "{:?}", sim.log);
}

/// Clips over a base at a spot, before a landmark or a few steps off: what the records say, and what is refused.
#[test]
fn a_play_is_made_standing_and_a_landmark_only_says_where() {
    let activity = |id: &str, value: &str| format!(r#"define(kind: "sf.interact.activity", id: "{id}", value: ({value})),"#);
    let well = r#"roles: {"well": landmark(is: "well", within_m: 9.0)}"#;
    let texts = [
        r#"define(kind: "sf.interact.clip_family", id: "loiter", value: (base: (at: spot))),"#.to_owned(),
        activity("peer", &format!(r#"bases: ["loiter"], spot: (before: "well", off_m: 1.0), {well}, moves: [(play: "t.peer", length_s: 4.0), (play: "t.hum", channels: [mouth])]"#)),
        activity("stroll_off", r#"bases: ["loiter"], spot: (away_m: (2.0, 5.0)), moves: [(play: "t.hum")]"#),
        activity("seated", r#"bases: ["perch"], moves: [(play: "t.hum")]"#),
        activity("based_on_none", r#"moves: [(play: "t.hum")]"#),
        activity("two", r#"bases: ["loiter"], moves: [(play: "t.hum", rest: (1.0, 2.0))]"#),
        activity("rest_moves", r#"bases: ["loiter"], moves: [(rest: (1.0, 2.0), length_s: 2.0)]"#),
        activity("both", &format!(r#"bases: ["loiter"], spot: (before: "well", off_m: 1.0, away_m: (2.0, 5.0)), {well}, moves: [(play: "t.hum")]"#)),
        activity("too_near", &format!(r#"bases: ["loiter"], spot: (before: "well"), {well}, moves: [(play: "t.hum")]"#)),
        activity("drawn", &format!(r#"bases: ["loiter"], {well}, moves: [(use: "draw", role: "well")]"#)),
        activity("backwards", r#"bases: ["loiter"], spot: (away_m: (5.0, 2.0)), moves: [(play: "t.hum")]"#),
    ];
    let (table, issues, errors) = compile(&format!("[{RECORDS}{}]", texts.concat()));
    assert!(errors.is_empty(), "{errors:?}");
    let bad: Vec<(&str, &str)> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str())).collect();
    let want = [
        ("seated", "moves[0]"), ("based_on_none", "moves[0]"), ("two", "moves[0]"), ("rest_moves", "moves[0]"), ("both", "spot"),
        ("too_near", "spot.off_m"), ("drawn", "moves[0]"), ("backwards", "spot.away_m"),
    ];
    assert_eq!(bad, want, "{issues:?}");
    let peer = &table.activities[&RecordId::new("peer")];
    assert_eq!(peer.spot, Some(StandSpot::Before { role: 0, off_m: Some(1.0) }));
    assert_eq!(peer.roles[0].find, Find::Landmark { is: "well".into(), within_m: 9.0 });
    assert_eq!(table.activities[&RecordId::new("stroll_off")].spot, Some(StandSpot::Away([2.0, 5.0])));

    // Over the base that holds the pose for itself, in turns (never one twice), with what each moves.
    let (mut sim, mut runner, mut props) = (Sim::default(), Runner::new(3, 10.0), Props::default());
    let w = wanted(Some(("loiter", None)), vec![rider("peer", Need::Must, &[("well", own(9, "well"))])]);
    let out = run(&mut sim, &mut runner, &table, &w, &mut props, "peer", 60);
    assert_eq!(report(&out, "peer"), Some(Report::Running));
    let clips: Vec<&Job> = sim.log.iter().skip(1).collect();
    assert!(clips.len() > 4, "{clips:?}");
    let body = Channels::POSE.and(Channels::HANDS);
    for (a, b) in clips.iter().zip(&clips[1..]) {
        assert_ne!(a, b, "the same twice in a row");
    }
    for c in clips {
        let Job::Clip { clip, channels, length_s } = c else { panic!("{c:?}") };
        let mouth = Channels::of(crate::performer::Channel::Mouth);
        let want = if clip == "t.peer" { (body.and(Channels::GAZE), Some(4.0)) } else { (body.and(mouth), None) };
        assert_eq!((*channels, *length_s), want, "{clip}");
    }

    // No longer wanted: the clip is stopped and the base left.
    let out = sim.tick(&mut runner, &table, &Wanted::default(), &mut props, None);
    assert!(out.stops.len() <= 1);
    for _ in 0..6 {
        sim.tick(&mut runner, &table, &Wanted::default(), &mut props, None);
    }
    assert!(matches!(sim.log.last(), Some(Job::Leave { .. })) && sim.running.is_empty(), "{:?}", sim.log.last());
}

/// A clip the host cannot play is left out; with none left the rider fails.
#[test]
fn a_clip_that_fails_is_left_out() {
    let (table, issues, _) = compile(
        r#"[define(kind: "sf.interact.clip_family", id: "loiter", value: (base: (at: spot))),
            define(kind: "sf.interact.activity", id: "hum", value: (bases: ["loiter"], moves: [(play: "t.hum"), (play: "t.sing"), (rest: (0.1, 0.1))]))]"#,
    );
    assert!(issues.is_empty(), "{issues:?}");
    let (mut runner, mut props) = (Runner::new(3, 10.0), Props::default());
    let w = wanted(Some(("loiter", None)), vec![rider("hum", Need::Must, &[])]);
    let (mut events, mut asked, mut end): (Vec<(JobId, JobEvent)>, Vec<String>, _) = (Vec::new(), Vec::new(), None);
    for t in 0..200 {
        let out = runner.tick(&table, &w, &Seen { now_ms: t * 100, events: &events, cut: None }, &mut props, &mut |_| FactValue::Missing);
        events.clear();
        for (id, job) in &out.jobs {
            if let Job::Clip { clip, .. } = job {
                asked.push(clip.clone());
                events.push((*id, JobEvent::Failed("no clip".into())));
            } else {
                events.push((*id, JobEvent::Done));
            }
        }
        end = report(&out, "hum");
    }
    asked.sort();
    assert_eq!(asked, ["t.hum", "t.sing"], "each is tried once");
    assert_eq!(end, Some(Report::Failed(Why::NoMove)));
}
