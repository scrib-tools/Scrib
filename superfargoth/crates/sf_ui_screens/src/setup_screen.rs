//! The setup screen: what has to be there before the game can start (`sf_ui::setup`), over the whole window. It knows no
//! rules: a driver (`setup_run.rs`, or a host's own) fills [`SetupScreenModel`] and answers each [`SetupScreenEvent`].
//!
//! - **Folder:** a field to type or paste into, the folders of one folder to walk through, "Take this folder" for what the
//!   field says. A folder dropped on the window counts as one taken, here and while the work waits for its start.
//! - **Work:** one bar over everything, the stage and the time left in words, "Stop".
//! - **Up and down** move over the field, the list and the buttons (clamped), and scroll the text where nothing is left to
//!   move to; **left and right** move between the buttons, and from the list to them and back.
//! - **The focus** begins on what most players want; after a step up in the list it is on the folder one came from.
//! - **Back** goes back to the folder there was, where there was one. It never closes the screen and never stops the work.
//! - **Busy:** a folder is looked at; what was on the screen stays, only "Quit" answers.
//!
//! Parts: `sf-setup` (the opaque root, on `kit::full_screen`, whose title it uses), `-page`, `-body`, `-note`, `-bad`, `-paths`, `-hint`, `-field`, `-list-title`,
//! `-list`, `-folder`, `-more`, `-stage`, `-bar`, `-bar-fill`, `-left`, `-foot`, `-buttons`, `-button`.

use std::path::{Path, PathBuf};

use bevy_color::Alpha;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_picking::events::PointerPress;
use bevy_text::{DEFAULT_REM_SIZE_PX, EditableText, RemSize, TextEdit, TextLayout};
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, ScrollPosition};
use bevy_ui_widgets::{Activate, ScrollArea};
use sf_ui::setup::{SetupNow, SetupPlace, SetupReason, SetupWhy};
use sf_ui::setup_folders::{FolderPage, FolderSpot, typed_folder};
use sf_ui_bevy::{FileDragAndDrop, ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::kit::{self, GAP};
use crate::scroll_mark::WholeLines;
use crate::setup_labels::SetupLabels;
use crate::widgets::{
    ScreenColors, breaks_words, button, column, framed_button, label, line, part, part_as, relabel, role, scroll_box, set_disabled, set_label,
    show, text_field, text_px,
};
use crate::{is_target, on_target, screen_of};

/// The page's width at the text size 100 %; the theme may restyle it.
const PAGE_WIDTH: f32 = 900.0; // tunables: const (UI layout width, px)
/// The longest path one can type (Windows' own limit).
const PATH_MAX: usize = 32_767; // tunables: const (field capacity)
/// More folders than this are not listed: every row is a node to lay out.
const LIST_MAX: usize = 400; // tunables: const (list capacity)
/// What one press scrolls a text that has no more to focus, in lines of 1 rem.
const SCROLL_LINES: f32 = 4.0; // tunables: const (UI layout, lines)

/// A folder found, by its step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetupFolder {
    pub step: String,
    /// The step's name.
    pub label: String,
    pub path: PathBuf,
    /// What a whole one has and this one has not.
    pub lacks: Vec<String>,
}

/// A folder is wanted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "a view's model: what is shown or not, each on its own")]
pub struct SetupFolderPage {
    pub step: String,
    pub label: String,
    pub note: String,
    /// Where it was looked for.
    pub places: Vec<SetupPlace>,
    /// The one just given, and why it is not the one.
    pub refused: Option<(PathBuf, SetupReason)>,
    /// What the field is to say; what is typed stays until this changes.
    pub path: String,
    /// The player asked for it, in the list or by taking a folder. Else what was typed meanwhile stays.
    pub walked: bool,
    /// The folder walked through; none until the first is read.
    pub list: Option<FolderPage>,
    /// Another one is being read.
    pub reading: bool,
    /// The step may be left out; there is a folder to go back to.
    pub skip: bool,
    pub keep: bool,
}

/// What the screen shows. Its texts are the records' own, in the player's language; the rest is said by [`SetupLabels`].
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SetupPage {
    /// Nothing yet.
    #[default]
    Blank,
    Folder(Box<SetupFolderPage>),
    /// One press starts the work; `without`: the game may start as it is.
    Ready { why: SetupWhy, without: bool, folders: Vec<SetupFolder> },
    /// `now.stage` is the text of the stage.
    Working { now: SetupNow, stopping: bool },
    /// `folders`: those the failed step works with.
    Failed { step: String, reason: SetupReason, usable: bool, skip: bool, folders: Vec<SetupFolder> },
    Finished,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetupScreenModel {
    pub page: SetupPage,
    /// The last choice is looked at.
    pub busy: bool,
}

/// A button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SetupAct {
    /// The folder in the field.
    Take,
    Prepare,
    TryAgain,
    Skip,
    StartWithout,
    /// Another folder than the page's `n`th.
    OtherFolder(usize),
    Keep,
    Stop,
    Quit,
}

/// A part that takes the focus.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SetupPart {
    Field,
    /// The list's way up.
    Up,
    /// The list's `n`th folder.
    Folder(usize),
    Act(SetupAct),
}

/// What the player wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupIntent {
    /// This folder (typed, picked or dropped) for the step that wants one, or that has one while the work waits.
    Take(PathBuf),
    /// The list is to show this.
    Open(FolderSpot),
    /// Another folder for this step.
    ChangeFolder(String),
    /// Back to the folder there is.
    Keep,
    /// On without the step.
    Skip,
    Prepare,
    StartWithout,
    Stop,
    TryAgain,
    Quit,
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct SetupScreenEvent {
    pub screen: Entity,
    pub intent: SetupIntent,
}

/// On a screen root: the setup screen (module docs). The driver writes `model` when it changes.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct SetupScreen {
    pub model: SetupScreenModel,
    focus: Option<SetupPart>,
    /// Where in the field and list the focus was last.
    above: Option<SetupPart>,
}

impl SetupScreenModel {
    /// The buttons, the usual one first.
    #[must_use]
    pub fn acts(&self) -> Vec<SetupAct> {
        let when = |on: bool, act: SetupAct| on.then_some(act);
        match &self.page {
            SetupPage::Blank | SetupPage::Finished => Vec::new(),
            SetupPage::Folder(page) => {
                [Some(SetupAct::Take), when(page.skip, SetupAct::Skip), when(page.keep, SetupAct::Keep), Some(SetupAct::Quit)].into_iter().flatten().collect()
            }
            SetupPage::Ready { without, folders, .. } => {
                let first = [Some(SetupAct::Prepare), when(*without, SetupAct::StartWithout)].into_iter().flatten();
                first.chain((0..folders.len()).map(SetupAct::OtherFolder)).chain([SetupAct::Quit]).collect()
            }
            // A stop may take a while: one can leave meanwhile.
            SetupPage::Working { stopping, .. } => [Some(SetupAct::Stop), when(*stopping, SetupAct::Quit)].into_iter().flatten().collect(),
            SetupPage::Failed { usable, skip, folders, .. } => {
                let first = [Some(SetupAct::TryAgain), when(*skip, SetupAct::Skip), when(*usable, SetupAct::StartWithout)].into_iter().flatten();
                first.chain((0..folders.len()).map(SetupAct::OtherFolder)).chain([SetupAct::Quit]).collect()
            }
        }
    }

    fn list(&self) -> Option<&FolderPage> {
        if let SetupPage::Folder(page) = &self.page { page.list.as_ref() } else { None }
    }

    /// The field and the list, top to bottom.
    fn above(&self) -> Vec<SetupPart> {
        if !matches!(self.page, SetupPage::Folder(_)) {
            return Vec::new();
        }
        let list = self.list();
        let up = list.and_then(|l| l.up.as_ref()).map(|_| SetupPart::Up);
        let folders = list.map_or(0, |l| l.folders.len().min(LIST_MAX));
        [SetupPart::Field].into_iter().chain(up).chain((0..folders).map(SetupPart::Folder)).collect()
    }

    /// Whether `other` is this page further on, not another one.
    fn same_page(&self, other: &Self) -> bool {
        match (&self.page, &other.page) {
            (SetupPage::Folder(a), SetupPage::Folder(b)) => a.step == b.step,
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        }
    }

    fn act_text(&self, act: SetupAct, labels: &SetupLabels) -> String {
        match (act, &self.page) {
            (SetupAct::Prepare, SetupPage::Ready { why: SetupWhy::Stopped, .. }) => labels.go_on.clone(),
            (SetupAct::Prepare, _) => labels.prepare.clone(),
            (SetupAct::StartWithout, SetupPage::Failed { .. }) => labels.start_anyway.clone(),
            (SetupAct::StartWithout, _) => labels.start_without.clone(),
            (SetupAct::OtherFolder(n), SetupPage::Ready { folders, .. } | SetupPage::Failed { folders, .. }) if folders.len() > 1 => {
                labels.other_folder_of.replace("{step}", folders.get(n).map_or("", |f| &f.label))
            }
            (SetupAct::OtherFolder(_), _) => labels.other_folder.clone(),
            (SetupAct::Take, _) => labels.take.clone(),
            (SetupAct::Keep, _) => labels.keep.clone(),
            (SetupAct::Skip, _) => labels.skip.clone(),
            (SetupAct::Stop, _) => labels.stop.clone(),
            (SetupAct::TryAgain, _) => labels.try_again.clone(),
            (SetupAct::Quit, _) => labels.quit.clone(),
        }
    }

    fn off(&self, act: SetupAct) -> bool {
        act != SetupAct::Quit && (self.busy || matches!(self.page, SetupPage::Working { stopping: true, .. }))
    }
}

impl SetupScreen {
    #[must_use]
    pub fn focus(&self) -> Option<SetupPart> {
        self.focus
    }

    fn set_focus(&mut self, part: SetupPart) {
        self.focus = Some(part);
        if !matches!(part, SetupPart::Act(_)) {
            self.above = Some(part);
        }
    }

    /// A press lands on `part`.
    fn point_at(&mut self, part: SetupPart) {
        let there = match part {
            SetupPart::Act(act) => self.model.acts().contains(&act),
            part => self.model.above().contains(&part),
        };
        if there {
            self.set_focus(part);
        }
    }

    /// One step (module docs); up (-1) or down (1) where the text is to scroll instead.
    pub fn navigate(&mut self, direction: CompassOctant) -> Option<f32> {
        let (above, acts) = (self.model.above(), self.model.acts());
        let act = |n: usize| acts.get(n).map(|a| SetupPart::Act(*a));
        let at = self.focus.and_then(|f| above.iter().position(|p| *p == f));
        let at_act = self.focus.and_then(|f| (0..acts.len()).find(|n| act(*n) == Some(f)));
        let to = match (direction, at, at_act) {
            (CompassOctant::North, Some(0), _) => return Some(-1.0),
            (CompassOctant::North, Some(n), _) => above.get(n - 1).copied(),
            (CompassOctant::North, None, _) => match above.last() {
                Some(last) => Some(*last),
                None => return Some(-1.0),
            },
            (CompassOctant::South, Some(n), _) => above.get(n + 1).copied().or_else(|| act(0)),
            (CompassOctant::South, None, Some(_)) => return Some(1.0),
            (CompassOctant::East, Some(_), _) | (_, None, None) => act(0),
            (CompassOctant::East, None, Some(n)) => act(n + 1),
            (CompassOctant::West, None, Some(0)) => self.above.filter(|p| above.contains(p)),
            (CompassOctant::West, None, Some(n)) => act(n - 1),
            _ => None,
        };
        if let Some(to) = to {
            self.set_focus(to);
        }
        None
    }

    /// `part` is confirmed or clicked, with `field` in the field.
    pub fn activate(&mut self, part: SetupPart, field: &str) -> Option<SetupIntent> {
        self.point_at(part);
        if self.focus != Some(part) || (!matches!(part, SetupPart::Act(_)) && self.model.busy) {
            return None;
        }
        let act = match part {
            SetupPart::Up => return self.model.list().and_then(|l| l.up.clone()).map(SetupIntent::Open),
            SetupPart::Folder(n) => return self.model.list().and_then(|l| l.folders.get(n)).map(|f| SetupIntent::Open(FolderSpot::In(f.clone()))),
            SetupPart::Field => SetupAct::Take,
            SetupPart::Act(act) => act,
        };
        if self.model.off(act) {
            return None;
        }
        Some(match act {
            SetupAct::Take => return Some(typed_folder(field)).filter(|f| !f.as_os_str().is_empty()).map(SetupIntent::Take),
            SetupAct::OtherFolder(n) => {
                let (SetupPage::Ready { folders, .. } | SetupPage::Failed { folders, .. }) = &self.model.page else { return None };
                return folders.get(n).map(|f| SetupIntent::ChangeFolder(f.step.clone()));
            }
            SetupAct::Prepare => SetupIntent::Prepare,
            SetupAct::TryAgain => SetupIntent::TryAgain,
            SetupAct::Skip => SetupIntent::Skip,
            SetupAct::StartWithout => SetupIntent::StartWithout,
            SetupAct::Keep => SetupIntent::Keep,
            SetupAct::Stop => SetupIntent::Stop,
            SetupAct::Quit => SetupIntent::Quit,
        })
    }

    fn back(&self) -> Option<SetupIntent> {
        let keep = matches!(&self.model.page, SetupPage::Folder(page) if page.keep) && !self.model.busy;
        keep.then_some(SetupIntent::Keep)
    }

    /// A folder dropped on the window.
    fn dropped(&self, path: &Path) -> Option<SetupIntent> {
        let wanted = match &self.model.page {
            SetupPage::Folder(_) => true,
            SetupPage::Ready { folders, .. } | SetupPage::Failed { folders, .. } => !folders.is_empty(),
            _ => false,
        };
        (wanted && !self.model.busy).then(|| SetupIntent::Take(path.into()))
    }

    /// The focus after `before` became the model there is now.
    fn settle(&mut self, before: &SetupScreenModel) {
        let (above, acts) = (self.model.above(), self.model.acts());
        let first = above.first().copied().or_else(|| acts.first().map(|a| SetupPart::Act(*a)));
        if !self.model.same_page(before) {
            (self.focus, self.above) = (first, first);
            return;
        }
        let at = |model: &SetupScreenModel| model.list().map(|l| l.at.clone());
        let from = at(before);
        if from != at(&self.model) {
            let came_from = self.model.list().zip(from).and_then(|(l, from)| l.folders.iter().position(|f| Some(f) == from.as_ref()));
            let to = came_from.map(SetupPart::Folder).filter(|p| above.contains(p)).or(above.get(1).copied()).or(first);
            self.above = to;
            if matches!(self.focus, Some(SetupPart::Up | SetupPart::Folder(_))) {
                self.focus = to;
            }
        }
        if !self.focus.is_some_and(|f| above.contains(&f) || acts.iter().any(|a| SetupPart::Act(*a) == f)) {
            self.focus = first;
        }
    }
}

/// A row of the list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Row {
    Up,
    Folder(usize, PathBuf),
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct SetupScreenParts {
    body: Entity,
    title: Entity,
    note: Entity,
    bad: Entity,
    paths: Entity,
    hint: Entity,
    field_line: Entity,
    field: Entity,
    list_title: Entity,
    more: Entity,
    stage: Entity,
    bar: Entity,
    fill: Entity,
    left: Entity,
    foot: Entity,
    rows: KeyedChildren<Row>,
    acts: KeyedChildren<SetupAct>,
    /// What the field was last given.
    written: String,
    seen: Option<SetupScreenModel>,
}

impl SetupScreenParts {
    /// The entity of `part`.
    #[must_use]
    pub fn entry(&self, part: SetupPart) -> Option<Entity> {
        match part {
            SetupPart::Field => Some(self.field),
            SetupPart::Up => self.rows.get(&Row::Up),
            SetupPart::Folder(n) => self.rows.iter().find_map(|(row, entity)| matches!(row, Row::Folder(i, _) if *i == n).then_some(entity)),
            SetupPart::Act(act) => self.acts.get(&act),
        }
    }

    /// The bar's fill, as wide as the work is done.
    #[must_use]
    pub fn fill(&self) -> Entity {
        self.fill
    }
}

/// A text of the page, hidden while it says nothing.
fn spawn_text(commands: &mut Commands, parent: Entity, name: &'static str, colors: &ScreenColors) -> Entity {
    let node = Node { display: Display::None, flex_shrink: 0.0, ..Node::default() };
    commands.spawn((label(name, "", colors), breaks_words(), node, ChildOf(parent))).id()
}

/// See [`spawn_text`]; a side note.
fn spawn_small(commands: &mut Commands, parent: Entity, name: &'static str, colors: &ScreenColors) -> Entity {
    let node = Node { display: Display::None, flex_shrink: 0.0, ..Node::default() };
    commands.spawn((kit::small_text(name, "", colors), node, ChildOf(parent))).id()
}

pub(crate) fn spawn_setup_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<SetupScreen>>) {
    for root in &roots {
        let frame = kit::full_screen(&mut commands, root, "sf-setup", "", &colors);
        // Nothing lies behind the first screen: its ground hides the window whole, also without a theme.
        commands.entity(root).insert(BackgroundColor(colors.panel.with_alpha(1.0)));
        let title = frame.title;
        let page = Node { width: text_px(PAGE_WIDTH), max_width: Val::Percent(100.0), min_height: Val::Px(0.0), ..column(GAP[2]) };
        let page = commands.spawn((part("sf-setup-page"), page, ChildOf(frame.body))).id();
        let body = Node { flex_grow: 0.0, flex_basis: Val::Auto, min_height: Val::Px(0.0), row_gap: text_px(GAP[1] * 2.0), padding: UiRect::right(text_px(GAP[1] * 2.0)), ..scroll_box() };
        let body = commands.spawn((part("sf-setup-body"), body, ScrollArea, WholeLines::default(), ScrollPosition::default(), ChildOf(page))).id();
        let [note, bad, paths] = ["sf-setup-note", "sf-setup-bad", "sf-setup-paths"].map(|name| spawn_text(&mut commands, body, name, &colors));
        let hint = spawn_small(&mut commands, body, "sf-setup-hint", &colors);
        let field_line = commands.spawn((part("sf-setup-field-line"), line(), ChildOf(body))).id();
        let field = text_field(&mut commands, field_line, "sf-setup-field", PATH_MAX, &colors);
        // A long path is one line, along which one moves.
        commands.entity(field).insert((SetupPart::Field, TextLayout::no_wrap()));
        let list_title = spawn_small(&mut commands, body, "sf-setup-list-title", &colors);
        let list = commands.spawn((part("sf-setup-list"), Node { flex_shrink: 0.0, ..column(2.0) }, ChildOf(body))).id();
        let more = spawn_small(&mut commands, body, "sf-setup-more", &colors);
        let stage = spawn_text(&mut commands, body, "sf-setup-stage", &colors);
        let bar = Node { height: Val::Px(14.0), flex_shrink: 0.0, overflow: Overflow::clip(), ..Node::default() };
        let bar = commands.spawn((part_as("sf-setup-bar", role::BOX), bar, BackgroundColor(colors.bar_track), ChildOf(body))).id();
        let fill = Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(0.0), height: Val::Percent(100.0), ..Node::default() };
        let fill = commands.spawn((part("sf-setup-bar-fill"), fill, BackgroundColor(colors.bar_fill), ChildOf(bar))).id();
        let [left, foot] = ["sf-setup-left", "sf-setup-foot"].map(|name| spawn_small(&mut commands, body, name, &colors));
        let buttons = Node { flex_shrink: 0.0, flex_wrap: FlexWrap::Wrap, row_gap: text_px(GAP[1]), column_gap: text_px(GAP[1]), ..line() };
        let buttons = commands.spawn((part("sf-setup-buttons"), buttons, ChildOf(page))).id();
        let (rows, acts) = (KeyedChildren::new(list), KeyedChildren::new(buttons));
        commands.entity(root).insert(SetupScreenParts {
            body, title, note, bad, paths, hint, field_line, field, list_title, more, stage, bar, fill, left, foot, rows, acts, written: String::new(), seen: None,
        });
    }
}

fn path_text(path: &Path) -> String {
    path.display().to_string()
}

/// What stands on the page beside the field, the list and the buttons.
#[derive(Default)]
struct PageTexts {
    title: String,
    note: String,
    bad: String,
    paths: String,
    hint: String,
    list_title: String,
    more: String,
    stage: String,
    left: String,
    /// Under the bar.
    foot: String,
}

/// What the folders lack that a whole one has, a line for each.
fn lacks_text(folders: &[SetupFolder], labels: &SetupLabels) -> String {
    let line = |f: &SetupFolder| {
        let said = labels.incomplete.replace("{what}", &f.lacks.join(", "));
        if folders.len() > 1 { labels.failed_line.replace("{step}", &f.label).replace("{reason}", &said) } else { said }
    };
    folders.iter().filter(|f| !f.lacks.is_empty()).map(line).collect::<Vec<_>>().join("\n")
}

fn list_texts(page: &SetupFolderPage, labels: &SetupLabels) -> (String, String) {
    let Some(list) = page.list.as_ref().filter(|_| !page.reading) else {
        return (if page.reading { labels.reading.clone() } else { String::new() }, String::new());
    };
    let title = match (&list.at, &list.failed) {
        (at, Some(words)) => {
            let reason = labels.wrong_file.replace("{words}", words);
            at.as_ref().map_or(reason.clone(), |at| labels.refused.replace("{path}", &path_text(at)).replace("{reason}", &reason))
        }
        (None, None) => labels.drives.clone(),
        (Some(at), None) => (if list.folders.is_empty() { &labels.no_folders } else { &labels.folders_in }).replace("{path}", &path_text(at)),
    };
    let more = list.folders.len().saturating_sub(LIST_MAX);
    (title, if more > 0 { labels.more_folders.replace("{n}", &more.to_string()) } else { String::new() })
}

fn texts(model: &SetupScreenModel, labels: &SetupLabels) -> PageTexts {
    let mut out = match &model.page {
        SetupPage::Blank => PageTexts::default(),
        SetupPage::Folder(page) => {
            let refused = page.refused.as_ref().map(|(path, reason)| labels.refused.replace("{path}", &path_text(path)).replace("{reason}", &labels.reason(reason)));
            let place = |p: &SetupPlace| (if p.origin.is_empty() { &labels.place_own } else { &labels.place }).replace("{origin}", &p.origin).replace("{path}", &path_text(&p.path));
            // Where it was looked for says nothing more once a folder is refused, or when one is only to be changed.
            let places = if refused.is_some() || page.keep || page.places.is_empty() {
                String::new()
            } else {
                [labels.looked_at.clone()].into_iter().chain(page.places.iter().map(place)).collect::<Vec<_>>().join("\n")
            };
            let (list_title, more) = list_texts(page, labels);
            PageTexts { title: page.label.clone(), note: page.note.clone(), bad: refused.unwrap_or_default(), paths: places, hint: labels.folder_hint.clone(), list_title, more, ..PageTexts::default() }
        }
        SetupPage::Ready { why, folders, .. } => {
            let [title, note] = labels.why(*why).map(Clone::clone);
            let line = |f: &SetupFolder| if folders.len() > 1 { labels.place.replace("{origin}", &f.label).replace("{path}", &path_text(&f.path)) } else { path_text(&f.path) };
            PageTexts { title, note, bad: lacks_text(folders, labels), paths: folders.iter().map(line).collect::<Vec<_>>().join("\n"), ..PageTexts::default() }
        }
        SetupPage::Working { now, stopping } => {
            let left = if *stopping { labels.stopping.clone() } else { labels.left(now.minutes, now.at_most) };
            PageTexts { title: labels.working_title.clone(), stage: now.stage.clone(), left, foot: labels.stop_note.clone(), ..PageTexts::default() }
        }
        SetupPage::Failed { step, reason, folders, .. } => {
            let reason = labels.reason(reason);
            let bad = if step.is_empty() { reason } else { labels.failed_line.replace("{step}", step).replace("{reason}", &reason) };
            // It may be why.
            let bad = [bad, lacks_text(folders, labels)].into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n");
            PageTexts { title: labels.failed_title.clone(), bad, hint: labels.failed_note.clone(), ..PageTexts::default() }
        }
        SetupPage::Finished => PageTexts { title: labels.finished.clone(), ..PageTexts::default() },
    };
    if model.busy {
        out.bad = String::new();
        out.hint.clone_from(&labels.looking);
    }
    out
}

/// Model → texts, list, bar, buttons and focus. Writes only what changed.
#[allow(clippy::too_many_arguments, reason = "system parameters")]
pub(crate) fn sync_setup_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    labels: Res<SetupLabels>,
    mut screens: Query<(&UiScreenRoot, &mut SetupScreen, &mut SetupScreenParts)>,
    mut fields: Query<&mut EditableText>,
    mut nodes: Query<&mut Node>,
    mut scrolls: Query<&mut ScrollPosition>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        if labels.is_changed() || parts.seen.as_ref() != Some(&screen.model) {
            let before = parts.seen.take().unwrap_or_default();
            screen.settle(&before);
            let model = screen.model.clone();
            if !model.same_page(&before)
                && let Ok(mut scroll) = scrolls.get_mut(parts.body)
            {
                *scroll = ScrollPosition::default();
            }
            write_page(&mut commands, &model, &before, parts, &labels, &colors, &mut nodes);
            if let SetupPage::Folder(page) = &model.page
                && !matches!(&before.page, SetupPage::Folder(old) if old.path == page.path && old.step == page.step)
                && let Ok(mut field) = fields.get_mut(parts.field)
                && (page.walked || !model.same_page(&before) || field.value().to_string() == parts.written)
            {
                parts.written.clone_from(&page.path);
                // Chosen whole: what is typed or pasted takes its place.
                field.editor_mut().set_text(&page.path);
                field.queue_edit(TextEdit::SelectAll);
            }
            parts.seen = Some(model);
        }
        if is_target(&stack, root)
            && let Some(target) = screen.focus.and_then(|c| parts.entry(c))
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

fn write_page(
    commands: &mut Commands,
    model: &SetupScreenModel,
    before: &SetupScreenModel,
    parts: &mut SetupScreenParts,
    labels: &SetupLabels,
    colors: &ScreenColors,
    nodes: &mut Query<&mut Node>,
) {
    let said = texts(model, labels);
    for (entity, text, color) in [
        (parts.title, said.title, colors.text),
        (parts.note, said.note, colors.text),
        (parts.bad, said.bad, colors.worse),
        (parts.paths, said.paths, colors.text),
        (parts.hint, said.hint, colors.muted),
        (parts.list_title, said.list_title, colors.muted),
        (parts.more, said.more, colors.muted),
        (parts.stage, said.stage, colors.text),
        (parts.left, said.left, colors.muted),
        (parts.foot, said.foot, colors.muted),
    ] {
        if let Ok(mut node) = nodes.get_mut(entity) {
            show(&mut node, !text.is_empty());
        }
        set_label(commands, entity, text, color);
    }
    let folder = matches!(model.page, SetupPage::Folder(_));
    let working = if let SetupPage::Working { now, .. } = &model.page { Some(now.fraction) } else { None };
    for (entity, on) in [(parts.field_line, folder), (parts.rows.parent(), folder), (parts.bar, working.is_some())] {
        if let Ok(mut node) = nodes.get_mut(entity) {
            show(&mut node, on);
        }
    }
    if let Some(done) = working
        && let Ok(mut node) = nodes.get_mut(parts.fill)
    {
        node.width = Val::Percent(done.clamp(0.0, 1.0) * 100.0);
    }
    // The buttons stand still while the list changes its length.
    if folder != matches!(before.page, SetupPage::Folder(_))
        && let Ok(mut node) = nodes.get_mut(parts.body)
    {
        node.flex_grow = if folder { 1.0 } else { 0.0 };
    }
    if model.list() != before.list() || !model.same_page(before) {
        let list = model.list();
        let up = list.and_then(|l| l.up.as_ref()).map(|_| Row::Up);
        let folders = list.map_or(&[][..], |l| &l.folders).iter().take(LIST_MAX).enumerate();
        parts.rows.sync(commands, up.into_iter().chain(folders.map(|(n, f)| Row::Folder(n, f.clone()))), |commands, row| {
            let (text, part) = match row {
                Row::Up => (labels.up.clone(), SetupPart::Up),
                Row::Folder(n, path) => (path.file_name().map_or_else(|| path_text(path), |name| name.to_string_lossy().into_owned()), SetupPart::Folder(*n)),
            };
            commands.spawn((button("sf-setup-folder", text, colors), part)).id()
        });
    }
    if let Some(up) = parts.rows.get(&Row::Up) {
        relabel(commands, up, labels.up.clone(), colors.text);
    }
    let acts = model.acts();
    parts.acts.sync(commands, acts.iter().copied(), |commands, act| {
        let node = Node { max_width: Val::Percent(100.0), justify_content: JustifyContent::Center, padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)), ..Node::default() };
        commands.spawn((framed_button("sf-setup-button", "", colors), SetupPart::Act(*act))).insert(node).id()
    });
    for act in acts {
        let Some(entity) = parts.acts.get(&act) else { continue };
        let off = model.off(act);
        relabel(commands, entity, model.act_text(act, labels), if off { colors.muted } else { colors.text });
        set_disabled(commands, entity, off);
    }
}

/// Navigation, Back and folders dropped on the window, for the target screen.
#[allow(clippy::too_many_arguments, reason = "system parameters")]
pub(crate) fn setup_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut drops: MessageReader<FileDragAndDrop>,
    stack: Res<ScreenStackRes>,
    rem: Option<Res<RemSize>>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut SetupScreen, &SetupScreenParts)>,
    mut bodies: Query<(&ComputedNode, &mut ScrollPosition)>,
    mut out: MessageWriter<SetupScreenEvent>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let backs: Vec<UiActionEvent> = actions.read().filter(|a| a.action == UiAction::Back).cloned().collect();
    let drops: Vec<PathBuf> = drops.read().filter_map(|d| if let FileDragAndDrop::DroppedFile { path_buf, .. } = d { Some(path_buf.clone()) } else { None }).collect();
    for (entity, root, mut screen, parts) in &mut screens {
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            let Some(way) = screen.navigate(nav.direction) else { continue };
            if let Ok((node, mut scroll)) = bodies.get_mut(parts.body) {
                let most = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0);
                let step = SCROLL_LINES * rem.as_ref().map_or(DEFAULT_REM_SIZE_PX, |r| r.0);
                let to = (scroll.y + way * step).clamp(0.0, most);
                if scroll.y.to_bits() != to.to_bits() {
                    scroll.y = to;
                }
            }
        }
        let back = backs.iter().any(|b| b.screen == root.0).then(|| screen.back()).flatten();
        // Several at once: the last one, as a later drop would.
        let dropped = drops.last().filter(|_| is_target(&stack, root)).and_then(|path| screen.dropped(path));
        for intent in back.into_iter().chain(dropped) {
            out.write(SetupScreenEvent { screen: entity, intent });
        }
    }
}

/// A part activated (confirm, click) → [`SetupScreen::activate`].
#[allow(clippy::too_many_arguments, reason = "system parameters")]
pub(crate) fn on_setup_part(
    activate: On<Activate>,
    kinds: Query<&SetupPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<(&mut SetupScreen, &SetupScreenParts)>,
    fields: Query<&EditableText>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<SetupScreenEvent>,
) {
    let Ok(part) = kinds.get(activate.entity).copied() else { return };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(root) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else { return };
    let Ok((mut screen, parts)) = screens.get_mut(root) else { return };
    let field = fields.get(parts.field).map(|f| f.value().to_string()).unwrap_or_default();
    if let Some(intent) = screen.activate(part, &field) {
        out.write(SetupScreenEvent { screen: root, intent });
    }
}

/// A press takes the focus to its part; the field has no [`Activate`] on a click.
pub(crate) fn on_setup_press(
    press: On<PointerPress>,
    kinds: Query<&SetupPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut SetupScreen>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(part) = kinds.get(press.entity).copied() else { return };
    if on_target(press.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(press.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
    {
        screen.point_at(part);
    }
}
