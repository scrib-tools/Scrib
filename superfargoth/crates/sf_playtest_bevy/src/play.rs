//! A playthrough from its start to its result, without a window and as fast as it goes.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bevy_app::App;
use bevy_ecs::world::World;
use bevy_time::TimeUpdateStrategy;
use log::warn;
use sf_playtest::{About, Difference, EventLog, Failure, Frames, Playthrough, Skill, State};

use crate::{Playtest, begin};

/// More updates than ticks, once the limits of all steps are through, before the player's clock counts as standing still.
const SPARE: u64 = 600; // tunables: const (ten seconds; a run makes one tick per update)
/// Between two looks at a host that loads.
const NAP: Duration = Duration::from_millis(2); // tunables: const (the disk's threads get the machine)
/// A host that loads longer than this never will.
const LOADS_MOST: Duration = Duration::from_secs(600); // tunables: const (a stop for a run nobody watches)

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
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Passed => write!(f, "passed"),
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
        let mut app = host.app()?;
        app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        begin(app.world_mut(), self.play, self.skill)?;
        let mut left = self.play.steps.iter().map(|s| u64::from(s.limit) + 1).sum::<u64>() + SPARE;
        let mut loads_since = None;
        while *app.world().resource::<Playtest>().state() == State::Running {
            let loads = host.loads(app.world());
            app.world_mut().resource_mut::<Playtest>().waits = loads;
            app.update();
            let mut test = app.world_mut().resource_mut::<Playtest>();
            if loads {
                if loads_since.get_or_insert_with(Instant::now).elapsed() > LOADS_MOST {
                    test.give_up("the game loads and loads");
                }
                std::thread::sleep(NAP);
                continue;
            }
            (loads_since, left) = (None, left - 1);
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
        for _ in 0..self.after {
            app.update();
        }
        let test = app.world().resource::<Playtest>();
        Ok(Run { state: test.state().clone(), log: test.log().clone(), report: test.report(self.name), frames: test.frames().clone() })
    }

    /// Plays it, writes what its frames cost ([`Self::frames`]), and plays it once more if it is red: with the same seed, on a fresh host. Writes the page about a failed step, and a second one
    /// (`<name>-<seed>-again.txt`) if the other run failed elsewhere. With the outcome come the runs.
    ///
    /// # Errors
    /// As [`Self::once`].
    pub fn run<H: Host>(&self, mut host: impl FnMut() -> H) -> Result<(Outcome, Vec<Run>), String> {
        // A page of an older run says nothing about this one.
        for again in [false, true] {
            _ = std::fs::remove_file(self.report(again));
            _ = std::fs::remove_file(self.frames(again));
        }
        let one = self.once(host())?;
        self.write_frames(&one, false);
        let State::Failed(first) = one.state.clone() else { return Ok((Outcome::Passed, vec![one])) };
        self.write(&one, false);
        let two = self.once(host())?;
        self.write_frames(&two, true);
        let outcome = if two.state == one.state {
            Outcome::Fails(first)
        } else {
            self.write(&two, true);
            Outcome::NotRepeatable { first, then: two.state.clone(), parts: one.log.difference(&two.log) }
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
        if let Err(e) = std::fs::create_dir_all(self.reports).and_then(|()| std::fs::write(path, text)) {
            warn!("playtest: {}: {e}", path.display());
        }
    }
}
