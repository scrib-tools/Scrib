//! Which step is on, and how it ends.

use std::fmt;

use sf_action::Tick;

use crate::{EventLog, Sight, Step, Words};

/// How far a verb is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    Going,
    Done,
    /// It can't be done any more; says why.
    Failed(String),
}

/// How far the playthrough is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Passed,
    Failed(Failure),
}

/// The step that failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// Counted from 1, as in the file.
    pub step: usize,
    pub verb: String,
    pub tick: Tick,
    pub why: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "step {} ({}) failed at tick {}: {}", self.step, self.verb, self.tick.0, self.why)
    }
}

/// Steps through a playthrough, by the player's own clock ([`Sight::tick`]): whoever has the verbs ticks the one that is on ([`Runner::acting`]) and tells how far it is
/// ([`Runner::advance`]).
#[derive(Clone, Debug)]
pub struct Runner {
    steps: Vec<Step>,
    at: usize,
    began: Option<Tick>,
    /// Events before this step.
    before: usize,
    /// The verb is done, and what is expected is waited for.
    done: bool,
    state: State,
}

impl Runner {
    #[must_use]
    pub fn new(mut steps: Vec<Step>, words: Words) -> Self {
        for step in &mut steps {
            step.expect = std::mem::take(&mut step.expect).into_iter().map(|e| e.worded(words)).collect();
        }
        Self { steps, at: 0, began: None, before: 0, done: false, state: State::Running }
    }

    #[must_use]
    pub fn state(&self) -> &State {
        &self.state
    }

    /// The step that is on, counted from 0; all of them once it has passed.
    #[must_use]
    pub fn step(&self) -> usize {
        self.at
    }

    /// All steps.
    #[must_use]
    pub fn steps(&self) -> usize {
        self.steps.len()
    }

    /// The events before the step that is on.
    #[must_use]
    pub fn before(&self) -> usize {
        self.before
    }

    /// The verb of a step, counted from 0.
    #[must_use]
    pub fn verb(&self, step: usize) -> &str {
        self.steps.get(step).map_or("", |s| s.verb.as_str())
    }

    /// The step that is on, or the one that failed.
    #[must_use]
    pub fn current(&self) -> Option<&Step> {
        self.steps.get(self.at)
    }

    /// The step whose verb has something to do, counted from 0.
    #[must_use]
    pub fn acting(&self) -> Option<usize> {
        (self.state == State::Running && !self.done).then_some(self.at)
    }

    /// One tick of the step that is on. `progress` is not looked at once the verb is done.
    pub fn advance(&mut self, progress: Progress, sight: &Sight, log: &EventLog) {
        let now = sight.tick;
        if self.state != State::Running {
            return;
        }
        let Some(step) = self.steps.get(self.at) else {
            self.state = State::Passed;
            return;
        };
        let began = *self.began.get_or_insert(now);
        if !self.done {
            match progress {
                Progress::Going => {}
                Progress::Done => self.done = true,
                Progress::Failed(why) => return self.fail(now, why),
            }
        }
        let missing = step.expect.iter().find(|e| !e.met(sight, log, self.before));
        if self.done && missing.is_none() {
            (self.at, self.began, self.before, self.done) = (self.at + 1, None, log.0.len(), false);
            if self.at == self.steps.len() {
                self.state = State::Passed;
            }
        } else if now.since(began) >= step.limit {
            let why = if self.done { format!("done, but not so: {missing:?}") } else { "not done".to_owned() };
            let limit = step.limit;
            self.fail(now, format!("{why} within {limit} ticks"));
        }
    }

    /// What the verb of a step that ran out of ticks waited for.
    pub fn waited(&mut self, what: &str) {
        if let State::Failed(f) = &mut self.state
            && !self.done
            && !what.is_empty()
        {
            f.why = format!("{}; it waited for {what}", f.why);
        }
    }

    /// The step that is on fails, for a reason its verb does not know of.
    pub fn fail(&mut self, tick: Tick, why: String) {
        if self.state == State::Running {
            self.break_off(tick, why);
        }
    }

    /// Red for what is no step's fault, even once all steps have passed; a run that is red already keeps its first reason. After the last step it is told with that one.
    pub fn break_off(&mut self, tick: Tick, why: String) {
        if matches!(self.state, State::Failed(_)) {
            return;
        }
        self.at = self.at.min(self.steps.len().saturating_sub(1));
        let verb = self.verb(self.at).to_owned();
        self.state = State::Failed(Failure { step: self.at + 1, verb, tick, why });
    }
}
