//! The parts of the first start's work (`setup_parts.rs`) for a made-up game, "Harbour".

use std::fs;
use std::sync::{Arc, Mutex};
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
    /// 0: to its end, 1: waits for a stop with "sew" and "knot" open, 2: breaks off there, 3: a net fails and a kind no part has, 4: as 1, with "sew" ended
    /// before the stop.
    how: Arc<AtomicU32>,
    waits: Arc<AtomicBool>,
    /// There is something from before, made from other wood.
    old: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    /// What it is made from.
    wood: Arc<AtomicU32>,
    /// What it was asked to look over, a look that waits for a stop, and one that finds a file it cannot read.
    looked: Arc<Mutex<Vec<Vec<String>>>>,
    looks: Arc<AtomicBool>,
    locked: Arc<AtomicBool>,
}

impl Yard {
    fn start(&self, dir: &TempDir, steps: &str) -> SetupRun {
        let mut db = RecordDb::new();
        crate::register_kinds(&mut db).unwrap();
        let source = db.add_source("harbour", &[]);
        let out = apply_record_file(&mut db, source, &format!("[{steps}]"), RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let (yard, done, old, wood) = (self.clone(), self.done.clone(), self.old.clone(), self.wood.clone());
        let check = move |_: &_| match (done.load(SeqCst), old.load(SeqCst)) {
            (true, _) => SetupCheck::Done,
            (_, true) => SetupCheck::Changed { usable: true },
            _ => SetupCheck::Missing,
        };
        let action = move |_: &_, progress: &Progress| yard.fit(progress);
        let stock = Stock { count: 2, bytes: 100 };
        let stocks = move |_: &_| [("plank", stock), ("keel", stock), ("cloth", stock), ("rust", stock)].map(|(k, s)| (k.to_owned(), s)).into();
        let verbs = SetupVerbs::default().with("fit", check, action).made_from("fit", move |_| Some(wood.load(SeqCst).to_string())).stocks("fit", stocks).looks_over("fit");
        SetupRun::start(SetupPlan { steps: setup_steps(&db), verbs, choices: Some(dir.path().join("setup.ron")), ..SetupPlan::default() })
    }

    fn fit(&self, progress: &Progress) -> Result<(), SetupError> {
        let asked = progress.to_look_over();
        if !asked.is_empty() {
            self.looked.lock().unwrap().push(asked);
            progress.begin(crate::progress::LOOK_STAGE, 0);
            while self.looks.load(SeqCst) {
                if progress.stopped() {
                    return Err(SetupError::Stopped);
                }
                std::thread::yield_now();
            }
            if self.locked.load(SeqCst) {
                progress.failed("cloth", "locked");
            }
        }
        progress.begin("hulls", 0);
        progress.begin("gear", 0);
        progress.begin_work("cut");
        progress.end_work("cut");
        progress.begin_work("sew");
        progress.begin_work("knot");
        if self.how.load(SeqCst) == 4 {
            progress.end_work("sew");
        }
        self.waits.store(true, SeqCst);
        match self.how.load(SeqCst) {
            how @ (1 | 4) => {
                while !progress.stopped() {
                    std::thread::yield_now();
                }
                if how == 1 {
                    progress.end_work("sew");
                }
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

use PartState::{Failed, Left, Missing, Ready, Running, ToCheck, Waiting};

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
        can_leave: true,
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

/// A yard whose verb asks before each work and says what it went without. `gone`: what of its work was left the last time.
fn left_yard(dir: &TempDir, wood: &Arc<AtomicU32>, hold: &Arc<AtomicBool>) -> SetupRun {
    let mut db = RecordDb::new();
    crate::register_kinds(&mut db).unwrap();
    let source = db.add_source("harbour", &[]);
    let steps = PARTS.replace("label: \"Gear\", weight: 4", "label: \"Gear\", weight: 4, holds: {\"cut\": 1, \"sew\": 1, \"knot\": 3}");
    assert!(apply_record_file(&mut db, source, &format!("[{steps}]"), RecordFormat::Ron).unwrap().errors.is_empty());
    let file = dir.path().join("made");
    let (made, now, content, hold) = (file.clone(), wood.clone(), wood.clone(), hold.clone());
    let check = move |_: &_| match fs::read_to_string(&file).unwrap_or_default().split_once(' ') {
        Some((wood, rest)) if wood == now.load(SeqCst).to_string() => if rest.is_empty() { SetupCheck::Done } else { SetupCheck::DoneButLeft },
        Some(_) => SetupCheck::Changed { usable: true },
        None => SetupCheck::Missing,
    };
    let wood = wood.clone();
    let action = move |_: &_, progress: &Progress| {
        progress.begin("hulls", 0);
        while hold.load(SeqCst) {
            std::thread::yield_now();
        }
        progress.begin("gear", 0);
        for work in ["cut", "sew", "knot"] {
            if progress.wants(work) {
                progress.begin_work(work);
                progress.end_work(work);
            }
        }
        fs::write(&made, format!("{} {}", wood.load(SeqCst), progress.passed_by().join(","))).unwrap();
        Ok(())
    };
    let verbs = SetupVerbs::default().with("fit", check, action).made_from("fit", move |_| Some(content.load(SeqCst).to_string()));
    SetupRun::start(SetupPlan { steps: setup_steps(&db), verbs, choices: Some(dir.path().join("setup.ron")), ..SetupPlan::default() })
}

#[test]
fn a_part_left_before_the_work_stays_left_over_a_restart_and_is_made_once_taken_back() {
    let (dir, wood, hold) = (TempDir::new().unwrap(), Arc::<AtomicU32>::default(), Arc::<AtomicBool>::default());
    let start = || left_yard(&dir, &wood, &hold);
    let mut run = start();
    assert!(!run.leave("fleet", "hulls") && !run.leave("fleet", "moat") && !run.leave("moor", "sails"), "it may not wait, or is not there");
    assert!(run.leave("fleet", "sails") && !run.leave("fleet", "sails"));
    assert!(matches!(start().state(), SetupState::Ready { without: false, .. }), "nothing is there yet");
    worked(&mut run);
    let finished = SetupState::Finished { complete: false };
    assert_eq!((states(&run), run.state()), (vec![Ready, Left, Ready], &finished));
    let mut run = start();
    assert_eq!((states(&run), run.state()), (vec![Ready, Left, Ready], &finished), "the next start knows it");
    run.prepare_open();
    assert_eq!(run.state(), &finished, "what is left is no work");
    // Other wood: the rest is to do, the sails stay left.
    wood.store(3, SeqCst);
    let mut run = start();
    assert_eq!((states(&run), matches!(run.state(), SetupState::Ready { without: true, .. })), (vec![ToCheck, Left, ToCheck], true));
    worked(&mut run);
    assert!(run.take_back("fleet", "sails") && !run.take_back("fleet", "sails"));
    assert!(matches!(start().state(), SetupState::Ready { without: true, .. }), "taken back is remembered too");
    assert_eq!(states(&run), [Ready, ToCheck, Ready]);
    worked(&mut run);
    assert_eq!((states(&run), start().state()), (vec![Ready; 3], &SetupState::Finished { complete: true }));
}

#[test]
fn while_it_runs_a_part_can_be_left_and_taken_back_until_its_work_begins() {
    let (dir, wood, hold) = (TempDir::new().unwrap(), Arc::<AtomicU32>::default(), Arc::new(AtomicBool::new(true)));
    let mut run = left_yard(&dir, &wood, &hold);
    run.prepare();
    until(&mut run, |run| states(run)[0] == Running);
    assert_eq!(states(&run), [Running, Waiting, Waiting]);
    assert!(run.leave("fleet", "sails") && run.leave("fleet", "nets") && run.take_back("fleet", "nets"));
    assert_eq!(states(&run), [Running, Left, Waiting]);
    assert_eq!(run.weights(), [("fleet/hulls".to_owned(), 1.0), ("fleet/gear".to_owned(), 3.0)], "the bar counts without them");
    hold.store(false, SeqCst);
    until(&mut run, |run| matches!(run.state(), SetupState::Finished { .. }));
    assert_eq!(states(&run), [Ready, Left, Ready]);
    // The answer to the worker holds.
    let (progress, both) = (Progress::default(), ["cut".to_owned(), "sew".to_owned()]);
    assert!(progress.wants("cut") && !progress.leave(&both) && progress.wants("sew"), "one began, so neither is left");
    let progress = Progress::default();
    assert!(progress.leave(&both) && !progress.wants("cut"));
    progress.take_back(&both);
    assert_eq!((progress.wants("sew"), progress.passed_by()), (true, vec!["cut".to_owned()]), "too late for the first");
}

#[test]
fn a_wrong_entry_in_the_choices_is_told_and_leaves_nothing() {
    let (dir, wood, hold) = (TempDir::new().unwrap(), Arc::<AtomicU32>::default(), Arc::<AtomicBool>::default());
    let file = dir.path().join("setup.ron");
    fs::write(&file, r#"(parts: {"fleet": {"hulls": (left: true), "moat": (left: true), "nets": (left: true)}, "moor": {"x": (left: true)}})"#).unwrap();
    let mut run = left_yard(&dir, &wood, &hold);
    assert_eq!((states(&run), run.take_issues().len()), (vec![Missing, Missing, Left], 3));
    fs::write(&file, r#"(parts: {"fleet": {"nets": (left: "often")}})"#).unwrap();
    let mut run = left_yard(&dir, &wood, &hold);
    assert_eq!((states(&run), run.take_issues().len()), (vec![Missing; 3], 1), "a file that does not read is told");
}

#[test]
fn leaving_the_part_a_run_failed_on_ends_the_matter() {
    let (dir, yard) = (TempDir::new().unwrap(), Yard::default());
    yard.how.store(2, SeqCst);
    let mut run = yard.start(&dir, PARTS);
    worked(&mut run);
    assert!(matches!(run.state(), SetupState::Failed { usable: false, .. }), "nothing to start with, so leaving does not hide it");
    assert!(run.leave("fleet", "nets"));
    assert!(matches!(run.state(), SetupState::Ready { without: false, .. }), "{:?}", run.state());
}

/// The sails were made before the stop, but the yard wrote nothing down: the old ones hang on the masts until a run ends.
#[test]
fn leaving_what_a_stop_cut_short_does_not_call_the_rest_ready() {
    let (dir, yard) = (TempDir::new().unwrap(), Yard::default());
    yard.old.store(true, SeqCst);
    yard.how.store(4, SeqCst);
    let mut run = yard.start(&dir, PARTS);
    run.prepare();
    until(&mut run, |_| yard.waits.load(SeqCst));
    run.stop();
    until(&mut run, |run| !matches!(run.state(), SetupState::Working | SetupState::Stopping));
    assert!(run.leave("fleet", "nets"));
    let open = |run: &SetupRun| matches!(run.state(), SetupState::Ready { without: true, .. });
    assert!(open(&run), "{:?}", run.state());
    let mut run = yard.start(&dir, PARTS);
    assert!(open(&run), "after a restart: {:?}", run.state());
    yard.how.store(0, SeqCst);
    worked(&mut run);
    assert!(matches!(run.state(), SetupState::Finished { .. }), "{:?}", run.state());
}

#[test]
fn a_part_prepared_again_is_looked_over_and_a_stop_there_keeps_it_asked_for() {
    let (dir, yard) = (TempDir::new().unwrap(), Yard::default());
    let mut run = yard.start(&dir, PARTS);
    assert!(run.part_by_part() && run.prepare_again("fleet", "nets"), "one that was never made too");
    let still = |run: &SetupRun| !matches!(run.state(), SetupState::Working | SetupState::Stopping);
    until(&mut run, still);
    assert_eq!((states(&run), run.state().clone()), (vec![Ready; 3], SetupState::Finished { complete: true }));
    yard.looks.store(true, SeqCst);
    assert!(!run.prepare_again("fleet", "masts") && !run.prepare_again("navy", "sails"), "no such part");
    assert!(run.prepare_again("fleet", "sails"));
    until(&mut run, |run| run.parts()[1].state == Running);
    assert_eq!(states(&run)[2], Waiting);
    // Not for a part, not for another one, while it runs or stops; nor can the one asked for be left then.
    assert!(!run.prepare_again("fleet", "nets") && !run.parts()[1].can_leave && !run.leave("fleet", "sails"));
    run.stop();
    assert!(!run.prepare_again("fleet", "nets"));
    until(&mut run, still);
    assert!(matches!(run.state(), SetupState::Ready { .. }), "{:?}", run.state());
    // The yard counts no nets, so those read as missing until a run says otherwise.
    assert_eq!(states(&run), [Ready, ToCheck, Missing], "nobody knows how the sails are");
    // Another start, as after a kill: the same, and any run looks first.
    let mut run = yard.start(&dir, PARTS);
    assert_eq!(states(&run), [Ready, ToCheck, Missing]);
    yard.looks.store(false, SeqCst);
    yard.locked.store(true, SeqCst);
    worked(&mut run);
    assert_eq!((states(&run), run.parts()[1].failures.clone()), (vec![Ready, Failed, Ready], vec![failure("cloth", "locked")]));
    yard.locked.store(false, SeqCst);
    run.prepare_open();
    until(&mut run, still);
    assert_eq!((states(&run), run.parts()[1].failures.len()), (vec![Ready; 3], 0));
    let cloth = || vec!["cloth".to_owned()];
    assert_eq!(*yard.looked.lock().unwrap(), [vec!["mesh".to_owned()], cloth(), cloth(), cloth()]);
    run.look_again();
    until(&mut run, |run| *run.state() != SetupState::Checking);
    yard.done.store(false, SeqCst);
    let mut run = yard.start(&dir, PARTS);
    worked(&mut run);
    assert_eq!(yard.looked.lock().unwrap().len(), 4, "once it came to its end it is not asked for any more");
}

#[test]
fn prepare_again_takes_back_a_part_that_is_left() {
    let (dir, wood, hold) = (TempDir::new().unwrap(), Arc::default(), Arc::default());
    let mut run = left_yard(&dir, &wood, &hold);
    assert!(!run.part_by_part() && !run.prepare_again("fleet", "nets"), "its verb looks nothing over");
    let yard = Yard::default();
    let mut run = yard.start(&dir, PARTS);
    assert!(run.leave("fleet", "nets"));
    assert_eq!(states(&run)[2], Left);
    assert!(run.prepare_again("fleet", "nets"));
    until(&mut run, |run| matches!(run.state(), SetupState::Finished { complete: true }));
    assert_eq!((states(&run), yard.looked.lock().unwrap().len()), (vec![Ready; 3], 1));
}
