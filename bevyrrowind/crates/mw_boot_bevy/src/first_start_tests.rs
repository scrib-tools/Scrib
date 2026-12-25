//! The first start over made-up folders, the shipped records and a made-up bake.

use std::fs;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::{Duration, Instant};

use sf_bake::{Manifest, ProductKey};
use sf_ui::Localizer;
use sf_ui::setup_parts::{PartState, SetupPartDef};
use sf_ui::setup::{SetupKind, SetupReason, SetupRun, SetupState, SetupStep, SetupWhy};
use tempfile::TempDir;

use super::*;

/// The tests' own user data folder: the profile is selected once in a process, and never the player's.
static USER: LazyLock<TempDir> = LazyLock::new(|| {
    let dir = TempDir::new().unwrap();
    mods::select(mods::Selection { user_data: Some(dir.path().to_path_buf()), profile: mw_mods::DEFAULT_PROFILE.into() });
    dir
});

pub(crate) fn words() -> Localizer {
    let text = mw_base::GAME.text("l10n/en/bevyrrowind.ftl");
    let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
    let source = sf_ui::L10nSource { mod_id: "test".into(), locale: en.clone(), path: "en.ftl".into(), text };
    let (words, issues) = Localizer::build(&[en], &[source], false);
    assert!(issues.is_empty(), "{issues:?}");
    words
}

/// A machine with a complete copy (`game`), one without its archive (`half`) and no copy at all (`empty`).
/// One machine at a time: `mods::profile_identity` is the process's last content, and a second test's would take its place.
static ALONE: Mutex<()> = Mutex::new(());

pub(crate) struct Machine {
    dir: TempDir,
    _alone: MutexGuard<'static, ()>,
    /// Bakes that ran, and what the next ones say.
    baked: Arc<AtomicU32>,
    fault: Option<&'static str>,
}

impl Machine {
    pub(crate) fn new() -> Self {
        LazyLock::force(&USER);
        let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = TempDir::new().unwrap();
        for (folder, files) in [("game", vec!["Morrowind.esm", "Morrowind.bsa"]), ("half", vec!["Morrowind.esm"]), ("empty", vec![])] {
            let data = dir.path().join(folder).join("Data Files");
            fs::create_dir_all(&data).unwrap();
            for file in files {
                fs::write(data.join(file), "").unwrap();
            }
        }
        Self { dir, _alone: alone, baked: Arc::default(), fault: None }
    }

    pub(crate) fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }

    pub(crate) fn plan(&self, candidates: &[(Origin, &str)], again: bool) -> (SetupPlan, Prepared) {
        let (cache, baked, fault) = (self.at("bake"), self.baked.clone(), self.fault);
        let store = cache.clone();
        let bake = move |install: &MorrowindInstall, progress: &Progress| -> Result {
            progress.begin("content", 0);
            let fingerprint = mods::load_content(install, false)?.fingerprint;
            progress.begin("models", 1);
            baked.fetch_add(1, SeqCst);
            let store = Store::open(&store)?;
            let exterior = mw_world::ids::exterior();
            let mut made = Manifest::default();
            for (step, subject) in [(sf_world::bake::DIR_STEP, exterior.as_str().to_owned()), (sf_terrain::bake::TILE_STEP, format!("{}|0|0|0", exterior.as_str()))] {
                made.products.insert(ProductKey::new(step, &subject), store.put(subject.as_bytes(), false)?);
            }
            let profile = mw_bake::profile_name(install);
            if !progress.wants("map") {
                store.save_without(&profile, &made, mw_bake::early::steps_of("map"), &Digest(fingerprint))?;
                return Ok(());
            }
            progress.begin_work("map");
            store.save_manifest(&profile, &made)?;
            store.save_profile_fingerprint(&profile, &Digest(fingerprint))?;
            fault.map_or(Ok(()), |fault| Err(fault.into()))
        };
        let candidates = candidates.iter().map(|(origin, path)| Candidate { origin: origin.clone(), path: self.at(path) }).collect();
        plan_on(Host { user: Some(self.at("user")), cache: Some(cache), candidates, bake: Box::new(bake) }, again)
    }

    pub(crate) fn start(&self, place: &str) -> SetupRun {
        SetupRun::start(self.plan(&[(Origin::Steam, place)], false).0)
    }

    fn prepared(&self) -> SetupRun {
        let mut run = self.start("game");
        run.prepare();
        settled(&mut run);
        run
    }
}

/// The parts of the bake in the shipped record.
pub(crate) fn shipped_parts() -> Vec<SetupPartDef> {
    let (steps, _) = steps();
    steps.into_iter().find_map(|s| if let SetupKind::Work { parts, .. } = s.def.kind { Some(parts) } else { None }).unwrap()
}

fn settled(run: &mut SetupRun) -> SetupState {
    let start = Instant::now();
    while matches!(run.state(), SetupState::Checking | SetupState::Working | SetupState::Stopping) {
        assert!(start.elapsed() < Duration::from_secs(120), "still {:?}", run.state());
        run.poll();
        std::thread::sleep(Duration::from_millis(1));
    }
    run.state().clone()
}

fn wants(refused: Option<(PathBuf, SetupReason)>) -> SetupState {
    SetupState::Folder { step: FOLDER_STEP.into(), refused }
}

const DONE: SetupState = SetupState::Finished { complete: true };

#[test]
fn the_shipped_steps_read_and_every_phase_of_the_bake_has_its_stage_and_its_words() {
    let (steps, faults) = steps();
    assert!(faults.is_empty(), "{faults:?}");
    let words = words();
    let said = |key: &str| assert!(words.has(key), "bevyrrowind.ftl has no line `{key} = ...`");
    for SetupStep { def, .. } in &steps {
        said(&def.label);
        said(&def.note);
    }
    let [SetupKind::Folder { missing, .. }, SetupKind::Work { run, needs, stages, .. }] = &steps.iter().map(|s| s.def.kind.clone()).collect::<Vec<_>>()[..] else {
        panic!("{steps:?}")
    };
    said(missing);
    assert_eq!((steps[0].id.as_str(), run.as_str(), needs[0].as_str()), (FOLDER_STEP, BAKE_VERB, FOLDER_STEP));
    for stage in stages {
        said(&stage.label);
    }
    for part in shipped_parts() {
        said(&part.label);
        assert_eq!(part.can_wait, !part.without.is_empty(), "{}", part.id);
        if part.can_wait {
            said(&part.without);
        }
    }
    for origin in [Origin::Explicit, Origin::Environment, Origin::Registry(String::new()), Origin::Steam] {
        said(&places(vec![Candidate { origin, path: PathBuf::new() }])[0].origin);
    }
    // The phases `bake::run` tells, in its order.
    let code = include_str!("bake.rs");
    let code = &code[code.find("pub fn run(").unwrap()..];
    let phases: Vec<_> = code
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("phase(\"").or_else(|| line.trim_start().strip_prefix("progress.begin(\"")))
        .map(|rest| rest.split('"').next().unwrap())
        .collect();
    // The look over a part has a function of its own, and comes when the content is read.
    assert_eq!((stages[1].id.as_str(), code.matches("begin(LOOK_STAGE").count()), (sf_ui::progress::LOOK_STAGE, 1));
    assert_eq!(stages.iter().map(|s| s.id.as_str()).filter(|id| *id != sf_ui::progress::LOOK_STAGE).collect::<Vec<_>>(), phases);
}

#[test]
fn a_start_without_a_copy_asks_for_it_and_refuses_a_folder_without_the_content_file() {
    let machine = Machine::new();
    let mut run = machine.start("nowhere");
    assert_eq!(*run.state(), wants(None));
    for (folder, reason) in [
        ("missing", SetupReason::NoFolder),
        ("empty", SetupReason::Lacks("setup-morrowind-missing".into())),
    ] {
        run.take_folder(machine.at(folder));
        assert_eq!(settled(&mut run), wants(Some((machine.at(folder), reason))));
    }
    run.take_folder(machine.at("game/Data Files"));
    assert_eq!(settled(&mut run), SetupState::Ready { why: SetupWhy::Never, without: false });
    assert!(run.lacking(FOLDER_STEP).is_empty());
}

/// Its files may lie unpacked in the folder: the game plays then.
#[test]
fn a_copy_without_its_archives_is_told_so_and_can_be_prepared() {
    let machine = Machine::new();
    let ready = SetupState::Ready { why: SetupWhy::Never, without: false };
    let mut run = machine.start("nowhere");
    for (folder, lacks) in [("half/Data Files", "Morrowind.bsa"), ("half", "Data Files/Morrowind.bsa")] {
        run.take_folder(machine.at(folder));
        assert_eq!((settled(&mut run), run.lacking(FOLDER_STEP)), (ready.clone(), [lacks.to_owned()].as_slice()));
        run.change_folder(FOLDER_STEP);
    }
    run.keep_folder();
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
}

#[test]
fn a_copy_without_its_archives_that_is_prepared_goes_straight_to_the_menu() {
    let machine = Machine::new();
    // An add-on's content file without its archive, too.
    fs::write(machine.at("half/Data Files/Tribunal.esm"), "").unwrap();
    let mut run = machine.start("half");
    assert_eq!(run.lacking(FOLDER_STEP), ["Data Files/Morrowind.bsa", "Data Files/Tribunal.bsa"]);
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
    assert_eq!(*machine.start("half").state(), DONE);
    let given = SetupRun::start(machine.plan(&[(Origin::Explicit, "half"), (Origin::Steam, "game")], false).0);
    assert_eq!((given.state(), given.folders().get(FOLDER_STEP)), (&DONE, Some(machine.at("half").as_path())));
    assert_eq!(machine.baked.load(SeqCst), 1);
}

#[test]
fn a_folder_given_at_the_start_is_refused_and_not_passed_over() {
    let machine = Machine::new();
    let run = SetupRun::start(machine.plan(&[(Origin::Explicit, "empty"), (Origin::Steam, "game")], false).0);
    assert_eq!(*run.state(), wants(Some((machine.at("empty"), SetupReason::Lacks("setup-morrowind-missing".into())))));
}

#[test]
fn the_folder_chosen_is_found_by_the_next_start_and_by_every_command() {
    let machine = Machine::new();
    let mut run = machine.start("nowhere");
    run.take_folder(machine.at("game"));
    settled(&mut run);
    drop(run);
    let run = machine.start("nowhere");
    assert_eq!(run.folders().get(FOLDER_STEP), Some(machine.at("game").as_path()));
    assert_eq!(*run.state(), SetupState::Ready { why: SetupWhy::Never, without: false });
    remember_folder(Some(&machine.at("user")));
    let remembered: Vec<_> = mw_install::candidates(None).into_iter().filter(|c| c.origin == Origin::Remembered).map(|c| c.path).collect();
    assert_eq!(remembered, [machine.at("game")]);
    assert!(places(mw_install::candidates(None)).iter().all(|p| p.path != machine.at("game")), "the choices' file says it");
}

#[test]
fn nothing_to_do_shows_nothing_and_hands_the_content_on() {
    let machine = Machine::new();
    assert_eq!(machine.prepared().state(), &DONE);
    let (plan, prepared) = machine.plan(&[(Origin::Steam, "game")], false);
    assert_eq!(*SetupRun::start(plan).state(), DONE);
    assert!(prepared.take(&machine.at("half")).is_none());
    assert!(prepared.take(&machine.at("game")).is_some(), "the game does not read it again");
    assert!(prepared.take(&machine.at("game")).is_none());
    // "Prepare again".
    let mut run = SetupRun::start(machine.plan(&[(Origin::Steam, "game")], true).0);
    assert_eq!(*run.state(), SetupState::Ready { why: SetupWhy::Again, without: true });
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
    assert_eq!(machine.baked.load(SeqCst), 2);
}

#[test]
fn the_parts_of_the_world_are_listed_with_what_the_store_holds_of_each() {
    let machine = Machine::new();
    let missing = machine.start("game").parts();
    assert_eq!(missing.len(), shipped_parts().len());
    assert!(missing.iter().all(|p| p.state == PartState::Missing), "{missing:#?}");
    machine.prepared();
    // A later start says the same of what is there, before anything runs.
    let parts = machine.start("game").parts();
    assert!(parts.iter().all(|p| p.state == PartState::Ready), "{parts:#?}");
    let stock = |id: &str| parts.iter().find(|p| p.id == id).unwrap().stock.unwrap();
    assert_eq!((stock("ground").count, stock("models").count), (2, 0));
    assert!(stock("ground").bytes > 0);
}

#[test]
fn changed_content_is_the_same_screen_and_the_older_data_can_be_used() {
    let machine = Machine::new();
    machine.prepared();
    let changed = |without| SetupState::Ready { why: SetupWhy::Changed, without };
    fs::write(machine.at("game/Data Files/Morrowind.esm"), "another").unwrap();
    let mut run = machine.start("game");
    assert_eq!(*run.state(), changed(true));
    run.start_without();
    assert_eq!(*run.state(), SetupState::Finished { complete: false });
    assert_eq!(*machine.start("game").state(), changed(true), "asked for again");
    // One more content file in the game's own list is another profile: there is nothing under its name yet.
    fs::write(machine.at("game/Morrowind.ini"), "[Game Files]\nGameFile0=Morrowind.esm\nGameFile1=New.esp\n").unwrap();
    assert_eq!(*machine.start("game").state(), changed(false));
}

/// BG-590: the content is the same, but an update of the game reads another format.
#[test]
fn data_of_another_format_is_prepared_again_and_not_played_with() {
    let machine = Machine::new();
    machine.prepared();
    let profile = mw_bake::profile_name(&MorrowindInstall::open(&machine.at("game")).unwrap());
    let store = Store::open(machine.at("bake")).unwrap();
    let mut made = store.load_manifest(&profile).unwrap();
    // The mark of a movement graph and a format no build ever writes.
    let mut graph = b"SFAG".to_vec();
    graph.extend(u32::MAX.to_le_bytes());
    made.products.insert(ProductKey::new("animgraph.compile", "people"), store.put(&graph, false).unwrap());
    store.save_manifest(&profile, &made).unwrap();
    let mut run = machine.start("game");
    assert_eq!(*run.state(), SetupState::Ready { why: SetupWhy::Changed, without: false }, "asked for, and no way past it");
    run.prepare();
    assert_eq!(settled(&mut run), DONE);
    assert_eq!(*machine.start("game").state(), DONE);
}

/// BG-571: a mod list edited by hand with a typing mistake is no first start.
#[test]
fn a_mod_list_with_a_typing_mistake_is_named_and_read_again_when_it_is_repaired() {
    let machine = Machine::new();
    machine.prepared();
    let list = mw_mods::UserDirs::detect(Some(USER.path())).unwrap().profiles().join(format!("{}.toml", mw_mods::DEFAULT_PROFILE));
    fs::create_dir_all(list.parent().unwrap()).unwrap();
    let before = fs::read(&list).ok();
    fs::write(&list, "enabled = [\n  \"morrowind\n]\n").unwrap();
    let mut run = machine.start("game");
    let state = run.state().clone();
    match before {
        Some(bytes) => fs::write(&list, bytes).unwrap(),
        None => fs::remove_file(&list).unwrap(),
    }
    let SetupState::Failed { step, reason: SetupReason::Said(words), usable: false, skip: false } = state else { panic!("{state:?}") };
    assert_eq!(step, "world");
    assert!(words.contains("line 2") && words.contains(mw_mods::DEFAULT_PROFILE), "{words}");
    run.try_again();
    assert_eq!(settled(&mut run), DONE);
    assert_eq!(machine.baked.load(SeqCst), 1, "nothing is made anew");
}

/// Closed or stopped while the distance is made: the game may start on what is there. Before the start point nothing is there yet.
#[test]
fn a_bake_that_ended_behind_its_start_point_can_be_played_and_one_before_it_cannot() {
    let machine = Machine::new();
    assert_eq!(*machine.start("game").state(), SetupState::Ready { why: SetupWhy::Never, without: false });
    machine.prepared();
    // As `mw_bake::early::may_start` leaves it, on a first bake.
    let install = MorrowindInstall::open(machine.at("game")).unwrap();
    let (store, profile) = (Store::open(machine.at("bake")).unwrap(), mw_bake::profile_name(&install));
    let made = store.load_manifest(&profile).unwrap();
    fs::remove_dir_all(machine.at("bake/profiles")).unwrap();
    assert_eq!(*machine.start("game").state(), SetupState::Ready { why: SetupWhy::Never, without: false }, "before it");
    store.save_early(&profile, &made, &mw_bake::early::LATER).unwrap();
    assert_eq!(*machine.start("game").state(), SetupState::Ready { why: SetupWhy::Changed, without: true }, "behind it");
}

#[test]
fn a_failure_the_player_starts_with_asks_again_only_for_other_content_or_when_asked_to() {
    let mut machine = Machine::new();
    machine.fault = Some("1 of 9 models failed");
    let failed = SetupState::Failed { step: "world".into(), reason: SetupReason::Said("1 of 9 models failed".into()), usable: true, skip: false };
    // Left on its page: no answer.
    assert_eq!(*machine.prepared().state(), failed);
    let mut run = machine.start("game");
    assert_eq!(*run.state(), SetupState::Ready { why: SetupWhy::Stopped, without: true });
    run.prepare();
    assert_eq!(settled(&mut run), failed);
    run.start_without();
    assert_eq!(*machine.start("game").state(), DONE);
    let again = SetupRun::start(machine.plan(&[(Origin::Steam, "game")], true).0);
    assert_eq!(*again.state(), SetupState::Ready { why: SetupWhy::Again, without: true });
    fs::write(machine.at("game/Data Files/Morrowind.esm"), "another").unwrap();
    assert_eq!(*machine.start("game").state(), SetupState::Ready { why: SetupWhy::Changed, without: true });
}

#[test]
fn the_next_start_gets_the_same_arguments_and_goes_round_no_circle() {
    let next = |args: &[&str], setup, folder: Option<&str>| {
        let args = restart_args(args.iter().map(Into::into), setup, folder.map(Path::new));
        args.into_iter().map(|a| a.into_string().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(next(&[], Setup::Skip, None), ["--setup", "skip"]);
    let kept = ["--profile", "night", "--morrowind", "old", "--user-data=here"];
    assert_eq!(next(&kept, Setup::Again, None), ["--profile", "night", "--morrowind", "old", "--user-data=here", "--setup", "again"]);
    let chosen = ["--profile", "night", "--user-data=here", "--morrowind", "D:/new one", "--setup", "skip"];
    assert_eq!(next(&kept, Setup::Skip, Some("D:/new one")), chosen);
    // One start after the other: nothing doubles.
    assert_eq!(next(&chosen, Setup::Skip, Some("D:/new one")), chosen);
    assert_eq!(next(&["--setup=again", "--morrowind=old"], Setup::Skip, Some("new")), ["--morrowind", "new", "--setup", "skip"]);
    for setup in [Setup::Look, Setup::Again, Setup::Page, Setup::Skip] {
        assert_eq!(Setup::parse(setup.word()), Ok(setup));
    }
    assert!(Setup::parse("twice").is_err());
}

/// Off as shipped; a record of the game's turns it on, and the player's own value counts more than that.
#[test]
fn the_start_pages_switch_is_the_games_then_the_players() {
    let own = |value: &str| {
        let overrides = sf_tunables_bevy::overrides::parse_file(&format!("other.thing = 3\nui.setup.start_page = {value}\n")).unwrap();
        vec![OverrideSet { origin: "tunables.toml".into(), overrides }]
    };
    assert!(!start_page_on(&[]) && start_page_on(&own("true")) && !start_page_on(&own("7")));
    let mut db = RecordDb::new();
    sf_tunables_bevy::presets::register_kinds(&mut db).unwrap();
    let game = db.add_source("game", &[]);
    let line = r#"[define(kind: "sf.tunable", id: "ui.setup.start_page", value: (value: true, source: "a test"))]"#;
    let outcome = sf_records::apply_record_file(&mut db, game, line, sf_records::RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert!(switched(&db, &[]) && !switched(&db, &own("false")));
    // Where it is asked: never after the page itself, always with the flag.
    let way = |setup: Setup| (setup.opens_page(|| false), setup.opens_page(|| true));
    assert_eq!([Setup::Look, Setup::Again, Setup::Page, Setup::Skip].map(way), [(false, true), (false, true), (true, true), (false, false)]);
}

#[test]
#[ignore = "measurement: what the switch costs a start"]
fn measure_the_start_pages_switch() {
    let start = Instant::now();
    let on = start_page_on(&[]);
    println!("start page: {on}, read in {:?}", start.elapsed());
}

#[test]
fn a_part_left_for_later_is_known_to_the_next_start_which_plays_and_makes_it_once_taken_back() {
    let machine = Machine::new();
    let map = |run: &SetupRun| run.parts().into_iter().find(|p| p.id == "map").unwrap().state;
    let mut run = machine.start("game");
    assert!(run.leave("world", "map") && !run.leave("world", "ground"));
    run.prepare();
    // The made-up bake tells of no other part's work, so those are asked for again; the store itself says what it is.
    settled(&mut run);
    let run = machine.start("game");
    assert_eq!(map(&run), PartState::Left);
    assert!(matches!(run.state(), SetupState::Ready { without: true, .. }), "{:?}", run.state());
    let mut run = machine.start("game");
    assert!(run.take_back("world", "map"));
    run.prepare();
    assert_eq!((settled(&mut run), map(&run)), (DONE, PartState::Ready));
}
