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
    pub again: String,
    pub retry: String,
    pub leave: String,
    pub take_back: String,
    pub other_folder: String,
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
    /// What a folder has not that a whole one has (`{what}` replaced).
    pub folder_lacks: String,
    /// The mods page (`{mods}`, `{version}`, `{n}` replaced).
    pub mods: String,
    pub mods_note: String,
    pub no_mods: String,
    pub mods_changed: String,
    pub mods_prepare: String,
    pub add_mods: String,
    pub open_folder: String,
    pub reload: String,
    pub undo: String,
    pub save: String,
    pub save_and_play: String,
    pub on: String,
    pub off: String,
    pub up: String,
    pub down: String,
    pub mod_new: String,
    pub mod_missing: String,
    pub mod_absent: String,
    pub mod_needs: String,
    pub mod_refuses: String,
    pub mod_version: String,
    pub mod_files: String,
    pub mod_loses: String,
    /// A download with several mods (`{on}`, `{n}` replaced), and what is asked before a mod that may do little is switched on.
    pub mod_parts_on: String,
    pub mod_shared: String,
    pub show_parts: String,
    pub hide_parts: String,
    pub mod_ask: String,
    pub mod_anyway: String,
    /// What the mods page's buttons answer (`{mods}`, `{words}`, `{path}` replaced).
    pub add_mods_note: String,
    pub no_mod_there: String,
    pub mods_there: String,
    pub mods_refused: String,
    pub mods_unread: String,
    pub mods_not_saved: String,
    pub folder_shut: String,
    pub folder_by_hand: String,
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
            again: "Prepare again".into(),
            retry: "Try again".into(),
            leave: "Skip for now".into(),
            take_back: "Don't skip".into(),
            other_folder: "Another folder".into(),
            ready: "Ready".into(),
            looking: "Checking what is there".into(),
            first: "Needs to be prepared once".into(),
            some_missing: "Not prepared yet: {parts}".into(),
            failed_one: "Failed: {part}".into(),
            failed_many: "{n} parts failed".into(),
            changed: "The game's files or mods have changed".into(),
            later: "Skipped for now: {parts}".into(),
            percent: "{n} %".into(),
            missing: "Not prepared".into(),
            to_check: "Not checked".into(),
            waiting: "Waiting".into(),
            running: "Running".into(),
            done: "Ready".into(),
            left: "Skipped".into(),
            failed: "Failed".into(),
            without: "Missing in the game: {what}".into(),
            more_failures: "{n} more".into(),
            folder_lacks: "Not in this folder: {what}".into(),
            mods: "Mods".into(),
            mods_note: "If two mods have the same file, the one lower in the list wins.".into(),
            no_mods: "The mods folder is empty".into(),
            mods_changed: "Unsaved changes".into(),
            mods_prepare: "The game has to be prepared for these mods".into(),
            add_mods: "Add mods".into(),
            open_folder: "Open mods folder".into(),
            reload: "Reload".into(),
            undo: "Undo changes".into(),
            save: "Save".into(),
            save_and_play: "Save and play".into(),
            on: "On".into(),
            off: "Off".into(),
            up: "Up".into(),
            down: "Down".into(),
            mod_new: "New".into(),
            mod_missing: "Not in the folder".into(),
            mod_absent: "Missing: {mods}. Add the mod it belongs to.".into(),
            mod_needs: "Needs: {mods}".into(),
            mod_refuses: "Conflicts with: {mods}".into(),
            mod_version: "Version {version}".into(),
            mod_files: "Files: {n}".into(),
            mod_loses: "Some files replaced by: {mods}".into(),
            mod_parts_on: "Parts on: {on} of {n}".into(),
            mod_shared: "Shared files".into(),
            show_parts: "Show parts".into(),
            hide_parts: "Hide parts".into(),
            mod_ask: "Much of this mod may not work.".into(),
            mod_anyway: "Switch on anyway".into(),
            add_mods_note: "Choose a mod's folder, a folder of mods, or a zip, 7z or rar file. They are copied to the mods folder.".into(),
            no_mod_there: "No mod in this folder".into(),
            mods_there: "Already in the mods folder: {mods}".into(),
            mods_refused: "Could not add from the mods folder: {words}".into(),
            mods_unread: "Could not read the mod list: {words}".into(),
            mods_not_saved: "Mods not saved: {words}".into(),
            folder_shut: "Could not open the mods folder: {words}".into(),
            folder_by_hand: "Open the mods folder yourself: {path}".into(),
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

    pub(crate) fn lacks(&self, what: &[String]) -> String {
        if what.is_empty() { String::new() } else { self.folder_lacks.replace("{what}", &what.join(", ")) }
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
