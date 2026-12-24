//! The start page's own words ([`StartLabels`]). The time left and "Stopping" are [`crate::SetupLabels`]'s.

use bevy_ecs::prelude::Resource;
use sf_ui::setup_parts::{PartNow, PartState, Stock};

/// Fixed words of the start page ([`crate::StartPage`]): English here, their Fluent ids in `stock_words.rs`. A part's name and what
/// is missing without it are its record's.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct StartLabels {
    /// Buttons.
    pub play: String,
    pub prepare: String,
    pub cancel: String,
    pub details: String,
    pub quit: String,
    pub back: String,
    pub again: String,
    pub retry: String,
    pub leave: String,
    pub take_back: String,
    /// The status line (`{part}`, `{parts}`, `{n}` replaced).
    pub ready: String,
    pub looking: String,
    pub first: String,
    pub some_missing: String,
    pub failed_one: String,
    pub failed_many: String,
    pub changed: String,
    pub later: String,
    pub percent: String,
    /// How a part stands.
    pub missing: String,
    pub to_check: String,
    pub waiting: String,
    pub running: String,
    pub done: String,
    pub left: String,
    pub failed: String,
    /// A part's row (`{what}`, `{n}` replaced).
    pub without: String,
    pub more_failures: String,
    /// Sizes (`{n}` replaced).
    pub megabytes: String,
    pub gigabytes: String,
}

impl Default for StartLabels {
    fn default() -> Self {
        Self {
            play: "Play".into(),
            prepare: "Prepare".into(),
            cancel: "Cancel".into(),
            details: "Details".into(),
            quit: "Quit".into(),
            back: "Back".into(),
            again: "Prepare again".into(),
            retry: "Try again".into(),
            leave: "Leave for later".into(),
            take_back: "Take back".into(),
            ready: "Ready".into(),
            looking: "Checking what is there".into(),
            first: "Has to be prepared once before the first game".into(),
            some_missing: "Not prepared yet: {parts}".into(),
            failed_one: "Failed: {part}".into(),
            failed_many: "{n} parts failed".into(),
            changed: "The game's files or mods have changed".into(),
            later: "Left for later: {parts}".into(),
            percent: "{n} %".into(),
            missing: "Not prepared".into(),
            to_check: "To check".into(),
            waiting: "Waiting".into(),
            running: "Running".into(),
            done: "Ready".into(),
            left: "Left for later".into(),
            failed: "Failed".into(),
            without: "Missing in the game: {what}".into(),
            more_failures: "{n} more".into(),
            megabytes: "{n} MB".into(),
            gigabytes: "{n} GB".into(),
        }
    }
}

const MIB: f64 = 1024.0 * 1024.0;
/// Failures of one part that are told line by line; the rest is counted.
const FAILURES_SHOWN: usize = 3; // tunables: const (UI layout, lines)

/// `seconds` as a clock shows them.
#[must_use]
pub fn clock(seconds: f64) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a clock's whole seconds")]
    let all = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

impl StartLabels {
    pub(crate) fn state(&self, state: PartState) -> &str {
        match state {
            PartState::Missing => &self.missing,
            PartState::ToCheck => &self.to_check,
            PartState::Waiting => &self.waiting,
            PartState::Running => &self.running,
            PartState::Ready => &self.done,
            PartState::Left => &self.left,
            PartState::Failed => &self.failed,
        }
    }

    /// The size of `stock`; nothing where there is none.
    #[must_use]
    pub fn size(&self, stock: Option<Stock>) -> String {
        let bytes = stock.map_or(0, |s| s.bytes);
        #[allow(clippy::cast_precision_loss, reason = "shown with a digit or two")]
        let megabytes = bytes as f64 / MIB;
        match bytes {
            0 => String::new(),
            _ if megabytes < 1.0 => self.megabytes.replace("{n}", "< 1"),
            _ if megabytes < 1000.0 => self.megabytes.replace("{n}", &format!("{megabytes:.0}")),
            _ => self.gigabytes.replace("{n}", &format!("{:.1}", megabytes / 1024.0)),
        }
    }

    /// Why `part` failed: each cause once, one to a line.
    pub(crate) fn causes(&self, part: &PartNow) -> String {
        let mut lines: Vec<&str> = Vec::new();
        for failure in part.failures.iter().filter(|_| part.state == PartState::Failed) {
            if !lines.contains(&failure.line.as_str()) {
                lines.push(&failure.line);
            }
        }
        let more = lines.len().saturating_sub(FAILURES_SHOWN);
        let more = (more > 0).then(|| self.more_failures.replace("{n}", &more.to_string()));
        lines.into_iter().take(FAILURES_SHOWN).map(str::to_owned).chain(more).collect::<Vec<_>>().join("\n")
    }
}
