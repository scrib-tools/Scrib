//! Test scene kit core, Bevy-free. Spec: `superfargoth/docs/specs/test-scene-kit.md`.
//!
//! A test scene declares its controls as data (`levels/<name>.kit.ron` in a game): a [`Kit`] of
//! tabbed [`Section`]s whose [`Row`]s are sliders, toggles, choices, buttons, A/B switches and
//! readouts, each bound to a tunable (by name) or to an action (by id, registered by the scene's
//! code), plus the scene's [`Check`] questions. This crate parses and validates a kit
//! ([`Kit::parse`], [`Kit::check_bindings`]), formats values and confirmations
//! ([`format_change`], [`Row::show`]) and composes the one scene line ([`scene_line`]). The panel,
//! the input seam and the toast are `sf_scenekit_bevy`'s.
//!
//! - **Quick keys are `Alt+1..Alt+9` only** ([`QuickKey`]): at most one per row, never two rows on
//!   one key. Whether a game binds them is the game's test (the kit knows no keymap).
//! - **A typo never shows a dead row:** a bound tunable or action that does not exist is a load
//!   error ([`KitError::UnknownTunable`], [`KitError::UnknownAction`]).

mod format;
mod tunables;
mod verdict;

#[cfg(test)]
mod tests;

use std::fmt;

use serde::Deserialize;

pub use format::{Chord, decimals, format_change, format_number, scene_line, snap};
pub use tunables::{ACCENT, BG, BG_ALPHA, BUTTON, DIM, FONT_PX, GLYPH_RATIO, OPEN_KEY, PANEL_WIDTH_PX, TEXT, TOAST_S, TUNABLES};
pub use verdict::{Answer, Verdict, append_toml, note_toml};

/// The most questions a check may ask (owner rule: 2-4 yes/no questions per check).
// tunables: const (an owner rule of the check format, not a quality or feel value)
pub const MAX_QUESTIONS: usize = 4;

/// A scene's controls (`levels/<name>.kit.ron`).
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Kit {
    /// The scene line's first words.
    pub title: String,
    /// Also stop the world while the panel is open (default: only the player's controls stop).
    #[serde(default)]
    pub pause_world: bool,
    /// One panel tab each, in order.
    #[serde(default)]
    pub sections: Vec<Section>,
    /// The visual checks this scene serves, with their questions (the Checks tab).
    #[serde(default)]
    pub checks: Vec<Check>,
}

/// One tab of rows.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub name: String,
    pub rows: Vec<Row>,
}

/// One arm of an [`Row::Ab`]: the tunable's value as `--set` takes it and a few words.
#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Arm {
    pub value: String,
    pub label: String,
}

/// A visual check the scene serves: its id and 1..[`MAX_QUESTIONS`] yes/no questions.
#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub id: String,
    /// What to look at (shown above the questions).
    #[serde(default)]
    pub look_for: String,
    pub questions: Vec<String>,
}

/// One control. Every row but a button and an A/B row binds a `tunable` or an `action` (exactly
/// one); `key` is an optional quick key (`"Alt+3"`).
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Row {
    Slider {
        id: String,
        label: String,
        #[serde(default)]
        tunable: Option<String>,
        #[serde(default)]
        action: Option<String>,
        min: f64,
        max: f64,
        step: f64,
        /// Shown after the value (`"m"`, `"s"`).
        #[serde(default)]
        unit: String,
        #[serde(default)]
        key: Option<String>,
    },
    Toggle {
        id: String,
        label: String,
        #[serde(default)]
        tunable: Option<String>,
        #[serde(default)]
        action: Option<String>,
        #[serde(default)]
        key: Option<String>,
    },
    /// A tunable choice takes the option text; an action takes its index.
    Choice {
        id: String,
        label: String,
        #[serde(default)]
        tunable: Option<String>,
        #[serde(default)]
        action: Option<String>,
        #[serde(default)]
        options: Vec<String>,
        /// An option list the scene's code provides at run time (`KitAppExt::kit_options`: one option per weather of the
        /// loaded book, say), so the file never lists data. Replaces `options`.
        #[serde(default)]
        options_from: Option<String>,
        #[serde(default)]
        key: Option<String>,
    },
    Button {
        id: String,
        label: String,
        action: String,
        #[serde(default)]
        key: Option<String>,
    },
    /// A look comparison: one tunable, two values (the scene registry's `ab`).
    Ab {
        id: String,
        label: String,
        tunable: String,
        a: Arm,
        b: Arm,
        #[serde(default)]
        key: Option<String>,
    },
    Readout {
        id: String,
        label: String,
        #[serde(default)]
        tunable: Option<String>,
        #[serde(default)]
        action: Option<String>,
    },
}

/// A row's widget kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Slider,
    Toggle,
    Choice,
    Button,
    Ab,
    Readout,
}

/// What a row reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bind<'a> {
    Tunable(&'a str),
    Action(&'a str),
}

/// A row's value: what a widget shows and what a change carries to its tunable or action.
#[derive(Clone, Debug, PartialEq)]
pub enum KitValue {
    Bool(bool),
    Float(f64),
    /// A choice's option, an A/B arm (0 = A).
    Index(usize),
    Text(String),
}

impl fmt::Display for KitValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(b) => f.write_str(on_off(*b)),
            Self::Float(v) => write!(f, "{v}"),
            Self::Index(i) => write!(f, "{i}"),
            Self::Text(t) => f.write_str(t),
        }
    }
}

/// `ON` / `OFF`, the confirmation words of every switch.
pub fn on_off(b: bool) -> &'static str {
    if b { "ON" } else { "OFF" }
}

/// A quick key: `Alt+1` .. `Alt+9` (the digit).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct QuickKey(u8);

impl QuickKey {
    /// `"Alt+3"` (any case, spaces allowed) -> 3; anything else is not a quick key.
    pub fn parse(text: &str) -> Option<Self> {
        let (modifier, key) = text.split_once('+')?;
        let key = key.trim();
        let digit = key.parse::<u8>().ok().filter(|d| (1..=9).contains(d) && key.len() == 1)?;
        modifier.trim().eq_ignore_ascii_case("alt").then_some(Self(digit))
    }

    /// The digit, 1..=9.
    pub fn digit(self) -> u8 {
        self.0
    }

    /// `"Alt+3"`.
    pub fn label(self) -> String {
        format!("Alt+{}", self.0)
    }
}

/// A kit that cannot load, named so the scene's author sees what to fix.
#[derive(thiserror::Error, Debug, Clone, PartialEq)]
pub enum KitError {
    #[error("kit RON: {0}")]
    Parse(String),
    #[error("the kit has no title")]
    NoTitle,
    #[error("row id {0:?} is used twice")]
    DuplicateId(String),
    #[error("row {row:?}: no tunable {name:?} (a typo would show a dead row)")]
    UnknownTunable { row: String, name: String },
    #[error("row {row:?}: no action {name:?} is registered")]
    UnknownAction { row: String, name: String },
    #[error("row {row:?}: quick key {key:?} is not Alt+1..Alt+9")]
    BadQuickKey { row: String, key: String },
    #[error("quick key {key} is on rows {first:?} and {second:?}")]
    DuplicateQuickKey { key: String, first: String, second: String },
    #[error("section {0:?} has no rows")]
    EmptySection(String),
    #[error("row {0:?} binds neither a tunable nor an action")]
    Unbound(String),
    #[error("row {0:?} binds both a tunable and an action")]
    TwoBindings(String),
    #[error("row {0:?}: min must be below max and the step positive")]
    BadRange(String),
    #[error("row {0:?}: a choice needs at least two options")]
    NoOptions(String),
    #[error("check {0:?} asks no question")]
    NoQuestions(String),
    #[error("check {check:?} asks {count} questions (at most {MAX_QUESTIONS})")]
    TooManyQuestions { check: String, count: usize },
}

impl Row {
    /// `(id, label, tunable, action, key)`.
    fn parts(&self) -> (&str, &str, Option<&str>, Option<&str>, Option<&str>) {
        match self {
            Self::Slider { id, label, tunable, action, key, .. }
            | Self::Toggle { id, label, tunable, action, key }
            | Self::Choice { id, label, tunable, action, key, .. } => (id, label, tunable.as_deref(), action.as_deref(), key.as_deref()),
            Self::Button { id, label, action, key } => (id, label, None, Some(action), key.as_deref()),
            Self::Ab { id, label, tunable, key, .. } => (id, label, Some(tunable), None, key.as_deref()),
            Self::Readout { id, label, tunable, action } => (id, label, tunable.as_deref(), action.as_deref(), None),
        }
    }

    pub fn id(&self) -> &str {
        self.parts().0
    }

    pub fn label(&self) -> &str {
        self.parts().1
    }

    /// The quick key as written (validated by [`Kit::validate`]).
    pub fn key(&self) -> Option<&str> {
        self.parts().4
    }

    /// The parsed quick key, if the row has a valid one.
    pub fn quick_key(&self) -> Option<QuickKey> {
        self.key().and_then(QuickKey::parse)
    }

    pub fn kind(&self) -> Kind {
        match self {
            Self::Slider { .. } => Kind::Slider,
            Self::Toggle { .. } => Kind::Toggle,
            Self::Choice { .. } => Kind::Choice,
            Self::Button { .. } => Kind::Button,
            Self::Ab { .. } => Kind::Ab,
            Self::Readout { .. } => Kind::Readout,
        }
    }

    /// What the row reads and writes.
    pub fn bind(&self) -> Result<Bind<'_>, KitError> {
        match self.parts() {
            (_, _, Some(t), None, _) => Ok(Bind::Tunable(t)),
            (_, _, None, Some(a), _) => Ok(Bind::Action(a)),
            (id, _, Some(_), Some(_), _) => Err(KitError::TwoBindings(id.to_owned())),
            (id, _, None, None, _) => Err(KitError::Unbound(id.to_owned())),
        }
    }

    /// The value as the row shows it: a slider's number at its step with its unit, a switch's
    /// ON / OFF, a choice's option, an A/B row's arm label.
    pub fn show(&self, value: &KitValue) -> String {
        match (self, value) {
            (Self::Slider { step, unit, .. }, KitValue::Float(v)) if unit.is_empty() => format_number(*v, *step),
            (Self::Slider { step, unit, .. }, KitValue::Float(v)) => format!("{} {unit}", format_number(*v, *step)),
            (Self::Choice { options, .. }, KitValue::Index(i)) => options.get(*i).cloned().unwrap_or_else(|| i.to_string()),
            (Self::Ab { a, b, .. }, KitValue::Index(i)) => (if *i == 0 { &a.label } else { &b.label }).clone(),
            (Self::Ab { a, b, .. }, KitValue::Text(t)) => {
                if *t == a.value {
                    a.label.clone()
                } else if *t == b.value {
                    b.label.clone()
                } else {
                    t.clone()
                }
            }
            (_, v) => v.to_string(),
        }
    }

    /// An A/B row's arm of `value` (0 = A, 1 = B), if it is one of them.
    pub fn arm_of(&self, value: &str) -> Option<usize> {
        match self {
            Self::Ab { a, b, .. } => [a, b].iter().position(|arm| arm.value == value),
            _ => None,
        }
    }
}

impl Kit {
    /// Parses and validates a kit's RON ([`Kit::validate`]); bindings are checked against the
    /// running app by [`Kit::check_bindings`].
    pub fn parse(text: &str) -> Result<Self, KitError> {
        // `tunable: "x"` rather than `tunable: Some("x")`: kits are written by hand.
        let options = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let kit: Self = options.from_str(text).map_err(|e| KitError::Parse(e.to_string()))?;
        kit.validate()?;
        Ok(kit)
    }

    /// The rules that need no app: a title, unique row ids, one binding per row, sane ranges and
    /// options, quick keys `Alt+1..9` on one row each, no empty section, 1..4 questions per check.
    pub fn validate(&self) -> Result<(), KitError> {
        if self.title.trim().is_empty() {
            return Err(KitError::NoTitle);
        }
        let mut ids: Vec<&str> = Vec::new();
        let mut keys: Vec<(QuickKey, &str)> = Vec::new();
        for section in &self.sections {
            if section.rows.is_empty() {
                return Err(KitError::EmptySection(section.name.clone()));
            }
            for row in &section.rows {
                let id = row.id();
                if ids.contains(&id) {
                    return Err(KitError::DuplicateId(id.to_owned()));
                }
                ids.push(id);
                row.bind()?;
                match row {
                    Row::Slider { min, max, step, .. } if !(min < max && *step > 0.0) => return Err(KitError::BadRange(id.to_owned())),
                    Row::Choice { options, options_from: None, .. } if options.len() < 2 => return Err(KitError::NoOptions(id.to_owned())),
                    _ => {}
                }
                if let Some(text) = row.key() {
                    let key = QuickKey::parse(text).ok_or_else(|| KitError::BadQuickKey { row: id.to_owned(), key: text.to_owned() })?;
                    if let Some((_, first)) = keys.iter().find(|(k, _)| *k == key) {
                        return Err(KitError::DuplicateQuickKey { key: key.label(), first: (*first).to_owned(), second: id.to_owned() });
                    }
                    keys.push((key, id));
                }
            }
        }
        for check in &self.checks {
            match check.questions.len() {
                0 => return Err(KitError::NoQuestions(check.id.clone())),
                n if n > MAX_QUESTIONS => return Err(KitError::TooManyQuestions { check: check.id.clone(), count: n }),
                _ => {}
            }
        }
        Ok(())
    }

    /// Every bound tunable and action exists (`tunable(name)`, `action(id)`: the app's).
    pub fn check_bindings(&self, tunable: impl Fn(&str) -> bool, action: impl Fn(&str) -> bool) -> Result<(), KitError> {
        for row in self.rows() {
            match row.bind()? {
                Bind::Tunable(name) if !tunable(name) => return Err(KitError::UnknownTunable { row: row.id().to_owned(), name: name.to_owned() }),
                Bind::Action(name) if !action(name) => return Err(KitError::UnknownAction { row: row.id().to_owned(), name: name.to_owned() }),
                _ => {}
            }
        }
        Ok(())
    }

    /// Every option provider a choice row names exists (`provider(id)`: the app's).
    pub fn check_options(&self, provider: impl Fn(&str) -> bool) -> Result<(), KitError> {
        for row in self.rows() {
            if let Row::Choice { options_from: Some(name), .. } = row
                && !provider(name)
            {
                return Err(KitError::UnknownAction { row: row.id().to_owned(), name: name.clone() });
            }
        }
        Ok(())
    }

    /// Every row, section by section.
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.sections.iter().flat_map(|s| s.rows.iter())
    }

    /// The row with this id.
    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows().find(|r| r.id() == id)
    }

    /// The rows with a quick key, by key.
    pub fn quick_keys(&self) -> Vec<(QuickKey, &Row)> {
        let mut keys: Vec<(QuickKey, &Row)> = self.rows().filter_map(|r| r.quick_key().map(|k| (k, r))).collect();
        keys.sort_by_key(|(k, _)| *k);
        keys
    }

    /// Every tunable a row binds (for "every tunable exists" tests and a tab's reset).
    pub fn tunables(&self) -> impl Iterator<Item = &str> {
        self.rows().filter_map(|r| match r.bind() {
            Ok(Bind::Tunable(t)) => Some(t),
            _ => None,
        })
    }

    /// Every action a row binds.
    pub fn actions(&self) -> impl Iterator<Item = &str> {
        self.rows().filter_map(|r| match r.bind() {
            Ok(Bind::Action(a)) => Some(a),
            _ => None,
        })
    }
}
