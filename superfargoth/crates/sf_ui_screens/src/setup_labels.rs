//! The setup screen's own words ([`SetupLabels`]), and which of them a state is told in.

use bevy_ecs::prelude::Resource;
use sf_ui::setup::{SetupReason, SetupWhy};

/// Fixed words of the setup screen ([`crate::SetupScreen`]), in the way of [`crate::ServiceLabels`]: English here, their Fluent ids in
/// `stock_words.rs`. Everything about one step (its name, its note, its stages) is its record's.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct SetupLabels {
    /// Why there is work: never done, stopped on the way, done for something else than is there now.
    pub never_title: String,
    pub never_note: String,
    pub stopped_note: String,
    pub changed_title: String,
    pub changed_note: String,
    pub again_title: String,
    pub again_note: String,
    /// The folder looked for: where it was looked for (`{origin}`, `{path}` replaced), how to give it.
    pub looked_at: String,
    pub place: String,
    pub place_own: String,
    pub folder_hint: String,
    /// The folder list (`{path}`, `{n}` replaced).
    pub folders_in: String,
    pub drives: String,
    pub no_folders: String,
    pub more_folders: String,
    pub reading: String,
    pub up: String,
    /// A folder just given is looked at; one that is refused (`{path}`, `{reason}` replaced).
    pub looking: String,
    pub refused: String,
    /// A folder that is taken, but lacks what a whole one has (`{what}` replaced).
    pub incomplete: String,
    /// The work.
    pub working_title: String,
    pub stop_note: String,
    pub stopping: String,
    /// The time left (`{n}` replaced; one minute has its own line, a language has its plurals there).
    pub left_unknown: String,
    pub left_under_one: String,
    pub left_one: String,
    pub left_many: String,
    pub left_most_one: String,
    pub left_most_many: String,
    /// What failed (`{step}`, `{reason}` replaced).
    pub failed_title: String,
    pub failed_line: String,
    pub failed_note: String,
    pub finished: String,
    /// Reasons (`{words}`: the system's or the work's own, `{what}`: what the step's record says is missing).
    pub no_folder: String,
    pub lacks: String,
    pub broke_off: String,
    pub unfinished: String,
    pub wrong_step: String,
    pub no_thread: String,
    pub wrong_file: String,
    pub wrong_records: String,
    /// Buttons (`{step}` replaced where there is more than one folder).
    pub prepare: String,
    pub go_on: String,
    pub start_without: String,
    pub start_anyway: String,
    pub other_folder: String,
    pub other_folder_of: String,
    pub take: String,
    pub keep: String,
    pub skip: String,
    pub stop: String,
    pub try_again: String,
    pub quit: String,
}

impl Default for SetupLabels {
    fn default() -> Self {
        Self {
            never_title: "First-time setup".into(),
            never_note: "The world is prepared once from your copy of the game. That folder is not changed.".into(),
            stopped_note: "Finished parts are kept.".into(),
            changed_title: "Your mods have changed".into(),
            changed_note: "Only what changed is prepared again.".into(),
            again_title: "Prepare again".into(),
            again_note: "Checks everything and makes what is missing or out of date.".into(),
            looked_at: "Not found. Looked in:".into(),
            place: "{origin}: {path}".into(),
            place_own: "Chosen by you: {path}".into(),
            folder_hint: "Type or paste the path, drop the folder on the window, or pick it below.".into(),
            folders_in: "In {path}:".into(),
            drives: "Drives:".into(),
            no_folders: "No folders in {path}.".into(),
            more_folders: "{n} more folders. Type the path to reach them.".into(),
            reading: "Reading...".into(),
            up: ".. up one folder".into(),
            looking: "Checking the folder...".into(),
            refused: "{path}: {reason}".into(),
            incomplete: "Not in this copy: {what}. You can go on, but its content may be missing in the game.".into(),
            working_title: "Preparing the world".into(),
            stop_note: "You can stop or quit at any time. Preparation resumes where it left off.".into(),
            stopping: "Stopping...".into(),
            left_unknown: "Estimating the time left".into(),
            left_under_one: "Less than a minute left".into(),
            left_one: "About a minute left".into(),
            left_many: "About {n} minutes left".into(),
            left_most_one: "At most a minute left".into(),
            left_most_many: "At most {n} minutes left".into(),
            failed_title: "A step failed".into(),
            failed_line: "{step}: {reason}".into(),
            failed_note: "Finished parts are kept.".into(),
            finished: "Everything is ready".into(),
            no_folder: "There is no such folder.".into(),
            lacks: "{what} is not in this folder.".into(),
            broke_off: "The step crashed: {words}".into(),
            unfinished: "The step stopped before it finished.".into(),
            wrong_step: "Error in the list of setup steps: {words}".into(),
            no_thread: "Could not start: {words}".into(),
            wrong_file: "Could not read or write a file: {words}".into(),
            wrong_records: "Could not read the list of setup steps ({words}). Reinstalling the game may help.".into(),
            prepare: "Prepare".into(),
            go_on: "Continue".into(),
            start_without: "Start without it".into(),
            start_anyway: "Start anyway".into(),
            other_folder: "Another folder".into(),
            other_folder_of: "Another folder: {step}".into(),
            take: "Use this folder".into(),
            keep: "Back".into(),
            skip: "Continue without it".into(),
            stop: "Stop".into(),
            try_again: "Try again".into(),
            quit: "Quit".into(),
        }
    }
}

impl SetupLabels {
    /// `reason` for the player.
    #[must_use]
    pub fn reason(&self, reason: &SetupReason) -> String {
        match reason {
            SetupReason::Said(words) => words.clone(),
            SetupReason::Panicked(words) => self.broke_off.replace("{words}", words),
            SetupReason::Unfinished => self.unfinished.clone(),
            SetupReason::UnknownVerb(_) | SetupReason::UnknownNeed(_) | SetupReason::Circle => self.wrong_step.replace("{words}", &reason.to_string()),
            SetupReason::NoThread(words) => self.no_thread.replace("{words}", words),
            SetupReason::NoFolder => self.no_folder.clone(),
            SetupReason::Lacks(what) => self.lacks.replace("{what}", what),
            SetupReason::Records(words) => self.wrong_records.replace("{words}", words),
            SetupReason::File(words) => self.wrong_file.replace("{words}", words),
        }
    }

    /// The time left: `minutes` as [`sf_ui::progress::minutes_shown`] gives them, none while it is not known.
    #[must_use]
    pub fn left(&self, minutes: Option<u32>, at_most: bool) -> String {
        let many = match (minutes, at_most) {
            (None, _) => return self.left_unknown.clone(),
            (Some(0), _) => return self.left_under_one.clone(),
            (Some(1), false) => return self.left_one.clone(),
            (Some(1), true) => return self.left_most_one.clone(),
            (Some(_), false) => &self.left_many,
            (Some(_), true) => &self.left_most_many,
        };
        many.replace("{n}", &minutes.unwrap_or_default().to_string())
    }

    pub(crate) fn why(&self, why: SetupWhy) -> [&String; 2] {
        match why {
            SetupWhy::Never => [&self.never_title, &self.never_note],
            SetupWhy::Stopped => [&self.never_title, &self.stopped_note],
            SetupWhy::Changed => [&self.changed_title, &self.changed_note],
            SetupWhy::Again => [&self.again_title, &self.again_note],
        }
    }
}
