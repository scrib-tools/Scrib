//! ACT1: the activity record and its runner (interaction-activities.md).

use std::sync::Arc;

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::activity::{Activity, ActivityTable, Ask, Event, Outcome, Runner, Seen, Stop};
use crate::data::{DataIssue, Vocabulary, register_kinds};
use crate::object_use::ObjectUseTable;

const PROPS: &str = r#"
    define(kind: "sf.anim.hand_pose", id: "wrap", value: (skeletons: { "humanoid": (clip: "pose.wrap") })),
    define(kind: "sf.interact.prop_class", id: "cup", value: (keypoints: { "body": "centre" })),
    define(kind: "sf.interact.use", id: "cup.drink", value: (grips: { "main": (at: "body", pose: "wrap", curl: 1.0) }, clips: "use.drink.cup")),
"#;

const ROLES: &str = r#"roles: { "seat": slot(all: ["seat"]), "drink": prop(any: ["cup"], near: "seat", within_m: 1.2) }"#;

const DRINKER: &str = r#"[
    in(role: "seat", steps: [
        use(role: "seat", name: "scoot_in"),
        take(role: "drink"),
        repeat(times: (2, 2), steps: [wait(s: (1.0, 1.0)), use(role: "drink", name: "drink")]),
        put_back(role: "drink"),
    ]),
]"#;

fn load(roles: &str, steps: &str) -> (ActivityTable, Vec<DataIssue>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let text = format!(r#"[{PROPS} define(kind: "sf.interact.activity", id: "a", value: ({roles}, steps: {steps}))]"#);
    let src = db.add_source("test", &[]);
    let outcome = apply_record_file(&mut db, src, &text, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let (uses, issues) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    assert!(issues.is_empty(), "{issues:?}");
    ActivityTable::from_db(&db, &uses)
}

fn drinker() -> Arc<Activity> {
    let (table, issues) = load(ROLES, DRINKER);
    assert!(issues.is_empty(), "{issues:?}");
    table.get(&RecordId::new("a")).unwrap().clone()
}

/// A host that takes `TICKS` to do anything, and knows what the body is left with.
#[derive(Default)]
struct Host {
    doing: Option<(Ask, u32)>,
    log: Vec<String>,
    seated: bool,
    holds: bool,
    scooted: bool,
}

const TICKS: u32 = 3;
const DT: f32 = 0.1;

impl Host {
    fn event(&mut self) -> Event {
        let Some((ask, left)) = self.doing.as_mut() else { return Event::Running };
        *left -= 1;
        if *left > 0 {
            return Event::Running;
        }
        let ask = ask.clone();
        self.doing = None;
        let mut undo = None;
        match ask {
            Ask::Enter(_) => self.seated = true,
            Ask::Leave(_) => {
                assert!(!self.scooted && !self.holds, "stands up with the chair out from the table and free hands: {:?}", self.log);
                self.seated = false;
            }
            Ask::Take(_) => self.holds = true,
            Ask::PutBack(_) => self.holds = false,
            Ask::Use { name, .. } if name == "scoot_in" => {
                self.scooted = true;
                undo = Some(RecordId::new("chair.scoot_out"));
            }
            Ask::Undo { .. } => {
                assert!(self.seated, "scoots out while still seated");
                self.scooted = false;
            }
            Ask::Use { .. } | Ask::Wait => {}
            Ask::Abort => *self = Self { log: std::mem::take(&mut self.log), ..Self::default() },
        }
        Event::Done { undo }
    }

    fn start(&mut self, ask: Ask) {
        self.log.push(match &ask {
            Ask::Use { name, .. } => name.clone(),
            Ask::Undo { use_id, .. } => use_id.as_str().to_owned(),
            Ask::Enter(_) => "enter".into(),
            Ask::Leave(_) => "leave".into(),
            Ask::Take(_) => "take".into(),
            Ask::PutBack(_) => "put_back".into(),
            Ask::Wait => "wait".into(),
            Ask::Abort => "abort".into(),
        });
        // A wait is the runner's own; anything new replaces what was under way (an abort).
        self.doing = (ask != Ask::Wait).then_some((ask, TICKS));
    }
}

/// Runs `activity`, `cut` at tick `at`; the host, the outcome and the ticks it took.
fn run(activity: &Arc<Activity>, at: usize, cut: &Seen) -> (Host, Outcome, usize) {
    let (mut runner, mut host) = (Runner::new(activity.clone()), Host::default());
    for tick in 0..1000 {
        let mut seen = Seen { event: host.event(), ..Seen::default() };
        if tick == at {
            (seen.stop, seen.lost) = (cut.stop, cut.lost);
            // What is lost is no longer used, held or moved.
            match cut.lost.map(|r| activity.roles[r].0.as_str()) {
                Some("seat") => (host.seated, host.scooted) = (false, false),
                Some("drink") => host.holds = false,
                _ => {}
            }
            if cut.lost.is_some() && cut.lost == host.doing.as_ref().and_then(|(a, _)| role_of(a)) {
                host.doing = None;
            }
        }
        if let Some(ask) = runner.step(&seen, DT, 30.0, &mut || 0.5) {
            host.start(ask);
        }
        if let Some(o) = runner.outcome() {
            return (host, o.clone(), tick);
        }
    }
    panic!("never over: {:?}, doing {:?}", host.log, runner.doing());
}

fn role_of(ask: &Ask) -> Option<usize> {
    match ask {
        Ask::Enter(r) | Ask::Leave(r) | Ask::Take(r) | Ask::PutBack(r) | Ask::Use { role: r, .. } | Ask::Undo { role: r, .. } => Some(*r),
        Ask::Wait | Ask::Abort => None,
    }
}

#[test]
fn the_drinker_runs_in_order_and_undoes_the_scoot_before_it_stands() {
    let (host, outcome, _) = run(&drinker(), usize::MAX, &Seen::default());
    assert_eq!(outcome, Outcome::Done);
    assert_eq!(host.log, ["enter", "scoot_in", "take", "wait", "drink", "wait", "drink", "put_back", "chair.scoot_out", "leave"]);
}

#[test]
fn cut_at_any_tick_in_any_way_it_leaves_nothing_behind() {
    let a = drinker();
    let role = |name: &str| a.roles.iter().position(|(n, _)| n == name);
    let total = run(&a, usize::MAX, &Seen::default()).2;
    let cuts = [
        (Seen { stop: Some(Stop::End), ..Seen::default() }, Outcome::Ended),
        (Seen { stop: Some(Stop::Preempt), ..Seen::default() }, Outcome::Preempted),
        (Seen { lost: role("drink"), ..Seen::default() }, Outcome::Lost(role("drink").unwrap())),
        (Seen { lost: role("seat"), ..Seen::default() }, Outcome::Lost(role("seat").unwrap())),
    ];
    for (cut, want) in &cuts {
        for at in 0..total {
            let (host, outcome, _) = run(&a, at, cut);
            assert!(!host.holds && !host.seated && !host.scooted, "{cut:?} at {at}: left with something: {:?}", host.log);
            assert_eq!(&outcome, want, "at {at}: {:?}", host.log);
        }
    }
}

/// A way in or to a prop that has not begun is dropped when the activity ends or loses a role; one that has is finished.
#[test]
fn an_ask_that_has_not_begun_is_dropped() {
    let a = drinker();
    let drink = a.roles.iter().position(|(n, _)| n == "drink");
    let ended = |at: fn(&Ask) -> bool, cut: &Seen| {
        let (mut runner, mut host) = (Runner::new(a.clone()), Host::default());
        for _ in 0..1000 {
            let mut seen = Seen { event: host.event(), ..Seen::default() };
            if host.doing.as_ref().is_some_and(|(ask, _)| at(ask)) {
                seen = Seen { event: Event::Running, ..cut.clone() };
                if cut.approaching {
                    host.doing = None;
                }
            }
            if let Some(ask) = runner.step(&seen, DT, 30.0, &mut || 0.5) {
                host.start(ask);
            }
            if let Some(o) = runner.outcome() {
                return (host.log, o.clone());
            }
        }
        panic!("never over: {:?}", host.log);
    };
    let end = Seen { stop: Some(Stop::End), approaching: true, ..Seen::default() };
    assert_eq!(ended(|a| matches!(a, Ask::Enter(_)), &end), (vec!["enter".to_owned()], Outcome::Ended));
    let lost = Seen { lost: drink, approaching: true, ..Seen::default() };
    assert_eq!(ended(|a| matches!(a, Ask::Enter(_)), &lost), (vec!["enter".to_owned()], Outcome::Lost(drink.unwrap())));
    let (log, outcome) = ended(|a| matches!(a, Ask::Take(_)), &end);
    assert_eq!((log.as_slice(), outcome), (["enter", "scoot_in", "take", "chair.scoot_out", "leave"].map(str::to_owned).as_slice(), Outcome::Ended));
}

#[test]
fn what_fails_or_gets_stuck_ends_it_with_the_reason() {
    let a = drinker();
    // The take fails: the scoot is undone and it stands up.
    let (mut runner, mut host) = (Runner::new(a.clone()), Host::default());
    while runner.outcome().is_none() {
        let failing = matches!(host.doing, Some((Ask::Take(_), _)));
        let event = if failing { Event::Failed("out of reach".into()) } else { host.event() };
        if let Some(ask) = runner.step(&Seen { event, ..Seen::default() }, DT, 30.0, &mut || 0.0) {
            host.start(ask);
        }
    }
    assert_eq!(host.log, ["enter", "scoot_in", "take", "chair.scoot_out", "leave"]);
    assert!(matches!(runner.outcome(), Some(Outcome::Failed(Ask::Take(_), why)) if why == "out of reach"));

    // A walk that gets closer goes on past the timeout; one that does not is aborted.
    let mut runner = Runner::new(a);
    assert!(matches!(runner.step(&Seen::default(), DT, 1.0, &mut || 0.0), Some(Ask::Enter(_))));
    for _ in 0..100 {
        assert_eq!(runner.step(&Seen { event: Event::Progressed, ..Seen::default() }, DT, 1.0, &mut || 0.0), None);
    }
    let aborted = (0..100).any(|_| runner.step(&Seen::default(), DT, 1.0, &mut || 0.0) == Some(Ask::Abort));
    assert!(aborted, "stuck, so aborted");
    runner.step(&Seen { event: Event::Done { undo: None }, ..Seen::default() }, DT, 1.0, &mut || 0.0);
    assert!(matches!(runner.outcome(), Some(Outcome::TimedOut(Ask::Enter(_)))));
}

#[test]
fn a_record_that_cannot_run_is_skipped_with_its_reason() {
    for (roles, steps, why) in [
        (ROLES, r#"[take(role: "drink")]"#, "still in the hand"),
        (ROLES, r#"[put_back(role: "drink")]"#, "not in the hand"),
        (ROLES, r#"[take(role: "drink"), take(role: "drink"), put_back(role: "drink")]"#, "in the hand already"),
        (ROLES, r#"[repeat(times: (1, 2), steps: [take(role: "drink")]), put_back(role: "drink")]"#, "hands as it started"),
        (ROLES, r#"[use(role: "drink", name: "juggle")]"#, "no use \"juggle\""),
        (ROLES, r#"[use(role: "drink", name: "drink")]"#, "uses a prop that is not in the hand"),
        (ROLES, r#"[take(role: "drink"), put_back(role: "drink"), use(role: "drink", name: "drink")]"#, "uses a prop that is not in the hand"),
        (ROLES, "[repeat(times: (0, 4294967295), steps: [wait(s: (1.0, 2.0))])]", "too wide a range"),
        (ROLES, r#"[in(role: "drink", steps: [wait(s: (1.0, 2.0))])]"#, "no slot role"),
        (ROLES, r#"[in(role: "seat", steps: [in(role: "seat", steps: [wait(s: (1.0, 2.0))])])]"#, "a slot inside a slot"),
        (ROLES, "[wait(s: (3.0, 2.0))]", "no range"),
        (ROLES, "[]", "no steps"),
        (r#"roles: { "drink": prop(any: ["mug"], near: "bar", within_m: 1.0) }"#, "[wait(s: (1.0, 2.0))]", "no prop class \"mug\""),
        (r#"roles: { "drink": prop(any: ["cup"], near: "bar", within_m: 1.0) }"#, "[wait(s: (1.0, 2.0))]", "is no slot role"),
    ] {
        let (table, issues) = load(roles, steps);
        assert!(table.0.is_empty(), "{steps}: skipped whole");
        assert!(issues.iter().any(|i| i.message.contains(why)), "{steps}: {why}: {issues:?}");
    }
}
