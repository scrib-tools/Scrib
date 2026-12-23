//! What happened in a run, to compare two of them.

use std::fmt;

use sf_action::{CharacterId, Tick};

/// Somebody, by the name the game gives them and their id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub name: String,
    pub id: CharacterId,
}

/// One event of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub tick: Tick,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// A blow landed, and what it took.
    Hit { by: Who, on: Who, damage: f32 },
    Died { who: Who, by: Option<Who> },
    /// A screen opened (or closed).
    Screen { name: String, open: bool },
    /// Words came up on a screen (`""`: on none, a short notice).
    Says { screen: String, words: String },
    /// A step was done, counted from 1.
    Step { step: usize, verb: String },
}

impl fmt::Display for Who {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.name, self.id.0)
    }
}

/// One line, exact: two events are the same if their lines are, so runs of two processes compare by text.
impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ", self.tick.0)?;
        match &self.what {
            What::Hit { by, on, damage } => write!(f, "hit {by} on {on}: {damage}"),
            What::Died { who, by: Some(by) } => write!(f, "died {who} by {by}"),
            What::Died { who, by: None } => write!(f, "died {who}"),
            What::Screen { name, open } => write!(f, "screen {name} {}", if *open { "opens" } else { "closes" }),
            What::Says { screen, words } => write!(f, "says {screen}: {words:?}"),
            What::Step { step, verb } => write!(f, "step {step} ({verb}) done"),
        }
    }
}

/// The events of a run, in their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventLog(pub Vec<Event>);

/// The first place where two logs part.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub at: usize,
    pub one: Option<Event>,
    pub other: Option<Event>,
    /// They part in the tick alone: the same thing, sooner or later.
    pub only_when: bool,
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = |e: &Option<Event>| e.as_ref().map_or_else(|| "nothing more".to_owned(), ToString::to_string);
        write!(f, "event {}: `{}`, the other run `{}`", self.at + 1, line(&self.one), line(&self.other))
    }
}

impl EventLog {
    pub fn push(&mut self, tick: Tick, what: What) {
        self.0.push(Event { tick, what });
    }

    /// Where this run and another part: another event, another order, another tick or another damage. `None`: they are the same.
    #[must_use]
    pub fn difference(&self, other: &Self) -> Option<Difference> {
        let at = (0..self.0.len().max(other.0.len())).find(|&i| self.0.get(i) != other.0.get(i))?;
        let (one, other) = (self.0.get(at).cloned(), other.0.get(at).cloned());
        let only_when = one.as_ref().zip(other.as_ref()).is_some_and(|(a, b)| a.what == b.what);
        Some(Difference { at, one, other, only_when })
    }

    /// Whether somebody of this name died, from event `from` on.
    #[must_use]
    pub fn died(&self, name: &str, from: usize) -> bool {
        self.0.iter().skip(from).any(|e| matches!(&e.what, What::Died { who, .. } if who.name == name))
    }
}
