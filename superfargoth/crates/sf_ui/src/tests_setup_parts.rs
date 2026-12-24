//! The parts of the first start's work (`setup_parts.rs`) for a made-up game, "Harbour".

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::time::{Duration, Instant};

use sf_records::{RecordDb, RecordFormat, apply_record_file};
use tempfile::TempDir;

use crate::progress::{Progress, WorkFailure, WorkTime};
use crate::setup::{SetupCheck, SetupChoices, SetupError, SetupKind, SetupPlan, SetupRun, SetupState, SetupVerbs, setup_steps};
use crate::setup_parts::{PartNow, PartState, SetupPartDef, Stock, ran};

const PARTS: &str = r#"
    define(kind: "ui.setup_step", id: "fleet", value: (label: "The fleet", kind: Work(run: "fit",
        stages: [(id: "hulls", label: "Hulls", weight: 1), (id: "gear", label: "Gear", weight: 4)],
        parts: [
            (id: "hulls", label: "Hulls", work: ["hulls"], steps: ["plank", "keel"]),
            (id: "sails", label: "Sails", work: ["cut", "sew"], steps: ["cloth"], can_wait: true, without: "The boats row."),
            (id: "nets", label: "Nets", work: ["knot"], steps: ["mesh"], can_wait: true),
        ]))),
"#;
const PLAIN: &str = r#"
    define(kind: "ui.setup_step", id: "fleet", value: (label: "The fleet", kind: Work(run: "fit", stages: [(id: "hulls", label: "Hulls", weight: 1)]))),
"#;

/// A yard: how its next run goes, and what is there.
#[derive(Clone, Default)]
struct Yard {
    /// 0: to its end, 1: waits for a stop with "sew" and "knot" open, 2: breaks off there, 3: a net fails and a kind no part has.
    how: Arc<AtomicU32>,
    waits: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    /// What it is made from.
    wood: Arc<AtomicU32>,
}

impl Yard {
    fn start(&self, dir: &TempDir, steps: &str) -> SetupRun {
        let mut db = RecordDb::new();
        crate::register_kinds(&mut db).unwrap();
        let source = db.add_source("harbour", &[]);
        let out = apply_record_file(&mut db, source, &format!("[{steps}]"), RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let (yard, done, wood) = (self.clone(), self.done.clone(), self.wood.clone());
        let check = move |_: &_| if done.load(SeqCst) { SetupCheck::Done } else { SetupCheck::Missing };
        let action = move |_: &_, progress: &Progress| yard.fit(progress);
        let stock = Stock { count: 2, bytes: 100 };
        let stocks = move |_: &_| [("plank", stock), ("keel", stock), ("cloth", stock), ("rust", stock)].map(|(k, s)| (k.to_owned(), s)).into();
        let verbs = SetupVerbs::default().with("fit", check, action).made_from("fit", move |_| Some(wood.load(SeqCst).to_string())).stocks("fit", stocks);
        SetupRun::start(SetupPlan { steps: setup_steps(&db), verbs, choices: Some(dir.path().join("setup.ron")), ..SetupPlan::default() })
    }

    fn fit(&self, progress: &Progress) -> Result<(), SetupError> {
        progress.begin("hulls", 0);
        progress.begin("gear", 0);
        progress.begin_work("cut");
        progress.end_work("cut");
        progress.begin_work("sew");
        progress.begin_work("knot");
        self.waits.store(true, SeqCst);
        match self.how.load(SeqCst) {
            1 => {
                while !progress.stopped() {
                    std::thread::yield_now();
                }
                progress.end_work("sew");
                return Err(SetupError::Stopped);
            }
            2 => {
                progress.end_work("sew");
                return Err(SetupError::Failed("the rope broke".into()));
            }
            3 => {
                progress.failed("mesh", "no twine");
                progress.failed("barnacle", "too old");
            }
            _ => {}
        }
        self.done.store(true, SeqCst);
        Ok(())
    }
}

fn until(run: &mut SetupRun, met: impl Fn(&SetupRun) -> bool) {
    let start = Instant::now();
    while !met(run) {
        assert!(start.elapsed() < Duration::from_secs(60), "still {:?}", run.state());
        run.poll();
        std::thread::yield_now();
    }
}

fn worked(run: &mut SetupRun) {
    run.prepare();
    until(run, |run| !matches!(run.state(), SetupState::Working | SetupState::Stopping));
}

fn states(run: &SetupRun) -> Vec<PartState> {
    run.parts().iter().map(|p| p.state).collect()
}

fn failure(step: &str, line: &str) -> WorkFailure {
    WorkFailure { step: step.into(), line: line.into() }
}

use PartState::{Failed, Missing, Ready, Running, ToCheck};

#[test]
fn the_parts_of_the_records_are_listed_with_what_they_own() {
    let dir = TempDir::new().unwrap();
    let mut run = Yard::default().start(&dir, PARTS);
    let parts = run.parts();
    assert_eq!(parts.iter().map(|p| p.stock.unwrap()).collect::<Vec<_>>(), [Stock { count: 4, bytes: 200 }, Stock { count: 2, bytes: 100 }, Stock::default()]);
    assert_eq!(states(&run), [ToCheck, ToCheck, Missing], "something of the first two is there");
    let sails = PartNow {
        step: "fleet".into(),
        id: "sails".into(),
        label: "Sails".into(),
        without: "The boats row.".into(),
        can_wait: true,
        state: ToCheck,
        stock: Some(Stock { count: 2, bytes: 100 }),
        ..PartNow::default()
    };
    assert_eq!(parts[1], sails);
    worked(&mut run);
    assert_eq!((states(&run), run.parts()[1].seconds), (vec![Ready; 3], Some(0.0)));
    assert_eq!(Yard::default().start(&dir, PARTS).parts()[0].seconds, Some(0.0), "the last time is remembered");
}

#[test]
fn parts_run_side_by_side_and_what_ended_before_a_stop_stays_ready_for_the_same_content() {
    let (dir, yard) = (TempDir::new().unwrap(), Yard::default());
    yard.how.store(1, SeqCst);
    let mut run = yard.start(&dir, PARTS);
    run.prepare();
    until(&mut run, |_| yard.waits.load(SeqCst));
    assert_eq!(states(&run), [Ready, Running, Running]);
    run.stop();
    until(&mut run, |run| matches!(run.state(), SetupState::Ready { .. }));
    let cut = [Ready, ToCheck, Missing];
    assert_eq!(states(&run), cut, "sewing ended after the stop, so perhaps not whole");
    assert_eq!(states(&yard.start(&dir, PARTS)), cut, "a later start says the same");
    yard.wood.store(7, SeqCst);
    assert_eq!(states(&yard.start(&dir, PARTS)), [ToCheck, ToCheck, Missing], "other wood");
}

#[test]
fn a_failure_is_told_on_its_part_until_the_part_is_made_again() {
    let (dir, yard) = (TempDir::new().unwrap(), Yard::default());
    yard.how.store(3, SeqCst);
    let mut run = yard.start(&dir, PARTS);
    worked(&mut run);
    assert_eq!((states(&run), run.parts()[2].failures.clone()), (vec![Ready, Ready, Failed], vec![failure("mesh", "no twine")]));
    let issues = run.take_issues();
    assert!(issues.iter().any(|(step, why)| step == "fleet" && why.to_string().contains("barnacle")), "{issues:?}");
    // The verb gives up: told on what ran then.
    yard.done.store(false, SeqCst);
    yard.how.store(2, SeqCst);
    let mut run = yard.start(&dir, PARTS);
    assert_eq!(states(&run)[2], Failed, "remembered");
    worked(&mut run);
    assert_eq!((states(&run), run.parts()[2].failures.clone()), (vec![Ready, Ready, Failed], vec![failure("knot", "the rope broke")]));
    yard.how.store(0, SeqCst);
    run.try_again();
    until(&mut run, |run| matches!(run.state(), SetupState::Finished { .. }));
    assert_eq!((states(&run), run.parts()[2].failures.len()), (vec![Ready; 3], 0));
}

#[test]
fn a_step_without_parts_is_one_and_old_files_read() {
    let (dir, yard) = (TempDir::new().unwrap(), Yard::default());
    fs::write(dir.path().join("setup.ron"), r#"(folders: {}, skipped: ["moor"], begun: ["fleet"], accepted: {"fleet": "3"})"#).unwrap();
    let old = SetupChoices::read(&dir.path().join("setup.ron")).unwrap().unwrap();
    assert_eq!((old.accepted.len(), old.parts.len()), (1, 0));
    yard.how.store(3, SeqCst);
    let mut run = yard.start(&dir, PLAIN);
    let SetupKind::Work { parts, .. } = &run.steps()[0].def.kind else { panic!("{:?}", run.steps()) };
    assert!(parts.is_empty());
    worked(&mut run);
    let parts = run.parts();
    assert_eq!((parts.len(), parts[0].id.as_str(), parts[0].label.as_str(), parts[0].state), (1, "fleet", "The fleet", Failed));
    assert_eq!((parts[0].failures.len(), parts[0].stock), (2, Some(Stock { count: 8, bytes: 400 })), "everything is its own");
    let kept = SetupChoices::read(&dir.path().join("setup.ron")).unwrap().unwrap();
    assert!(kept.skipped.contains("moor") && kept.parts["fleet"]["fleet"].seconds.is_some(), "{kept:?}");
}

#[test]
#[allow(clippy::float_cmp, reason = "whole seconds")]
fn a_part_counts_what_runs_at_the_same_time_once() {
    let part = SetupPartDef { work: vec!["cut".into(), "sew".into()], ..SetupPartDef::default() };
    let time = |id: &str, began, ended| WorkTime { id: id.into(), began, ended, cut: false };
    let times = [time("cut", 1.0, Some(5.0)), time("sew", 3.0, Some(6.0)), time("knot", 0.0, Some(50.0)), time("cut", 10.0, None)];
    let now = ran(&part, &times, 12.0);
    assert_eq!((now.seconds, now.running, now.whole), (7.0, true, false));
    assert!(ran(&part, &times[..2], 12.0).whole && !ran(&part, &times[..1], 12.0).whole);

    let clock = Arc::new(AtomicU64::new(2));
    let ticks = clock.clone();
    let progress = Progress::with_clock(move || Duration::from_secs(ticks.load(SeqCst)));
    progress.begin_work("cut");
    clock.store(9, SeqCst);
    progress.begin_work("sew");
    progress.stop();
    progress.end_work("cut");
    let cut = WorkTime { cut: true, ..time("cut", 2.0, Some(9.0)) };
    assert_eq!(progress.works(), (vec![cut, time("sew", 9.0, None)], 9.0));
}
