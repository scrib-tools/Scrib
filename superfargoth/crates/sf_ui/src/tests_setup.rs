//! The first start's steps (`setup.rs`) for a made-up game, "Harbour".
#![allow(clippy::float_cmp)] // half of four knots

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::time::{Duration, Instant};

use sf_records::{RecordDb, RecordFormat, apply_record_file};
use tempfile::TempDir;

use crate::setup::{SetupCheck, SetupChoices, SetupError, SetupPlace, SetupPlan, SetupReason, SetupRun, SetupState, SetupVerbs, SetupWhy, setup_steps};
use crate::setup_folders::{FolderBrowser, FolderSpot, typed_folder};

const STEPS: &str = r#"
    define(kind: "ui.setup_step", id: "nets", value: (label: "Mend the nets", order: 2, kind: Work(run: "mend", needs: ["harbour"],
        stages: [(id: "knots", label: "Knots", weight: 4)]))),
    define(kind: "ui.setup_step", id: "harbour", value: (label: "The harbour", kind: Folder(holds: ["Quay/Bell.dat", "old.dat"], missing: "the bell"))),
"#;

/// A disk, and a verb that counts four knots; each is kept.
struct Harbour {
    dir: TempDir,
    knots: Arc<AtomicU32>,
    /// The verb waits for a stop before each knot after the second.
    slow: Arc<AtomicBool>,
    trouble: Arc<AtomicU32>,
    changed: Arc<AtomicBool>,
    more: &'static str,
}

impl Harbour {
    fn new() -> Self {
        Self::in_folder(TempDir::new().unwrap())
    }

    fn in_folder(dir: TempDir) -> Self {
        fs::create_dir_all(dir.path().join("game/QUAY")).unwrap();
        fs::write(dir.path().join("game/QUAY/bell.DAT"), "").unwrap();
        fs::create_dir(dir.path().join("empty")).unwrap();
        Self { dir, knots: Arc::default(), slow: Arc::default(), trouble: Arc::default(), changed: Arc::default(), more: "" }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }

    fn start(&self, place: &str) -> SetupRun {
        SetupRun::start(self.plan(place))
    }

    fn plan(&self, place: &str) -> SetupPlan {
        self.plan_of(STEPS, place)
    }

    fn plan_of(&self, steps: &str, place: &str) -> SetupPlan {
        let mut db = RecordDb::new();
        crate::register_kinds(&mut db).unwrap();
        let source = db.add_source("harbour", &[]);
        let out = apply_record_file(&mut db, source, &format!("[{steps}{}]", self.more), RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let (knots, changed) = (self.knots.clone(), self.changed.clone());
        let check = move |_: &_| match knots.load(SeqCst) {
            4 if changed.load(SeqCst) => SetupCheck::Changed { usable: true },
            4 => SetupCheck::Done,
            _ => SetupCheck::Missing,
        };
        let (knots, slow, trouble, changed) = (self.knots.clone(), self.slow.clone(), self.trouble.clone(), self.changed.clone());
        let verbs = SetupVerbs::default().with("mend", check, move |folders, progress| {
            assert!(folders.get("harbour").is_some());
            changed.store(false, SeqCst);
            progress.begin("knots", 4);
            let ready = u64::from(knots.load(SeqCst));
            progress.add(ready);
            progress.reused(ready);
            while knots.load(SeqCst) < 4 {
                while slow.load(SeqCst) && knots.load(SeqCst) == 2 && !progress.stopped() {
                    std::thread::yield_now();
                }
                if progress.stopped() {
                    return Err(SetupError::Stopped);
                }
                match trouble.swap(0, SeqCst) {
                    1 => return Err(SetupError::Failed("the rope broke".into())),
                    2 => panic!("a wave"),
                    _ => knots.fetch_add(1, SeqCst),
                };
                progress.add(1);
            }
            Ok(())
        });
        let places = vec![SetupPlace { step: "harbour".into(), path: self.at(place), origin: "Fish shop".into(), given: false }];
        SetupPlan { steps: setup_steps(&db), places, verbs, choices: Some(self.at("own/setup.ron")), ..SetupPlan::default() }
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

fn settled(run: &mut SetupRun) -> SetupState {
    until(run, |run| !matches!(run.state(), SetupState::Checking | SetupState::Working | SetupState::Stopping));
    run.state().clone()
}

fn folder(refused: Option<(PathBuf, SetupReason)>) -> SetupState {
    SetupState::Folder { step: "harbour".into(), refused }
}

const DONE: SetupState = SetupState::Finished { complete: true };
const NEVER: SetupState = SetupState::Ready { why: SetupWhy::Never, without: false };

#[test]
fn a_wrong_folder_is_refused_with_its_reason_and_the_right_one_is_remembered() {
    let harbour = Harbour::new();
    let mut run = harbour.start("nowhere");
    assert_eq!(*run.state(), folder(None));
    assert!(!run.may_skip(), "required");
    assert_eq!(run.places("harbour")[0].origin, "Fish shop");
    for (path, reason) in [("empty", SetupReason::Lacks("the bell".into())), ("gone", SetupReason::NoFolder)] {
        run.take_folder(harbour.at(path));
        assert_eq!(settled(&mut run), folder(Some((harbour.at(path), reason))));
    }
    run.take_folder(typed_folder(&format!(" \"{}\" ", harbour.at("game").display())));
    assert_eq!(settled(&mut run), NEVER, "whatever the case of the letters");
    let again = harbour.start("nowhere");
    assert_eq!((again.state(), again.folders().get("harbour")), (&NEVER, Some(harbour.at("game").as_path())));
}

#[test]
fn what_a_folder_lacks_of_a_whole_one_is_told_and_it_is_taken_all_the_same() {
    let mut harbour = Harbour::new();
    harbour.more = r#"define(kind: "ui.setup_step", id: "yard", value: (label: "Yard", order: -1, kind: Folder(holds: ["keel.a", "keel.b"], missing: "a keel",
        expects: [(path: "rope.dat"), (path: "Quay/lamp.dat", beside: "quay/bell.dat", missing: "the lamp")]))),"#;
    let mut run = harbour.start("game");
    run.take_folder(harbour.at("game"));
    let refused = Some((harbour.at("game"), SetupReason::Lacks("a keel".into())));
    assert_eq!(settled(&mut run), SetupState::Folder { step: "yard".into(), refused }, "nothing of the yard is there");
    assert!(run.lacking("yard").is_empty(), "no folder yet");
    fs::write(harbour.at("game/keel.b"), "").unwrap();
    let lacks = |run: &mut SetupRun, what: &[&str]| {
        run.change_folder("yard");
        run.take_folder(harbour.at("game"));
        assert_eq!((settled(run), run.lacking("yard")), (NEVER, what.iter().map(ToString::to_string).collect::<Vec<_>>().as_slice()));
    };
    lacks(&mut run, &["rope.dat", "the lamp"]);
    assert_eq!(harbour.start("game").lacking("yard"), ["rope.dat", "the lamp"], "a later start says it too");
    fs::write(harbour.at("game/Rope.DAT"), "").unwrap();
    lacks(&mut run, &["the lamp"]);
    fs::remove_file(harbour.at("game/QUAY/bell.DAT")).unwrap();
    fs::write(harbour.at("game/old.dat"), "").unwrap();
    lacks(&mut run, &[]);
    // Done work is done, whatever the folder lacks.
    fs::remove_file(harbour.at("game/Rope.DAT")).unwrap();
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
    let again = harbour.start("game");
    assert_eq!((again.state(), again.lacking("yard")), (&DONE, ["rope.dat".to_owned()].as_slice()));
}

#[test]
fn a_folder_the_host_was_given_comes_before_the_remembered_one_and_a_found_one_is_not_remembered() {
    let harbour = Harbour::new();
    let own = harbour.at("own/setup.ron");
    let mut run = harbour.start("game");
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
    assert!(SetupChoices::read(&own).unwrap().unwrap().folders.is_empty(), "only found");
    fs::write(harbour.at("empty/old.dat"), "").unwrap();
    let choice = SetupChoices { folders: [("harbour".into(), harbour.at("empty"))].into(), ..SetupChoices::default() };
    choice.write(&own).unwrap();
    assert_eq!(harbour.start("game").folders().get("harbour"), Some(harbour.at("empty").as_path()), "chosen before found");
    let mut plan = harbour.plan("game");
    plan.places[0].given = true;
    assert_eq!(SetupRun::start(plan).folders().get("harbour"), Some(harbour.at("game").as_path()));
    let mut plan = harbour.plan("gone");
    plan.places[0].given = true;
    assert_eq!(*SetupRun::start(plan).state(), folder(Some((harbour.at("gone"), SetupReason::NoFolder))), "said, not passed over");
}

#[test]
fn a_relative_folder_is_remembered_whole() {
    // Below the working folder: the system's own may be on another drive, where no relative path leads.
    let here = std::env::current_dir().unwrap();
    let harbour = Harbour::in_folder(TempDir::new_in(&here).unwrap());
    let mut run = harbour.start("nowhere");
    run.take_folder(harbour.at("game").strip_prefix(&here).unwrap());
    assert_eq!(settled(&mut run), NEVER);
    let own = SetupChoices::read(&harbour.at("own/setup.ron")).unwrap().unwrap();
    assert!(own.folders["harbour"].is_absolute(), "{:?}", own.folders);
}

#[test]
fn no_steps_or_steps_that_do_not_read_are_a_failure_not_an_end() {
    let harbour = Harbour::new();
    for (plan, words) in [
        (SetupPlan { steps: Vec::new(), ..harbour.plan("game") }, "none"),
        (SetupPlan { faults: vec!["steps.ron: a comma".into()], ..harbour.plan("game") }, "steps.ron: a comma"),
    ] {
        harbour.knots.store(4, SeqCst);
        let mut run = SetupRun::start(plan);
        let failed = SetupState::Failed { step: String::new(), reason: SetupReason::Records(words.into()), usable: false, skip: false };
        assert_eq!(*run.state(), failed);
        run.start_without();
        run.try_again();
        assert_eq!(settled(&mut run), failed);
    }
}

#[test]
fn work_that_kept_everything_and_then_failed_is_unfinished_at_the_next_start() {
    let harbour = Harbour::new();
    harbour.knots.store(4, SeqCst);
    let spoil = |plan: &mut SetupPlan, end: fn() -> Result<(), SetupError>| {
        plan.verbs = SetupVerbs::default().with("mend", |_| SetupCheck::Done, move |_, _| end());
        plan.again = true;
    };
    let mut plan = harbour.plan("game");
    spoil(&mut plan, || Err(SetupError::Failed("a knot slipped".into())));
    let mut run = SetupRun::start(plan);
    assert_eq!(*run.state(), SetupState::Ready { why: SetupWhy::Again, without: true });
    run.prepare();
    let reason = SetupReason::Said("a knot slipped".into());
    assert_eq!(settled(&mut run), SetupState::Failed { step: "nets".into(), reason, usable: true, skip: false });
    assert_eq!(run.failed_folders(), ["harbour"]);
    let stopped = SetupState::Ready { why: SetupWhy::Stopped, without: true };
    let mut run = harbour.start("game");
    assert_eq!(*run.state(), stopped, "its check says done");
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
    assert_eq!(*harbour.start("game").state(), DONE);
    // Done over, and stopped on the way.
    let mut plan = harbour.plan("game");
    spoil(&mut plan, || Err(SetupError::Stopped));
    let mut run = SetupRun::start(plan);
    run.prepare();
    assert_eq!(settled(&mut run), stopped);
}

#[test]
fn a_failure_the_player_starts_with_is_asked_for_again_only_for_other_content() {
    // The work fails after it kept what it has (`kept`), or before: then the old products are there, for something else.
    for kept in [true, false] {
        let harbour = Harbour::new();
        let start = |content: &'static str, again: bool, broken: bool| {
            let mut plan = harbour.plan("game");
            let verb = move |_: &_, _: &_| if broken { Err(SetupError::Failed("a knot slipped".into())) } else { Ok(()) };
            let check = move |_: &_| if kept || !broken { SetupCheck::Done } else { SetupCheck::Changed { usable: true } };
            plan.verbs = SetupVerbs::default().with("mend", check, verb).made_from("mend", move |folders| folders.get("harbour").map(|_| content.to_owned()));
            plan.again = again;
            SetupRun::start(plan)
        };
        let reads_the_failure = |content, again| {
            let mut run = start(content, again, true);
            assert!(matches!(run.state(), SetupState::Ready { .. }), "{:?}", run.state());
            run.prepare();
            assert!(matches!(settled(&mut run), SetupState::Failed { usable: true, .. }));
            run
        };
        // Quitting on the page is no answer: it asks again.
        drop(reads_the_failure("herring", true));
        assert_eq!(*start("herring", false, true).state(), SetupState::Ready { why: SetupWhy::Stopped, without: true });
        reads_the_failure("herring", false).start_without();
        assert_eq!(*start("herring", false, true).state(), DONE, "kept {kept}");
        // Leaving it for later on the first page is no answer either.
        let mut run = start("herring", true, true);
        assert_eq!(*run.state(), SetupState::Ready { why: SetupWhy::Again, without: true });
        run.start_without();
        assert_eq!(*start("herring", false, true).state(), DONE);
        if !kept {
            let changed = SetupState::Ready { why: SetupWhy::Changed, without: true };
            assert_eq!(*start("cod", false, true).state(), changed, "other content");
        }
        // Done over, and left on the failure page: asked for again, until it works.
        drop(reads_the_failure("herring", true));
        let mut run = start("herring", false, false);
        assert_eq!(*run.state(), SetupState::Ready { why: SetupWhy::Stopped, without: true });
        run.prepare();
        assert_eq!(settled(&mut run), DONE);
    }
}

#[test]
fn a_file_stands_for_its_folder_and_another_folder_may_be_taken() {
    let harbour = Harbour::new();
    let mut run = harbour.start("game");
    run.change_folder("harbour");
    run.keep_folder();
    assert_eq!(*run.state(), NEVER);
    run.change_folder("harbour");
    fs::write(harbour.at("empty/old.dat"), "").unwrap();
    run.take_folder(harbour.at("empty/old.dat"));
    assert_eq!(settled(&mut run), NEVER);
    assert_eq!(run.folders().get("harbour"), Some(harbour.at("empty").as_path()));
}

#[test]
fn another_folder_is_taken_when_all_is_ready_and_back_leaves_everything_as_it_was() {
    let harbour = Harbour::new();
    let (own, game, empty) = (harbour.at("own/setup.ron"), harbour.at("game"), harbour.at("empty"));
    let mut run = harbour.start("game");
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
    let kept = fs::read_to_string(&own).unwrap();
    let there = |run: &SetupRun| run.folders().get("harbour").map(Path::to_path_buf);
    run.change_folder("harbour");
    assert_eq!((run.state(), there(&run)), (&folder(None), Some(game.clone())));
    run.keep_folder();
    assert_eq!(*run.state(), DONE);
    // Refused, twice: the old one is still there to go back to, and nothing was looked at or written.
    harbour.changed.store(true, SeqCst);
    run.change_folder("harbour");
    for _ in 0..2 {
        run.take_folder(&empty);
        assert_eq!(settled(&mut run), folder(Some((empty.clone(), SetupReason::Lacks("the bell".into())))));
    }
    run.keep_folder();
    assert_eq!((run.state(), there(&run), fs::read_to_string(&own).unwrap()), (&DONE, Some(game), kept));
    // A good one: everything is looked at again.
    fs::write(harbour.at("empty/old.dat"), "").unwrap();
    run.change_folder("harbour");
    run.take_folder(&empty);
    assert_eq!(*run.state(), SetupState::Checking);
    assert_eq!((settled(&mut run), there(&run)), (SetupState::Ready { why: SetupWhy::Changed, without: true }, Some(empty.clone())));
    assert_eq!(harbour.start("game").folders().get("harbour"), Some(empty.as_path()), "remembered");
}

#[test]
fn back_from_another_folder_is_the_failure_it_was_and_none_is_taken_while_work_runs() {
    let harbour = Harbour::new();
    harbour.trouble.store(1, SeqCst);
    let mut run = harbour.start("game");
    run.prepare();
    let failed = settled(&mut run);
    assert!(matches!(failed, SetupState::Failed { .. }));
    run.change_folder("harbour");
    run.keep_folder();
    assert_eq!(*run.state(), failed);
    harbour.slow.store(true, SeqCst);
    run.try_again();
    run.change_folder("harbour");
    assert_eq!(*run.state(), SetupState::Working);
    run.stop();
    run.change_folder("harbour");
    assert_eq!(*run.state(), SetupState::Stopping);
}

#[test]
fn found_and_one_press_does_it_and_the_next_start_has_nothing_to_do() {
    let harbour = Harbour::new();
    let mut run = harbour.start("game");
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
    assert_eq!(*harbour.start("game").state(), DONE);
}

#[test]
fn a_failure_or_a_panic_is_told_and_another_try_goes_on_from_there() {
    for (trouble, reason) in [(1, SetupReason::Said("the rope broke".into())), (2, SetupReason::Panicked("a wave".into()))] {
        let harbour = Harbour::new();
        harbour.knots.store(1, SeqCst);
        harbour.trouble.store(trouble, SeqCst);
        let mut run = harbour.start("game");
        run.prepare();
        assert_eq!(settled(&mut run), SetupState::Failed { step: "nets".into(), reason, usable: false, skip: false });
        assert_eq!(harbour.knots.load(SeqCst), 1);
        run.start_without();
        assert!(matches!(run.state(), SetupState::Failed { .. }), "not usable");
        run.try_again();
        assert_eq!(settled(&mut run), DONE);
    }
}

#[test]
fn it_stops_when_asked_and_goes_on_from_there_another_day() {
    let harbour = Harbour::new();
    harbour.slow.store(true, SeqCst);
    let mut run = harbour.start("game");
    run.prepare();
    until(&mut run, |run| run.now().fraction == 0.5);
    assert_eq!((run.now().stage.as_str(), run.now().minutes), ("Knots", None));
    run.stop();
    assert_eq!(*run.state(), SetupState::Stopping);
    let stopped = SetupState::Ready { why: SetupWhy::Stopped, without: false };
    assert_eq!((settled(&mut run), harbour.knots.load(SeqCst)), (stopped.clone(), 2));
    run.prepare();
    drop(run);
    let mut run = harbour.start("game");
    assert_eq!(*run.state(), stopped);
    harbour.slow.store(false, SeqCst);
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
}

#[test]
fn a_changed_step_says_so_may_be_left_and_runs() {
    let harbour = Harbour::new();
    harbour.knots.store(4, SeqCst);
    harbour.changed.store(true, SeqCst);
    let changed = SetupState::Ready { why: SetupWhy::Changed, without: true };
    let mut run = harbour.start("game");
    assert_eq!(*run.state(), changed);
    run.start_without();
    assert_eq!(*run.state(), SetupState::Finished { complete: false });
    let mut run = harbour.start("game");
    assert_eq!(*run.state(), changed);
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
}

#[test]
fn one_more_step_is_one_more_record() {
    let mut harbour = Harbour::new();
    harbour.more = r#"
        define(kind: "ui.setup_step", id: "charts", value: (label: "Charts", order: 1, required: false, kind: Folder())),
        define(kind: "ui.setup_step", id: "sails", value: (label: "Sails", order: 3, kind: Work(run: "mend", needs: ["nets", "harbour"]))),"#;
    let mut run = harbour.start("game");
    assert_eq!(*run.state(), SetupState::Folder { step: "charts".into(), refused: None });
    assert!(run.may_skip());
    run.skip();
    run.prepare();
    assert_eq!(settled(&mut run), SetupState::Finished { complete: false });
    assert_eq!(*harbour.start("game").state(), SetupState::Finished { complete: false }, "not asked for again");
}

#[test]
fn an_unknown_verb_is_an_issue_and_a_failure_only_where_the_step_is_required() {
    let mut harbour = Harbour::new();
    harbour.knots.store(4, SeqCst);
    let reason = SetupReason::UnknownVerb("fly".into());
    harbour.more = r#"define(kind: "ui.setup_step", id: "gulls", value: (label: "Gulls", required: false, kind: Work(run: "fly"))),"#;
    let mut run = harbour.start("game");
    assert_eq!(run.take_issues(), [("gulls".into(), reason.clone())]);
    assert_eq!(*run.state(), SetupState::Finished { complete: false });
    harbour.more = r#"define(kind: "ui.setup_step", id: "gulls", value: (label: "Gulls", kind: Work(run: "fly"))),"#;
    assert_eq!(*harbour.start("game").state(), SetupState::Failed { step: "gulls".into(), reason, usable: false, skip: false });
}

/// What the work is compared with does not read: said at once, not taken for work never done, and looked at again on "try again".
#[test]
fn a_check_that_fails_says_why_and_try_again_looks_again() {
    let harbour = Harbour::new();
    let (torn, bound) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicU32::new(0)));
    let (list, count) = (torn.clone(), bound.clone());
    let check = move |_: &_| if list.load(SeqCst) { Err(SetupReason::Said("line 3 is torn".into())) } else { Ok(SetupCheck::Done) };
    let action = move |_: &_, _: &_| {
        count.fetch_add(1, SeqCst);
        Ok(())
    };
    let mut run = SetupRun::start(SetupPlan { verbs: SetupVerbs::default().with("mend", check, action), ..harbour.plan("game") });
    assert!(matches!(run.state(), SetupState::Failed { reason: SetupReason::Said(words), usable: false, skip: false, .. } if words == "line 3 is torn"), "{:?}", run.state());
    run.try_again();
    assert!(matches!(settled(&mut run), SetupState::Failed { .. }), "still torn");
    torn.store(false, SeqCst);
    run.try_again();
    assert_eq!(settled(&mut run), SetupState::Finished { complete: true });
    assert_eq!(bound.load(SeqCst), 0, "no work for it");
}

#[test]
fn an_unreadable_choices_file_is_told_and_kept() {
    let harbour = Harbour::new();
    fs::create_dir(harbour.at("own")).unwrap();
    fs::write(harbour.at("own/setup.ron"), "scribble").unwrap();
    let mut run = harbour.start("game");
    assert!(matches!(run.take_issues()[..], [(_, SetupReason::File(_))]));
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
    assert_eq!(fs::read_to_string(harbour.at("own/setup.broken.ron")).unwrap(), "scribble");
}

#[test]
fn the_folder_list_reads_off_the_frame() {
    let harbour = Harbour::new();
    let mut browser = FolderBrowser::default();
    browser.open(FolderSpot::Near(harbour.at("no/such/place")));
    let start = Instant::now();
    while !browser.poll() {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::yield_now();
    }
    let page = browser.page().unwrap();
    assert_eq!(page.at.as_deref(), Some(harbour.dir.path()));
    assert_eq!(page.folders, [harbour.at("empty"), harbour.at("game")]);
    assert_eq!(page.up, harbour.dir.path().parent().map(|p| FolderSpot::In(p.into())));
}

/// A harbour that is there, but without the oars a whole one has.
const OARS: (&str, &str) = (r#"missing: "the bell""#, r#"missing: "the bell", expects: [(path: "oars.dat")]"#);

#[test]
fn a_whole_folder_found_later_comes_before_one_that_lacks_something() {
    let harbour = Harbour::new();
    fs::create_dir_all(harbour.at("copy/quay")).unwrap();
    fs::write(harbour.at("copy/quay/bell.dat"), "").unwrap();
    let start = |whole: &str, given: bool| {
        fs::remove_file(harbour.at("game/oars.dat")).ok();
        fs::remove_file(harbour.at("copy/oars.dat")).ok();
        if !whole.is_empty() {
            fs::write(harbour.at(whole).join("oars.dat"), "").unwrap();
        }
        let mut plan = harbour.plan_of(&STEPS.replacen(OARS.0, OARS.1, 1), "copy");
        plan.places[0].given = given;
        plan.places.push(SetupPlace { path: harbour.at("game"), given: false, ..plan.places[0].clone() });
        let run = SetupRun::start(plan);
        (run.folders().get("harbour").map(Path::to_path_buf), run.lacking("harbour").len())
    };
    assert_eq!(start("game", false), (Some(harbour.at("game")), 0), "the whole one");
    assert_eq!(start("copy", false), (Some(harbour.at("copy")), 0));
    assert_eq!(start("", false), (Some(harbour.at("copy")), 1), "none is whole: the first");
    assert_eq!(start("game", true), (Some(harbour.at("copy")), 1), "what the host was given stays");
}

#[test]
fn a_failure_does_not_name_what_came_meanwhile() {
    let harbour = Harbour::new();
    let mut run = SetupRun::start(harbour.plan_of(&STEPS.replacen(OARS.0, OARS.1, 1), "game"));
    assert_eq!(run.lacking("harbour"), ["oars.dat"]);
    fs::write(harbour.at("game/oars.dat"), "").unwrap();
    harbour.trouble.store(1, SeqCst);
    run.prepare();
    assert!(matches!(settled(&mut run), SetupState::Failed { .. }));
    assert!(run.lacking("harbour").is_empty());
}
