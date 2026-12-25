//! A playthrough as a file (`playtests/<name>.ron`).

use std::fmt;

use ron::value::RawValue;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use sf_vfs::{DirEntry, Vfs, VfsPath};

use crate::{EventLog, Sight};

/// The words for a key of the player's language; what is no key is the words themselves.
pub type Words<'a> = &'a dyn Fn(&str) -> String;

/// A playthrough: one player, from a start, step by step.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Playthrough {
    /// What it shows.
    pub description: String,
    pub start: Start,
    /// The dice of the whole run: the foes' and the player's.
    pub seed: u64,
    /// Who plays: `playtests/skill/<skill>.ron`.
    pub skill: String,
    /// How `go_to`, and what is made of it, gets there.
    #[serde(default)]
    pub travel: Travel,
    /// Buttons, by key or words, that are chosen whenever they come up between other things: a message box to be read and closed.
    #[serde(default)]
    pub dismiss: Vec<String>,
    pub steps: Vec<Step>,
}

/// How the player gets from place to place. The steps are the same either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum Travel {
    /// In one step, as through a door: for whatever is not about the way.
    #[default]
    Jump,
    /// On foot.
    Walk,
}

/// Where a playthrough begins. The host goes there before the first tick.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub enum Start {
    /// A level by its name.
    Level(String),
    /// The main menu, before a game.
    MainMenu,
}

/// One thing to do.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The name a crate registered the verb under.
    #[serde(rename = "do")]
    pub verb: String,
    /// What the verb needs to know: its own fields, read by it ([`Step::args`]).
    pub with: Box<RawValue>,
    /// What must be so once the verb is done.
    #[serde(default)]
    pub expect: Vec<Expect>,
    /// Ticks (60 a second) until the step has failed.
    pub limit: u32,
}

/// Something a person could see that must be so at a step's end.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub enum Expect {
    /// Somebody of this name died during the step.
    Died(String),
    /// This screen is open.
    Screen(String),
    /// These words stand somewhere on the screen, in a line of their own or within one: a key of the player's language, or the words.
    Says(String),
    /// The player stands in the world and lives.
    Alive,
    /// The player is in this part of the world, as the game names it.
    In(String),
    /// So many there are of something the game can count, by the game's name for it.
    Is(String, i64),
    /// No more than so many.
    AtMost(String, i64),
    /// So many more than when the step began (fewer: below 0).
    Gained(String, i64),
    /// So much or more: for what goes on by itself, as a clock does.
    GainedAtLeast(String, i64),
    Not(Box<Self>),
}

impl Expect {
    /// With the words in place of their keys.
    #[must_use]
    pub fn worded(self, words: Words) -> Self {
        match self {
            Self::Says(key) => Self::Says(words(&key)),
            Self::Not(what) => Self::Not(Box::new(what.worded(words))),
            other => other,
        }
    }

    /// What the game must count for it.
    #[must_use]
    pub fn counted(&self) -> Option<&str> {
        match self {
            Self::Is(what, _) | Self::AtMost(what, _) | Self::Gained(what, _) | Self::GainedAtLeast(what, _) => Some(what),
            Self::Not(what) => what.counted(),
            _ => None,
        }
    }

    /// Whether it asks in which part of the world the player is.
    #[must_use]
    pub fn asks_where(&self) -> bool {
        match self {
            Self::In(_) => true,
            Self::Not(what) => what.asks_where(),
            _ => false,
        }
    }

    /// Whether it is so. `before`: the events before the step.
    #[must_use]
    pub fn met(&self, sight: &Sight, log: &EventLog, before: usize) -> bool {
        match self {
            Self::Died(name) => log.died(name, before),
            Self::Screen(name) => sight.screen.open.contains(name),
            Self::Says(words) => sight.screen.says(words),
            Self::Alive => sight.me.alive,
            Self::In(place) => sight.here == *place,
            Self::Is(what, n) => sight.counts.get(what).is_some_and(|c| c.now == *n),
            Self::AtMost(what, n) => sight.counts.get(what).is_some_and(|c| c.now <= *n),
            Self::Gained(what, n) => sight.counts.get(what).is_some_and(|c| c.now.saturating_sub(c.before) == *n),
            Self::GainedAtLeast(what, n) => sight.counts.get(what).is_some_and(|c| c.now.saturating_sub(c.before) >= *n),
            Self::Not(what) => !what.met(sight, log, before),
        }
    }
}

/// A file that is not there or not right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileError {
    pub path: String,
    pub why: String,
}

impl FileError {
    pub(crate) fn new(path: &str, why: impl fmt::Display) -> Self {
        Self { path: path.to_owned(), why: why.to_string() }
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.why)
    }
}

impl std::error::Error for FileError {}

/// Whether a playthrough's name is plain (ASCII letters, digits, `_` and `-`; `/` after the folder it lies in): hosts make folders of it, and empty them.
///
/// # Errors
/// It is not.
pub fn plain_name(name: &str) -> Result<(), String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let part = |p: &str| !p.is_empty() && p.chars().all(plain);
    if name.split('/').all(part) { Ok(()) } else { Err(format!("{name:?} is no name of a playthrough: letters, digits, `_` and `-` only, and `/` between folders")) }
}

pub(crate) fn read(vfs: &Vfs, path: &str) -> Result<String, FileError> {
    let at = VfsPath::new(path).map_err(|e| FileError::new(path, e))?;
    let bytes = vfs.read(&at).map_err(|e| FileError::new(path, e))?;
    String::from_utf8(bytes).map_err(|e| FileError::new(path, e))
}

impl Playthrough {
    /// The names of the playthroughs in the folder `playtests/<folder>/`, in order, with those in folders within it.
    #[must_use]
    pub fn names(vfs: &Vfs, folder: &str) -> Vec<String> {
        let mut names = Vec::new();
        for entry in vfs.read_dir(&format!("playtests/{folder}")) {
            match &entry {
                DirEntry::File(_) => names.extend(entry.name().strip_suffix(".ron").map(|n| format!("{folder}/{n}"))),
                DirEntry::Dir(within) => names.extend(Self::names(vfs, &format!("{folder}/{within}"))),
            }
        }
        names
    }

    /// Reads `playtests/<name>.ron`.
    ///
    /// # Errors
    /// It is not there, or wrong; the message names the file.
    pub fn read(vfs: &Vfs, name: &str) -> Result<Self, FileError> {
        let path = format!("playtests/{name}.ron");
        Self::parse(&path, &read(vfs, &path)?)
    }

    /// # Errors
    /// The text is no playthrough; the message names `path`.
    pub fn parse(path: &str, text: &str) -> Result<Self, FileError> {
        let play: Self = ron::from_str(text).map_err(|e| FileError::new(path, e))?;
        if play.steps.is_empty() {
            return Err(FileError::new(path, "no steps"));
        }
        if let Some(i) = play.steps.iter().position(|s| s.limit == 0) {
            return Err(FileError::new(path, format!("step {}: a limit of 0 ticks", i + 1)));
        }
        Ok(play)
    }
}

impl Step {
    /// A step no file has: a verb made of others gives them their arguments with it.
    ///
    /// # Errors
    /// `with` is no RON.
    pub fn new(verb: &str, with: &str) -> Result<Self, String> {
        let with = RawValue::from_boxed_ron(with.into()).map_err(|e| format!("{verb}: {with}: {e}"))?;
        Ok(Self { verb: verb.to_owned(), with, expect: Vec::new(), limit: u32::MAX })
    }

    /// The arguments, as the verb has them.
    ///
    /// # Errors
    /// They are not what the verb takes.
    pub fn args<T: DeserializeOwned>(&self) -> Result<T, String> {
        ron::from_str(self.with.get_ron()).map_err(|e| e.to_string())
    }
}
