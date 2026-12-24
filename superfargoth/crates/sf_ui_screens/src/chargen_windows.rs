//! Character creation as one window after another (`superfargoth/docs/specs/character-creation.md`), over an opaque full
//! screen. It knows no order, no rules and no words: the app fills [`ChargenWindowsModel`] with the window that is open and
//! answers each [`ChargenWindowsEvent`] with the next model (or closes the screen).
//!
//! - **A window** is its parts side by side ([`ChargenWindowPart`]: a field, a list, the lines of a review, each opening its
//!   window), a text about the picks beside them, a notice, Back and Done.
//! - **Buttons** ([`ChargenWindowPart::Buttons`]: a menu, a form, a chooser, a question) make it a *stacked* window: the text and
//!   the fields on top, under them the other parts as columns, all in one body that scrolls. The focus goes the way it looks:
//!   up and down through the fields and a column, left and right between the columns in the same row.
//! - **Up and down** move in the part and on to Done; in a list that is the pick at once. **Left and right** move between
//!   the parts, and between Back and Done.
//! - **A stepper** ([`ChargenWindowPart::Stepper`]) is a line with its pick and an arrow either side: left, right, the arrows and Enter
//!   change it, round and round. Steppers stand under each other.
//! - **A picture** ([`ChargenWindowsModel::figure`], `chargen_figure.rs`) makes a first column: the picture, the slider that turns
//!   it, the steppers. Left and right belong to what is in it, so up from its top leads back to the other columns.
//! - **A field** may have a button under it that asks the app for a text ([`ChargenWindowsIntent::Suggest`]), the way of a pad.
//! - **Done**: its button, Enter in a field, Enter on the pick of the first list, or a second click on it.
//! - **What goes out** names its window ([`ChargenWindowsEvent::window`]), and what was typed goes before what was pressed
//!   ([`chargen_windows_input`]): the last letter before Enter belongs to the window it was typed in.
//! - **Back**: its button, or the Back action. The screen never closes itself; the app may close it on a Back.
//!
//! Parts: `sf-chargen-windows` (the root), `-window`, `-body`, `-part`, `-title`, `-entries`, `-option`, `-row`, `-input`, `-suggest`,
//! `-links`, `-link-row`, `-link`, `-link-value`, `-lines`, `-stack`, `-columns`, `-column`, `-choice`, `-detail`, `-text`, `-note`, `-footer`, `-back`, `-done` (each `sf-chargen-..`).

use bevy_color::Alpha;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy_math::CompassOctant;
use bevy_picking::events::PointerPress;
use bevy_text::{EditableText, TextLayout};
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ScrollArea};
use sf_ui_bevy::{ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::chargen_figure::{ChargenTurnPace, ChargenFigureParts, StepperParts, spawn_figure, spawn_stepper};
use crate::chargen_screen::ChargenScreenParts;
use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::widgets::{
    ScreenColors, WINDOW_MAX_HEIGHT, WINDOW_MAX_WIDTH, breaks_as_measured, breaks_words, button, centred_window, classes, column, framed_button, label, line, part, part_as, relabel, role,
    scroll_box, set_label, text_field, text_px,
};
use crate::{is_target, on_target, screen_of};

/// A window without a size of its own (px): one with lists, and one with only fields (as high as they are).
const LISTS: [u16; 2] = [640, 433]; // tunables: const (UI layout size, px)
const FIELDS_WIDTH: f32 = 320.0; // tunables: const (UI layout width, px)
/// The longest text a field takes (characters): a name, and a [`ChargenWindowPart::Text`] that is `long`.
const TEXT_MAX: usize = 32; // tunables: const (field capacity)
const LONG_MAX: usize = 1000; // tunables: const (field capacity)
/// The lines a long text shows.
const LONG_LINES: f32 = 6.0; // tunables: const (UI layout, lines)

/// A line of a review: a button and what was picked there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenLink {
    pub label: String,
    pub value: String,
}

/// What a window has side by side. An empty title is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChargenWindowPart {
    /// `suggest`: the button that asks for a text; `None`: there is none. `long`: several lines, more letters.
    Text { title: String, value: String, suggest: Option<String>, long: bool },
    List { title: String, options: Vec<String>, picked: Option<usize> },
    /// The one that is picked, and an arrow either side; all of them only by stepping.
    Stepper { title: String, options: Vec<String>, picked: Option<usize> },
    /// A text that takes no focus. `under`: in the column of the part before it that is no stepper.
    Lines { title: String, text: String, under: bool },
    Links(Vec<ChargenLink>),
    /// Each opens something ([`ChargenWindowsIntent::Open`]); a move onto one is no pick. `marked`: the one that holds now, where the
    /// focus begins. `under`: in the column of the part before it (module docs, "stacked").
    Buttons { title: String, labels: Vec<String>, marked: Option<usize>, under: bool },
}

impl ChargenWindowPart {
    fn title(&self) -> &str {
        match self {
            Self::Text { title, .. } | Self::List { title, .. } | Self::Stepper { title, .. } | Self::Lines { title, .. } | Self::Buttons { title, .. } => title,
            Self::Links(_) => "",
        }
    }
}

/// The column of the picture ([`ChargenWindowsModel::figure`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenFigure {
    pub title: String,
    /// The app has a picture to show ([`ChargenWindowsParts::picture`]); without one only the title and the steppers are there.
    pub shown: bool,
    /// Where the slider stands when the window opens ([`sf_ui::turn`]); from then on [`ChargenWindowsScreen::turned`].
    pub turned: u16,
}

/// The window that is open; every string is the app's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenWindowsModel {
    /// Which window this is: another id is another window, its focus at its start.
    pub window: String,
    /// Width and height (px at the text size 100 %); absent: by what is in it.
    pub size: Option<[u16; 2]>,
    pub parts: Vec<ChargenWindowPart>,
    /// A picture of the character in a first column, over the steppers; `None`: no such column.
    pub figure: Option<ChargenFigure>,
    /// Where the focus begins; absent, or not there: at the window's start.
    pub start: Option<ChargenWindowsPart>,
    /// About the picks, beside the parts (over them in a stacked window); empty: no such box.
    pub detail: String,
    /// What is wrong with a Done that was refused; empty: nothing.
    pub notice: String,
    /// `None`: the window has no Back.
    pub back: Option<String>,
    /// `None`: no Done, one of the buttons is the answer.
    pub done: Option<String>,
}

impl ChargenWindowsModel {
    /// Its parts stand over each other (module docs).
    fn stacked(&self) -> bool {
        self.parts.iter().any(|p| matches!(p, ChargenWindowPart::Buttons { .. }))
    }

    /// The parts of each column, left to right; the picture's is the first. In a stacked window the fields are in none.
    fn columns(&self) -> Vec<Vec<usize>> {
        let (stacked, first) = (self.stacked(), usize::from(self.figure.is_some()));
        let mut columns: Vec<Vec<usize>> = vec![Vec::new(); first];
        for (p, part) in self.parts.iter().enumerate() {
            let after_stepper = |column: &Vec<usize>| column.last().is_some_and(|last| self.stepper(*last));
            let joins = match part {
                ChargenWindowPart::Text { .. } if stacked => continue,
                ChargenWindowPart::Stepper { .. } if first == 1 => {
                    columns[0].push(p);
                    continue;
                }
                ChargenWindowPart::Stepper { .. } => columns.last().is_some_and(after_stepper),
                ChargenWindowPart::Buttons { under, .. } | ChargenWindowPart::Lines { under, .. } => *under,
                _ => false,
            };
            match columns.get_mut(first..).and_then(<[_]>::last_mut) {
                Some(column) if joins => column.push(p),
                _ => columns.push(vec![p]),
            }
        }
        columns
    }

    fn stepper(&self, part: usize) -> bool {
        matches!(self.parts.get(part), Some(ChargenWindowPart::Stepper { .. }))
    }
}

/// What the player asked for; `part` counts the model's parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChargenWindowsIntent {
    Pick { part: usize, option: usize },
    Text { part: usize, value: String },
    /// A text from the app for this field.
    Suggest { part: usize },
    /// The button of a review's line.
    Open { part: usize, link: usize },
    Back,
    Done,
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ChargenWindowsEvent {
    pub screen: Entity,
    /// The [`ChargenWindowsModel::window`] it was asked in: the answer to an earlier event may have opened another since.
    pub window: String,
    pub intent: ChargenWindowsIntent,
}

/// An activatable entry.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChargenWindowsPart {
    Field(usize),
    /// The button under a field.
    Suggest(usize),
    /// Part and place: an option, or a button of a review or a [`ChargenWindowPart::Buttons`].
    Item(usize, usize),
    /// The slider that turns the picture.
    Turn,
    Stepper(usize),
    /// A stepper's arrows; the focus is the stepper's.
    Less(usize),
    More(usize),
    Back,
    Done,
}

/// On a screen root: creation in windows. The app writes `model` when it changes.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct ChargenWindowsScreen {
    pub model: ChargenWindowsModel,
    focus: Option<ChargenWindowsPart>,
    /// The option of the last click: a second one on it is Done.
    clicked: Option<ChargenWindowsPart>,
    /// The window `focus` belongs to.
    window: String,
    /// Where the slider of the picture stands.
    turned: f32,
    /// Asked for and not sent yet ([`chargen_windows_input`]).
    asked: Vec<ChargenWindowsIntent>,
    /// `asked` waited a frame for what was typed.
    waited: bool,
}

impl ChargenWindowsScreen {
    #[must_use]
    pub fn new(model: ChargenWindowsModel) -> Self {
        let mut screen = Self { model, ..Self::default() };
        screen.enter();
        screen
    }

    #[must_use]
    pub fn focus(&self) -> Option<ChargenWindowsPart> {
        self.focus
    }

    /// Where the slider that turns the picture stands ([`sf_ui::turn::angle`]); `None`: the window has no picture.
    #[must_use]
    pub fn turned(&self) -> Option<f32> {
        self.model.figure.as_ref().filter(|f| f.shown).map(|_| self.turned)
    }

    /// Turns the picture to this place of the slider, or as near as it goes.
    pub fn turn(&mut self, to: f32) {
        self.turned = to.clamp(0.0, sf_ui::turn::LAST);
    }

    pub(crate) fn turn_with_focus(&mut self, to: f32) {
        self.turn(to);
        self.focus = Some(ChargenWindowsPart::Turn);
        self.clicked = None;
    }

    /// The window's start: where the model says, the marked button, its first part with an entry; Done where there are only the
    /// buttons of a review.
    fn enter(&mut self) {
        self.window.clone_from(&self.model.window);
        self.clicked = None;
        self.turned = self.model.figure.as_ref().map_or(0.0, |f| f32::from(f.turned));
        let parts = || (0..self.model.parts.len()).filter(|p| !matches!(self.model.parts[*p], ChargenWindowPart::Links(_)));
        let marked = || parts().filter(|p| matches!(self.model.parts[*p], ChargenWindowPart::Buttons { marked: Some(_), .. })).find_map(|p| self.entry_of(p));
        let start = self.model.start.filter(|start| self.exists(*start));
        let first = || self.first().filter(|_| parts().next().is_some());
        self.focus = start.or_else(marked).or_else(first).or_else(|| self.footer());
    }

    /// The first part with an entry; steppers and the slider only where there is nothing else.
    fn first(&self) -> Option<ChargenWindowsPart> {
        let parts = |steppers| (0..self.model.parts.len()).filter(move |p| self.model.stepper(*p) == steppers);
        let turn = || Some(ChargenWindowsPart::Turn).filter(|e| self.exists(*e));
        parts(false).find_map(|p| self.entry_of(p)).or_else(turn).or_else(|| parts(true).find_map(|p| self.entry_of(p)))
    }

    /// The entry under the parts: Done, else Back.
    fn footer(&self) -> Option<ChargenWindowsPart> {
        [ChargenWindowsPart::Done, ChargenWindowsPart::Back].into_iter().find(|e| self.exists(*e))
    }

    /// The entry a part takes the focus with: its field, its pick, else its first.
    fn entry_of(&self, part: usize) -> Option<ChargenWindowsPart> {
        match self.model.parts.get(part)? {
            ChargenWindowPart::Text { .. } => Some(ChargenWindowsPart::Field(part)),
            ChargenWindowPart::List { options, picked, .. } => {
                (!options.is_empty()).then(|| ChargenWindowsPart::Item(part, picked.filter(|p| *p < options.len()).unwrap_or(0)))
            }
            ChargenWindowPart::Stepper { options, .. } => (!options.is_empty()).then_some(ChargenWindowsPart::Stepper(part)),
            ChargenWindowPart::Lines { .. } => None,
            ChargenWindowPart::Links(links) => (!links.is_empty()).then_some(ChargenWindowsPart::Item(part, 0)),
            ChargenWindowPart::Buttons { labels, marked, .. } => {
                (!labels.is_empty()).then(|| ChargenWindowsPart::Item(part, marked.filter(|m| *m < labels.len()).unwrap_or(0)))
            }
        }
    }

    fn exists(&self, entry: ChargenWindowsPart) -> bool {
        match entry {
            ChargenWindowsPart::Field(p) => matches!(self.model.parts.get(p), Some(ChargenWindowPart::Text { .. })),
            ChargenWindowsPart::Suggest(p) => self.suggests(p),
            ChargenWindowsPart::Item(p, i) => i < self.items(p),
            ChargenWindowsPart::Turn => self.turned().is_some(),
            ChargenWindowsPart::Stepper(p) | ChargenWindowsPart::Less(p) | ChargenWindowsPart::More(p) => {
                matches!(self.model.parts.get(p), Some(ChargenWindowPart::Stepper { options, .. }) if !options.is_empty())
            }
            ChargenWindowsPart::Back => self.model.back.is_some(),
            ChargenWindowsPart::Done => self.model.done.is_some(),
        }
    }

    fn suggests(&self, part: usize) -> bool {
        matches!(self.model.parts.get(part), Some(ChargenWindowPart::Text { suggest: Some(_), .. }))
    }

    /// A press on a field takes the focus there; a click on it is no [`Activate`].
    fn press(&mut self, entry: ChargenWindowsPart) {
        if matches!(entry, ChargenWindowsPart::Field(_)) && self.exists(entry) {
            self.focus = Some(entry);
            self.clicked = None;
        }
    }

    fn items(&self, part: usize) -> usize {
        match self.model.parts.get(part) {
            Some(ChargenWindowPart::List { options, .. }) => options.len(),
            Some(ChargenWindowPart::Links(links)) => links.len(),
            Some(ChargenWindowPart::Buttons { labels, .. }) => labels.len(),
            _ => 0,
        }
    }

    /// The focus on something that is there: a new window's start, or the pick of a list that changed under it.
    fn settle(&mut self) {
        if self.window != self.model.window {
            self.enter();
        } else if let Some(focus) = self.focus.filter(|f| !self.exists(*f)) {
            let part = if let ChargenWindowsPart::Item(p, _) = focus { self.entry_of(p) } else { None };
            self.focus = part.or_else(|| self.footer());
        }
    }

    /// One navigation step (module docs); a move onto an option asks for it as the pick.
    pub fn navigate(&mut self, direction: CompassOctant) -> Option<ChargenWindowsIntent> {
        use ChargenWindowsPart::{Back, Done, Field, Item, Suggest};
        let focus = self.focus?;
        if self.model.stacked() {
            self.focus = Some(self.beside(focus, direction)?);
            return None;
        }
        let sideways = match direction {
            CompassOctant::East => Some(true),
            CompassOctant::West => Some(false),
            _ => None,
        };
        match (focus, sideways) {
            (ChargenWindowsPart::Stepper(p), Some(next)) => return self.step(p, next),
            // The pace is not the screen's: it is turned in [`chargen_windows_input`].
            (ChargenWindowsPart::Turn, Some(_)) => return None,
            _ => {}
        }
        let to = match (focus, direction) {
            (Item(p, i), CompassOctant::South) if i + 1 < self.items(p) => Some(Item(p, i + 1)),
            (Item(p, i), CompassOctant::North) if i > 0 => Some(Item(p, i - 1)),
            (Field(p), CompassOctant::South) if self.suggests(p) => Some(Suggest(p)),
            (Suggest(p), CompassOctant::North) => Some(Field(p)),
            (Back, CompassOctant::East) => self.footer().filter(|to| *to != focus),
            (Back | Done, CompassOctant::North) => match self.first() {
                Some(Field(p)) if self.suggests(p) => Some(Suggest(p)),
                first => first,
            },
            (Done, CompassOctant::West) => self.model.back.is_some().then_some(Back),
            (Back | Done, _) => None,
            _ => self.over(focus, direction),
        }?;
        self.focus = Some(to);
        match to {
            Item(part, option) if self.picked(part).is_some_and(|picked| picked != Some(option)) => Some(ChargenWindowsIntent::Pick { part, option }),
            _ => None,
        }
    }

    /// From a part of a plain window to another: down and up in its column, down from its end to the footer, left and right to the
    /// next column with an entry. Up from the top of steppers and the slider: to the window's first other part.
    fn over(&self, focus: ChargenWindowsPart, direction: CompassOctant) -> Option<ChargenWindowsPart> {
        use ChargenWindowsPart::{Field, Item, Stepper, Suggest, Turn};
        let turn = self.exists(Turn).then_some(Turn);
        let entries = |(c, parts): (usize, &Vec<usize>)| turn.filter(|_| c == 0).into_iter().chain(parts.iter().filter_map(|p| self.entry_of(*p))).collect::<Vec<_>>();
        let columns: Vec<Vec<_>> = self.model.columns().iter().enumerate().map(entries).collect();
        let same = |e: &ChargenWindowsPart| match (*e, focus) {
            (Item(a, _), Item(b, _)) | (Field(a), Suggest(b)) => a == b,
            (e, focus) => e == focus,
        };
        let (c, r) = columns.iter().enumerate().find_map(|(c, column)| Some((c, column.iter().position(same)?)))?;
        match direction {
            CompassOctant::South => columns[c].get(r + 1).copied().or_else(|| self.footer()),
            CompassOctant::North if r > 0 => Some(columns[c][r - 1]),
            CompassOctant::North => self.first().filter(|_| matches!(focus, Turn | Stepper(_))).filter(|to| *to != focus),
            CompassOctant::East => columns[c + 1..].iter().find_map(|column| column.first().copied()),
            CompassOctant::West => columns[..c].iter().rev().find_map(|column| column.first().copied()),
            _ => None,
        }
    }

    /// The next or the one before in a stepper, round and round.
    fn step(&self, part: usize, next: bool) -> Option<ChargenWindowsIntent> {
        let Some(ChargenWindowPart::Stepper { options, picked, .. }) = self.model.parts.get(part) else { return None };
        let count = options.len();
        let option = match (picked, next) {
            _ if count == 0 => return None,
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
        };
        (*picked != Some(option)).then_some(ChargenWindowsIntent::Pick { part, option })
    }

    /// The entry next to `focus` in a stacked window.
    fn beside(&self, focus: ChargenWindowsPart, direction: CompassOctant) -> Option<ChargenWindowsPart> {
        use ChargenWindowsPart::{Back, Done, Field, Item, Less, More, Stepper, Suggest, Turn};
        let fields = (0..self.model.parts.len()).flat_map(|p| [Field(p), Suggest(p)]).filter(|e| self.exists(*e)).collect::<Vec<_>>();
        let entries = |column: Vec<usize>| column.into_iter().flat_map(|p| (0..self.items(p)).map(move |i| Item(p, i))).collect::<Vec<_>>();
        let columns: Vec<Vec<_>> = self.model.columns().into_iter().map(entries).filter(|c| !c.is_empty()).collect();
        let in_column = columns.iter().enumerate().find_map(|(c, column)| Some((c, column.iter().position(|e| *e == focus)?)));
        match (focus, direction) {
            (Back, CompassOctant::East) => self.exists(Done).then_some(Done),
            (Done, CompassOctant::West) => self.exists(Back).then_some(Back),
            (Back | Done, CompassOctant::North) => columns.first().unwrap_or(&fields).last().copied(),
            (Back | Done | Turn | Stepper(_) | Less(_) | More(_), _) => None,
            (Field(_) | Suggest(_), _) => {
                let at = fields.iter().position(|e| *e == focus)?;
                match direction {
                    CompassOctant::North => fields.get(at.checked_sub(1)?).copied(),
                    CompassOctant::South => fields.get(at + 1).or_else(|| columns.first()?.first()).copied().or_else(|| self.footer()),
                    _ => None,
                }
            }
            (Item(..), _) => {
                let (column, row) = in_column?;
                let to = |column: &Vec<ChargenWindowsPart>| column.get(row).or(column.last()).copied();
                match direction {
                    CompassOctant::North if row == 0 => fields.last().copied(),
                    CompassOctant::North => columns[column].get(row - 1).copied(),
                    CompassOctant::South => columns[column].get(row + 1).copied().or_else(|| self.footer()),
                    CompassOctant::East => columns.get(column + 1).and_then(to),
                    CompassOctant::West => columns.get(column.checked_sub(1)?).and_then(to),
                    _ => None,
                }
            }
        }
    }

    /// The pick of a list; `None`: no list.
    #[allow(clippy::option_option, reason = "no list, or a list without a pick")]
    fn picked(&self, part: usize) -> Option<Option<usize>> {
        match self.model.parts.get(part) {
            Some(ChargenWindowPart::List { picked, .. }) => Some(*picked),
            _ => None,
        }
    }

    /// Activating an entry (module docs); `click`: with the pointer.
    pub fn activate(&mut self, entry: ChargenWindowsPart, click: bool) -> Option<ChargenWindowsIntent> {
        if !self.exists(entry) {
            return None;
        }
        self.focus = Some(match entry {
            ChargenWindowsPart::Less(p) | ChargenWindowsPart::More(p) => ChargenWindowsPart::Stepper(p),
            entry => entry,
        });
        let again = !click || self.clicked == Some(entry);
        self.clicked = click.then_some(entry);
        let first = self.model.parts.iter().position(|p| matches!(p, ChargenWindowPart::List { .. }));
        match entry {
            ChargenWindowsPart::Back => Some(ChargenWindowsIntent::Back),
            ChargenWindowsPart::Less(part) => self.step(part, false),
            ChargenWindowsPart::More(part) => self.step(part, true),
            // A click on its words is only the focus.
            ChargenWindowsPart::Stepper(part) => if click { None } else { self.step(part, true) },
            ChargenWindowsPart::Turn => None,
            ChargenWindowsPart::Suggest(part) => Some(ChargenWindowsIntent::Suggest { part }),
            ChargenWindowsPart::Field(_) if click => None,
            ChargenWindowsPart::Field(_) | ChargenWindowsPart::Done => self.model.done.is_some().then_some(ChargenWindowsIntent::Done),
            ChargenWindowsPart::Item(part, option) => match self.picked(part) {
                None => Some(ChargenWindowsIntent::Open { part, link: option }),
                Some(picked) if picked != Some(option) => Some(ChargenWindowsIntent::Pick { part, option }),
                Some(_) => (again && first == Some(part)).then_some(ChargenWindowsIntent::Done),
            },
        }
    }
}

/// The entities of one part.
#[derive(Debug)]
enum Shown {
    /// Field and suggestion button.
    Field(Entity, Option<Entity>),
    List(KeyedChildren<usize>),
    /// Button and value.
    Links(Vec<(Entity, Entity)>),
    Buttons(Vec<Entity>),
    Stepper(StepperParts),
    /// Its text.
    Lines(Entity),
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct ChargenWindowsParts {
    window: Entity,
    body: Entity,
    shown: Vec<Shown>,
    pub(crate) figure: Option<ChargenFigureParts>,
    detail: Option<Entity>,
    notice: Entity,
    back: Entity,
    done: Entity,
    seen: Option<ChargenWindowsModel>,
}

impl ChargenWindowsParts {
    /// An empty node for the app's picture of the character, while the window has one.
    #[must_use]
    pub fn picture(&self) -> Option<Entity> {
        self.figure.as_ref().map(|f| f.picture)
    }

    fn stepper(&self, part: usize) -> Option<&StepperParts> {
        match self.shown.get(part)? {
            Shown::Stepper(stepper) => Some(stepper),
            _ => None,
        }
    }

    /// The entity of an entry of the open window.
    #[must_use]
    pub fn entry(&self, entry: ChargenWindowsPart) -> Option<Entity> {
        match entry {
            ChargenWindowsPart::Back => Some(self.back),
            ChargenWindowsPart::Done => Some(self.done),
            ChargenWindowsPart::Turn => self.figure.as_ref().map(|f| f.row),
            ChargenWindowsPart::Stepper(p) => self.stepper(p).map(|s| s.row),
            ChargenWindowsPart::Less(p) => self.stepper(p).map(|s| s.less),
            ChargenWindowsPart::More(p) => self.stepper(p).map(|s| s.more),
            ChargenWindowsPart::Field(p) => match self.shown.get(p)? {
                Shown::Field(e, _) => Some(*e),
                _ => None,
            },
            ChargenWindowsPart::Suggest(p) => match self.shown.get(p)? {
                Shown::Field(_, e) => *e,
                _ => None,
            },
            ChargenWindowsPart::Item(p, i) => match self.shown.get(p)? {
                Shown::List(items) => items.get(&i),
                Shown::Links(links) => links.get(i).map(|l| l.0),
                Shown::Buttons(buttons) => buttons.get(i).copied(),
                Shown::Field(..) | Shown::Stepper(_) | Shown::Lines(_) => None,
            },
        }
    }
}

fn display(shown: bool) -> Display {
    if shown { Display::Flex } else { Display::None }
}

fn window_node(model: &ChargenWindowsModel) -> Node {
    let only_fields = model.figure.is_none() && model.detail.is_empty() && model.parts.iter().all(|p| matches!(p, ChargenWindowPart::Text { .. }));
    let own = if model.stacked() || only_fields { None } else { Some(LISTS) };
    let size = model.size.or(own).map(|s| s.map(|px| text_px(f32::from(px))));
    let width = if model.columns().len() > 1 { f32::from(LISTS[0]) } else { FIELDS_WIDTH };
    let [width, height] = size.unwrap_or([text_px(width), Val::Auto]);
    Node { width, height, max_width: WINDOW_MAX_WIDTH, max_height: WINDOW_MAX_HEIGHT, padding: UiRect::all(Val::Px(14.0)), ..column(10.0) }
}

/// The body: what is left of a window with a height, else as high as what is in it.
fn body_node(model: &ChargenWindowsModel) -> Node {
    let fixed = window_node(model).height != Val::Auto;
    Node {
        column_gap: Val::Px(12.0),
        min_height: Val::Px(0.0),
        align_items: AlignItems::Stretch,
        flex_grow: if fixed { 1.0 } else { 0.0 },
        flex_basis: if fixed { Val::Px(0.0) } else { Val::Auto },
        ..Node::default()
    }
}

pub(crate) fn spawn_chargen_windows(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<ChargenWindowsScreen>>) {
    for root in &roots {
        // The question it was opened from stood here (`chargen_screen.rs`).
        commands.entity(root).despawn_related::<Children>().remove::<ChargenScreenParts>();
        commands.entity(root).insert((
            part("sf-chargen-windows"),
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() },
            BackgroundColor(colors.panel.with_alpha(1.0)),
        ));
        let empty = ChargenWindowsModel::default();
        let window = commands
            .spawn((part_as("sf-chargen-window", role::WINDOW), centred_window(window_node(&empty)), BackgroundColor(colors.panel), ChildOf(root)))
            .id();
        let body = commands.spawn((part("sf-chargen-body"), body_node(&empty), ChildOf(window))).id();
        let notice = commands.spawn((label("sf-chargen-note", "", &colors), ChildOf(window))).id();
        let footer = Node { justify_content: JustifyContent::FlexEnd, flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(6.0), ..line() };
        let footer = commands.spawn((part("sf-chargen-footer"), footer, ChildOf(window))).id();
        let back = commands.spawn((framed_button("sf-chargen-back", "", &colors), ChargenWindowsPart::Back, ChildOf(footer))).id();
        let done = commands.spawn((framed_button("sf-chargen-done", "", &colors), ChargenWindowsPart::Done, ChildOf(footer))).id();
        commands.entity(root).insert(ChargenWindowsParts { window, body, shown: Vec::new(), figure: None, detail: None, notice, back, done, seen: None });
    }
}

/// A text in a framed box that scrolls.
fn text_box(commands: &mut Commands, body: Entity, colors: &ScreenColors) -> Entity {
    // Twice a list's width: its lines are the longest.
    let node = Node { min_width: Val::Px(0.0), flex_grow: 2.0, ..scroll_box() };
    let holder = commands.spawn((part_as("sf-chargen-detail", role::BOX), node, ScrollArea, ChildOf(body))).id();
    let text = commands.spawn((label("sf-chargen-text", "", colors), ChildOf(holder))).id();
    commands.entity(text).insert(breaks_as_measured());
    text
}

/// A field of its kind, with `value` in it. What a field can hold is lost with its text, so both are made here.
fn editable(value: &str, long: bool) -> EditableText {
    let mut text = EditableText::new(value);
    text.max_characters = Some(if long { LONG_MAX } else { TEXT_MAX });
    if long {
        text.visible_lines = Some(LONG_LINES);
    }
    text
}

/// Where the parts of a stacked window go: over each other in a box that scrolls. Returns it, the row of its columns and each
/// part's column.
fn stack(commands: &mut Commands, model: &ChargenWindowsModel, body: Entity, colors: &ScreenColors) -> (Entity, Entity, Option<Entity>, Vec<Option<Entity>>) {
    let node = Node { flex_grow: 1.0, min_width: Val::Px(0.0), overflow: Overflow::scroll_y(), ..column(10.0) };
    let stack = commands.spawn((part("sf-chargen-stack"), node, ScrollArea, ChildOf(body))).id();
    let detail = (!model.detail.is_empty()).then(|| {
        let text = commands.spawn((label("sf-chargen-text", "", colors), ChildOf(stack))).id();
        commands.entity(text).insert((Node { flex_shrink: 0.0, ..Node::default() }, breaks_as_measured()));
        text
    });
    let columns = commands.spawn((part("sf-chargen-columns"), Node { column_gap: Val::Px(16.0), flex_shrink: 0.0, ..Node::default() })).id();
    let mut places = vec![None; model.parts.len()];
    for parts in model.columns() {
        let node = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..column(10.0) };
        let holder = commands.spawn((part("sf-chargen-column"), node, ChildOf(columns))).id();
        for p in parts {
            places[p] = Some(holder);
        }
    }
    (stack, columns, detail, places)
}

/// The columns of a plain window that hold more than a part: the picture's, and one with parts under each other. A part alone is
/// its own column. Returns each part's column.
fn plain_columns(commands: &mut Commands, screen: &ChargenWindowsScreen, parts: &mut ChargenWindowsParts, colors: &ScreenColors) -> Vec<Option<Entity>> {
    let model = &screen.model;
    let mut places = vec![None; model.parts.len()];
    for (c, column) in model.columns().iter().enumerate() {
        let holder = match &model.figure {
            Some(figure) if c == 0 => {
                let (holder, made) = spawn_figure(commands, parts.body, figure, screen.turned, colors);
                parts.figure = made;
                holder
            }
            _ if column.len() == 1 => continue,
            _ => {
                let node = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..self::column(10.0) };
                commands.spawn((part("sf-chargen-column"), node, ChildOf(parts.body))).id()
            }
        };
        for p in column {
            places[*p] = Some(holder);
        }
    }
    places
}

/// The entities of another window's parts.
fn build(commands: &mut Commands, screen: &ChargenWindowsScreen, parts: &mut ChargenWindowsParts, labels: &ScreenLabels, colors: &ScreenColors) {
    let model = &screen.model;
    commands.entity(parts.body).despawn_related::<Children>();
    commands.entity(parts.window).insert(centred_window(window_node(model)));
    commands.entity(parts.body).insert(body_node(model));
    parts.shown.clear();
    parts.figure = None;
    let stacked = model.stacked().then(|| stack(commands, model, parts.body, colors));
    let places = if stacked.is_none() { plain_columns(commands, screen, parts, colors) } else { Vec::new() };
    for (p, content) in model.parts.iter().enumerate() {
        let (parent, node) = match &stacked {
            Some((stack, _, _, columns)) => (columns[p].unwrap_or(*stack), Node { flex_shrink: 0.0, min_width: Val::Px(0.0), ..column(4.0) }),
            // Under each other: a line keeps its height, the others share the rest.
            None if model.stepper(p) => (places[p].unwrap_or(parts.body), Node { flex_shrink: 0.0, min_width: Val::Px(0.0), ..column(4.0) }),
            None => (places[p].unwrap_or(parts.body), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..column(4.0) }),
        };
        let holder = commands.spawn((part("sf-chargen-part"), node, ChildOf(parent))).id();
        if model.stepper(p) {
            let made = spawn_stepper(commands, holder, labels, colors);
            commands.entity(made.row).insert(ChargenWindowsPart::Stepper(p));
            commands.entity(made.less).insert(ChargenWindowsPart::Less(p));
            commands.entity(made.more).insert(ChargenWindowsPart::More(p));
            parts.shown.push(Shown::Stepper(made));
            continue;
        }
        let title = commands.spawn((label("sf-chargen-title", content.title(), colors), ChildOf(holder))).id();
        let node = Node { display: display(!content.title().is_empty()), flex_shrink: 0.0, ..Node::default() };
        commands.entity(title).insert((node, breaks_words()));
        parts.shown.push(match content {
            ChargenWindowPart::Text { suggest, long, .. } => {
                let row = commands.spawn((part("sf-chargen-row"), line(), ChildOf(holder))).id();
                let field = text_field(commands, row, "sf-chargen-input", TEXT_MAX, colors);
                let wraps = if *long { breaks_words() } else { TextLayout::no_wrap() };
                commands.entity(field).insert((ChargenWindowsPart::Field(p), wraps, editable("", *long)));
                let suggest = suggest.as_ref().map(|_| {
                    let row = commands.spawn((part("sf-chargen-row"), line(), ChildOf(holder))).id();
                    commands.spawn((framed_button("sf-chargen-suggest", "", colors), ChargenWindowsPart::Suggest(p), ChildOf(row))).id()
                });
                Shown::Field(field, suggest)
            }
            ChargenWindowPart::List { .. } => {
                Shown::List(KeyedChildren::new(commands.spawn((part_as("sf-chargen-entries", role::BOX), scroll_box(), ScrollArea, ChildOf(holder))).id()))
            }
            ChargenWindowPart::Stepper { .. } => continue,
            ChargenWindowPart::Lines { .. } => {
                let node = Node { min_width: Val::Px(0.0), ..scroll_box() };
                let lines = commands.spawn((part("sf-chargen-lines"), node, ScrollArea, ChildOf(holder))).id();
                let text = commands.spawn((label("sf-chargen-text", "", colors), ChildOf(lines))).id();
                commands.entity(text).insert(breaks_as_measured());
                Shown::Lines(text)
            }
            ChargenWindowPart::Links(links) => {
                let list = commands.spawn((part_as("sf-chargen-links", role::BOX), scroll_box(), ScrollArea, ChildOf(holder))).id();
                let row = |i| {
                    let node = Node { justify_content: JustifyContent::SpaceBetween, flex_wrap: FlexWrap::Wrap, ..line() };
                    let row = commands.spawn((part("sf-chargen-link-row"), node, ChildOf(list))).id();
                    let link = commands.spawn((framed_button("sf-chargen-link", "", colors), ChargenWindowsPart::Item(p, i), ChildOf(row))).id();
                    let value = commands.spawn((label("sf-chargen-link-value", "", colors), ChildOf(row))).id();
                    commands.entity(value).insert((Node { max_width: Val::Percent(100.0), min_width: Val::Px(0.0), ..Node::default() }, breaks_words()));
                    (link, value)
                };
                Shown::Links((0..links.len()).map(row).collect())
            }
            ChargenWindowPart::Buttons { labels, .. } => {
                let button = |i| {
                    let choice = commands.spawn((framed_button("sf-chargen-choice", "", colors), ChargenWindowsPart::Item(p, i), ChildOf(holder))).id();
                    // The body scrolls: the buttons keep the height of their words.
                    commands.entity(choice).entry::<Node>().and_modify(|mut node| node.flex_shrink = 0.0);
                    choice
                };
                Shown::Buttons((0..labels.len()).map(button).collect())
            }
        });
    }
    parts.detail = match stacked {
        // After the fields, wherever the model has them.
        Some((stack, columns, detail, _)) => {
            commands.entity(columns).insert(ChildOf(stack));
            detail
        }
        None => (!model.detail.is_empty()).then(|| text_box(commands, parts.body, colors)),
    };
}

/// `a` and `b` have the same entities, lists aside: those follow their options.
fn same_shape(a: &ChargenWindowsModel, b: &ChargenWindowsModel) -> bool {
    let kind = |part: &ChargenWindowPart| match part {
        ChargenWindowPart::Text { suggest, long, .. } => (usize::from(suggest.is_some()), *long),
        ChargenWindowPart::List { .. } | ChargenWindowPart::Stepper { .. } => (0, false),
        ChargenWindowPart::Lines { under, .. } => (0, *under),
        ChargenWindowPart::Links(links) => (links.len(), false),
        ChargenWindowPart::Buttons { labels, under, .. } => (labels.len(), *under),
    };
    let alike = |(a, b): (&ChargenWindowPart, &ChargenWindowPart)| std::mem::discriminant(a) == std::mem::discriminant(b) && a.title() == b.title() && kind(a) == kind(b);
    let figure = |m: &ChargenWindowsModel| m.figure.as_ref().map(|f| (f.title.clone(), f.shown));
    a.window == b.window && figure(a) == figure(b) && a.size == b.size && a.detail.is_empty() == b.detail.is_empty() && a.parts.len() == b.parts.len() && a.parts.iter().zip(&b.parts).all(alike)
}

/// Model and focus → texts, entries, classes and focus. Writes only what changed.
pub(crate) fn sync_chargen_windows(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    (colors, labels): (Res<ScreenColors>, Res<ScreenLabels>),
    mut screens: Query<(&UiScreenRoot, &mut ChargenWindowsScreen, &mut ChargenWindowsParts)>,
    mut fields: Query<&mut EditableText>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        if parts.seen.as_ref() != Some(&screen.model) {
            screen.settle();
            let model = &screen.model;
            if !parts.seen.as_ref().is_some_and(|seen| same_shape(seen, model)) {
                build(&mut commands, &screen, parts, &labels, &colors);
            }
            for (p, (content, shown)) in model.parts.iter().zip(&mut parts.shown).enumerate() {
                match (content, shown) {
                    // A field just made holds nothing yet: its text goes in with it.
                    (ChargenWindowPart::Text { value, suggest, long, .. }, Shown::Field(field, button)) => {
                        match fields.get_mut(*field) {
                            Ok(mut text) if text.value().to_string() != *value => text.editor_mut().set_text(value),
                            Ok(_) => {}
                            Err(_) => _ = commands.entity(*field).insert(editable(value, *long)),
                        }
                        if let (Some(button), Some(words)) = (button, suggest) {
                            relabel(&mut commands, *button, words.clone(), colors.text);
                        }
                    }
                    (ChargenWindowPart::List { options, picked, .. }, Shown::List(items)) => {
                        items.sync(&mut commands, 0..options.len(), |commands, i| {
                            let row = commands.spawn((button("sf-chargen-option", "", &colors), ChargenWindowsPart::Item(p, *i))).id();
                            // The list scrolls: its rows keep the height of their words.
                            commands.entity(row).entry::<Node>().and_modify(|mut node| node.flex_shrink = 0.0);
                            row
                        });
                        for (i, option) in options.iter().enumerate() {
                            let Some(entity) = items.get(&i) else { continue };
                            let on = *picked == Some(i);
                            relabel(&mut commands, entity, option.clone(), if on { colors.better } else { colors.text });
                            commands.entity(entity).insert(classes("sf-chargen-option", &[("picked", on)]));
                        }
                    }
                    (ChargenWindowPart::Stepper { title, options, picked }, Shown::Stepper(stepper)) => {
                        let now = picked.and_then(|p| options.get(p));
                        let words = [title, now.unwrap_or(title)].into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>();
                        let words = if now.is_some() { words.join(": ") } else { title.clone() };
                        set_label(&mut commands, stepper.value, words, colors.text);
                    }
                    (ChargenWindowPart::Lines { text, .. }, Shown::Lines(label)) => set_label(&mut commands, *label, text.clone(), colors.text),
                    (ChargenWindowPart::Links(links), Shown::Links(rows)) => {
                        for (link, (button, value)) in links.iter().zip(rows) {
                            relabel(&mut commands, *button, link.label.clone(), colors.text);
                            set_label(&mut commands, *value, link.value.clone(), colors.text);
                        }
                    }
                    (ChargenWindowPart::Buttons { labels, marked, .. }, Shown::Buttons(buttons)) => {
                        for (i, (label, button)) in labels.iter().zip(buttons).enumerate() {
                            let on = *marked == Some(i);
                            relabel(&mut commands, *button, label.clone(), if on { colors.better } else { colors.text });
                            commands.entity(*button).insert(classes("sf-chargen-choice", &[(role::FRAMED, true), ("picked", on)]));
                        }
                    }
                    _ => {}
                }
            }
            if let Some(detail) = parts.detail {
                set_label(&mut commands, detail, model.detail.clone(), colors.text);
            }
            set_label(&mut commands, parts.notice, model.notice.clone(), colors.worse);
            commands.entity(parts.notice).insert(Node { display: display(!model.notice.is_empty()), flex_shrink: 0.0, ..Node::default() });
            relabel(&mut commands, parts.back, model.back.clone().unwrap_or_default(), colors.text);
            relabel(&mut commands, parts.done, model.done.clone().unwrap_or_default(), colors.text);
            for (button, label) in [(parts.back, &model.back), (parts.done, &model.done)] {
                let shown = label.is_some();
                commands.entity(button).entry::<Node>().and_modify(move |mut node| node.display = display(shown));
            }
            parts.seen = Some(model.clone());
        }
        if !is_target(&stack, root) {
            continue;
        }
        if let Some(target) = screen.focus.and_then(|c| parts.entry(c))
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

/// Run condition: something pressed is still to be sent.
pub(crate) fn asks(screens: Query<&ChargenWindowsScreen>) -> bool {
    screens.iter().any(|s| !s.asked.is_empty())
}

/// Navigation, Back and the fields' typing on the target screen, and what was pressed ([`on_chargen_windows_part`]).
/// Typing goes out first. A letter of this very frame is in its field only at the frame's end (`bevy_text`
/// `apply_text_edits`), so what was pressed with it waits for the next.
pub(crate) fn chargen_windows_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut ChargenWindowsScreen, &ChargenWindowsParts)>,
    fields: Query<Ref<EditableText>>,
    pace: Res<ChargenTurnPace>,
    mut out: MessageWriter<ChargenWindowsEvent>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let backs: Vec<UiActionEvent> = actions.read().filter(|a| a.action == UiAction::Back).cloned().collect();
    for (entity, root, mut screen, parts) in &mut screens {
        // The entities are the window's that was built last: the model may be another one's already.
        let Some(window) = parts.seen.as_ref().map(|seen| seen.window.clone()) else { continue };
        let mut typing = false;
        for (part, shown) in parts.shown.iter().enumerate().filter(|_| window == screen.model.window) {
            let (Shown::Field(field, _), Some(ChargenWindowPart::Text { value, .. })) = (shown, screen.model.parts.get(part)) else { continue };
            let Ok(text) = fields.get(*field) else { continue };
            typing |= !text.pending_edits.is_empty();
            if !text.is_changed() {
                continue;
            }
            let typed = text.value().to_string();
            if typed != *value {
                out.write(ChargenWindowsEvent { screen: entity, window: window.clone(), intent: ChargenWindowsIntent::Text { part, value: typed } });
            }
        }
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            if screen.focus == Some(ChargenWindowsPart::Turn) {
                let by = match nav.direction {
                    CompassOctant::East => pace.page,
                    CompassOctant::West => -pace.page,
                    _ => 0.0,
                };
                let to = screen.turned + by;
                screen.turn(to);
            }
            let intent = screen.navigate(nav.direction);
            screen.asked.extend(intent);
        }
        if backs.iter().any(|b| b.screen == root.0) {
            screen.asked.push(ChargenWindowsIntent::Back);
        }
        if screen.asked.is_empty() {
            continue;
        }
        if typing && !screen.waited {
            screen.waited = true;
            continue;
        }
        screen.waited = false;
        out.write_batch(std::mem::take(&mut screen.asked).into_iter().map(|intent| ChargenWindowsEvent { screen: entity, window: window.clone(), intent }));
    }
}

/// A press on a field → the focus, or the next frame would put it back where it was.
pub(crate) fn on_chargen_windows_press(
    press: On<PointerPress>,
    kinds: Query<&ChargenWindowsPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut ChargenWindowsScreen>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(part) = kinds.get(press.entity).copied() else { return };
    if on_target(press.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(press.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
    {
        screen.press(part);
    }
}

/// An entry activated (confirm, click) → [`ChargenWindowsScreen::activate`]; [`chargen_windows_input`] sends it.
pub(crate) fn on_chargen_windows_part(
    activate: On<Activate>,
    kinds: Query<&ChargenWindowsPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut ChargenWindowsScreen>,
    stack: Res<ScreenStackRes>,
    keys: Option<Res<InputFocusVisible>>,
) {
    let Ok(part) = kinds.get(activate.entity).copied() else { return };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else { return };
    let Ok(mut screen) = screens.get_mut(entity) else { return };
    // The focus shows while keys or a pad are in use, and not after a click.
    let click = keys.is_some_and(|k| !k.0);
    let intent = screen.activate(part, click);
    screen.asked.extend(intent);
}
