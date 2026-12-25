//! The test player (`playtests/*.ron`) fights the brute: twice the same, by its skill file, and how often it wins.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use sf_action_bevy::InputTaken;
use sf_physics_bevy::Physics;
use sf_camera_bevy::PlayerCamera;
use sf_playtest::{About, EventLog, Expect, Hands, Playthrough, Progress, Skill, Spot, Start, State, Step, Travel};
use sf_playtest_bevy::{
    Guide, Host, Jumps, Line, Listed, Now, Outcome, Play, Playtest, PlaytestAppExt, PlaytestPlugin, Rule, Tally, Verb, batch, begin, leave_unsaved,
};
use sf_save_bevy::{LoadRequest, SaveConfig};
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer};

use sf_combat_bevy::{Combatant, CombatantDied};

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

/// A life of the sample on a folder of its own; `more` adds to each app.
fn host(play: &Playthrough, more: impl Fn(&mut App)) -> impl FnMut() -> App {
    let (level, menu) = match &play.start {
        Start::Level(level) => (level.clone(), false),
        Start::MainMenu => ("start".to_owned(), true),
    };
    let folder = tempfile::tempdir().expect("a folder");
    move || {
        let run = Run::built(Content::load(&level).expect("the level loads"), menu.then(|| folder.path()), menu, |app| {
            app.add_plugins(PlaytestPlugin::<Physics>::default()).insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
            if let Some(mut saves) = app.world_mut().get_resource_mut::<SaveConfig>() {
                // A file written beside the game is done when the disk is, not at a tick.
                saves.background = false;
            }
            more(app);
        });
        run.app
    }
}

/// How `name` is played, its page about a failed step written to `reports`.
fn as_played<'a>(name: &'a str, (play, skill): &'a (Playthrough, Skill), reports: &'a Path) -> Play<'a> {
    Play { name, play, skill, reports, after: AFTER }
}

/// One run, whatever comes of it.
fn play(files: &(Playthrough, Skill)) -> (State, EventLog) {
    let run = as_played("once", files, Path::new("")).once(host(&files.0, |_| {})).expect("every step has its verb");
    (run.state, run.log)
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

/// `playtests/job.ron` and who plays it.
fn job() -> (Playthrough, Skill) {
    let content = Content::load("start").expect("the sample's files load");
    let file = Playthrough::read(content.vfs(), "job").expect("the playthrough reads");
    let skill = Skill::read(content.vfs(), &file.skill).expect("the skill reads");
    (file, skill)
}

/// New game, the job taken, the brute beaten, the medal paid, kept by a save, by a load and by Continue.
#[test]
fn the_job_is_played_from_the_main_menu_to_the_medal_twice_the_same() {
    let files = job();
    let (state, log) = play(&files);
    assert_eq!(state, State::Passed, "\n{}", lines(&log));
    println!("{}", lines(&log));
    same(&log, &play(&files).1);
}

/// A screen is seen as the frame shows it: what `Last` closes behind the picture is gone with the next one, on every run.
#[test]
fn what_is_closed_after_the_picture_is_gone_in_the_next() {
    let files = files(r#"(description: "d", start: Level("duel"), seed: 1, skill: "careful", steps: [
        (do: "press", with: Key("ui.open_menu"), expect: [Not(Screen("pause"))], limit: 120)])"#);
    let run = as_played("shut", &files, Path::new("")).once(host(&files.0, |app| {
        app.add_systems(Last, |world: &mut World| world.resource_mut::<ScreenStackRes>().0.clear(sf_ui::Layer::Menu));
    }));
    let run = run.expect("it plays");
    let at = |opens: bool| {
        let is = |e: &&sf_playtest::Event| matches!(&e.what, sf_playtest::What::Screen { name, open } if name == "pause" && *open == opens);
        run.log.0.iter().find(is).unwrap_or_else(|| panic!("opens: {opens}\n{}", lines(&run.log))).tick.0
    };
    assert_eq!(at(false), at(true) + 1, "{}", lines(&run.log));
}

/// The sample's way to jump: one level, all of it there, so the body is simply put down.
fn jumps() -> Jumps {
    fn find(world: &World, name: &str) -> Option<Spot> {
        let mut all = world.try_query::<(&Name, &GlobalTransform, Option<&ActionBody>)>()?;
        let at = all.iter(world).find(|(n, ..)| n.as_str() == name).map(|(_, at, body)| body.map_or(at.translation().as_dvec3(), |b| b.loco.position.to_f64()))?;
        Some(Spot { space: String::new(), at, yaw: None })
    }
    fn go(world: &mut World, spot: &Spot) {
        let mut players = world.query_filtered::<&mut ActionBody, With<Player>>();
        players.single_mut(world).expect("one player").teleport(WorldPos::from_f64(spot.at), spot.yaw.unwrap_or_default());
    }
    Jumps { find, here: |_| String::new(), loaded: |_, _| true, waits: |_| None, go }
}

/// The job's own steps, without a walk between them: the stick is left alone wherever the file says `go_to`.
#[test]
fn the_job_is_played_with_jumps_twice_the_same_and_sooner() {
    let mut files = job();
    let (walked, on_foot) = play(&files);
    assert_eq!(walked, State::Passed);
    files.0.travel = Travel::Jump;
    let ways: Vec<usize> = (1..=files.0.steps.len()).filter(|i| files.0.steps[i - 1].verb == "go_to").collect();
    let run = || {
        let ways = ways.clone();
        let run = as_played("jumps", &files, Path::new("")).once(host(&files.0, move |app| {
            let ways = ways.clone();
            app.insert_resource(jumps()).add_systems(Last, move |test: Option<Res<Playtest>>| {
                let Some(test) = test.filter(|t| *t.state() == State::Running && ways.contains(&t.step().0)) else { return };
                assert_eq!(test.hands().stick, Vec2::ZERO, "a jump walks at step {}", test.step().0);
            });
        }));
        run.expect("every step has its verb")
    };
    let one = run();
    assert_eq!(one.state, State::Passed, "{}\n{}", one.report.unwrap_or_default(), lines(&one.log));
    same(&one.log, &run().log);
    let spent = |log: &EventLog| {
        let mut before = 0;
        let steps = log.0.iter().filter(|e| matches!(e.what, sf_playtest::What::Step { .. })).enumerate();
        steps.map(|(i, e)| { let took = e.tick.0 - std::mem::replace(&mut before, e.tick.0); if ways.contains(&(i + 1)) { took } else { 0 } }).sum::<u32>()
    };
    let last = |log: &EventLog| log.0.iter().rfind(|e| matches!(e.what, sf_playtest::What::Step { .. })).map_or(0, |e| e.tick.0);
    println!("on foot {} ticks, {} of them on the way; with jumps {}, {}", last(&on_foot), spent(&on_foot), last(&one.log), spent(&one.log));
    assert!(2 * spent(&one.log) < spent(&on_foot));
}

/// What the sample counts, and its death by rule: health that is gone, told as a blow tells it.
fn rules(app: &mut App) {
    fn dead(world: &World, name: &str) -> i64 {
        let mut all = world.try_query::<(&Name, &Combatant)>().expect("fighters");
        i64::try_from(all.iter(world).filter(|(n, c)| n.as_str() == name && c.fighter.dead()).count()).expect("a few")
    }
    fn kill(world: &mut World, name: &str) {
        let mut all = world.query::<(Entity, &Name, &mut Combatant)>();
        let Some((who, _, mut fighter)) = all.iter_mut(world).find(|(_, n, c)| n.as_str() == name && !c.fighter.dead()) else { return };
        fighter.fighter.vitals.health.cur = 0.0;
        world.write_message(CombatantDied { who, killer: None });
    }
    fn count(world: &World, what: &str) -> Result<i64, String> {
        what.strip_prefix("dead:").map(|name| dead(world, name)).ok_or_else(|| format!("{what:?} is nothing to count"))
    }
    app.insert_resource(jumps()).insert_resource(Rule { kill, dead }).insert_resource(Tally { count });
}

/// Who is to die at the end of the frame, uncounted until then.
#[derive(Resource)]
struct Doomed(String);

/// The job again, its brute dead by rule in place of the fight: the job hears of it as of any death, and is paid.
#[test]
fn the_job_is_done_with_a_death_by_rule() {
    let mut ruled = job();
    let (_, fought) = play(&ruled);
    ruled.0.travel = Travel::Jump;
    let fight = ruled.0.steps.iter().position(|s| s.verb == "fight").expect("it fights");
    let old = ruled.0.steps[fight].clone();
    let mut expect = old.expect.clone();
    expect.push(Expect::Gained("dead:sample/brute".to_owned(), 1));
    ruled.0.steps[fight] = Step { expect, limit: old.limit, ..Step::new("kill", r#"(who: "sample/brute", near: 2.0)"#).expect("RON") };
    let run = || as_played("rule", &ruled, Path::new("")).once(host(&ruled.0, rules)).expect("every step has its verb");
    let one = run();
    assert_eq!(one.state, State::Passed, "{}\n{}", one.report.unwrap_or_default(), lines(&one.log));
    same(&one.log, &run().log);
    let last = |log: &EventLog| log.0.iter().rfind(|e| matches!(e.what, sf_playtest::What::Step { .. })).map_or(0, |e| e.tick.0);
    println!("fought and walked: {} ticks; by rule: {}", last(&fought), last(&one.log));

    // One who does not fight dies without a word of the fighting: the log has the death all the same, once.
    let mut quiet = ruled.clone();
    quiet.0.steps.truncate(fight + 1);
    // The sample's job hears only of deaths in a fight: not what this is about.
    // Nor does it ask for the death by name: the step ends with the count alone.
    quiet.0.steps[fight].expect.retain(|e| !matches!(e, Expect::Says(_) | Expect::Died(_)));
    let silent = |app: &mut App| {
        rules(app);
        let loud = *app.world().resource::<Rule>();
        app.insert_resource(Rule {
            kill: |world, name| world.insert_resource(Doomed(name.to_owned())),
            ..loud
        });
        // Counted in the frame, after the tick that asked.
        app.add_systems(Last, |doomed: Option<Res<Doomed>>, mut all: Query<(&Name, &mut Combatant)>| {
            let Some(doomed) = doomed else { return };
            let who = all.iter_mut().find(|(n, c)| n.as_str() == doomed.0 && !c.fighter.dead());
            if let Some((_, mut fighter)) = who { fighter.fighter.vitals.health.cur = 0.0; }
        });
    };
    let run = as_played("quiet", &quiet, Path::new("")).once(host(&quiet.0, silent)).expect("every step has its verb");
    assert_eq!(run.state, State::Passed, "{}\n{}", run.report.unwrap_or_default(), lines(&run.log));
    assert_eq!(run.log.0.iter().filter(|e| matches!(e.what, sf_playtest::What::Died { .. })).count(), 1, "{}", lines(&run.log));
    // Within its own step: a later one that waits for such a death must not meet this one.
    let place = |is: fn(&sf_playtest::What) -> bool| run.log.0.iter().rposition(|e| is(&e.what));
    assert!(place(|w| matches!(w, sf_playtest::What::Died { .. })) < place(|w| matches!(w, sf_playtest::What::Step { .. })), "{}", lines(&run.log));

    // Nobody of that name, a thing the game does not count, a game without the rule: each says so.
    let step = |step: &str| files(&format!(r#"(description: "d", start: Level("duel"), seed: 1, skill: "careful", steps: [{step}])"#));
    let nobody = step(r#"(do: "falls", with: "nobody", limit: 60)"#);
    let State::Failed(f) = as_played("no", &nobody, Path::new("")).once(host(&nobody.0, rules)).expect("it plays").state else { panic!("it passed") };
    assert!(f.why.contains("a living \"nobody\" here to die"), "{f}");
    let refused = |files: &(Playthrough, Skill), with: fn(&mut App)| begin(host(&files.0, with)().world_mut(), &files.0, &files.1).unwrap_err();
    let hats = step(r#"(do: "wait_for", with: Is("hats", 1), limit: 60)"#);
    assert!(refused(&hats, rules).contains("\"hats\" is nothing to count"));
    assert!(refused(&hats, |_| {}).contains("this game counts nothing"));
    assert!(refused(&step(r#"(do: "kill", with: (who: "x", near: 2.0), limit: 60)"#), |app| _ = app.insert_resource(jumps())).contains("by: Fight"));
}

/// The sample as a host that goes back to its menu between two quests; `built` counts its starts.
struct Menu<'a> {
    folder: tempfile::TempDir,
    built: &'a AtomicU32,
}

impl Host for Menu<'_> {
    fn app(&mut self) -> Result<App, String> {
        self.built.fetch_add(1, Ordering::Relaxed);
        let content = Content::load("start").map_err(|e| e.to_string())?;
        let run = Run::built(content, Some(self.folder.path()), true, |app| {
            app.add_plugins(PlaytestPlugin::<Physics>::default()).insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
            app.world_mut().resource_mut::<SaveConfig>().background = false;
            rules(app);
            app.add_verb("breaks", |m| m.step.args::<()>().map(|()| Box::new(Breaks) as Box<dyn Verb>));
        });
        Ok(run.app)
    }

    fn back(&mut self, mut played: App) -> Result<App, String> {
        leave_unsaved(&mut played, self.folder.path()).map(|()| played)
    }
}

/// `playtests/quests/` as a batch plays it, with `more` files after its own; what is told, and how often the game was started.
fn quests(more: &[(&str, &str)], reports: &Path, alone: bool) -> (Vec<Line>, u32) {
    let content = Content::load("start").expect("the sample's files load");
    let named = Playthrough::names(content.vfs(), "quests").into_iter().map(|name| (name.clone(), Playthrough::read(content.vfs(), &name)));
    let made_up = more.iter().map(|(name, text)| ((*name).to_owned(), Playthrough::parse(name, text)));
    let read = |(name, play): (String, Result<Playthrough, _>)| {
        let files = play.and_then(|p| Skill::read(content.vfs(), &p.skill).map(|s| (p, s)));
        (name, files.map_err(|e: sf_playtest::FileError| e.to_string()))
    };
    let mut listed: Vec<Listed> = named.map(read).collect();
    let own = listed.len();
    listed.extend(made_up.map(read));
    // A good one after the bad ones.
    if !more.is_empty() {
        listed.push(listed[own - 1].clone());
    }
    let built = AtomicU32::new(0);
    let mut told = Vec::new();
    let lines = batch(&listed, reports, AFTER, alone, |_| Menu { folder: tempfile::tempdir().expect("a folder"), built: &built }, |line| told.push(line.clone()));
    assert_eq!(told, lines);
    for line in &lines {
        println!("{line}");
    }
    (lines, built.into_inner())
}

/// One start of the game for the whole folder, and nothing of one quest is left in the next: `stone.ron` looks for it.
#[test]
fn a_folder_of_quests_is_played_in_one_life_of_the_game() {
    let folder = tempfile::tempdir().expect("a folder");
    let (lines, built) = quests(&[], folder.path(), false);
    assert!(lines.len() > 1 && lines.iter().all(Line::passed));
    assert_eq!(built, 1, "each quest builds the game anew");
    assert_eq!(lines[1].after, [lines[0].name.clone()]);
    assert!(lines[0].to_string().starts_with("quests/job: passed, by jumps ("), "{}", lines[0]);
    assert!(folder.path().join("quests/job-1-frames.md").exists());
}

/// A red quest and one that can't be read have their lines, and the next plays in a fresh game.
#[test]
fn a_red_quest_does_not_stop_the_others() {
    let folder = tempfile::tempdir().expect("a folder");
    let red = r#"(description: "d", start: MainMenu, seed: 1, skill: "careful", steps: [(do: "wait_for", with: Screen("hats"), limit: 30)])"#;
    let (lines, built) = quests(&[("odd/red", red), ("odd/torn", "(")], folder.path(), false);
    let [.., before, red, torn, last] = &lines[..] else { panic!("too few lines") };
    assert!(before.passed() && last.passed() && last.after.is_empty());
    assert!(matches!(&red.outcome, Ok(Outcome::Fails(f)) if f.step == 1) && red.after.contains(&before.name), "{red}");
    assert!(torn.outcome.is_err() && torn.to_string().starts_with("odd/torn: not played: odd/torn"), "{torn}");
    // The first, the red one's second run, the last.
    assert_eq!(built, 3);
    assert!(folder.path().join("odd/red-1.txt").exists());
}

/// A fault of the game in the middle of a quest.
struct Breaks;

impl Verb for Breaks {
    fn tick(&mut self, _: &Now, _: &mut Hands) -> Progress {
        panic!("the quest log is torn")
    }
}

/// A panic is a red line of its own, and the next plays in a fresh game.
#[test]
fn a_quest_that_panics_does_not_stop_the_others() {
    let folder = tempfile::tempdir().expect("a folder");
    let breaks = r#"(description: "d", start: MainMenu, seed: 1, skill: "careful", steps: [(do: "breaks", with: (), limit: 30)])"#;
    let (lines, built) = quests(&[("odd/breaks", breaks)], folder.path(), false);
    let [.., before, red, last] = &lines[..] else { panic!("too few lines") };
    assert!(before.passed() && last.passed() && last.after.is_empty());
    assert!(matches!(&red.outcome, Ok(Outcome::Panics(why)) if why.contains("quest log is torn")), "{red}");
    assert!(red.to_string().contains("in one game after"), "{red}");
    assert_eq!(built, 2, "the first and the last");
}

/// A game with a fault outside the test player's own steps.
struct Torn<'a> {
    menu: Menu<'a>,
    tears: Tears,
    /// The panics of other threads.
    count: Arc<AtomicU64>,
}

/// When it breaks: on the way back to the menu in the open, or on another thread.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tears {
    OnTheWayOut,
    WhileItIsBuilt,
    InAStep,
    AfterTheLastStep,
    AThreadOnTheWayOut,
}

impl Host for Torn<'_> {
    fn app(&mut self) -> Result<App, String> {
        let mut app = self.menu.app()?;
        let (tears, count) = (self.tears, self.count.clone());
        if tears == Tears::WhileItIsBuilt {
            count.fetch_add(1, Ordering::Relaxed);
        }
        app.add_systems(Last, move |test: Option<Res<Playtest>>| {
            let now = test.is_some_and(|t| match tears {
                Tears::InAStep => *t.state() == State::Running,
                Tears::AfterTheLastStep => *t.state() == State::Passed,
                _ => false,
            });
            count.fetch_add(u64::from(now), Ordering::Relaxed);
        });
        Ok(app)
    }

    fn panics(&self) -> u64 {
        self.count.load(Ordering::Relaxed)
    }

    fn back(&mut self, app: App) -> Result<App, String> {
        assert!(self.tears != Tears::OnTheWayOut, "the world is torn");
        self.count.fetch_add(1, Ordering::Relaxed);
        Ok(app)
    }
}

/// A panic on the way back to the menu is the line of the quest whose world it was, and one on another thread makes a run red.
#[test]
fn a_panic_is_the_line_of_the_quest_it_belongs_to() {
    let folder = tempfile::tempdir().expect("a folder");
    let quest = r#"(description: "d", start: MainMenu, seed: 1, skill: "careful", steps: [(do: "choose", with: (row: "menu-new"), expect: [Screen("hud")], limit: 600)])"#;
    let plays: Vec<Listed> = ["one", "two"].map(|name| (name.to_owned(), Ok(files(quest)))).into();
    let lines = |tears| {
        let built = AtomicU32::new(0);
        let host = |_: &Playthrough| Torn { menu: Menu { folder: tempfile::tempdir().expect("a folder"), built: &built }, tears, count: Arc::default() };
        batch(&plays, folder.path(), AFTER, false, host, |line| println!("{line}"))
    };
    let out = lines(Tears::OnTheWayOut);
    assert!(matches!(&out[0].outcome, Ok(Outcome::Panics(why)) if why.contains("the world is torn")), "{}", out[0]);
    assert!(out[1].passed() && out[1].after.is_empty(), "{}", out[1]);
    for tears in [Tears::WhileItIsBuilt, Tears::InAStep, Tears::AfterTheLastStep] {
        let thread = lines(tears);
        assert!(matches!(&thread[0].outcome, Ok(Outcome::Fails(f)) if f.why.contains("another thread") && f.step == 1 && f.verb == "choose"), "{tears:?}: {}", thread[0]);
        let page = std::fs::read_to_string(folder.path().join("one-1.txt")).unwrap_or_default();
        assert!(page.contains("another thread") && page.contains("choose"), "{tears:?}: {page}");
    }
    let out = lines(Tears::AThreadOnTheWayOut);
    assert!(matches!(&out[0].outcome, Ok(Outcome::Panics(why)) if why.contains("another thread")), "{}", out[0]);
    assert!(out[1].after.is_empty() && out[1].passed(), "{}", out[1]);
}

/// A real fight goes in a fresh game as it does alone; asked for, every quest gets one.
#[test]
fn a_fight_and_who_is_to_be_alone_get_a_fresh_game() {
    let folder = tempfile::tempdir().expect("a folder");
    let fight = r#"(description: "d", start: MainMenu, seed: 1, skill: "careful", steps: [(do: "kill", with: (who: "nobody", near: 2.0, by: Fight), limit: 30)])"#;
    let (lines, _) = quests(&[("odd/fight", fight)], folder.path(), false);
    let [.., before, red, _] = &lines[..] else { panic!("too few lines") };
    assert!(!before.after.is_empty() && red.after.is_empty(), "{red}");
    let (lines, built) = quests(&[], folder.path(), true);
    assert!(lines.iter().all(|l| l.passed() && l.after.is_empty()));
    assert_eq!(built as usize, lines.len());
}

/// Saves elsewhere are nobody's to delete.
#[test]
fn a_game_that_saves_elsewhere_is_not_emptied() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut app = Menu { folder: tempfile::tempdir().expect("a folder"), built: &AtomicU32::new(0) }.app().expect("it is built");
    assert!(leave_unsaved(&mut app, folder.path()).unwrap_err().contains("did not end in a game"));
    let new = files(r#"(description: "d", start: MainMenu, seed: 1, skill: "careful", steps: [(do: "choose", with: (row: "menu-new"), expect: [Screen("hud")], limit: 600)])"#);
    begin(app.world_mut(), &new.0, &new.1).expect("the verb");
    while *app.world().resource::<Playtest>().state() == State::Running {
        app.update();
    }
    assert!(leave_unsaved(&mut app, folder.path()).unwrap_err().contains("it saves in"));
    assert!(leave_unsaved(&mut app, Path::new("")).is_err());
}

/// Nobody is put into a wall, and a step that waits says for what; without a way to jump the file is refused.
#[test]
fn a_jump_that_can_not_be_says_why() {
    let why = |to: &str, near: f32| {
        let files = files(&format!(r#"(description: "d", start: Level("duel"), seed: 1, skill: "careful", steps: [(do: "go_to", with: (to: {to}, near: {near}), limit: 60)])"#));
        let run = as_played("no", &files, Path::new("")).once(host(&files.0, |app| _ = app.insert_resource(jumps())));
        let State::Failed(f) = run.expect("it plays").state else { panic!("it passed") };
        f.why
    };
    assert!(why(r#"Thing("nobody")"#, 1.5).contains("waited for Thing(\"nobody\") to be anywhere"));
    assert!(why("At(9000.0, 9000.0)", 1.5).contains("no free floor within 1.5 m"));
    let (mut play, skill) = job();
    play.travel = Travel::Jump;
    let mut app = host(&play, |_| {})();
    assert!(begin(app.world_mut(), &play, &skill).unwrap_err().contains("travel: Walk"));
}

/// The job's save, load and Continue without the job: from its first save on, the medal never paid.
fn keeps() -> (Playthrough, Skill) {
    let (mut file, skill) = job();
    let from = file.steps.iter().position(|s| s.verb == "save").expect("it saves");
    let ben = file.steps.iter().rposition(|s| s.verb == "go_to").expect("it goes back to Ben");
    let new = file.steps[0].clone();
    file.steps = std::iter::once(new).chain(file.steps[from..ben].iter().cloned()).collect();
    for step in &mut file.steps {
        step.expect.retain(|e| *e != Expect::Says("item-medal".to_owned()));
    }
    (file, skill)
}

/// As the game is played: saves are written beside it. The player waits for its notice, however long the disk takes.
#[test]
fn save_load_and_continue_work_with_the_games_own_settings() {
    let files = keeps();
    let run = as_played("keeps", &files, Path::new("")).once(host(&files.0, |app| {
        let mut saves = app.world_mut().resource_mut::<SaveConfig>();
        saves.background = SaveConfig::default().background;
        assert!(saves.background);
    }));
    let run = run.expect("it plays");
    assert_eq!(run.state, State::Passed, "\n{}", lines(&run.log));
    // Every step's frames were measured, over the second start of the game too, and their stages with them.
    let about = About { name: "keeps", seed: files.0.seed, steps: &files.0.steps, how: "a test", target: None };
    let page = run.frames.page(&about);
    println!("{page}");
    let cell = |line: &str, i: usize| line.split('|').nth(i).map(|c| c.trim().to_owned()).unwrap_or_default();
    let heads = page.lines().find(|l| l.starts_with("| step")).expect("the heading");
    let fixed = heads.split('|').position(|c| c.trim() == "fixed").expect("the fixed stage");
    for i in 1..=files.0.steps.len() {
        let line = page.lines().find(|l| l.starts_with(&format!("| {i} |"))).unwrap_or_else(|| panic!("no frames of step {i} in\n{page}"));
        assert!(cell(line, fixed).parse::<f64>().is_ok_and(|ms| ms >= 0.0), "{line}");
    }
    assert!(cell(page.lines().find(|l| l.starts_with("| all |")).expect("the whole run"), fixed).parse::<f64>().is_ok_and(|ms| ms > 0.0));
}

/// The file's check of a load can fail: here the game says that it loaded, and did not.
#[test]
fn a_load_that_brings_nothing_back_is_found_out() {
    let files = keeps();
    let run = as_played("keeps", &files, Path::new("")).once(host(&files.0, |app| {
        app.add_systems(PostUpdate, |mut asked: ResMut<Messages<LoadRequest>>, mut toasts: ResMut<Toasts>, words: Res<UiLocalizer>| {
            if asked.drain().count() > 0 {
                toasts.push(words.0.text("load-done").expect("the notice"));
            }
        });
    }));
    let State::Failed(f) = run.expect("it plays").state else { panic!("it passed") };
    let step = &files.0.steps[f.step - 1];
    assert!(step.expect.contains(&Expect::Not(Box::new(Expect::Says("item-stone".to_owned())))) && f.why.contains("Stone"), "{f}");
}

/// The world is drawn ten times a second: six ticks on one picture. What is chosen is still what was meant.
#[test]
fn the_menus_are_played_at_a_low_frame_rate() {
    let (play, skill) = keeps();
    let mut app = host(&play, |_| {})();
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(6));
    // Up to where the game ends itself: this test starts it once.
    let last = play.steps.iter().position(|s| s.verb == "start_again").expect("it starts again");
    let play = Playthrough { steps: play.steps[..last].to_vec(), ..play.clone() };
    begin(app.world_mut(), &play, &skill).expect("every step has its verb");
    for _ in 0..6000 {
        app.update();
        match app.world().resource::<Playtest>().state() {
            State::Running => {}
            State::Passed => return,
            State::Failed(f) => panic!("{f}\n{}", app.world().resource::<Playtest>().report("slow").unwrap_or_default()),
        }
    }
    panic!("it takes for ever");
}

/// After the last step, and after a failed one, the devices are the player's again.
#[test]
fn who_sits_there_takes_over_at_the_end() {
    for (row, limit) in [("menu-new", 600), ("no such row", 30)] {
        let files = files(&format!(r#"(description: "d", start: MainMenu, seed: 1, skill: "careful", steps: [(do: "choose", with: (row: "{row}"), expect: [Screen("hud")], limit: {limit})])"#));
        let mut app = host(&files.0, |_| {})();
        app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        begin(app.world_mut(), &files.0, &files.1).expect("every step has its verb");
        let taken = |app: &mut App| app.world_mut().query_filtered::<(), With<InputTaken>>().iter(app.world()).count();
        for _ in 0..5 { app.update(); }
        assert_eq!(taken(&mut app), 1);
        assert_eq!(app.world().resource::<Playtest>().state(), &State::Running);
        while *app.world().resource::<Playtest>().state() == State::Running { app.update(); }
        for _ in 0..5 { app.update(); }
        assert_eq!(taken(&mut app), 0, "{row}");
        if limit == 600 {
            let at = |app: &mut App| WorldPos::ORIGIN.delta_f32(app.world_mut().query_filtered::<&ActionBody, With<Player>>().single(app.world()).expect("one player").loco.position);
            let before = at(&mut app);
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyW);
            for _ in 0..60 { app.update(); }
            assert!(at(&mut app).distance(before) > 1.0, "the key walks");
        }
    }
}

/// The file's steps in place of the job's.
fn files(play: &str) -> (Playthrough, Skill) {
    (Playthrough::parse("p", play).expect("it reads"), duel("careful", 1).1)
}

/// The step, why, and what stood on the screen are in the page about it; red twice the same is a failure.
#[test]
fn a_failed_step_leaves_a_page_that_explains_it() {
    let files = files(r#"(description: "d", start: MainMenu, seed: 7, skill: "careful", steps: [
        (do: "choose", with: (row: "menu-new"), expect: [Screen("hud")], limit: 600),
        (do: "press", with: Key("gameplay.items"), expect: [Screen("items"), Says("item-medal")], limit: 90)])"#);
    let folder = tempfile::tempdir().expect("a folder");
    let play = as_played("no-medal", &files, folder.path());
    let (outcome, runs) = play.run(|| host(&files.0, |_| {})).expect("it plays");
    let Outcome::Fails(failure) = &outcome else { panic!("{outcome}") };
    assert_eq!((failure.step, failure.verb.as_str(), runs.len()), (2, "press", 2));
    let page = std::fs::read_to_string(folder.path().join("no-medal-7.txt")).expect("the page");
    println!("{page}");
    for word in ["step 2 (press)", "not so", "Medal", "within 90 ticks", "gameplay.items", "the player: at", "screens open: [\"hud\", \"items\"]", "step 1 (choose) done"] {
        assert!(page.contains(word), "no {word:?} in\n{page}");
    }
    // The words of the list's screen.
    assert!(page.lines().any(|l| l.trim_start().starts_with("items: \"")), "{page}");
    assert!(!play.report(true).exists());
}

#[derive(Resource)]
struct Life(u32);

/// A verb a second life of the host answers otherwise.
struct Moody;

impl Verb for Moody {
    fn tick(&mut self, now: &Now, _: &mut Hands) -> Progress {
        if now.world.resource::<Life>().0 == 0 { Progress::Failed("a bad day".to_owned()) } else { Progress::Done }
    }
}

#[test]
fn green_after_red_is_no_pass() {
    let files = files(r#"(description: "d", start: Level("duel"), seed: 1, skill: "careful", steps: [(do: "moody", with: (), limit: 60)])"#);
    let folder = tempfile::tempdir().expect("a folder");
    let play = as_played("moody", &files, folder.path());
    let from = |first: u32| {
        let lives = AtomicU32::new(first);
        play.run(|| {
            let life = lives.fetch_add(1, Ordering::Relaxed);
            host(&files.0, move |app| _ = app.insert_resource(Life(life)).add_verb("moody", |_| Ok(Box::new(Moody))))
        })
        .expect("it plays")
        .0
    };
    let outcome = from(0);
    let Outcome::NotRepeatable { first, then: State::Passed, parts: Some(_) } = &outcome else { panic!("{outcome}") };
    assert!(first.why == "a bad day" && outcome.to_string().contains("does not repeat"), "{outcome}");
    assert!(play.report(false).exists());
    // Green at once is a pass, and the old page is gone.
    assert_eq!(from(1), Outcome::Passed);
    assert!(!play.report(false).exists());
}

/// Quit, the program started again, Continue: one playthrough, two lives of the game on one folder.
#[test]
fn the_game_is_quit_and_started_again_within_a_playthrough() {
    let files = files(r#"(description: "d", start: MainMenu, seed: 1, skill: "careful", steps: [
        (do: "wait_for", with: Not(Says("menu-continue")), limit: 60),
        (do: "choose", with: (row: "menu-new"), expect: [Screen("hud")], limit: 600),
        (do: "press", with: Key("ui.open_menu"), expect: [Screen("pause")], limit: 600),
        (do: "choose", with: (row: "menu-quit"), expect: [Says("pause-confirm-quit-saves")], limit: 600),
        (do: "choose", with: (row: "yes"), limit: 600),
        (do: "start_again", with: (), expect: [Screen("main_menu"), Says("menu-continue")], limit: 600),
        (do: "choose", with: (row: "menu-continue"), expect: [Screen("hud"), Not(Screen("main_menu"))], limit: 1200)])"#);
    let (state, log) = play(&files);
    assert_eq!(state, State::Passed, "\n{}", lines(&log));
}

/// What a game adds: a verb made of others, a place only its map knows, and a button that is chosen whenever it comes up.
#[test]
fn a_game_makes_verbs_of_verbs_and_tells_where_places_are() {
    let files = files(r#"(description: "d", start: MainMenu, seed: 1, skill: "careful", travel: Walk, dismiss: ["menu-new"], steps: [
        (do: "visit", with: "far post", expect: [Screen("hud"), Not(Screen("main_menu"))], limit: 1200)])"#);
    let at: Arc<Mutex<Vec3>> = Arc::default();
    let note = at.clone();
    let host = host(&files.0, move |app| {
        let note = note.clone();
        app.insert_resource(Guide { place: |_, name| (name == "far post").then_some(bevy::math::DVec3::new(0.0, 0.0, 3.0)), way: |_, _, to| Some(vec![to]) })
            .add_verb("visit", |m| {
                let to: String = m.step.args()?;
                m.chain(&[("wait_for", "Screen(\"hud\")".to_owned()), ("go_to", format!("(to: Thing({to:?}), near: 1.0)"))])
            })
            .add_systems(Last, move |bodies: Query<&ActionBody, With<Player>>| {
                if let Ok(body) = bodies.single() { *note.lock().expect("one writer") = WorldPos::ORIGIN.delta_f32(body.loco.position); }
            });
    });
    let run = as_played("visit", &files, Path::new("")).once(host).expect("it plays");
    assert_eq!(run.state, State::Passed, "\n{}", lines(&run.log));
    let at = *at.lock().expect("one writer");
    assert!(at.with_y(0.0).distance(Vec3::new(0.0, 0.0, 3.0)) < 2.0, "it stands at {at}");
}

/// `look_at` turns the view onto a place behind the player, and `press` with a button makes the body jump.
#[test]
fn the_view_turns_to_a_place_and_the_body_jumps() {
    let files = files(r#"(description: "d", start: Level("duel"), seed: 1, skill: "careful", steps: [
        (do: "look_at", with: (at: At(-30.0, 40.0)), limit: 300),
        (do: "press", with: Button(Jump), limit: 60)])"#);
    let seen: Arc<Mutex<Vec<(f32, Vec3)>>> = Arc::default();
    let note = seen.clone();
    let host = host(&files.0, move |app| {
        let note = note.clone();
        app.add_systems(Last, move |cameras: Query<&PlayerCamera>, bodies: Query<&ActionBody, With<Player>>| {
            let (Ok(camera), Ok(body)) = (cameras.single(), bodies.single()) else { return };
            note.lock().expect("one writer").push((camera.look().yaw, WorldPos::ORIGIN.delta_f32(body.loco.position)));
        });
    });
    let run = as_played("jump", &files, Path::new("")).once(host).expect("it plays");
    assert_eq!(run.state, State::Passed);
    let seen = seen.lock().expect("one writer");
    let ((first, ground), (yaw, feet)) = (seen[0], seen[seen.len() - 1]);
    let to = Vec3::new(-30.0, 0.0, 40.0) - feet;
    let off = |yaw: f32| sf_controller::forward(yaw).angle_between(to.with_y(0.0)).to_degrees();
    assert!(off(first) > 30.0 && off(yaw) < 10.0, "{:.0} degrees off at first, {:.0} at the end", off(first), off(yaw));
    let highest = seen.iter().map(|(_, at)| at.y).fold(f32::MIN, f32::max);
    assert!(highest > ground.y + 0.3, "the feet rose {:.2} m", highest - ground.y);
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

/// A climb is no wall: it walks up the ramp and the stairs to a goal that is only reached over them.
#[test]
fn it_walks_up_a_ramp_and_stairs() {
    // The upper end of each, and the ground before its lower end (levels/start.ron).
    for (what, before) in [("ramp", "(-6.0, -4.5)"), ("stairs", "(8.0, -7.0)")] {
        let up = files(&format!(
            r#"(description: "d", start: Level("start"), seed: 1, skill: "careful", travel: Walk, steps: [
                (do: "go_to", with: (to: Thing("top of {what}"), near: 0.5, by: [{before}]), limit: 1200)])"#
        ));
        let run = as_played("up", &up, Path::new("")).once(host(&up.0, |app| {
            app.insert_resource(Guide {
                place: |_, name| match name {
                    "top of ramp" => Some(bevy::math::DVec3::new(-6.0, 1.3, -9.5)),
                    "top of stairs" => Some(bevy::math::DVec3::new(8.0, 1.5, -11.2)),
                    _ => None,
                },
                way: |_, _, to| Some(vec![to]),
            });
        }));
        let run = run.expect("every step has its verb");
        assert_eq!(run.state, State::Passed, "{what}: {}\n{}", run.report.unwrap_or_default(), lines(&run.log));
    }
}
