//! What stands between the setup's steps (`sf_ui::setup::SetupRun`), the mods ([`StartModHost`]) and the start page: [`StartRunPlugin`] fills
//! [`StartPageModel`] when something is another than before, answers [`StartIntent`] and tells the host the end ([`StartEnd`]).
//!
//! - A folder that is wanted, "Another folder" and "Add mods" open the folder page of the setup screen over the start page, in the screen [`FOLDER_SCREEN`].
//! - **Save** writes the profile, then everything is checked again. **Save and play** prepares first when that finds work.
//! - Play decides nothing for later starts: what failed or is missing is on the page again the next time. **Leave for later** does.
//!
//! A host inserts [`StartDriver`], opens a screen with [`crate::StartPage`] and waits for the message.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::setup::{SetupReason, SetupRun, SetupState, SetupWhy};
use sf_ui::setup_parts::PartState;
use sf_ui_bevy::{FileDragAndDrop, ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};

use crate::setup_labels::SetupLabels;
use crate::setup_run::{FolderWalk, SetupDriver, SetupPlugin, SetupRules};
use crate::setup_screen::{SetupFolderPage, SetupIntent, SetupPage, SetupScreen, SetupScreenEvent, SetupScreenModel};
use crate::start_labels::StartLabels;
use crate::start_mod_host::{MODS_SETTLE_S, StartModHost, StartModRun};
use crate::start_page::{StartIntent, StartPage, StartPageEvent, StartPageModel, StartRun};
use crate::ScreenSystems;

/// The record of the screen the folder pages open in.
pub const FOLDER_SCREEN: &str = "setup";

/// The end of the start page, once.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartEnd {
    /// The game is to start, as it is.
    Play,
    /// The player leaves. Work is asked to stop; what it finished stays.
    Quit,
}

#[derive(Resource, Clone, Copy, Debug)]
struct Settle(Duration);

/// "Add mods": the folder page is the player's walk to them.
#[derive(Default)]
struct Adding {
    walk: FolderWalk,
    chosen: PathBuf,
    refused: Option<(PathBuf, SetupReason)>,
}

/// The run and the mods the page shows.
#[derive(Resource)]
pub struct StartDriver {
    setup: SetupDriver,
    mods: Option<StartModRun>,
    model: StartPageModel,
    /// What the last button could not do.
    told: Option<String>,
    adding: Option<Adding>,
    /// The game starts once nothing is left to prepare.
    then_play: bool,
    ended: bool,
    /// The folder page's screen, while it is open.
    folder_page: Option<Entity>,
}

impl StartDriver {
    /// `run`: best from [`SetupRun::start_looking`]. No `mods`: the page lists none and changes none.
    #[must_use]
    pub fn new(run: SetupRun, mods: Option<StartModHost>, title: impl Into<String>, version: impl Into<String>) -> Self {
        let mods = mods.map(|host| StartModRun::new(host, run.folders()));
        let model = StartPageModel { title: title.into(), version: version.into(), busy: true, ..StartPageModel::default() };
        Self { setup: SetupDriver::new(run), mods, model, told: None, adding: None, then_play: false, ended: false, folder_page: None }
    }

    #[must_use]
    pub fn run(&self) -> &SetupRun {
        self.setup.run()
    }

    fn answer(&mut self, intent: StartIntent, labels: &StartLabels) -> Option<StartEnd> {
        self.told = None;
        let run = self.setup.run_mut();
        match intent {
            StartIntent::Play => return self.model.play.then_some(StartEnd::Play),
            StartIntent::Quit => {
                run.stop();
                return Some(StartEnd::Quit);
            }
            StartIntent::Prepare => run.prepare_open(),
            // "Try again" of a failed part too: a damaged product may be why. A host that cannot look over a part offers only that one, and
            // the work goes over what is not ready.
            StartIntent::PrepareAgain(part) => {
                if !run.prepare_again(&part.step, &part.id) {
                    run.prepare_open();
                }
            }
            StartIntent::Cancel => {
                run.stop();
                self.then_play = false;
            }
            StartIntent::LeaveForLater(part) => _ = run.leave(&part.step, &part.id),
            StartIntent::TakeBack(part) => _ = run.take_back(&part.step, &part.id),
            StartIntent::ChangeFolder(step) => run.change_folder(&step),
            intent => self.answer_mods(intent, labels),
        }
        None
    }

    fn answer_mods(&mut self, intent: StartIntent, labels: &StartLabels) {
        let Some(mods) = &mut self.mods else { return };
        match intent {
            StartIntent::AddMods => {
                let mut adding = Adding::default();
                adding.walk.begin(mods.host.folder.clone());
                self.adding = Some(adding);
            }
            StartIntent::OpenModsFolder => {
                self.told = mods.show().err().map(|words| {
                    let line = if words.is_empty() { &labels.folder_by_hand } else { &labels.folder_shut };
                    line.replace("{path}", &mods.host.folder.display().to_string()).replace("{words}", &words)
                });
            }
            StartIntent::ReloadMods => mods.read(),
            StartIntent::UndoMods => mods.undo(),
            StartIntent::SwitchMod { id, on } => mods.switch(&id, on),
            StartIntent::MoveMod { id, down } => mods.shift(&id, down),
            StartIntent::SaveMods | StartIntent::SaveModsAndPlay => match mods.save() {
                Ok(()) => {
                    self.setup.run_mut().look_again();
                    self.then_play = intent == StartIntent::SaveModsAndPlay;
                }
                Err(words) => self.told = Some(labels.mods_not_saved.replace("{words}", &words)),
            },
            _ => {}
        }
    }

    /// Something dropped on the page itself: as if it had been chosen on the folder page, which says how it went.
    fn dropped(&mut self, path: PathBuf, labels: &StartLabels) {
        if self.adding.is_none() && self.mods.is_some() {
            self.answer(StartIntent::AddMods, labels);
            self.answer_folder(SetupIntent::Take(path));
        }
    }

    fn answer_folder(&mut self, intent: SetupIntent) -> Option<StartEnd> {
        let Some(adding) = &mut self.adding else {
            return self.setup.answer(intent).map(|_| StartEnd::Quit);
        };
        match intent {
            SetupIntent::Take(path) => {
                adding.refused = None;
                adding.chosen.clone_from(&path);
                if let Some(Err(words)) = self.mods.as_mut().map(|mods| mods.add(path.clone())) {
                    adding.walk.refused(path.clone());
                    adding.refused = Some((path, SetupReason::NoThread(words)));
                }
            }
            SetupIntent::Open(spot) => adding.walk.go(spot),
            SetupIntent::Keep => self.adding = None,
            SetupIntent::Quit => return Some(StartEnd::Quit),
            _ => {}
        }
        None
    }

    /// The copy came to its end: back to the mods, or the page says why not.
    fn added(&mut self, labels: &StartLabels) -> bool {
        let Some(added) = self.mods.as_mut().and_then(StartModRun::added) else { return false };
        let Some(adding) = &mut self.adding else { return true };
        let reason = match added {
            Ok(done) if done.added.is_empty() && done.there.is_empty() => SetupReason::Said(labels.no_mod_there.clone()),
            Ok(done) => {
                self.told = (!done.there.is_empty()).then(|| labels.mods_there.replace("{mods}", &done.there.join(", ")));
                self.adding = None;
                return true;
            }
            Err(_) if !adding.chosen.exists() => SetupReason::NoFolder,
            Err(words) => SetupReason::File(words),
        };
        adding.walk.refused(adding.chosen.clone());
        adding.refused = Some((adding.chosen.clone(), reason));
        true
    }

    /// What the folder screen shows; none: it is closed.
    fn folder_model(&self, labels: &StartLabels) -> Option<SetupScreenModel> {
        if let Some(adding) = &self.adding {
            let page = SetupFolderPage { step: "mods".into(), label: labels.add_mods.clone(), note: labels.add_mods_note.clone(), refused: adding.refused.clone(), keep: true, ..adding.walk.page() };
            return Some(SetupScreenModel { page: SetupPage::Folder(Box::new(page)), busy: self.mods.as_ref().is_some_and(StartModRun::adding) });
        }
        // The answer to a folder is looked at: the question stays until then.
        let asked = match self.run().state() {
            SetupState::Folder { .. } => true,
            SetupState::Checking => self.folder_page.is_some(),
            _ => false,
        };
        asked.then(|| self.setup.model().clone())
    }

    /// The page as of now.
    fn write(&mut self, labels: &StartLabels, setup: &SetupLabels, text: &dyn Fn(&str) -> String) {
        let run = self.setup.run();
        let state = run.state().clone();
        self.model.part_by_part = run.part_by_part();
        self.model.busy = matches!(state, SetupState::Checking | SetupState::Folder { .. });
        self.model.run = matches!(state, SetupState::Working | SetupState::Stopping).then(|| {
            let now = run.now();
            // Not finer than a bar shows: the page is drawn again with every change.
            let fraction = (now.fraction * 1000.0).floor() / 1000.0;
            StartRun { fraction, minutes: now.minutes, at_most: now.at_most, stopping: state == SetupState::Stopping }
        });
        self.model.folders = self.setup.folders(text);
        // While it looks, what was there stands; the host's verbs are busy then too. So it does while another folder is wanted.
        let another = matches!(&state, SetupState::Folder { step, .. } if run.folders().get(step).is_some());
        if state != SetupState::Checking && !another {
            self.model.play = match &state {
                SetupState::Finished { .. } => true,
                SetupState::Ready { without, .. } => *without,
                SetupState::Failed { usable, .. } => *usable,
                _ => false,
            };
            self.model.parts = run.parts();
            for part in &mut self.model.parts {
                (part.label, part.without) = (text(&part.label), text(&part.without));
                part.seconds = part.seconds.map(f64::floor);
            }
        }
        let failed = match &state {
            SetupState::Failed { step, reason, .. } if !self.model.parts.iter().any(|p| p.state == PartState::Failed) => {
                let reason = setup.reason(reason);
                let step = run.step(step).map(|s| text(&s.def.label));
                Some(step.map_or_else(|| reason.clone(), |step| setup.failed_line.replace("{step}", &step).replace("{reason}", &reason)))
            }
            _ => None,
        };
        let unread = self.mods.as_ref().and_then(|m| m.unread.as_ref()).map(|words| labels.mods_unread.replace("{words}", words));
        let refused = self.mods.as_ref().filter(|m| !m.refused.is_empty()).map(|m| labels.mods_refused.replace("{words}", &m.refused.join("\n")));
        self.model.trouble = self.told.clone().or(unread).or(failed).or(refused);
        let ready = matches!(state, SetupState::Finished { .. });
        let changed = matches!(state, SetupState::Ready { why: SetupWhy::Changed, .. });
        match &mut self.mods {
            Some(mods) => self.model.mods = mods.rows(ready, self.model.play, changed, labels),
            None => self.model.mods.locked = true,
        }
    }

    /// Goes on to the game after "Save and play", once there is nothing left to prepare.
    fn go_on(&mut self) -> Option<StartEnd> {
        match self.setup.run().state() {
            _ if !self.then_play => {}
            SetupState::Finished { .. } => return Some(StartEnd::Play),
            SetupState::Ready { .. } => self.setup.run_mut().prepare(),
            SetupState::Checking | SetupState::Working => {}
            _ => self.then_play = false,
        }
        None
    }
}

/// The systems of [`StartDriver`] (module docs) and their tunables. Needs [`crate::SfScreensPlugin`].
pub struct StartRunPlugin;

impl Plugin for StartRunPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<SetupPlugin>() {
            app.add_plugins(SetupPlugin);
        }
        app.insert_resource(Settle(Duration::from_secs_f32(MODS_SETTLE_S.default_value()))).add_message::<StartEnd>();
        let _ = app.add_tunable(&MODS_SETTLE_S).bind_resource(|r: &mut Settle, v| r.0 = Duration::from_secs_f32(v));
        app.add_systems(Update, drive_start.run_if(resource_exists::<StartDriver>).after(ScreenSystems::Input).before(ScreenSystems::Sync));
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines, reason = "system parameters; one pass a frame")]
fn drive_start(
    mut commands: Commands,
    mut driver: ResMut<StartDriver>,
    (rules, settle, labels, setup_labels): (Res<SetupRules>, Res<Settle>, Res<StartLabels>, Res<SetupLabels>),
    strings: Option<Res<UiLocalizer>>,
    registry: Res<UiRegistryRes>,
    mut stack: ResMut<ScreenStackRes>,
    mut asked: MessageReader<StartPageEvent>,
    mut folders: MessageReader<SetupScreenEvent>,
    mut pages: Query<&mut StartPage>,
    mut screens: Query<&mut SetupScreen>,
    (mut out, mut drops): (MessageWriter<StartEnd>, MessageReader<FileDragAndDrop>),
) {
    let driver = &mut *driver;
    if rules.is_changed() {
        driver.setup.run_mut().set_rules(rules.0);
    }
    let words = labels.is_changed() || setup_labels.is_changed() || strings.as_ref().is_some_and(DetectChanges::is_changed);
    let text = |key: &str| strings.as_ref().and_then(|s| s.0.text(key)).unwrap_or_else(|| key.to_owned());
    let (mut end, mut news) = (None, words);
    // The folder page, while it is open, takes them itself.
    let dropped = drops.read().filter_map(|d| if let FileDragAndDrop::DroppedFile { path_buf, .. } = d { Some(path_buf.clone()) } else { None }).last();
    if let Some(path) = dropped.filter(|_| driver.folder_page.is_none()) {
        driver.dropped(path, &labels);
        news = true;
    }
    for event in asked.read() {
        end = end.or(driver.answer(event.intent.clone(), &labels));
        news = true;
    }
    for event in folders.read().filter(|e| driver.folder_page == Some(e.screen)).cloned().collect::<Vec<_>>() {
        end = end.or(driver.answer_folder(event.intent));
        news = true;
    }
    news |= driver.setup.look(words, &text);
    let found = driver.setup.run().folders().clone();
    if let Some(mods) = &mut driver.mods {
        mods.follow(&found);
        news |= mods.look(Instant::now(), settle.0);
    }
    news |= driver.added(&labels);
    news |= driver.adding.as_mut().is_some_and(|adding| adding.walk.poll());
    end = end.or(driver.go_on());
    if let Some(end) = end
        && !driver.ended
    {
        driver.ended = true;
        out.write(end);
    }
    if news {
        driver.write(&labels, &setup_labels, &text);
    }
    for mut page in &mut pages {
        if (news || page.is_added()) && page.model != driver.model {
            page.model = driver.model.clone();
        }
    }
    if !news {
        return;
    }
    match (driver.folder_model(&labels), driver.folder_page) {
        (Some(model), Some(screen)) => {
            if let Ok(mut screen) = screens.get_mut(screen)
                && screen.model != model
            {
                screen.model = model;
            }
        }
        (Some(model), None) => {
            let mut screen = SetupScreen::default();
            screen.model = model;
            driver.folder_page = Some(commands.spawn((UiScreenRoot(FOLDER_SCREEN.into()), screen)).id());
            if let Err(e) = stack.0.push(&registry.0, FOLDER_SCREEN) {
                warn!("screen {FOLDER_SCREEN}: {e}");
            }
        }
        (None, Some(screen)) => {
            commands.entity(screen).despawn();
            driver.folder_page = None;
            stack.0.close(FOLDER_SCREEN);
        }
        (None, None) => {}
    }
}
