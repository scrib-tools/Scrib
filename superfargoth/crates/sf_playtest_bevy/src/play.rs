//! A playthrough from its start to its result, without a window and as fast as it goes.

use std::any::Any;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bevy_app::App;
use bevy_ecs::world::World;
use bevy_time::TimeUpdateStrategy;
use log::warn;
use sf_action::Tick;
use sf_playtest::{About, Difference, EventLog, Failure, Frames, Playthrough, Skill, Start, State, Travel};

use crate::verbs::fights;
use crate::{Playtest, begin};

/// More updates than ticks, once the limits of all steps are through, before the player's clock counts as standing still.
const SPARE: u64 = 600; // tunables: const (ten seconds; a run makes one tick per update)
/// Between two looks at a host that loads.
const NAP: Duration = Duration::from_millis(2); // tunables: const (the disk's threads get the machine)
/// A host that loads longer than this never will.
pub const LOADS_MOST: Duration = Duration::from_secs(600); // tunables: const (a stop for a run nobody watches)

/// How often a host that loads says what it waits for.
const TELLS: Duration = Duration::from_secs(10); // tunables: const (a line in a developer's log)

/// One life of a game on one user's folder: [`Play::run`] asks for a fresh one per run. A closure that builds the app is one.
pub trait Host {
    /// The game at the playthrough's start, finished and cleaned up, with [`crate::PlaytestPlugin`] and every verb. Asked again after the
    /// player has quit: the same folders, a new process as far as the game can tell.
    ///
    /// # Errors
    /// It can't be built.
    fn app(&mut self) -> Result<App, String>;

    /// It waits for the disk: real time, which no tick can stand for. The player's clock stands still meanwhile, as a person waits
    /// for a loading screen; the game's goes on.
    fn loads(&self, _: &World) -> bool {
        false
    }

    /// What it waits for while it [`Self::loads`], for the log and the page of a run that ends there.
    fn waits_for(&self, _: &World) -> String {
        "it does not say for what".to_owned()
    }

    /// Panics so far in this process, on any thread: one on a background thread never reaches the runner.
    fn panics(&self) -> u64 {
        0
    }

    /// The game of a playthrough that passed, for the next one ([`batch`]): at its start again, as for a new player, with nothing kept of
    /// the last. A host whose game can leave to its main menu does that ([`crate::leave_unsaved`]) and saves the load; else it is built anew.
    ///
    /// # Errors
    /// It can't be: the next playthrough gets a host of its own.
    fn back(&mut self, played: App) -> Result<App, String> {
        drop(played);
        self.app()
    }
}

impl<F: FnMut() -> App> Host for F {
    fn app(&mut self) -> Result<App, String> {
        Ok(self())
    }
}

/// What to play, and how.
#[derive(Clone, Copy, Debug)]
pub struct Play<'a> {
    /// The file's name, for the report.
    pub name: &'a str,
    pub play: &'a Playthrough,
    pub skill: &'a Skill,
    /// The folder the page about a failed step goes to: `<name>-<seed>.txt`.
    pub reports: &'a Path,
    /// Updates after the last step: what it set going still belongs to the log.
    pub after: u32,
}

/// One run.
#[derive(Clone, Debug)]
pub struct Run {
    /// Never [`State::Running`].
    pub state: State,
    pub log: EventLog,
    /// The page about the step that failed.
    pub report: Option<String>,
    /// What the frames cost: the CPU alone, no picture is drawn.
    pub frames: Frames,
    /// Of the player's clock, from the first step to the end of the last.
    pub ticks: u32,
    /// The clock when it began: 0 in a fresh game, later after another playthrough. The log, the failure and the page count from the game's start.
    pub from: Tick,
}

impl Run {
    /// Its end and its log as if the clock had begun at 0: what two runs of one seed have in common, wherever each began.
    fn since_begun(&self) -> (State, EventLog) {
        let since = |at: Tick| Tick(at.0.wrapping_sub(self.from.0));
        let (mut state, mut log) = (self.state.clone(), self.log.clone());
        if let State::Failed(failure) = &mut state {
            failure.tick = since(failure.tick);
        }
        log.0.iter_mut().for_each(|e| e.tick = since(e.tick));
        (state, log)
    }
}

/// What a playthrough came to.
#[allow(clippy::large_enum_variant)] // one per playthrough
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Passed,
    /// Red twice, with the same failure in the same tick.
    Fails(Failure),
    /// Red once, and something else the second time: a fault of its own, whatever the step was. Never a pass.
    NotRepeatable {
        first: Failure,
        then: State,
        /// Where the logs of the two part.
        parts: Option<Difference>,
    },
    /// The game broke off with this message. Not played again: there is no log to compare.
    Panics(String),
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Passed => write!(f, "passed"),
            Self::Panics(why) => write!(f, "the game panics: {why}"),
            Self::Fails(failure) => write!(f, "fails, twice the same: {failure}"),
            Self::NotRepeatable { first, then, parts } => {
                write!(f, "does not repeat: first {first}; with the same seed ")?;
                match then {
                    State::Failed(other) => write!(f, "{other}")?,
                    _ => write!(f, "it passed")?,
                }
                parts.as_ref().map_or(Ok(()), |d| write!(f, "; the runs part at {d}"))
            }
        }
    }
}

impl Play<'_> {
    /// One run, one fixed tick per update.
    ///
    /// # Errors
    /// The game can't be built, or a step's verb or arguments are wrong.
    pub fn once(&self, mut host: impl Host) -> Result<Run, String> {
        let panics = host.panics();
        let app = host.app()?;
        Ok(self.play_in(app, &mut host, panics)?.0)
    }

    /// One run in `app`, which stands at the start; it comes back as the last step left it, or as `None` if the game has ended itself.
    /// `panics`: how many the host had counted before this run, a fresh game's start included.
    fn play_in(&self, mut app: App, host: &mut impl Host, panics: u64) -> Result<(Run, Option<App>), String> {
        app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        begin(app.world_mut(), self.play, self.skill)?;
        let mut left = self.play.steps.iter().map(|s| u64::from(s.limit) + 1).sum::<u64>() + SPARE;
        let mut loads_since = None;
        let mut told = Duration::ZERO;
        let from = app.world().resource::<Playtest>().sight.tick;
        while *app.world().resource::<Playtest>().state() == State::Running {
            let loads = host.loads(app.world());
            app.world_mut().resource_mut::<Playtest>().waits = loads;
            app.update();
            if host.panics() > panics {
                // Now, while its step is still on.
                app.world_mut().resource_mut::<Playtest>().broke(ELSEWHERE);
                break;
            }
            if loads {
                let since = loads_since.get_or_insert_with(Instant::now).elapsed();
                if since > LOADS_MOST {
                    let why = format!("the game loads and loads: {}", host.waits_for(app.world()));
                    app.world_mut().resource_mut::<Playtest>().give_up(&why);
                } else if since > told + TELLS {
                    told = since;
                    warn!("playtest: loading for {} s: {}", since.as_secs(), host.waits_for(app.world()));
                }
                std::thread::sleep(NAP);
                continue;
            }
            (loads_since, told, left) = (None, Duration::ZERO, left - 1);
            let mut test = app.world_mut().resource_mut::<Playtest>();
            if left == 0 {
                test.give_up("the player's clock stands still");
            }
            if test.wants_again() {
                let test = app.world_mut().remove_resource::<Playtest>().ok_or("no playthrough")?;
                // The old life ends first: its files are closed.
                drop(app);
                app = host.app()?;
                app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
                test.go_on(app.world_mut());
            }
        }
        let to = app.world().resource::<Playtest>().sight.tick;
        for _ in 0..self.after {
            app.update();
        }
        if host.panics() > panics {
            app.world_mut().resource_mut::<Playtest>().broke(ELSEWHERE);
        }
        let test = app.world_mut().remove_resource::<Playtest>().ok_or("no playthrough")?;
        let run = Run { state: test.state().clone(), log: test.log().clone(), report: test.report(self.name), frames: test.frames().clone(), ticks: to.0.wrapping_sub(from.0), from };
        Ok((run, (!test.ended).then_some(app)))
    }

    /// Plays it, writes what its frames cost ([`Self::frames`]), and plays it once more if it is red: with the same seed, on a fresh host. Writes the page about a failed step, and a second one
    /// (`<name>-<seed>-again.txt`) if the other run failed elsewhere. With the outcome come the runs.
    ///
    /// # Errors
    /// As [`Self::once`].
    pub fn run<H: Host>(&self, mut host: impl FnMut() -> H) -> Result<(Outcome, Vec<Run>), String> {
        self.forget();
        let one = self.once(host())?;
        self.settle(one, host)
    }

    /// A page of an older run says nothing about this one.
    fn forget(&self) {
        for again in [false, true] {
            _ = std::fs::remove_file(self.report(again));
            _ = std::fs::remove_file(self.frames(again));
        }
    }

    /// The pages of the first run, and the second one if it is red.
    fn settle<H: Host>(&self, one: Run, mut host: impl FnMut() -> H) -> Result<(Outcome, Vec<Run>), String> {
        self.write_frames(&one, false);
        let State::Failed(first) = one.state.clone() else { return Ok((Outcome::Passed, vec![one])) };
        self.write(&one, false);
        let two = self.once(host())?;
        self.write_frames(&two, true);
        let ((one_ends, one_log), (two_ends, two_log)) = (one.since_begun(), two.since_begun());
        let outcome = if two_ends == one_ends {
            Outcome::Fails(first)
        } else {
            self.write(&two, true);
            Outcome::NotRepeatable { first, then: two.state.clone(), parts: one_log.difference(&two_log) }
        };
        Ok((outcome, vec![one, two]))
    }

    /// Where the page about a failed step goes: of the first run, or of the one after it.
    #[must_use]
    pub fn report(&self, again: bool) -> PathBuf {
        self.reports.join(format!("{}-{}{}.txt", self.name, self.play.seed, if again { "-again" } else { "" }))
    }

    /// A page that can't be written does not change the result.
    fn write(&self, run: &Run, again: bool) {
        let Some(text) = &run.report else { return };
        self.page(&self.report(again), text);
    }

    /// Where the page about the frames goes.
    #[must_use]
    pub fn frames(&self, again: bool) -> PathBuf {
        self.reports.join(format!("{}-{}{}-frames.md", self.name, self.play.seed, if again { "-again" } else { "" }))
    }

    fn write_frames(&self, run: &Run, again: bool) {
        let build = if cfg!(debug_assertions) { "dev" } else { "release" };
        let how = format!("Played by a {build} build without a window: the CPU alone, one fixed tick a frame, as fast as it goes. No player's frame rate");
        self.page(&self.frames(again), &run.frames.page(&About { name: self.name, seed: self.play.seed, steps: &self.play.steps, how: &how, target: None }));
    }

    fn page(&self, path: &Path, text: &str) {
        if let Err(e) = std::fs::create_dir_all(path.parent().unwrap_or(self.reports)).and_then(|()| std::fs::write(path, text)) {
            warn!("playtest: {}: {e}", path.display());
        }
    }
}

/// A playthrough of a [`batch`]: its name, and what its files say, or what is wrong with them.
pub type Listed = (String, Result<(Playthrough, Skill), String>);

/// What one playthrough of a [`batch`] came to; printed, it is one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub name: String,
    /// An error: it could not be played at all.
    pub outcome: Result<Outcome, String>,
    /// The first run's; 0 if there was none.
    pub ticks: u32,
    /// Real time, with the game's start and a second run.
    pub took: Duration,
    /// Nobody walked: the way itself is not tested.
    pub jumps: bool,
    /// The playthroughs before it in the same life of the game. A red one that does not repeat alone may be their doing.
    pub after: Vec<String>,
}

impl Line {
    #[must_use]
    pub fn passed(&self) -> bool {
        self.outcome == Ok(Outcome::Passed)
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.name)?;
        match &self.outcome {
            Ok(outcome) => write!(f, "{outcome}")?,
            Err(e) => write!(f, "not played: {e}")?,
        }
        if self.jumps && self.passed() {
            write!(f, ", by jumps")?;
        }
        write!(f, " ({} ticks, {:.1} s)", self.ticks, self.took.as_secs_f64())?;
        if self.after.is_empty() {
            return Ok(());
        }
        match &self.outcome {
            // What another left behind may have helped it as well.
            Ok(Outcome::Passed | Outcome::Panics(_)) => write!(f, "; in one game after {}", self.after.join(", ")),
            Ok(Outcome::NotRepeatable { .. }) => write!(f, "; the first run came after {} in the same game, the second was alone", self.after.join(", ")),
            _ => Ok(()),
        }
    }
}

/// Why a run is red whose own thread went on.
const ELSEWHERE: &str = "something in the game panicked on another thread: see the log";

/// What a panic said.
fn said(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied());
    text.unwrap_or("without a word").to_owned()
}

/// Plays one after the other, as [`Play::run`] does each, and tells `told` the line of each as soon as it is known. While they pass and begin in
/// the same place they share one life of the game ([`Host::back`]); after a red one the next begins in a fresh one, and what can't be played, or panics, does not stop the others.
/// One with a real fight ([`fights`]) begins in a fresh one too, so that it goes as it does alone. `alone`: all do, which shows whether a green one leans on those before it.
pub fn batch<H: Host>(plays: &[Listed], reports: &Path, after: u32, alone: bool, mut host: impl FnMut(&Playthrough) -> H, mut told: impl FnMut(&Line)) -> Vec<Line> {
    let mut lines = Vec::new();
    // The next one may play in the game of one that began at `start`.
    let shares = |next: Option<&Listed>, start: &Start| !alone && matches!(next, Some((_, Ok((play, _)))) if play.start == *start && !play.steps.iter().any(fights));
    // The game at its start again, and who has played in it.
    let mut kept: Option<(H, App, Vec<String>)> = None;
    for (at, (name, files)) in plays.iter().enumerate() {
        let since = Instant::now();
        let (mut ticks, mut before) = (0, Vec::new());
        let mut play_it = |(play, skill): (Playthrough, Skill)| {
            let todo = Play { name, play: &play, skill: &skill, reports, after };
            todo.forget();
            let (mut life, app, mut played, panics) = if let Some((life, app, played)) = kept.take() {
                let panics = life.panics();
                (life, app, played, panics)
            } else {
                let mut life = host(&play);
                let panics = life.panics();
                let app = life.app()?;
                (life, app, Vec::new(), panics)
            };
            before.clone_from(&played);
            let (run, left) = todo.play_in(app, &mut life, panics)?;
            ticks = run.ticks;
            if let Some(app) = left.filter(|_| run.state == State::Passed && shares(plays.get(at + 1), &play.start)) {
                played.push(name.clone());
                // Still this one's: a panic of its world on the way out is not the next one's.
                let back = life.back(app);
                if life.panics() > panics {
                    return Ok(Outcome::Panics(ELSEWHERE.to_owned()));
                }
                match back {
                    Ok(app) => kept = Some((life, app, played)),
                    Err(e) => warn!("playtest: a fresh game after {name}: {e}"),
                }
            } else {
                // Its files are closed before the next life of the game.
                drop(life);
            }
            Ok(todo.settle(run, || host(&play))?.0)
        };
        // The app it broke in is gone with it; the next begins in a fresh one.
        let outcome = files.clone().and_then(|files| catch_unwind(AssertUnwindSafe(|| play_it(files))).unwrap_or_else(|panic| Ok(Outcome::Panics(said(&*panic)))));
        let jumps = files.as_ref().is_ok_and(|(play, _)| play.travel == Travel::Jump);
        let line = Line { name: name.clone(), outcome, ticks, took: since.elapsed(), jumps, after: before };
        told(&line);
        lines.push(line);
    }
    lines
}
