//! What stands between the first start's steps (`sf_ui::setup::SetupRun`) and the setup screen: [`SetupPlugin`] polls the run,
//! reads the folders of the list, answers the screen's intents and tells the host the end ([`SetupEvent`]).
//!
//! A host starts a [`SetupRun`]; when that is not [`SetupState::Finished`] at once, it adds this plugin, inserts
//! [`SetupDriver`], opens a screen with [`SetupScreen`] and waits for the event.

use std::path::PathBuf;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::progress::{EstimateRules, KNOWN_AFTER_S, KNOWN_AFTER_SHARE, UNKNOWN_MOST, WEIGHT_S};
use sf_ui::setup::{SetupKind, SetupNow, SetupReason, SetupRun, SetupState};
use sf_ui::setup_folders::{FolderBrowser, FolderSpot};
use sf_ui_bevy::UiLocalizer;

use crate::ScreenSystems;
use crate::setup_screen::{SetupFolder, SetupFolderPage, SetupIntent, SetupPage, SetupScreen, SetupScreenEvent, SetupScreenModel};

/// The end of the setup, once.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupEvent {
    /// The game can start; `complete`: nothing was left out.
    Finished { complete: bool },
    /// The player leaves. The work is asked to stop; what it finished stays.
    Quit,
}

/// The estimate's tunables ([`sf_ui::progress::PROGRESS_TUNABLES`]).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct SetupRules(pub EstimateRules);

/// The folder list and the field of a [`SetupFolderPage`].
#[derive(Default)]
pub(crate) struct FolderWalk {
    browser: FolderBrowser,
    /// What the field is to say.
    path: String,
    /// The page under way is the player's, or the first: the field says it too.
    follow: bool,
    /// The player asked for it: a page of the list, or the answer to a folder taken.
    walked: bool,
}

impl FolderWalk {
    /// The first page: the nearest folder there is.
    pub fn begin(&mut self, near: PathBuf) {
        self.path.clear();
        (self.follow, self.walked) = (true, false);
        self.browser.open(FolderSpot::Near(near));
    }

    pub fn go(&mut self, spot: FolderSpot) {
        (self.follow, self.walked) = (true, true);
        self.browser.open(spot);
    }

    /// The one just given is not the one: it stays in the field, to be mended.
    pub fn refused(&mut self, path: PathBuf) {
        self.path = path.display().to_string();
        (self.follow, self.walked) = (false, true);
        self.browser.open(FolderSpot::Near(path));
    }

    /// Takes a list that is ready; whether the page is another one than at the last look.
    pub fn poll(&mut self) -> bool {
        let reading = self.browser.reading();
        if self.browser.poll() && self.follow {
            self.path = self.browser.page().and_then(|p| p.at.as_ref()).map(|at| at.display().to_string()).unwrap_or_default();
        }
        // Also a read that began since the last look.
        reading
    }

    pub fn page(&self) -> SetupFolderPage {
        let list = self.browser.page().cloned();
        SetupFolderPage { path: self.path.clone(), walked: self.walked, list, reading: self.browser.reading(), ..SetupFolderPage::default() }
    }
}

/// The run the screen shows.
#[derive(Resource)]
pub struct SetupDriver {
    run: SetupRun,
    walk: FolderWalk,
    seen: Option<(SetupState, SetupNow)>,
    model: SetupScreenModel,
    ended: bool,
}

impl SetupDriver {
    #[must_use]
    pub fn new(run: SetupRun) -> Self {
        Self { run, walk: FolderWalk::default(), seen: None, model: SetupScreenModel::default(), ended: false }
    }

    #[must_use]
    pub fn run(&self) -> &SetupRun {
        &self.run
    }

    pub(crate) fn run_mut(&mut self) -> &mut SetupRun {
        &mut self.run
    }

    pub(crate) fn model(&self) -> &SetupScreenModel {
        &self.model
    }

    pub(crate) fn answer(&mut self, intent: SetupIntent) -> Option<SetupEvent> {
        match intent {
            SetupIntent::Take(path) => {
                let first = self.run.steps().iter().find(|s| matches!(s.def.kind, SetupKind::Folder { .. })).map(|s| s.id.clone());
                // Dropped while the work waits: for the first folder.
                if let Some(step) = first {
                    self.run.change_folder(&step);
                }
                self.run.take_folder(path);
            }
            SetupIntent::Open(spot) => self.walk.go(spot),
            SetupIntent::ChangeFolder(step) => self.run.change_folder(&step),
            SetupIntent::Keep => self.run.keep_folder(),
            SetupIntent::Skip => self.run.skip(),
            SetupIntent::Prepare => self.run.prepare(),
            SetupIntent::StartWithout => self.run.start_without(),
            SetupIntent::Stop => self.run.stop(),
            SetupIntent::TryAgain => self.run.try_again(),
            SetupIntent::Quit => {
                self.run.stop();
                return Some(SetupEvent::Quit);
            }
        }
        None
    }

    /// The list's folder for a step that is asked for now: the one refused, the one there is, the first place looked at.
    fn browse(&mut self, step: &str) {
        let refused = if let SetupState::Folder { refused: Some((path, _)), .. } = self.run.state() { Some(path.clone()) } else { None };
        if let Some(path) = refused {
            self.walk.refused(path);
        } else {
            let there = self.run.folders().get(step).map(PathBuf::from);
            self.walk.begin(there.or_else(|| self.run.places(step).into_iter().next().map(|p| p.path)).unwrap_or_default());
        }
    }

    /// The folder of `step`, when there is one.
    fn folder(&self, step: &str, text: &dyn Fn(&str) -> String) -> Option<SetupFolder> {
        let path = self.run.folders().get(step)?.to_path_buf();
        let label = text(&self.run.step(step)?.def.label);
        Some(SetupFolder { step: step.to_owned(), label, path, lacks: self.run.lacking(step).iter().map(|what| text(what)).collect() })
    }

    /// The folders there are, in the order of their steps.
    pub(crate) fn folders(&self, text: &dyn Fn(&str) -> String) -> Vec<SetupFolder> {
        self.run.steps().iter().filter_map(|s| self.folder(&s.id, text)).collect()
    }

    fn page(&self, state: &SetupState, text: &dyn Fn(&str) -> String) -> Option<SetupPage> {
        let words = |reason: &SetupReason| match reason {
            SetupReason::Lacks(what) => SetupReason::Lacks(text(what)),
            reason => reason.clone(),
        };
        let label = |id: &str| self.run.step(id).map_or_else(|| id.to_owned(), |s| text(&s.def.label));
        Some(match state {
            SetupState::Checking => return None,
            SetupState::Folder { step, refused } => SetupPage::Folder(Box::new(SetupFolderPage {
                step: step.clone(),
                label: label(step),
                note: self.run.step(step).map(|s| text(&s.def.note)).unwrap_or_default(),
                places: self.run.places(step).into_iter().map(|mut place| {
                    place.origin = text(&place.origin);
                    place
                }).collect(),
                refused: refused.as_ref().map(|(path, reason)| (path.clone(), words(reason))),
                skip: self.run.may_skip(),
                keep: self.run.folders().get(step).is_some(),
                ..self.walk.page()
            })),
            SetupState::Ready { why, without } => {
                SetupPage::Ready { why: *why, without: *without, folders: self.folders(text) }
            }
            SetupState::Working | SetupState::Stopping => {
                let now = self.run.now().clone();
                SetupPage::Working { now: SetupNow { stage: text(&now.stage), ..now }, stopping: *state == SetupState::Stopping }
            }
            SetupState::Failed { step, reason, usable, skip } => {
                let step = if step.is_empty() { String::new() } else { label(step) };
                let folders = self.run.failed_folders().iter().filter_map(|id| self.folder(id, text)).collect();
                SetupPage::Failed { step, reason: words(reason), usable: *usable, skip: *skip, folders }
            }
            SetupState::Finished { .. } => SetupPage::Finished,
        })
    }
}

impl SetupDriver {
    /// Takes what the run and the list have ready and brings the model up to it; whether anything is another now. `again`: the words are.
    pub(crate) fn look(&mut self, again: bool, text: &dyn Fn(&str) -> String) -> bool {
        self.run.poll();
        for (step, reason) in self.run.take_issues() {
            warn!("setup: {step}: {reason}");
        }
        let (state, now) = (self.run.state().clone(), self.run.now().clone());
        let before = self.seen.take();
        let mut news = again || before.as_ref().is_none_or(|(s, n)| *s != state || *n != now);
        if let SetupState::Folder { step, .. } = &state {
            if before.as_ref().is_none_or(|(s, _)| *s != state) {
                self.browse(step);
            }
            news |= self.walk.poll();
        }
        if news {
            if let Some(page) = self.page(&state, text) {
                self.model.page = page;
            }
            self.model.busy = state == SetupState::Checking;
        }
        self.seen = Some((state, now));
        news
    }
}

/// The systems of [`SetupDriver`] (module docs), and the estimate's tunables. Needs [`crate::SfScreensPlugin`].
pub struct SetupPlugin;

impl Plugin for SetupPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SetupRules>().add_message::<SetupEvent>();
        let _ = app.add_tunable(&KNOWN_AFTER_S).bind_resource(|r: &mut SetupRules, v| r.0.known_after_s = v);
        let _ = app.add_tunable(&KNOWN_AFTER_SHARE).bind_resource(|r: &mut SetupRules, v| r.0.known_after_share = v);
        let _ = app.add_tunable(&UNKNOWN_MOST).bind_resource(|r: &mut SetupRules, v| r.0.unknown_most = v);
        let _ = app.add_tunable(&WEIGHT_S).bind_resource(|r: &mut SetupRules, v| r.0.weight_s = v);
        app.add_systems(Update, drive_setup.run_if(resource_exists::<SetupDriver>).after(ScreenSystems::Input).before(ScreenSystems::Sync));
    }
}

fn drive_setup(
    mut driver: ResMut<SetupDriver>,
    rules: Res<SetupRules>,
    strings: Option<Res<UiLocalizer>>,
    mut intents: MessageReader<SetupScreenEvent>,
    mut screens: Query<&mut SetupScreen>,
    mut out: MessageWriter<SetupEvent>,
) {
    let driver = &mut *driver;
    if rules.is_changed() {
        driver.run.set_rules(rules.0);
    }
    for intent in intents.read() {
        if let Some(event) = driver.answer(intent.intent.clone())
            && !driver.ended
        {
            driver.ended = true;
            out.write(event);
        }
    }
    let words = |key: &str| strings.as_ref().and_then(|s| s.0.text(key)).unwrap_or_else(|| key.to_owned());
    let news = driver.look(strings.as_ref().is_some_and(DetectChanges::is_changed), &words);
    if let SetupState::Finished { complete } = *driver.run.state()
        && !driver.ended
    {
        driver.ended = true;
        out.write(SetupEvent::Finished { complete });
    }
    for mut screen in &mut screens {
        if news || screen.is_added() {
            screen.model = driver.model.clone();
        }
    }
}
