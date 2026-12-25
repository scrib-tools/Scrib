//! The start page: what opens when the program does, before a game runs. It is a view over a plain [`StartPageModel`]; a host fills
//! that and answers each [`StartPageEvent`]. The page does nothing by itself: it starts no work and writes no file.
//!
//! - **Home:** title, version, one status line, Play. While work runs: its percentage, the parts under way, Cancel.
//! - **Details:** the game's folders, each with the button for another one; every part with its state, size and clock, why it failed, and its buttons.
//! - **Mods:** every mod with its switch, its place and its details; a download with several is one row that opens. One that may do little here
//!   is switched on by a second press, under the reason. The page only asks: the host changes the list and the rows follow.
//! - **The large button** is Play while the game can start as it is, else Prepare. It has the focus until the player moves it.
//! - **Up and down** go from line to line of buttons, **left and right** along one; past the first and the last line, and where there is no button, they scroll.
//! - **Back** goes home, by its key or a click on the line of keys. On the home page it does nothing and is not named.
//!
//! A button is known by what it does and to which part or mod, so the focus stays on it when rows come, go or move.
//! `start_page_view.rs` has the systems and the names of the nodes.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use bevy_math::CompassOctant;
use sf_ui::setup_parts::{PartNow, PartState};
use sf_ui_bevy::{UiHandlesBack, UiOwnsFocus};

use crate::setup_labels::SetupLabels;
use crate::setup_screen::SetupFolder;
use crate::start_labels::StartLabels;
use crate::start_mods::{StartMod, StartMods};

/// A part of the work, by its step and its own id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PartId {
    pub step: String,
    pub id: String,
}

impl PartId {
    #[must_use]
    pub fn of(part: &PartNow) -> Self {
        Self { step: part.step.clone(), id: part.id.clone() }
    }
}

/// The work under way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StartRun {
    /// 0 to 1.
    pub fraction: f32,
    /// The time left, as [`sf_ui::progress::minutes_shown`] gives it; none while it is not known.
    pub minutes: Option<u32>,
    pub at_most: bool,
    /// The player cancelled, it has not ended yet.
    pub stopping: bool,
}

/// What the page shows. Its texts are in the player's language; the fixed words are [`StartLabels`]. The host writes it when something
/// differs: clocks in whole seconds, or the page draws every frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartPageModel {
    pub title: String,
    pub version: String,
    /// The game can start as it is.
    pub play: bool,
    /// The host looks at what is there: only what needs no answer from it can be pressed.
    pub busy: bool,
    /// What is wrong beside the parts, in words for the player.
    pub trouble: Option<String>,
    pub run: Option<StartRun>,
    /// The game's folders.
    pub folders: Vec<SetupFolder>,
    pub parts: Vec<PartNow>,
    /// The host can prepare one ready part again: only then is it offered. A failed part's "Try again" always is.
    pub part_by_part: bool,
    pub mods: StartMods,
}

/// Which of its pages is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartView {
    #[default]
    Home,
    Details,
    Mods,
}

/// A button; on its entity too.
#[derive(Component, Clone, Debug, PartialEq, Eq, Hash)]
pub enum StartAct {
    Play,
    Prepare,
    Cancel,
    Details,
    Quit,
    /// Prepare this part again.
    Again(PartId),
    Leave(PartId),
    TakeBack(PartId),
    /// Another folder for the step with this id.
    Folder(String),
    Mods,
    AddMods,
    OpenFolder,
    Reload,
    Undo,
    Save,
    SaveAndPlay,
    /// These are of the mod with this id.
    Switch(String),
    Up(String),
    Down(String),
    About(String),
    /// Shows or hides the parts of the download with this id.
    Parts(String),
}

/// What the player wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartIntent {
    Play,
    /// All that is not ready and not left for later.
    Prepare,
    Cancel,
    PrepareAgain(PartId),
    LeaveForLater(PartId),
    /// No longer for later.
    TakeBack(PartId),
    /// Another folder for the step with this id.
    ChangeFolder(String),
    Quit,
    AddMods,
    OpenModsFolder,
    /// The mods folder read again; what is changed stays.
    ReloadMods,
    /// The mods as they were saved.
    UndoMods,
    SaveMods,
    SaveModsAndPlay,
    SwitchMod { id: String, on: bool },
    /// One place up or down.
    MoveMod { id: String, down: bool },
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct StartPageEvent {
    pub screen: Entity,
    pub intent: StartIntent,
}

/// On a screen root: the start page (module docs).
#[derive(Component, Clone, Debug, Default)]
#[require(bevy_ui::Node, UiOwnsFocus, UiHandlesBack)]
pub struct StartPage {
    pub model: StartPageModel,
    view: StartView,
    focus: Option<StartAct>,
    /// The player chose the focus on this page.
    moved: bool,
    /// The mod whose details are open.
    about: Option<String>,
    /// The downloads whose parts are shown.
    open: BTreeSet<String>,
    /// The mod that is switched on only by a second press ([`StartMod::asks`]).
    asking: Option<String>,
}

/// What a row stands for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StartRow {
    /// By its step.
    Folder(String),
    Part(PartId),
    /// By its id.
    Mod(String),
}

impl StartAct {
    fn row(&self) -> Option<StartRow> {
        match self {
            Self::Again(part) | Self::Leave(part) | Self::TakeBack(part) => Some(StartRow::Part(part.clone())),
            Self::Folder(step) => Some(StartRow::Folder(step.clone())),
            Self::Switch(id) | Self::Up(id) | Self::Down(id) | Self::About(id) | Self::Parts(id) => Some(StartRow::Mod(id.clone())),
            _ => None,
        }
    }
}

/// The line under the title.
pub(crate) struct Status {
    pub text: String,
    pub bad: bool,
}

impl StartPageModel {
    fn in_state(&self, state: PartState) -> Vec<&PartNow> {
        self.parts.iter().filter(|p| p.state == state).collect()
    }

    /// Whether a run would have something to do.
    fn has_work(&self) -> bool {
        self.parts.iter().any(|p| matches!(p.state, PartState::Missing | PartState::ToCheck | PartState::Failed))
    }

    /// The buttons that start and stop, the usual one first.
    fn main_acts(&self) -> Vec<StartAct> {
        match (&self.run, self.play) {
            (Some(_), _) => vec![StartAct::Cancel],
            // The first look at what is there: on most days it ends in Play, so that stands there, and answers then.
            (None, false) if self.busy && self.parts.is_empty() => vec![StartAct::Play],
            (None, false) => vec![StartAct::Prepare],
            (None, true) if self.has_work() => vec![StartAct::Play, StartAct::Prepare],
            (None, true) => vec![StartAct::Play],
        }
    }

    /// The buttons of `part`'s row.
    pub(crate) fn part_acts(&self, part: &PartNow) -> Vec<StartAct> {
        let id = PartId::of(part);
        // What the work under way has not begun can still be left, and taken back.
        let (one, still) = (self.part_by_part, self.run.is_none());
        let again = still && (part.state == PartState::Failed || one && matches!(part.state, PartState::Ready | PartState::ToCheck));
        let again = again.then(|| StartAct::Again(id.clone()));
        let leave = part.can_leave.then(|| StartAct::Leave(id.clone()));
        let take_back = (part.state == PartState::Left).then_some(StartAct::TakeBack(id));
        [again, leave, take_back].into_iter().flatten().collect()
    }

    /// The buttons of `folder`'s row. The work under way reads the folder it was begun with.
    pub(crate) fn folder_acts(&self, folder: &SetupFolder) -> Vec<StartAct> {
        if self.run.is_some() { Vec::new() } else { vec![StartAct::Folder(folder.step.clone())] }
    }

    pub(crate) fn off(&self, act: &StartAct) -> bool {
        match act {
            StartAct::Quit | StartAct::Details | StartAct::Mods | StartAct::OpenFolder | StartAct::About(_) | StartAct::Parts(_) => false,
            StartAct::Cancel => self.run.is_some_and(|r| r.stopping),
            StartAct::Leave(_) | StartAct::TakeBack(_) => self.busy || self.run.is_some_and(|r| r.stopping),
            // The mods stay as the work under way found them.
            _ if self.busy || self.run.is_some() => true,
            StartAct::AddMods | StartAct::Undo | StartAct::Save | StartAct::SaveAndPlay | StartAct::Switch(_) | StartAct::Up(_) | StartAct::Down(_) if self.mods.locked => true,
            StartAct::Undo | StartAct::Save => !self.mods.changed,
            StartAct::Up(id) => self.mods.at_end(id, false),
            StartAct::Down(id) => self.mods.at_end(id, true),
            _ => false,
        }
    }

    pub(crate) fn act_text<'a>(&self, act: &StartAct, labels: &'a StartLabels) -> &'a str {
        match act {
            StartAct::Play => &labels.play,
            StartAct::Prepare => &labels.prepare,
            StartAct::Cancel => &labels.cancel,
            StartAct::Details | StartAct::About(_) => &labels.details,
            StartAct::Quit => &labels.quit,
            StartAct::Again(part) if self.parts.iter().any(|p| p.state == PartState::Failed && PartId::of(p) == *part) => &labels.retry,
            StartAct::Again(_) => &labels.again,
            StartAct::Leave(_) => &labels.leave,
            StartAct::TakeBack(_) => &labels.take_back,
            StartAct::Folder(_) => &labels.other_folder,
            StartAct::Mods => &labels.mods,
            StartAct::AddMods => &labels.add_mods,
            StartAct::OpenFolder => &labels.open_folder,
            StartAct::Reload => &labels.reload,
            StartAct::Undo => &labels.undo,
            StartAct::Save => &labels.save,
            StartAct::SaveAndPlay => &labels.save_and_play,
            StartAct::Switch(id) => if self.mods.get(id).is_some_and(|m| m.on) { &labels.on } else { &labels.off },
            StartAct::Up(_) => &labels.up,
            StartAct::Down(_) => &labels.down,
            StartAct::Parts(_) => &labels.show_parts,
        }
    }

    /// What matters most on `view`, in one line.
    pub(crate) fn status(&self, view: StartView, labels: &StartLabels, setup: &SetupLabels) -> Status {
        let good = |text: String| Status { text, bad: false };
        let bad = |text: String| Status { text, bad: true };
        let names = |parts: &[&PartNow]| parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>().join(", ");
        if let Some(run) = self.run {
            return good(if run.stopping { setup.stopping.clone() } else { setup.left(run.minutes, run.at_most) });
        }
        if self.busy {
            return good(labels.looking.clone());
        }
        if let Some(trouble) = &self.trouble {
            return bad(trouble.clone());
        }
        if view == StartView::Mods {
            return good(if self.mods.prepare { labels.mods_prepare.clone() } else { String::new() });
        }
        if self.mods.changed {
            return good(labels.mods_changed.clone());
        }
        let [missing, failed, to_check, left] = [PartState::Missing, PartState::Failed, PartState::ToCheck, PartState::Left].map(|state| self.in_state(state));
        match failed[..] {
            [] => {}
            [one] => return bad(labels.failed_one.replace("{part}", &one.label)),
            _ => return bad(labels.failed_many.replace("{n}", &failed.len().to_string())),
        }
        good(if !self.play && missing.len() + left.len() == self.parts.len() {
            labels.first.clone()
        } else if !missing.is_empty() {
            labels.some_missing.replace("{parts}", &names(&missing))
        } else if !to_check.is_empty() {
            labels.changed.clone()
        } else if !left.is_empty() {
            labels.later.replace("{parts}", &names(&left))
        } else {
            labels.ready.clone()
        })
    }
}

impl StartPage {
    #[must_use]
    pub fn new(model: StartPageModel) -> Self {
        Self { model, ..Self::default() }
    }

    #[must_use]
    pub fn view(&self) -> StartView {
        self.view
    }

    #[must_use]
    pub fn focus(&self) -> Option<&StartAct> {
        self.focus.as_ref()
    }

    /// The parts listed: all of them, or at home those under way.
    pub(crate) fn parts(&self) -> impl Iterator<Item = &PartNow> {
        self.model.parts.iter().filter(|p| match self.view {
            StartView::Home => p.state == PartState::Running,
            StartView::Details => true,
            StartView::Mods => false,
        })
    }

    /// The folders listed.
    pub(crate) fn folders(&self) -> &[SetupFolder] {
        if self.view == StartView::Details { &self.model.folders } else { &[] }
    }

    /// The mods listed, each with whether it is a part of the download over it.
    pub(crate) fn mods(&self) -> impl Iterator<Item = (&StartMod, bool)> {
        let rows: &[StartMod] = if self.view == StartView::Mods { &self.model.mods.rows } else { &[] };
        rows.iter().flat_map(|r| {
            let parts: &[StartMod] = if self.open.contains(&r.id) { &r.parts } else { &[] };
            std::iter::once((r, false)).chain(parts.iter().map(|p| (p, true)))
        })
    }

    /// The downloads whose parts are shown.
    #[must_use]
    pub fn open(&self) -> &BTreeSet<String> {
        &self.open
    }

    /// The mod that waits for a second press to be switched on.
    #[must_use]
    pub fn asking(&self) -> Option<&str> {
        self.asking.as_deref()
    }

    /// What stands on the button of `act`.
    pub(crate) fn act_text<'a>(&self, act: &StartAct, labels: &'a StartLabels) -> &'a str {
        match act {
            StartAct::Switch(id) if self.asking() == Some(id) => &labels.mod_anyway,
            StartAct::Parts(id) if self.open.contains(id) => &labels.hide_parts,
            _ => self.model.act_text(act, labels),
        }
    }

    /// The mod whose details are open.
    #[must_use]
    pub fn about(&self) -> Option<&str> {
        self.about.as_deref()
    }

    /// The buttons over the rows.
    pub(crate) fn top(&self) -> Vec<StartAct> {
        match self.view {
            StartView::Home => Vec::new(),
            StartView::Details => self.model.main_acts().into_iter().filter(|a| *a != StartAct::Play).collect(),
            StartView::Mods => vec![StartAct::AddMods, StartAct::OpenFolder],
        }
    }

    /// The home page's buttons, one to a line.
    pub(crate) fn menu(&self) -> Vec<StartAct> {
        match self.view {
            StartView::Home => self.model.main_acts().into_iter().chain([StartAct::Mods, StartAct::Details, StartAct::Quit]).collect(),
            StartView::Details | StartView::Mods => Vec::new(),
        }
    }

    /// The buttons under the rows.
    pub(crate) fn foot(&self) -> Vec<StartAct> {
        if self.view == StartView::Mods { vec![StartAct::Reload, StartAct::Undo, StartAct::Save, StartAct::SaveAndPlay] } else { Vec::new() }
    }

    /// The lines of buttons, top to bottom.
    #[must_use]
    pub fn lines(&self) -> Vec<Vec<StartAct>> {
        let folders = self.folders().iter().map(|f| self.model.folder_acts(f));
        let rows: Vec<_> = if self.view == StartView::Details { self.parts().map(|p| self.model.part_acts(p)).collect() } else { Vec::new() };
        let mods = self.mods().map(|(m, _)| StartMods::acts(m));
        let menu = self.menu().into_iter().map(|act| vec![act]);
        [self.top()].into_iter().chain(folders).chain(rows).chain(mods).chain(menu).chain([self.foot()]).filter(|line| !line.is_empty()).collect()
    }

    fn at(lines: &[Vec<StartAct>], act: &StartAct) -> Option<(usize, usize)> {
        lines.iter().enumerate().find_map(|(n, line)| line.iter().position(|a| a == act).map(|m| (n, m)))
    }

    fn go(&mut self, view: StartView) {
        let from = std::mem::replace(&mut self.view, view);
        (self.focus, self.moved) = match (view, from) {
            (StartView::Home, StartView::Details) => (Some(StartAct::Details), true),
            (StartView::Home, StartView::Mods) => (Some(StartAct::Mods), true),
            // What failed is why one looks.
            (StartView::Details, _) => {
                let failed = self.model.parts.iter().find(|p| p.state == PartState::Failed);
                (failed.and_then(|p| self.model.part_acts(p).into_iter().next()), true)
            }
            _ => (None, view != StartView::Home),
        };
        if self.focus.is_none() {
            self.focus = self.lines().into_iter().flatten().next();
        }
    }

    /// The focus once the model is another than when the buttons were `before`.
    pub(crate) fn settle(&mut self, before: &[Vec<StartAct>]) {
        let lines = self.lines();
        let first = lines.iter().flatten().next().cloned();
        let Some(focus) = self.focus.clone().filter(|_| self.moved) else {
            self.focus = first;
            return;
        };
        if Self::at(&lines, &focus).is_some() {
            return;
        }
        // Another button of the same row, else what stands where it stood.
        let same = lines.iter().flatten().find(|a| a.row().is_some() && a.row() == focus.row()).cloned();
        let there = || {
            let (n, m) = Self::at(before, &focus)?;
            let line = lines.get(n.min(lines.len().checked_sub(1)?))?;
            line.get(m.min(line.len() - 1)).cloned()
        };
        self.focus = same.or_else(there).or(first);
    }

    /// A press lands on `act`.
    pub(crate) fn point_at(&mut self, act: &StartAct) {
        if self.focus.as_ref() != Some(act) && Self::at(&self.lines(), act).is_some() {
            (self.focus, self.moved) = (Some(act.clone()), true);
        }
    }

    /// One step (module docs); up (-1) or down (1) where the rows are to scroll instead.
    pub fn navigate(&mut self, direction: CompassOctant) -> Option<f32> {
        let lines = self.lines();
        let Some((n, m)) = self.focus.as_ref().and_then(|f| Self::at(&lines, f)) else {
            return match direction {
                CompassOctant::North => Some(-1.0),
                CompassOctant::South => Some(1.0),
                _ => None,
            };
        };
        let in_line = |n: usize| lines.get(n).map(|line| line[m.min(line.len() - 1)].clone());
        let to = match direction {
            CompassOctant::North if n == 0 => return Some(-1.0),
            CompassOctant::South if n + 1 == lines.len() => return Some(1.0),
            CompassOctant::North => in_line(n - 1),
            CompassOctant::South => in_line(n + 1),
            CompassOctant::East => lines[n].get(m + 1).cloned(),
            CompassOctant::West => m.checked_sub(1).map(|m| lines[n][m].clone()),
            _ => None,
        };
        if to.is_some() {
            (self.focus, self.moved) = (to, true);
        }
        None
    }

    /// `act` is confirmed or clicked.
    pub fn activate(&mut self, act: &StartAct) -> Option<StartIntent> {
        self.point_at(act);
        if self.focus.as_ref() != Some(act) || self.model.off(act) {
            return None;
        }
        let asked = self.asking.take();
        if let StartAct::Switch(id) = act
            && asked.as_ref() != Some(id)
            && self.model.mods.get(id).is_some_and(|m| m.asks && !m.on)
        {
            self.asking = Some(id.clone());
            return None;
        }
        Some(match act.clone() {
            StartAct::Details => {
                self.go(StartView::Details);
                return None;
            }
            StartAct::Mods => {
                self.go(StartView::Mods);
                return None;
            }
            StartAct::About(id) => {
                self.about = Some(id).filter(|id| self.about.as_ref() != Some(id));
                return None;
            }
            StartAct::Parts(id) => {
                if !self.open.remove(&id) {
                    self.open.insert(id);
                }
                return None;
            }
            StartAct::Play => StartIntent::Play,
            StartAct::Prepare => StartIntent::Prepare,
            StartAct::Cancel => StartIntent::Cancel,
            StartAct::Quit => StartIntent::Quit,
            StartAct::Again(part) => StartIntent::PrepareAgain(part),
            StartAct::Leave(part) => StartIntent::LeaveForLater(part),
            StartAct::TakeBack(part) => StartIntent::TakeBack(part),
            StartAct::Folder(step) => StartIntent::ChangeFolder(step),
            StartAct::AddMods => StartIntent::AddMods,
            StartAct::OpenFolder => StartIntent::OpenModsFolder,
            StartAct::Reload => StartIntent::ReloadMods,
            StartAct::Undo => StartIntent::UndoMods,
            StartAct::Save => StartIntent::SaveMods,
            StartAct::SaveAndPlay => StartIntent::SaveModsAndPlay,
            StartAct::Switch(id) => StartIntent::SwitchMod { on: !self.model.mods.get(&id)?.on, id },
            StartAct::Up(id) => StartIntent::MoveMod { id, down: false },
            StartAct::Down(id) => StartIntent::MoveMod { id, down: true },
        })
    }

    pub(crate) fn back(&mut self) {
        if self.view != StartView::Home {
            self.go(StartView::Home);
        }
    }
}
