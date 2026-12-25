//! The character creation screen (`superfargoth/docs/specs/character-creation.md`): a full screen that asks one question at a
//! time. The line of steps under the question says what was answered; at the left the step's list or field, in the middle the
//! character, at the right the chosen one. The screen knows no rules and no words: the app fills [`ChargenScreenModel`] and answers
//! each [`ChargenScreenEvent`] with a new one.
//!
//! - **Steps**: previous and next tab (`UiAction::TabPrev`, `TabNext`), left and right, or a click on one.
//! - **Options**: up and down move over the options, then "go on" and Confirm (clamped). Coming onto an option picks it. Confirm on
//!   it, or a second click, goes on to the next step ([`ChargenScreen::activate`]).
//! - **Ways**: a step may offer other ways to its pick ([`ChargenTab::ways`]), a button each under its list. Down through the
//!   list leads to them; walking there is no choice, so the pick is again the one the walk set off from
//!   ([`ChargenScreen::navigate`]). What one leads to is the app's: it takes this screen away, shows its own, and puts it back as
//!   it was ([`ChargenScreen::come_back`]).
//! - **Text**: Bevy's own `TextInput`, focused while its step shows; each change goes out. The framework's router leaves
//!   the typing keys to it (`sf_ui_bevy` "Typing"). Activating it (Enter, pad confirm) goes on, on the last step to Confirm.
//!   The app may offer a suggestion button, so a pad alone gets through.
//! - **Rows**: choices, sliders and buttons ([`crate::chargen_rows`]). On a choice or a slider left and right change it; the tab actions
//!   are the steps' there as everywhere.
//! - **Review**: the answers as rows, each opens its step.
//! - **Figure**: a column the app draws the character into ([`ChargenScreenParts::figure`], e.g. `sf_stage_bevy`'s `StageView`);
//!   there only while [`ChargenScreenModel::figure`]. The wheel over it, a drag and the scroll stick turn it ([`ChargenScreen::turned`]).
//! - **Confirm** stands on every step and is live while [`ChargenScreenModel::ready`]. While a step that must be seen
//!   ([`ChargenTab::must_see`]) was never open, it leads there first. Back closes the screen like any stack screen.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use bevy_asset::{AssetId, AssetServer, Assets, Handle, LoadState};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy_math::{CompassOctant, UVec2, Vec2};
use bevy_picking::events::PointerPress;
use bevy_text::{EditableText, Justify, TextColor, TextLayout};
use bevy_time::{Real, Time};
use bevy_ui::prelude::*;
use bevy_ui::widget::NodeImageMode;
use bevy_ui_widgets::{Activate, ScrollArea, ScrollIntoView, TextInput};
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui::turn::LAST;
use sf_ui_bevy::{ScreenStackRes, UiAction, UiActionEvent, UiFocusable, UiNavEvent, UiOwnsFocus, UiScreenRoot};
use sf_ui_css::UiClass;

use crate::chargen_figure::{Turns, on_chargen_drag};
use crate::chargen_rows::{ChargenRow, RowNodes, RowPlace, spawn_row, sync_row};
use crate::chargen_windows::ChargenWindowsParts;
use crate::keyed::KeyedChildren;
use crate::kit::{self, GAP};
use crate::labels::ScreenLabels;
use crate::widgets::{ScreenColors, breaks_words, classes, label, part, part_as, relabel, role, set_disabled, set_label, spawn_framed_button, text_px};
use crate::{is_target, on_target, screen_of};

/// The shares of the width: the list, the figure, the chosen one.
const SHARES: [f32; 3] = [3.0, 4.0, 4.0]; // tunables: const (layout proportion)
/// The most of the window's height the line of steps takes (percent): with long answers in a large text it scrolls.
const STEPS_MOST: f32 = 25.0; // tunables: const (layout proportion)
/// The most of its column's height the note and the buttons take (percent): the list keeps the rest.
const FOOT_MOST: f32 = 50.0; // tunables: const (layout proportion)
/// A picture is drawn at most this many times its own pixels wide: more is a blur.
const PICTURE_MOST: f32 = 2.0; // tunables: const (layout proportion)
/// The longest text a step takes (characters).
const TEXT_MAX: usize = 32; // tunables: const (field capacity)

/// `ui.chargen.stay_s`: how long the focus stands on an option until that is what the player chose, not one passed on the way.
pub const STAY_S: Def<f32> = def!(float "ui.chargen.stay_s" = 1.0)
    .range(0.2, 10.0)
    .unit(Unit::Seconds)
    .help("Walking through a list to another way to choose keeps the option one stood on for this long, not the last one passed")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of this screen.
pub const CHARGEN_TUNABLES: &[&dyn AnyDef] = &[&STAY_S];

/// The live [`STAY_S`]. Without the resource its default.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ChargenStay(pub f32);

impl Default for ChargenStay {
    fn default() -> Self {
        Self(STAY_S.default_value())
    }
}

/// Short lines under a small heading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenFacts {
    pub title: String,
    /// Words, and a value beside them (may be empty).
    pub lines: Vec<(String, String)>,
}

/// One option of a step, worded by the app: what the right side shows while it is chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenOptionView {
    pub name: String,
    pub text: String,
    /// Takes no room while there is none, or while it is not loaded.
    pub picture: Option<Handle<Image>>,
    pub facts: Vec<ChargenFacts>,
}

/// One answer in a review.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenAnswer {
    pub label: String,
    pub value: String,
    /// The step it opens.
    pub tab: usize,
}

/// What a step shows.
#[derive(Clone, Debug, PartialEq)]
pub enum ChargenBody {
    /// Free text. `suggest`: the label of a button that asks the app for a text (`None`: no button).
    Text { value: String, hint: String, suggest: Option<String> },
    /// One of a list.
    Options { options: Vec<ChargenOptionView>, picked: Option<usize> },
    /// What was picked, and what it comes to.
    Review { rows: Vec<ChargenAnswer>, facts: Vec<ChargenFacts> },
    /// Rows to walk, each with its own to change. `page` tells one set of them from another: another one is new, and the focus is on its first.
    Rows { page: usize, rows: Vec<ChargenRow> },
}

/// One step.
#[derive(Clone, Debug, PartialEq)]
pub struct ChargenTab {
    pub title: String,
    /// The screen's title while the step is open.
    pub question: String,
    /// What was picked, in the line of steps; empty: nothing yet.
    pub answer: String,
    /// A required pick is missing (class `missing`).
    pub missing: bool,
    /// Confirm leads here first while the player never opened it: a text one should be asked for, not only given a default.
    pub must_see: bool,
    pub body: ChargenBody,
    /// Other ways to this step's pick than its list: a button each.
    pub ways: Vec<String>,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChargenScreenModel {
    pub tabs: Vec<ChargenTab>,
    /// The app shows a picture of the character in the figure's column.
    pub figure: bool,
    /// Over the buttons: what is missing. Empty: nothing.
    pub note: String,
    /// The button to the next step.
    pub next_label: String,
    pub confirm_label: String,
    /// Nothing required is missing.
    pub ready: bool,
}

/// What the player asked for; the app answers with a new model (or closes the screen).
#[derive(Clone, Debug, PartialEq)]
pub enum ChargenIntent {
    Pick { tab: usize, option: usize },
    Text { tab: usize, value: String },
    /// A text from the app for this tab.
    Suggest { tab: usize },
    /// Into another way to this tab's pick.
    Way { tab: usize, way: usize },
    /// The choice of this row by so many: 1 on, -1 back.
    Step { tab: usize, row: usize, by: i32 },
    /// The slider of this row to here: within its range, on its grid.
    Slide { tab: usize, row: usize, to: f32 },
    /// The button of this row.
    Press { tab: usize, row: usize },
    Confirm,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct ChargenScreenEvent {
    pub screen: Entity,
    pub intent: ChargenIntent,
}

/// An activatable entry.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChargenPart {
    Tab(usize),
    /// An option of the open step.
    Option(usize),
    /// A row of the open review.
    Answer(usize),
    /// A row of the open step's [`ChargenBody::Rows`].
    Row(usize),
    Text,
    Suggest,
    /// Another way to the open step's pick.
    Way(usize),
    /// To the next step; not on the last one.
    Next,
    Confirm,
}

/// On a screen root: the creation screen. The app writes `model` when it changes.
#[derive(Component, Clone, Debug)]
#[require(Node, UiOwnsFocus)]
pub struct ChargenScreen {
    pub model: ChargenScreenModel,
    tab: usize,
    focus: Option<ChargenPart>,
    /// The page of rows the focus was put on.
    page: Option<usize>,
    /// What the last click was on, while nothing else moved: a second one goes on.
    clicked: Option<ChargenPart>,
    /// The walk through the list that goes on: its direction, and the pick it set off from.
    walk: Option<(CompassOctant, Option<usize>)>,
    /// When the last direction came (real time).
    moved_at: Option<Duration>,
    /// The tabs that were open.
    opened: BTreeSet<usize>,
    /// How far the figure is turned (`sf_ui::turn`).
    turned: f32,
}

impl Default for ChargenScreen {
    fn default() -> Self {
        // The middle of the places is the front.
        Self { model: ChargenScreenModel::default(), tab: 0, focus: None, page: None, clicked: None, walk: None, moved_at: None, opened: BTreeSet::new(), turned: LAST / 2.0 }
    }
}

impl ChargenScreen {
    /// The first tab, focus on its pick.
    #[must_use]
    pub fn new(model: ChargenScreenModel) -> Self {
        let mut screen = Self { model, ..Self::default() };
        screen.open_tab(0);
        screen
    }

    /// The screen as it was, back from the way the player left it by, with the app's new model. `taken`: that way led to a pick, and the
    /// focus is on what leads on; else on the button of that way.
    pub fn come_back(&mut self, model: ChargenScreenModel, taken: bool) {
        self.model = model;
        self.clicked = None;
        self.walk = None;
        let order = self.order();
        if taken && let Some(on) = order.iter().find(|p| matches!(p, ChargenPart::Next | ChargenPart::Confirm)) {
            self.focus = Some(*on);
            self.page = self.page();
        }
    }

    #[must_use]
    pub fn tab(&self) -> usize {
        self.tab
    }

    #[must_use]
    pub fn focus(&self) -> Option<ChargenPart> {
        self.focus
    }

    /// How far the figure is turned (`sf_ui::turn`), while there is one.
    #[must_use]
    pub fn turned(&self) -> Option<f32> {
        self.model.figure.then_some(self.turned)
    }

    /// Turns the figure to this place; past an end it goes round.
    pub fn turn(&mut self, to: f32) {
        self.turned = to.rem_euclid(LAST);
    }

    /// Whether another step follows the open one.
    #[must_use]
    pub fn has_next(&self) -> bool {
        self.tab + 1 < self.model.tabs.len()
    }

    pub(crate) fn body(&self) -> Option<&ChargenBody> {
        self.model.tabs.get(self.tab).map(|t| &t.body)
    }

    /// The open step's pick, if it is in its list.
    fn picked(&self) -> Option<usize> {
        match self.body() {
            Some(ChargenBody::Options { picked, options }) => picked.filter(|i| *i < options.len()),
            _ => None,
        }
    }

    /// The open step's entries, its other ways, "go on" while a step follows, then Confirm.
    fn order(&self) -> Vec<ChargenPart> {
        let mut order = match self.body() {
            Some(ChargenBody::Text { suggest, .. }) => {
                let mut o = vec![ChargenPart::Text];
                o.extend(suggest.as_ref().map(|_| ChargenPart::Suggest));
                o
            }
            Some(ChargenBody::Options { options, .. }) => (0..options.len()).map(ChargenPart::Option).collect(),
            Some(ChargenBody::Review { rows, .. }) => (0..rows.len()).map(ChargenPart::Answer).collect(),
            Some(ChargenBody::Rows { rows, .. }) => (0..rows.len()).map(ChargenPart::Row).collect(),
            None => Vec::new(),
        };
        order.extend((0..self.model.tabs.get(self.tab).map_or(0, |t| t.ways.len())).map(ChargenPart::Way));
        order.extend(self.has_next().then_some(ChargenPart::Next));
        order.push(ChargenPart::Confirm);
        order
    }

    /// Opens step `tab` (clamped), focus on its pick or its first entry, never on another way; in a review on what leads on.
    pub fn open_tab(&mut self, tab: usize) {
        self.tab = tab.min(self.model.tabs.len().saturating_sub(1));
        self.opened.insert(self.tab);
        self.clicked = None;
        self.walk = None;
        let first = self.order().into_iter().find(|p| !matches!(p, ChargenPart::Way(_) | ChargenPart::Answer(_)));
        self.focus = self.picked().map(ChargenPart::Option).or(first);
        self.page = self.page();
    }

    /// The mouse is on this row now.
    pub(crate) fn focus_row(&mut self, row: usize) {
        self.focus = Some(ChargenPart::Row(row));
        self.clicked = None;
        self.walk = None;
    }

    /// A direction comes at `now`: after `stay` without one the player had chosen what they stood on.
    fn clock(&mut self, now: Duration, stay: f32) {
        if self.moved_at.replace(now).is_some_and(|before| now.saturating_sub(before).as_secs_f32() >= stay) {
            self.walk = None;
        }
    }

    /// One navigation step: up and down over the entries, left and right over the steps (both clamped), but on a row that has
    /// something to change left and right change it. Coming onto an option picks it.
    /// From the list onto another way the pick is again the one this walk set off from: a walk begins on the pick the step opened with,
    /// where the player turned round, came into the list, or had stood for [`STAY_S`].
    pub fn navigate(&mut self, direction: CompassOctant) -> Option<ChargenIntent> {
        let order = self.order();
        let at = self.focus.and_then(|c| order.iter().position(|o| *o == c));
        self.clicked = None;
        let to = match direction {
            CompassOctant::South => at.map_or(0, |i| (i + 1).min(order.len() - 1)),
            CompassOctant::North => at.map_or(0, |i| i.saturating_sub(1)),
            CompassOctant::East | CompassOctant::West => {
                let on = direction == CompassOctant::East;
                if let Some(row) = self.changing_row() {
                    return self.change_row(row, if on { 1 } else { -1 });
                }
                self.step_tab(on);
                return None;
            }
            _ => return None,
        };
        // Into the list from below: to the pick, or the way up would change it.
        let from_list = matches!(self.focus, Some(ChargenPart::Option(_)));
        if !from_list || self.walk.is_none_or(|(way, _)| way != direction) {
            self.walk = from_list.then(|| (direction, self.picked()));
        }
        let to = match order[to] {
            ChargenPart::Option(_) if !from_list => self.picked().map_or(order[to], ChargenPart::Option),
            to => to,
        };
        let moved = self.focus != Some(to);
        self.focus = Some(to);
        match to {
            ChargenPart::Option(option) if moved => self.pick(option),
            ChargenPart::Way(_) => self.walk.take().and_then(|(_, chosen)| self.pick(chosen?)),
            _ => None,
        }
    }

    /// `option` is the open step's pick from now on: the app's answer comes a frame later, and the next step may be in this one.
    fn pick(&mut self, option: usize) -> Option<ChargenIntent> {
        let tab = self.tab;
        let Some(ChargenBody::Options { picked, .. }) = self.model.tabs.get_mut(tab).map(|t| &mut t.body) else { return None };
        (picked.replace(option) != Some(option)).then_some(ChargenIntent::Pick { tab, option })
    }

    /// The next or previous step; at either end nothing moves.
    pub fn step_tab(&mut self, next: bool) {
        let to = if next { self.tab + 1 } else { self.tab.wrapping_sub(1) };
        if to < self.model.tabs.len() {
            self.open_tab(to);
        }
    }

    /// To the next step; on the last one to Confirm.
    fn go_on(&mut self) {
        if self.has_next() {
            self.step_tab(true);
        } else {
            self.focus = Some(ChargenPart::Confirm);
        }
    }

    /// Activating an entry (module docs), by a key or a pad, or by a `click`.
    pub fn activate(&mut self, part: ChargenPart, click: bool) -> Option<ChargenIntent> {
        let tab = self.tab;
        self.walk = None;
        let again = std::mem::replace(&mut self.clicked, click.then_some(part)) == Some(part);
        match part {
            ChargenPart::Tab(i) => {
                self.open_tab(i);
                None
            }
            ChargenPart::Answer(i) => {
                if let Some(ChargenBody::Review { rows, .. }) = self.body()
                    && let Some(to) = rows.get(i).map(|r| r.tab)
                {
                    self.open_tab(to);
                }
                None
            }
            // A letter of this same frame is in the field only at the frame's end: never a Confirm from here.
            ChargenPart::Text if click => {
                self.focus = Some(part);
                None
            }
            ChargenPart::Text | ChargenPart::Next => {
                self.go_on();
                None
            }
            ChargenPart::Option(option) => {
                self.focus = Some(part);
                let intent = self.pick(option);
                if !click || again {
                    self.go_on();
                }
                intent
            }
            ChargenPart::Row(row) => {
                self.focus = Some(part);
                self.press_row(row)
            }
            ChargenPart::Suggest => {
                self.focus = Some(part);
                Some(ChargenIntent::Suggest { tab })
            }
            ChargenPart::Way(way) => {
                self.focus = Some(part);
                Some(ChargenIntent::Way { tab, way })
            }
            ChargenPart::Confirm => {
                self.focus = Some(part);
                if !self.model.ready {
                    return None;
                }
                if let Some(unseen) = (0..self.model.tabs.len()).find(|i| self.model.tabs[*i].must_see && !self.opened.contains(i)) {
                    self.open_tab(unseen);
                    return None;
                }
                Some(ChargenIntent::Confirm)
            }
        }
    }

    /// The right side: the focused option (else the pick), the typed text with its hint, the review's facts, the focused row.
    #[must_use]
    pub fn chosen(&self) -> ChargenOptionView {
        match self.body() {
            Some(ChargenBody::Options { options, .. }) => {
                let focused = match self.focus {
                    Some(ChargenPart::Option(i)) => Some(i),
                    _ => self.picked(),
                };
                focused.and_then(|i| options.get(i)).cloned().unwrap_or_default()
            }
            Some(ChargenBody::Text { value, hint, .. }) => ChargenOptionView { name: value.clone(), text: hint.clone(), ..ChargenOptionView::default() },
            Some(ChargenBody::Review { facts, .. }) => ChargenOptionView { facts: facts.clone(), ..ChargenOptionView::default() },
            Some(ChargenBody::Rows { rows, .. }) => {
                let focused = if let Some(ChargenPart::Row(i)) = self.focus { rows.get(i) } else { None };
                focused.map(|r| ChargenOptionView { name: r.label.clone(), text: r.value.clone(), ..ChargenOptionView::default() }).unwrap_or_default()
            }
            None => ChargenOptionView::default(),
        }
    }
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct ChargenScreenParts {
    question: Entity,
    tabs: KeyedChildren<ChargenPart>,
    /// The open step's entries; the key carries the step, and a row's page and kind, so another step's or page's are new entities.
    entries: KeyedChildren<(usize, ChargenPart, Option<RowPlace>)>,
    /// What is in the rows among them.
    rows: BTreeMap<usize, RowNodes>,
    /// The open step's other ways, keyed as the entries.
    ways: KeyedChildren<(usize, ChargenPart)>,
    figure: Entity,
    chosen: Chosen,
    note: Entity,
    next: Entity,
    confirm: Entity,
    seen: Option<(ChargenScreenModel, usize)>,
    seen_chosen: Option<ChargenOptionView>,
    /// The pixels of the pictures seen so far: one for the graphics card alone may give up what it is once it was drawn.
    pixels: BTreeMap<AssetId<Image>, UVec2>,
}

/// The column of the chosen one.
#[derive(Clone, Copy, Debug)]
struct Chosen {
    /// Scrolls.
    column: Entity,
    name: Entity,
    picture: Entity,
    text: Entity,
    facts: Entity,
}

impl ChargenScreenParts {
    /// The figure's column: an empty node for the app's picture of the character.
    #[must_use]
    pub fn figure(&self) -> Entity {
        self.figure
    }

    /// The node of the chosen one's picture; `display: none` without one.
    #[must_use]
    pub fn picture(&self) -> Entity {
        self.chosen.picture
    }

    /// The entity of an entry of the open step `tab`, a step's name, "go on" or Confirm.
    #[must_use]
    pub fn entry(&self, tab: usize, part: ChargenPart) -> Option<Entity> {
        match part {
            ChargenPart::Confirm => Some(self.confirm),
            ChargenPart::Next => Some(self.next),
            ChargenPart::Tab(_) => self.tabs.get(&part),
            ChargenPart::Way(_) => self.ways.get(&(tab, part)),
            _ => self.entries.iter().find(|((t, p, _), _)| (*t, *p) == (tab, part)).map(|(_, e)| e),
        }
    }
}

/// The figure's column, no room taken while there is none.
fn figure_column(shown: bool) -> Node {
    let display = if shown { Display::Flex } else { Display::None };
    Node { flex_grow: SHARES[1], flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), display, ..Node::default() }
}

/// A thing in a column that scrolls: it keeps its height.
fn whole() -> Node {
    Node { flex_shrink: 0.0, ..Node::default() }
}

/// The node of a picture of `pixels` on a node drawn at `scale` (the window's pixels for one of the interface): the column's width, never
/// more than [`PICTURE_MOST`] times its own pixels, in its own shape. `None`: no room taken.
fn picture_node(pixels: Option<UVec2>, scale: f32) -> Node {
    let Some(size) = pixels.map(UVec2::as_vec2).filter(|s| s.min_element() > 0.0) else {
        return Node { display: Display::None, ..whole() };
    };
    Node { width: Val::Percent(100.0), max_width: Val::Px(size.x * PICTURE_MOST / scale), aspect_ratio: Some(size.x / size.y), ..whole() }
}

pub(crate) fn spawn_chargen_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<ChargenScreen>>) {
    for root in &roots {
        // One of its ways stood here ([`ChargenTab::ways`]).
        commands.entity(root).despawn_related::<Children>().remove::<ChargenWindowsParts>();
        let screen = kit::full_screen(&mut commands, root, "sf-chargen", "", &colors);
        let tabs = kit::tabs(&mut commands, screen.head, "sf-chargen-tabs");
        commands.entity(tabs).entry::<Node>().and_modify(|mut node| {
            node.width = Val::Percent(100.0);
            node.margin.top = text_px(GAP[1]);
            node.max_height = Val::Vh(STEPS_MOST);
            node.overflow = Overflow::scroll_y();
        });
        commands.entity(tabs).insert(ScrollArea);
        // `flex_basis` 0: each column takes its share of the window, never its content's width.
        let style = Node {
            flex_direction: FlexDirection::Column,
            flex_grow: SHARES[0],
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(0.0),
            row_gap: text_px(GAP[2]),
            ..Node::default()
        };
        let left = commands.spawn((part("sf-chargen-list"), style, ChildOf(screen.body))).id();
        let entries = kit::list(&mut commands, left, "sf-chargen-entries", 1.0);
        commands.entity(entries).insert(Entries);
        let style = Node { flex_direction: FlexDirection::Column, row_gap: text_px(GAP[1]), max_height: Val::Percent(FOOT_MOST), overflow: Overflow::scroll_y(), ..whole() };
        let foot = commands.spawn((part("sf-chargen-foot"), style, ScrollArea, ChildOf(left))).id();
        let style = Node { flex_wrap: FlexWrap::Wrap, column_gap: text_px(GAP[1]), row_gap: text_px(GAP[1]), display: Display::None, ..whole() };
        let ways = commands.spawn((part("sf-chargen-ways"), style, ChildOf(foot))).id();
        let note = commands.spawn((kit::small_text("sf-chargen-note", "", &colors), ChildOf(foot))).id();
        let style = Node { flex_wrap: FlexWrap::Wrap, column_gap: text_px(GAP[1]), row_gap: text_px(GAP[1]), ..whole() };
        let buttons = commands.spawn((part("sf-chargen-buttons"), style, ChildOf(foot))).id();
        let button = |commands: &mut Commands, name, entry: ChargenPart| {
            let (button, _) = spawn_framed_button(commands, Some(buttons), name, "", &colors);
            commands.entity(button).insert(entry).entry::<Node>().and_modify(|mut node| node.max_width = Val::Percent(100.0));
            button
        };
        let next = button(&mut commands, "sf-chargen-next", ChargenPart::Next);
        let confirm = button(&mut commands, "sf-chargen-confirm", ChargenPart::Confirm);
        let figure = commands.spawn((part("sf-chargen-figure"), Turns, figure_column(false), ChildOf(screen.body))).observe(on_chargen_drag).id();
        let column = kit::list(&mut commands, screen.body, "sf-chargen-detail", SHARES[2]);
        commands.entity(column).entry::<Node>().and_modify(|mut node| node.row_gap = text_px(GAP[2]));
        let name = commands.spawn((kit::title_text("sf-chargen-name", "", &colors), ChildOf(column))).insert(whole()).id();
        let image = ImageNode { image_mode: NodeImageMode::Stretch, ..ImageNode::default() };
        let picture = commands.spawn((part("sf-chargen-picture"), image, picture_node(None, 1.0), ChildOf(column))).id();
        let style = Node { flex_shrink: 0.0, ..kit::reading_width() };
        let text = commands.spawn((label("sf-chargen-text", "", &colors), ChildOf(column))).insert((style, breaks_words())).id();
        let style = Node { flex_wrap: FlexWrap::Wrap, column_gap: text_px(GAP[3]), row_gap: text_px(GAP[2]), ..whole() };
        let facts = commands.spawn((part("sf-chargen-facts"), style, ChildOf(column))).id();
        commands.entity(root).insert(ChargenScreenParts {
            question: screen.title,
            tabs: KeyedChildren::new(tabs),
            entries: KeyedChildren::new(entries),
            rows: BTreeMap::new(),
            ways: KeyedChildren::new(ways),
            figure,
            chosen: Chosen { column, name, picture, text, facts },
            note,
            next,
            confirm,
            seen: None,
            seen_chosen: None,
            pixels: BTreeMap::new(),
        });
    }
}

/// The text field: Bevy's, one line, holding `value`.
fn text_field(commands: &mut Commands, value: &str, colors: &ScreenColors) -> Entity {
    let mut text = EditableText::new(value);
    text.max_characters = Some(TEXT_MAX);
    commands
        .spawn((
            part_as("sf-chargen-input", role::BOX),
            Node { padding: UiRect::all(text_px(GAP[1])), border: UiRect::all(Val::Px(1.0)), margin: UiRect::bottom(text_px(GAP[1])), ..whole() },
            BorderColor::all(colors.muted),
            TextInput,
            text,
            TextLayout::no_wrap(),
            colors.font(1.0),
            TextColor(colors.text),
            UiFocusable,
            ChargenPart::Text,
        ))
        .observe(on_field_press)
        .id()
}

/// A press on the field → the focus, or the next frame would put it back where it was.
fn on_field_press(press: On<PointerPress>, parents: Query<&ChildOf>, roots: Query<&UiScreenRoot>, stack: Res<ScreenStackRes>, mut screens: Query<&mut ChargenScreen>) {
    if on_target(press.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(press.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
    {
        screen.focus = Some(ChargenPart::Text);
    }
}

/// A step's name with, small under it, its answer.
fn spawn_step(commands: &mut Commands, parent: Entity, colors: &ScreenColors) -> Entity {
    let tab = kit::tab(commands, parent, "sf-chargen-tab", "", false, colors);
    commands.entity(tab).entry::<Node>().and_modify(|mut node| {
        node.flex_direction = FlexDirection::Column;
        node.align_items = AlignItems::Start;
        node.max_width = Val::Percent(100.0);
    });
    commands.spawn((kit::small_text("sf-chargen-answer", "", colors), bevy_picking::Pickable::IGNORE, ChildOf(tab)));
    tab
}

/// The text of `entity`'s second child (a step's answer, a row's value), in place.
fn set_second(commands: &mut Commands, entity: Entity, text: String) {
    commands.queue(move |world: &mut World| {
        let Some(child) = world.get::<Children>(entity).and_then(|c| c.get(1).copied()) else { return };
        if world.get::<Text>(child).is_some_and(|t| t.0 != text) {
            world.entity_mut(child).insert(Text::new(text));
        }
    });
}

/// A half of its row, however long its words are.
pub(crate) fn half(mut node: Mut<Node>) {
    node.flex_grow = 1.0;
    node.flex_shrink = 1.0;
    node.flex_basis = Val::Px(0.0);
    node.min_width = Val::Px(0.0);
}

/// A row of a list or a review (`answer`: with something at its right).
pub(crate) fn entry_row(commands: &mut Commands, list: Entity, name: &'static str, answer: bool, colors: &ScreenColors) -> kit::Row {
    let row = kit::row(commands, list, name, "", "", colors);
    // Shares of the row, not the words' own width: `kit::row`'s least width of nothing stood them letter under letter. An
    // answer may be as long as a name gets, so both sides give way.
    commands.entity(row.label).entry::<Node>().and_modify(half);
    if answer {
        commands.entity(row.value).insert(breaks_words().with_justify(Justify::Right)).entry::<Node>().and_modify(half);
    }
    row
}

/// The classes of `entity`, written only when they differ: a theme looks at each write.
pub(crate) fn set_classes(commands: &mut Commands, entity: Entity, class: UiClass) {
    commands.queue(move |world: &mut World| {
        if world.get::<UiClass>(entity).is_some_and(|c| *c != class) {
            world.entity_mut(entity).insert(class);
        }
    });
}

/// The groups of short lines, beside each other while there is room.
fn spawn_facts(commands: &mut Commands, parent: Entity, facts: &[ChargenFacts], colors: &ScreenColors) {
    for group in facts {
        let node = Node { flex_direction: FlexDirection::Column, row_gap: text_px(GAP[0]), max_width: Val::Percent(100.0), ..Node::default() };
        let holder = commands.spawn((part("sf-chargen-fact"), node, ChildOf(parent))).id();
        if !group.title.is_empty() {
            commands.spawn((kit::small_text("sf-chargen-fact-title", group.title.clone(), colors), ChildOf(holder)));
        }
        for (words, value) in &group.lines {
            let node = Node { justify_content: JustifyContent::SpaceBetween, column_gap: text_px(GAP[2]), ..Node::default() };
            let line = commands.spawn((node, ChildOf(holder))).id();
            commands.spawn((label("sf-chargen-fact-words", words.clone(), colors), ChildOf(line))).insert(breaks_words());
            if !value.is_empty() {
                commands.spawn((label("sf-row-value", value.clone(), colors), ChildOf(line))).insert(whole());
            }
        }
    }
}

/// Model, step and focus → texts, entries, classes and focus. Writes only what changed.
#[allow(clippy::too_many_lines, clippy::too_many_arguments, reason = "one pass over the parts")]
pub(crate) fn sync_chargen_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    (colors, labels): (Res<ScreenColors>, Res<ScreenLabels>),
    mut screens: Query<(&UiScreenRoot, &mut ChargenScreen, &mut ChargenScreenParts)>,
    mut fields: Query<&mut EditableText>,
    mut focus: ResMut<InputFocus>,
    (images, server): (Option<Res<Assets<Image>>>, Option<Res<AssetServer>>),
    (laid, mut scrolls): (Query<&ComputedNode>, Query<&mut ScrollPosition>),
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let open = screen.tab.min(screen.model.tabs.len().saturating_sub(1));
        let order = screen.order();
        if !screen.focus.is_some_and(|c| order.contains(&c)) || screen.page != screen.page() {
            screen.open_tab(open);
        }
        if parts.seen.as_ref().is_none_or(|(m, t)| *m != screen.model || *t != open) {
            let model = screen.model.clone();
            if parts.seen.as_ref().is_none_or(|(m, _)| m.figure != model.figure) {
                commands.entity(parts.figure).insert(figure_column(model.figure));
            }
            let question = model.tabs.get(open).map(|t| t.question.clone()).unwrap_or_default();
            set_label(&mut commands, parts.question, question, colors.text);
            set_label(&mut commands, parts.note, model.note.clone(), colors.muted);
            commands.entity(parts.note).entry::<Node>().and_modify({
                let shown = !model.note.is_empty();
                move |mut node| crate::widgets::show(&mut node, shown)
            });
            let tabs: Vec<_> = (0..model.tabs.len()).map(ChargenPart::Tab).collect();
            let line = parts.tabs.parent();
            parts.tabs.sync(&mut commands, tabs, |commands, part| {
                let tab = spawn_step(commands, line, &colors);
                commands.entity(tab).insert(*part);
                tab
            });
            for (i, tab) in model.tabs.iter().enumerate() {
                let Some(entity) = parts.tabs.get(&ChargenPart::Tab(i)) else { continue };
                relabel(&mut commands, entity, tab.title.clone(), colors.text);
                set_second(&mut commands, entity, tab.answer.clone());
                set_classes(&mut commands, entity, classes("sf-chargen-tab", &[(role::TAB, true), ("selected", i == open), ("missing", tab.missing)]));
            }
            let body = model.tabs.get(open).map(|t| &t.body);
            let keys: Vec<_> = order.iter().filter(|p| !matches!(p, ChargenPart::Way(_) | ChargenPart::Next | ChargenPart::Confirm)).map(|p| (open, *p, screen.place(*p))).collect();
            let list = parts.entries.parent();
            let made = &mut parts.rows;
            parts.entries.sync(&mut commands, keys, |commands, (_, part, _)| match (part, body) {
                (ChargenPart::Row(i), Some(ChargenBody::Rows { rows, .. })) => {
                    let nodes = spawn_row(commands, list, *i, rows[*i].kind, &labels, &colors);
                    made.insert(*i, nodes);
                    nodes.button
                }
                (ChargenPart::Text, Some(ChargenBody::Text { value, .. })) => text_field(commands, value, &colors),
                (ChargenPart::Suggest, _) => {
                    let (button, _) = spawn_framed_button(commands, None, "sf-chargen-suggest", "", &colors);
                    commands.entity(button).insert(*part).entry::<Node>().and_modify(|mut node| {
                        node.align_self = AlignSelf::Start;
                        node.max_width = Val::Percent(100.0);
                    });
                    button
                }
                _ => {
                    let name = if matches!(part, ChargenPart::Answer(_)) { "sf-chargen-link" } else { "sf-chargen-option" };
                    let row = entry_row(commands, list, name, matches!(part, ChargenPart::Answer(_)), &colors);
                    commands.entity(row.button).insert(*part);
                    row.button
                }
            });
            match body {
                Some(ChargenBody::Text { value, suggest, .. }) => {
                    if let Some(label) = suggest
                        && let Some(entity) = parts.entry(open, ChargenPart::Suggest)
                    {
                        relabel(&mut commands, entity, label.clone(), colors.text);
                    }
                    // The app's text (a suggestion) → the field; the field's own typing came back equal.
                    if let Some(mut field) = parts.entry(open, ChargenPart::Text).and_then(|e| fields.get_mut(e).ok())
                        && field.value().to_string() != *value
                    {
                        field.editor_mut().set_text(value);
                    }
                }
                Some(ChargenBody::Options { options, picked }) => {
                    for (i, option) in options.iter().enumerate() {
                        let Some(entity) = parts.entry(open, ChargenPart::Option(i)) else { continue };
                        relabel(&mut commands, entity, option.name.clone(), colors.text);
                        set_classes(&mut commands, entity, classes("sf-chargen-option", &[(role::ROW, true), ("selected", *picked == Some(i))]));
                    }
                }
                Some(ChargenBody::Review { rows, .. }) => {
                    for (i, row) in rows.iter().enumerate() {
                        let Some(entity) = parts.entry(open, ChargenPart::Answer(i)) else { continue };
                        relabel(&mut commands, entity, row.label.clone(), colors.text);
                        set_second(&mut commands, entity, row.value.clone());
                    }
                }
                Some(ChargenBody::Rows { rows, .. }) => {
                    for (i, row) in rows.iter().enumerate() {
                        if let Some(nodes) = parts.rows.get(&i) {
                            sync_row(&mut commands, *nodes, row, &colors);
                        }
                    }
                }
                None => {}
            }
            let ways = model.tabs.get(open).map(|t| t.ways.as_slice()).unwrap_or_default();
            let holder = parts.ways.parent();
            let any = !ways.is_empty();
            commands.entity(holder).entry::<Node>().and_modify(move |mut node| crate::widgets::show(&mut node, any));
            let keys: Vec<_> = (0..ways.len()).map(|i| (open, ChargenPart::Way(i))).collect();
            parts.ways.sync(&mut commands, keys, |commands, (_, part)| {
                let (button, _) = spawn_framed_button(commands, None, "sf-chargen-way", "", &colors);
                commands.entity(button).insert(*part).entry::<Node>().and_modify(|mut node| node.max_width = Val::Percent(100.0));
                button
            });
            for (i, words) in ways.iter().enumerate() {
                if let Some(entity) = parts.ways.get(&(open, ChargenPart::Way(i))) {
                    relabel(&mut commands, entity, words.clone(), colors.text);
                }
            }
            relabel(&mut commands, parts.next, model.next_label.clone(), colors.text);
            let shown = order.contains(&ChargenPart::Next);
            commands.entity(parts.next).entry::<Node>().and_modify(move |mut node| crate::widgets::show(&mut node, shown));
            relabel(&mut commands, parts.confirm, model.confirm_label.clone(), if model.ready { colors.text } else { colors.muted });
            set_disabled(&mut commands, parts.confirm, !model.ready);
            parts.seen = Some((model, open));
        }
        let chosen = screen.chosen();
        let image = chosen.picture.as_ref().map(Handle::id);
        if let Some(id) = image
            && !parts.pixels.contains_key(&id)
        {
            if let Some(size) = images.as_ref().and_then(|i| i.get(id)).map(Image::size) {
                parts.pixels.insert(id, size);
                // Now it takes room.
                parts.seen_chosen = None;
            } else if server.as_ref().is_some_and(|s| matches!(s.load_state(id), LoadState::Loading)) {
                // Nothing else wakes this system when it is there (`open.rs`). A failed one lets it sleep.
                screen.set_changed();
            }
        }
        if parts.seen_chosen.as_ref() != Some(&chosen) {
            let c = parts.chosen;
            set_label(&mut commands, c.name, chosen.name.clone(), colors.text);
            set_label(&mut commands, c.text, chosen.text.clone(), colors.text);
            for (entity, shown) in [(c.name, !chosen.name.is_empty()), (c.text, !chosen.text.is_empty())] {
                commands.entity(entity).entry::<Node>().and_modify(move |mut node| crate::widgets::show(&mut node, shown));
            }
            let scale = laid.get(c.column).map_or(1.0, ComputedNode::inverse_scale_factor).recip();
            let pixels = image.and_then(|id| parts.pixels.get(&id).copied());
            commands.entity(c.picture).insert(picture_node(pixels, scale));
            if let Some(picture) = &chosen.picture {
                commands.entity(c.picture).insert(ImageNode { image: picture.clone(), image_mode: NodeImageMode::Stretch, ..ImageNode::default() });
            }
            if parts.seen_chosen.as_ref().is_none_or(|s| s.facts != chosen.facts) {
                commands.entity(c.facts).despawn_related::<Children>();
                spawn_facts(&mut commands, c.facts, &chosen.facts, &colors);
            }
            // Another one is read from its top.
            if let Ok(mut scroll) = scrolls.get_mut(c.column)
                && scroll.0 != Vec2::ZERO
            {
                scroll.0 = Vec2::ZERO;
            }
            parts.seen_chosen = Some(chosen);
        }
        if !is_target(&stack, root) {
            continue;
        }
        if let Some(target) = screen.focus.and_then(|c| parts.entry(open, c))
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

/// On the list of a step's entries.
#[derive(Component)]
pub(crate) struct Entries;

/// Run condition of [`keep_pick_whole`]: the list was laid out anew.
pub(crate) fn entries_laid_out(lists: Query<(), (With<Entries>, Changed<ComputedNode>)>) -> bool {
    !lists.is_empty()
}

/// The list or what it holds has another height (what stands under it came or grew, the text got larger) → the pick is in sight whole.
/// `scroll_to_focus` looks once for each entry the focus comes to, and not at a pick the focus is not on.
pub(crate) fn keep_pick_whole(
    mut commands: Commands,
    screens: Query<(&ChargenScreen, &ChargenScreenParts)>,
    laid: Query<&ComputedNode>,
    mut seen: Local<Option<(Entity, f32, f32)>>,
) {
    for (screen, parts) in &screens {
        let list = parts.entries.parent();
        let pick = screen.picked().and_then(|o| parts.entry(screen.tab, ChargenPart::Option(o)));
        let (Ok(node), Some(pick)) = (laid.get(list), pick) else { continue };
        let now = Some((list, node.size().y, node.content_size().y));
        // Not laid out yet: the list changes once more when it is.
        if *seen != now && laid.get(pick).is_ok_and(|n| n.size().y > 0.0) {
            commands.trigger(ScrollIntoView { entity: pick });
            *seen = now;
        }
    }
}

/// Navigation, the tab actions and the field's typing on the target screen.
pub(crate) fn chargen_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut ChargenScreen, &ChargenScreenParts)>,
    fields: Query<&EditableText, Changed<EditableText>>,
    (time, stay): (Res<Time<Real>>, Option<Res<ChargenStay>>),
    mut out: MessageWriter<ChargenScreenEvent>,
) {
    let stay = stay.map(|s| *s).unwrap_or_default().0;
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    for (entity, root, mut screen, parts) in &mut screens {
        let tab = screen.tab;
        if let Some(ChargenBody::Text { value, .. }) = screen.body()
            && let Some(field) = parts.entry(tab, ChargenPart::Text).and_then(|e| fields.get(e).ok())
        {
            let typed = field.value().to_string();
            if typed != *value {
                out.write(ChargenScreenEvent { screen: entity, intent: ChargenIntent::Text { tab, value: typed } });
            }
        }
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            screen.clock(time.elapsed(), stay);
            if let Some(intent) = screen.navigate(nav.direction) {
                out.write(ChargenScreenEvent { screen: entity, intent });
            }
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            match action.action {
                UiAction::TabNext => screen.step_tab(true),
                UiAction::TabPrev => screen.step_tab(false),
                _ => {}
            }
        }
    }
}

/// An entry activated (confirm, click) → [`ChargenScreen::activate`].
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn on_chargen_screen_part(
    activate: On<Activate>,
    kinds: Query<&ChargenPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut ChargenScreen>,
    stack: Res<ScreenStackRes>,
    keys: Option<Res<InputFocusVisible>>,
    mut out: MessageWriter<ChargenScreenEvent>,
) {
    let Ok(part) = kinds.get(activate.entity).copied() else { return };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else { return };
    let Ok(mut screen) = screens.get_mut(entity) else { return };
    // The focus shows while keys or a pad are in use, and not after a click.
    let click = keys.is_some_and(|k| !k.0);
    if let Some(intent) = screen.activate(part, click) {
        out.write(ChargenScreenEvent { screen: entity, intent });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(n: usize, picked: Option<usize>) -> ChargenBody {
        let options = (0..n).map(|i| ChargenOptionView { name: format!("o{i}"), text: format!("text {i}"), ..ChargenOptionView::default() }).collect();
        ChargenBody::Options { options, picked }
    }

    fn screen(ready: bool) -> ChargenScreen {
        let tab = |body| ChargenTab { title: String::new(), question: String::new(), answer: String::new(), missing: false, must_see: false, body, ways: Vec::new() };
        let text = ChargenBody::Text { value: "Ash".into(), hint: "hint".into(), suggest: Some("another".into()) };
        let rows = [2, 1].map(|tab| ChargenAnswer { tab, ..ChargenAnswer::default() }).into();
        let facts = vec![ChargenFacts { title: "all".into(), lines: Vec::new() }];
        let tabs = vec![tab(text), tab(options(3, Some(1))), tab(options(2, None)), tab(ChargenBody::Review { rows, facts })];
        ChargenScreen::new(ChargenScreenModel { tabs, ready, ..ChargenScreenModel::default() })
    }

    fn at(s: &ChargenScreen) -> (usize, Option<ChargenPart>) {
        (s.tab(), s.focus())
    }

    #[test]
    fn chargen_screen_steps_open_on_the_pick_and_clamp() {
        let mut s = screen(true);
        assert_eq!(at(&s), (0, Some(ChargenPart::Text)));
        assert_eq!((s.chosen().name.as_str(), s.chosen().text.as_str()), ("Ash", "hint"));
        s.navigate(CompassOctant::West);
        assert_eq!(s.tab(), 0, "clamped");
        assert_eq!(s.activate(ChargenPart::Text, false), None, "Enter in the field: the next step");
        assert_eq!(at(&s), (1, Some(ChargenPart::Option(1))));
        s.navigate(CompassOctant::East);
        assert_eq!(at(&s), (2, Some(ChargenPart::Option(0))), "no pick: the first");
        s.navigate(CompassOctant::East);
        s.navigate(CompassOctant::East);
        assert_eq!(at(&s), (3, Some(ChargenPart::Confirm)), "a review opens on what leads on");
        assert_eq!(s.chosen().facts[0].title, "all");
        s.activate(ChargenPart::Tab(1), true);
        assert_eq!(s.tab(), 1);
    }

    #[test]
    fn chargen_moving_picks_and_the_way_up_into_the_list_does_not() {
        let mut s = screen(true);
        s.open_tab(1);
        assert_eq!(s.navigate(CompassOctant::North), Some(ChargenIntent::Pick { tab: 1, option: 0 }));
        assert_eq!(s.chosen().text, "text 0", "at once, not with the app's answer");
        assert_eq!(s.navigate(CompassOctant::North), None, "clamped: nothing new");
        assert_eq!(s.navigate(CompassOctant::South), Some(ChargenIntent::Pick { tab: 1, option: 1 }), "back, though the app has not answered");
        s.navigate(CompassOctant::South);
        assert_eq!((s.navigate(CompassOctant::South), s.focus()), (None, Some(ChargenPart::Next)));
        assert_eq!(s.chosen().text, "text 2", "off the list: the pick");
        s.activate(ChargenPart::Option(0), true);
        s.focus = Some(ChargenPart::Next);
        assert_eq!((s.navigate(CompassOctant::North), s.focus()), (None, Some(ChargenPart::Option(0))), "the pick, not the last");
    }

    #[test]
    fn chargen_enter_goes_on_and_a_click_does_with_the_second() {
        let mut s = screen(true);
        s.open_tab(1);
        assert_eq!(s.activate(ChargenPart::Option(1), false), None, "it is the pick already");
        assert_eq!(s.tab(), 2);
        assert_eq!(s.activate(ChargenPart::Option(0), false), Some(ChargenIntent::Pick { tab: 2, option: 0 }), "no pick yet: this one");
        assert_eq!(s.tab(), 3);
        s.open_tab(1);
        assert_eq!((s.activate(ChargenPart::Option(1), true), s.tab()), (None, 1), "the first click on the pick stays");
        assert_eq!(s.activate(ChargenPart::Option(2), true), Some(ChargenIntent::Pick { tab: 1, option: 2 }));
        assert_eq!((s.activate(ChargenPart::Option(1), true).is_some(), s.tab()), (true, 1), "another one is a first click again");
        assert_eq!((s.activate(ChargenPart::Option(1), true), s.tab()), (None, 2), "the second");
        assert_eq!((s.activate(ChargenPart::Next, true), s.tab()), (None, 3));
    }

    #[test]
    fn chargen_other_ways_stand_under_the_list_and_come_back_to_what_leads_on() {
        let mut s = screen(true);
        s.model.tabs[1].ways = vec!["ask".into(), "make".into()];
        s.open_tab(1);
        assert_eq!(s.focus(), Some(ChargenPart::Option(1)), "the step opens on its pick");
        assert_eq!(s.order()[3..], [ChargenPart::Way(0), ChargenPart::Way(1), ChargenPart::Next, ChargenPart::Confirm]);
        assert_eq!(s.activate(ChargenPart::Way(1), false), Some(ChargenIntent::Way { tab: 1, way: 1 }));
        s.turn(7.0);
        let model = s.model.clone();
        s.come_back(model.clone(), false);
        assert_eq!((at(&s), s.turned), ((1, Some(ChargenPart::Way(1))), 7.0), "left without one: where the player was");
        assert_eq!((s.navigate(CompassOctant::North), s.focus()), (None, Some(ChargenPart::Way(0))), "over the other");
        s.navigate(CompassOctant::North);
        assert_eq!(s.focus(), Some(ChargenPart::Option(1)), "into the list: to the pick");
        s.come_back(model, true);
        assert_eq!(at(&s), (1, Some(ChargenPart::Next)));
        s.model.tabs[2].ways = vec!["ask".into()];
        s.open_tab(2);
        assert_eq!(s.focus(), Some(ChargenPart::Option(0)), "no pick yet: still the list");
        s.open_tab(0);
        assert!(!s.order().iter().any(|p| matches!(p, ChargenPart::Way(_))), "only that step");
    }

    /// Ten options, the first picked, and one other way under them; `steps` of the focus, `true` up, and the seconds before each.
    fn walked(steps: &[(bool, f32)]) -> (Option<usize>, Option<ChargenPart>) {
        let mut s = screen(true);
        s.model.tabs[1].body = options(10, Some(0));
        s.model.tabs[1].ways = vec!["ask".into()];
        s.open_tab(1);
        let mut now = Duration::from_secs(100);
        for (up, wait) in steps {
            now += Duration::from_secs_f32(*wait);
            s.clock(now, 1.0);
            s.navigate(if *up { CompassOctant::North } else { CompassOctant::South });
        }
        (s.picked(), s.focus())
    }

    #[test]
    fn a_walk_to_another_way_keeps_what_was_chosen_before_it() {
        let way = Some(ChargenPart::Way(0));
        let (down, up) = ((false, 0.1), (true, 0.1));
        assert_eq!(walked(&[down; 10]), (Some(0), way), "the pick the step opened with");
        assert_eq!(walked(&[down; 9]), (Some(9), Some(ChargenPart::Option(9))), "in the list moving picks");
        let turned = [down, down, down, down, down, down, up];
        assert_eq!(walked(&[&turned[..], &[down; 5]].concat()), (Some(5), way), "where they turned round");
        let stood = [&[down; 4][..], &[(false, 1.5)], &[down; 5]].concat();
        assert_eq!(walked(&stood), (Some(4), way), "where they stood");
        let slow = [&[down; 4][..], &[(false, 1.5)], &[(false, 0.9); 5]].concat();
        assert_eq!(walked(&slow), (Some(4), way), "one press after another is a walk, too");
        assert_eq!(walked(&[&[down; 10][..], &[up]].concat()), (Some(0), Some(ChargenPart::Option(0))), "and back to it");
    }

    #[test]
    fn chargen_review_rows_open_their_step() {
        let mut s = screen(true);
        s.open_tab(3);
        s.navigate(CompassOctant::North);
        assert_eq!(s.focus(), Some(ChargenPart::Answer(1)));
        s.activate(ChargenPart::Answer(0), false);
        assert_eq!(s.tab(), 2, "the step the row names, not the row's place");
        s.model.tabs.rotate_left(1);
        s.open_tab(2);
        assert_eq!(s.focus(), Some(ChargenPart::Next), "a step follows");
    }

    #[test]
    fn enter_in_a_field_on_the_last_chargen_step_goes_to_confirm() {
        let mut s = screen(true);
        s.model.tabs.rotate_left(1);
        s.open_tab(3);
        assert_eq!(s.focus(), Some(ChargenPart::Text));
        assert_eq!(s.activate(ChargenPart::Text, false), None);
        assert_eq!(at(&s), (3, Some(ChargenPart::Confirm)));
    }

    #[test]
    fn chargen_confirm_leads_to_a_step_that_must_be_seen_until_it_was_open() {
        let mut s = screen(true);
        s.model.tabs.rotate_left(1);
        s.model.tabs[3].must_see = true;
        let mut walked = s.clone();
        assert_eq!(s.activate(ChargenPart::Confirm, false), None, "not asked yet");
        assert_eq!(at(&s), (3, Some(ChargenPart::Text)));
        s.step_tab(false);
        assert_eq!(s.activate(ChargenPart::Confirm, false), Some(ChargenIntent::Confirm), "from any step, once seen");
        walked.open_tab(3);
        assert_eq!(walked.activate(ChargenPart::Confirm, false), Some(ChargenIntent::Confirm), "opened by the player");
        walked.model.tabs[0].must_see = true;
        assert_eq!(walked.activate(ChargenPart::Confirm, false), Some(ChargenIntent::Confirm), "the first is open from the start");
    }

    #[test]
    fn chargen_screen_confirms_only_when_ready() {
        let mut s = screen(false);
        assert_eq!(s.activate(ChargenPart::Suggest, false), Some(ChargenIntent::Suggest { tab: 0 }));
        assert_eq!(s.activate(ChargenPart::Confirm, false), None, "something is missing");
        s.model.ready = true;
        assert_eq!(s.activate(ChargenPart::Confirm, false), Some(ChargenIntent::Confirm));
    }

    #[test]
    fn a_chargen_picture_keeps_its_shape_and_is_at_most_twice_its_pixels_wide() {
        let node = picture_node(Some(UVec2::new(256, 128)), 1.0);
        assert_eq!((node.width, node.max_width, node.aspect_ratio), (Val::Percent(100.0), Val::Px(512.0), Some(2.0)));
        assert_eq!(picture_node(Some(UVec2::new(256, 128)), 2.0).max_width, Val::Px(256.0), "the window's pixels count");
        assert_eq!(picture_node(None, 1.0).display, Display::None);
        assert_eq!(picture_node(Some(UVec2::ZERO), 1.0).display, Display::None);
    }

    #[test]
    fn the_chargen_figure_goes_round() {
        let mut s = screen(true);
        assert_eq!(s.turned(), None, "no figure");
        s.model.figure = true;
        let front = s.turned().unwrap();
        s.turn(front + LAST);
        assert!((s.turned().unwrap() - front).abs() < 1e-3);
        s.turn(-1.0);
        assert!((s.turned().unwrap() - (LAST - 1.0)).abs() < 1e-3);
    }
}
