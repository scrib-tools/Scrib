//! The test player (`playtests/*.ron`) fights the brute: twice the same, by its skill file, and how often it wins.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use sf_physics_bevy::Physics;
use sf_playtest::{EventLog, Playthrough, Skill, Start, State};
use sf_playtest_bevy::{Playtest, PlaytestPlugin, begin};
use sf_save_bevy::SaveConfig;

use super::*;

/// After the last step the run goes on so long: a death's screen belongs to the log.
const AFTER: u32 = 240;

/// The files of `playtests/duel.ron`, played by `skill`.
fn duel(skill: &str, seed: u64) -> (Playthrough, Skill) {
    let content = Content::load("duel").expect("the sample's files load");
    let mut play = Playthrough::read(content.vfs(), "duel").expect("the playthrough reads");
    play.seed = seed;
    (play, Skill::read(content.vfs(), skill).expect("the skill reads"))
}

/// Plays it to its end, one fixed tick per update.
fn play((play, skill): &(Playthrough, Skill)) -> (State, EventLog) {
    let (level, menu) = match &play.start {
        Start::Level(level) => (level.as_str(), false),
        Start::MainMenu => ("start", true),
    };
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::built(Content::load(level).expect("the level loads"), menu.then(|| folder.path()), menu, |app| {
        app.add_plugins(PlaytestPlugin::<Physics>::default()).insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        if let Some(mut saves) = app.world_mut().get_resource_mut::<SaveConfig>() {
            // A file written beside the game is done when the disk is, not at a tick.
            saves.background = false;
        }
    });
    begin(run.app.world_mut(), play, skill).expect("every step has its verb");
    let test = |r: &Run| (r.app.world().resource::<Playtest>().state().clone(), r.app.world().resource::<Playtest>().log().clone());
    while test(&run).0 == State::Running {
        run.app.update();
    }
    let state = test(&run).0;
    for _ in 0..AFTER {
        run.app.update();
    }
    (state, test(&run).1)
}

fn lines(log: &EventLog) -> String {
    log.0.iter().flat_map(|e| [e.to_string(), "\n".to_owned()]).collect()
}

fn same(one: &EventLog, other: &EventLog) {
    if let Some(d) = one.difference(other) {
        panic!("the runs part at {d}\n{}", lines(one));
    }
}

#[test]
fn one_fight_runs_twice_the_same_and_another_seed_another_way() {
    for skill in ["careful", "careless"] {
        let files = duel(skill, 1);
        let (state, log) = play(&files);
        assert!(log.0.len() > 3, "{state:?}\n{}", lines(&log));
        let (again, second) = play(&files);
        same(&log, &second);
        assert_eq!(state, again);
        let other = log.difference(&play(&duel(skill, 2)).1).expect("another seed is another fight");
        println!("{skill}, seed 2 parts at {other}");
        println!("{skill}: {state:?}\n{}", lines(&log));
    }
}

/// `playtests/job.ron`: new game, the job taken, the brute beaten, the medal paid, kept by a save, by a load and by Continue.
#[test]
fn the_job_is_played_from_the_main_menu_to_the_medal_twice_the_same() {
    let content = Content::load("start").expect("the sample's files load");
    let file = Playthrough::read(content.vfs(), "job").expect("the playthrough reads");
    let skill = Skill::read(content.vfs(), &file.skill).expect("the skill reads");
    let files = (file, skill);
    let (state, log) = play(&files);
    assert_eq!(state, State::Passed, "\n{}", lines(&log));
    println!("{}", lines(&log));
    same(&log, &play(&files).1);
}

/// Under a screen that pauses the game the limit counts on, and what is not on the screen is not found there.
#[test]
fn a_medal_nobody_was_paid_is_missed_in_the_open_list() {
    const PLAY: &str = r#"(description: "d", start: MainMenu, seed: 1, skill: "careful", steps: [
        (do: "choose", with: (row: "menu-new"), expect: [Screen("hud")], limit: 600),
        (do: "press", with: Key("gameplay.items"), expect: [Screen("items"), Says("item-medal")], limit: 120)])"#;
    let skill = duel("careful", 1).1;
    let files = |text: &str| (Playthrough::parse("p", text).expect("it reads"), skill.clone());
    let State::Failed(f) = play(&files(PLAY)).0 else { panic!("it passed") };
    assert!(f.step == 2 && f.why.contains("Medal") && f.why.contains("120"), "{f}");
    let refused = std::panic::catch_unwind(|| play(&files(&PLAY.replacen("gameplay.items", "gameplay.itms", 1))));
    let why = refused.expect_err("a key nobody has").downcast::<String>().expect("a message");
    assert!(why.contains("step 2") && why.contains("gameplay.itms"), "{why}");
}

#[test]
fn it_runs_the_same_beside_busy_threads() {
    let files = duel("careless", 2);
    let quiet = play(&files);
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        for _ in 0..2 * std::thread::available_parallelism().map_or(4, usize::from) {
            s.spawn(|| while !stop.load(Ordering::Relaxed) { std::hint::spin_loop(); });
        }
        let busy = std::panic::catch_unwind(|| play(&files));
        stop.store(true, Ordering::Relaxed);
        let busy = busy.expect("it plays");
        same(&quiet.1, &busy.1);
        assert_eq!(quiet.0, busy.0);
    });
}

const LOG: &str = "log|";

#[test]
#[ignore = "helper: a process of its own for `it_runs_the_same_in_another_process`"]
fn a_run_for_another_process() {
    lines(&play(&duel("careful", 3)).1).lines().for_each(|l| println!("{LOG}{l}"));
}

#[test]
fn it_runs_the_same_in_another_process() {
    let run = || {
        let exe = std::env::current_exe().expect("this test's exe");
        let out = Command::new(exe).args(["--exact", "playtest::a_run_for_another_process", "--ignored", "--nocapture"]).output().expect("it starts");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| Some(format!("{}\n", l.split_once(LOG)?.1))).collect::<String>()
    };
    let here = lines(&play(&duel("careful", 3)).1);
    assert!(here.lines().count() > 3);
    assert_eq!(run(), here);
    assert_eq!(run(), here);
}

#[test]
fn a_step_nobody_knows_is_refused_before_it_starts() {
    let (mut play, skill) = duel("careful", 1);
    play.steps[0].verb = "juggle".to_owned();
    let mut app = App::new();
    app.add_plugins(PlaytestPlugin::<Physics>::default());
    let e = begin(app.world_mut(), &play, &skill).unwrap_err();
    assert!(e.contains("step 1") && e.contains("juggle") && e.contains("fight"), "{e}");
}

/// The skill is read, not decoration: one that never swings beats nobody.
#[test]
fn who_never_swings_does_not_win() {
    let (play_file, mut skill) = duel("careful", 1);
    skill.swings.most = 0;
    let (state, log) = play(&(play_file, skill));
    assert!(matches!(state, State::Failed(_)) && !log.died("sample/brute", 0), "{state:?}");
}

#[test]
#[ignore = "measurement: how often each skill beats the brute, 20 seeds each"]
fn how_often_each_skill_wins() {
    const SEEDS: u32 = 20;
    for skill in ["careful", "careless"] {
        let mut won = 0;
        let (mut ends, mut taken) = (Vec::new(), Vec::new());
        for seed in 0..SEEDS {
            let (state, log) = play(&duel(skill, u64::from(seed)));
            won += u32::from(state == State::Passed);
            ends.push(log.0.iter().rfind(|e| matches!(e.what, sf_playtest::What::Died { .. })).map_or(0, |e| e.tick.0));
            taken.push(log.0.iter().filter(|e| matches!(&e.what, sf_playtest::What::Hit { on, .. } if on.name == "player")).count());
        }
        // Wilson's 95 % interval.
        let (n, p, z) = (f64::from(SEEDS), f64::from(won) / f64::from(SEEDS), 1.96_f64);
        let (mid, half) = ((p + z * z / (2.0 * n)) / (1.0 + z * z / n), z / (1.0 + z * z / n) * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt());
        ends.sort_unstable();
        taken.sort_unstable();
        println!("{skill}: {won} of {SEEDS} won ({:.0} %, 95 % interval {:.0} to {:.0} %); a death at tick {} to {}, blows taken {} to {}", p * 100.0, (mid - half) * 100.0, (mid + half) * 100.0, ends[0], ends[ends.len() - 1], taken[0], taken[taken.len() - 1]);
    }
}
