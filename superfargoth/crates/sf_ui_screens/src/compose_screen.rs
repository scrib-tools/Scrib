//! A composing screen (`superfargoth/docs/specs/crafting.md` "UI"): on the left what can go in, on the right what is in it,
//! one entry open with its values under it, below them what it comes to, a name and Make. The screen knows no rules and no
//! words: the app fills [`ComposeScreenModel`] and answers each [`ComposeScreenEvent`] with a new one.
//!
//! - **Values:** a [`ComposeRow`] that means nothing for its entry is not in the list. `Step` asks for so many steps from
//!   the value the app has, so two presses in one frame both count; `Set` is for a slider that is dragged.
//! - **A question** ([`ComposeQuestion`]) comes before an option that needs a second pick; while it is there it takes the
//!   options' place, and nothing was added yet.
//! - **Up and down** move over the left side or the right one (clamped), **left and right** between the two; on a value they
//!   change it (held, they go on), and the buttons that stand side by side are also walked sideways.
//! - **The focus follows** what appears: a question's first answer, an entry's first value; and goes back to the option or
//!   the entry it came from. When the part it is on goes, it takes the one now at its place.
//! - **Back** closes the question, then the open values, then asks to close the screen. Confirm on the open entry closes
//!   its values too, on the name it moves on to Make (typing: `craft_screen`).

use std::collections::HashMap;

use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::PointerPress;
use bevy_text::{EditableText, TextLayout};
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ScrollArea, SliderRange, SliderStep, SliderValue, ValueChange};
use sf_ui_bevy::{ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::widgets::{
    ScreenColors, StatBar, button, centred_window, classes, column, framed_button, label, line, part, part_as, relabel, role, scroll_box, set_disabled,
    set_label, spawn_slider, text_field, text_px, thumb_left,
};
use crate::{is_target, on_target, screen_of};

/// The window and its right side (px at the text size 100 %); layout constants, a theme may restyle them.
const WINDOW: Vec2 = Vec2::new(1120.0, 760.0); // tunables: const (UI layout size, px)
const RIGHT_WIDTH: f32 = 620.0; // tunables: const (UI layout width, px)
/// A value's text, so the sliders stand in one column; and the slider's own width ([`spawn_slider`]).
const TEXT_WIDTH: f32 = 120.0; // tunables: const (UI layout width, px)
const SLIDER_WIDTH: f32 = 160.0; // tunables: const (UI layout width, px)
const GAP: f32 = 8.0; // tunables: const (UI layout width, px)
/// The longest name (characters).
const NAME_MAX: usize = 48; // tunables: const (field capacity)

/// Something that can be added, or an answer to a question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeOption {
    /// The app's own number for it.
    pub key: u64,
    pub name: String,
    /// It is in already.
    pub marked: bool,
}

/// What a value is and what it can become.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposeValue {
    /// One of a few, gone through round and round; not `live`: the only one.
    Choice { live: bool },
    Number { value: u32, min: u32, max: u32, step: u32 },
}

impl ComposeValue {
    /// It can go on (`up`) or back.
    fn moves(&self, up: bool) -> bool {
        match *self {
            Self::Choice { live } => live,
            Self::Number { value, max, .. } if up => value < max,
            Self::Number { value, min, .. } => value > min,
        }
    }
}

/// One value of the open entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposeRow {
    /// The app's own number for it.
    pub key: u64,
    pub label: String,
    /// The value in words, with its unit.
    pub text: String,
    pub value: ComposeValue,
}

/// Asked before an option goes in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeQuestion {
    pub title: String,
    pub options: Vec<ComposeOption>,
    pub cancel_label: String,
}

/// A line of what it comes to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeTotal {
    pub label: String,
    pub value: String,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeScreenModel {
    pub heading: String,
    pub options_title: String,
    pub options: Vec<ComposeOption>,
    /// In the list's place while it is empty.
    pub no_options: String,
    pub question: Option<ComposeQuestion>,
    pub entries_title: String,
    /// A line per entry, in order.
    pub entries: Vec<String>,
    /// In the list's place while it is empty.
    pub no_entries: String,
    /// The entry whose `rows` are shown.
    pub open: Option<usize>,
    pub rows: Vec<ComposeRow>,
    pub remove_label: String,
    /// Closes the open entry's values.
    pub done_label: String,
    pub totals: Vec<ComposeTotal>,
    pub name_label: String,
    pub name: String,
    /// What came of the last request, else what is missing.
    pub note: String,
    pub make_label: String,
    pub close_label: String,
    /// Make can be pressed.
    pub ready: bool,
}

/// What the player asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposeIntent {
    /// The option with this key.
    Add(u64),
    /// The question's option with this key.
    Answer(u64),
    /// The question goes away, nothing is added.
    Cancel,
    /// The values of entry `n`.
    Open(usize),
    /// The open entry's values close.
    Done,
    /// Entry `n` out.
    Remove(usize),
    /// The open entry's row with this key, `by` steps on (back when negative).
    Step { row: u64, by: i32 },
    /// The open entry's row with this key to `value`.
    Set { row: u64, value: u32 },
    Name(String),
    Make,
    Close,
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ComposeScreenEvent {
    pub screen: Entity,
    pub intent: ComposeIntent,
}

/// An activatable entry.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposePart {
    /// An option of the list, by its key.
    Option(u64),
    /// An option of the question, by its key.
    Answer(u64),
    Cancel,
    Entry(usize),
    /// A value of the open entry, by its key.
    Value(u64),
    /// The mouse's buttons beside a value; the focus stays on [`ComposePart::Value`].
    Less(u64),
    More(u64),
    Done,
    Remove,
    Name,
    Make,
    Close,
}

/// On a screen root: the composing screen. The app writes `model` when it changes.
#[derive(Component, Clone, Debug)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct ComposeScreen {
    pub model: ComposeScreenModel,
    focus: Option<ComposePart>,
    /// Where among the options, the question's answers and the open entry's values the focus was last.
    option: usize,
    answer: usize,
    value: usize,
    /// Where on the right side the focus was last.
    right: ComposePart,
    /// The model the focus last settled on had a question, and this entry open.
    asking: bool,
    open: Option<usize>,
}

impl Default for ComposeScreen {
    fn default() -> Self {
        Self::new(ComposeScreenModel::default())
    }
}

impl ComposeScreen {
    /// Focus on the first option once the screen shows.
    #[must_use]
    pub fn new(model: ComposeScreenModel) -> Self {
        Self { model, focus: None, option: 0, answer: 0, value: 0, right: ComposePart::Make, asking: false, open: None }
    }

    #[must_use]
    pub fn focus(&self) -> Option<ComposePart> {
        self.focus
    }

    /// The left side, top to bottom.
    fn left_side(&self) -> Vec<ComposePart> {
        match &self.model.question {
            Some(q) => q.options.iter().map(|o| ComposePart::Answer(o.key)).chain([ComposePart::Cancel]).collect(),
            None => self.model.options.iter().map(|o| ComposePart::Option(o.key)).collect(),
        }
    }

    /// The right side, top to bottom.
    fn right_side(&self) -> Vec<ComposePart> {
        let mut parts = Vec::new();
        for n in 0..self.model.entries.len() {
            parts.push(ComposePart::Entry(n));
            if self.model.open == Some(n) {
                parts.extend(self.model.rows.iter().map(|r| ComposePart::Value(r.key)));
                parts.extend([ComposePart::Done, ComposePart::Remove]);
            }
        }
        parts.extend([ComposePart::Name, ComposePart::Make, ComposePart::Close]);
        parts
    }

    fn row(&self, key: u64) -> Option<&ComposeRow> {
        self.model.rows.iter().find(|r| r.key == key)
    }

    /// The part of the left side the focus goes to when it comes back; `None`: nothing is there.
    fn left(&self) -> Option<ComposePart> {
        let (side, at) = (self.left_side(), if self.model.question.is_some() { self.answer } else { self.option });
        side.get(at.min(side.len().saturating_sub(1))).copied()
    }

    /// The open entry's value at the place the focus was last.
    fn value(&self) -> ComposePart {
        self.model.rows.get(self.value.min(self.model.rows.len().saturating_sub(1))).map_or(ComposePart::Done, |r| ComposePart::Value(r.key))
    }

    fn entry(&self, n: usize) -> Option<ComposePart> {
        self.model.entries.len().checked_sub(1).map(|last| ComposePart::Entry(n.min(last)))
    }

    fn set_focus(&mut self, part: ComposePart) {
        self.focus = Some(part);
        let place = self.left_side().iter().position(|p| *p == part);
        match part {
            ComposePart::Option(_) => self.option = place.unwrap_or(self.option),
            ComposePart::Answer(_) | ComposePart::Cancel => self.answer = place.unwrap_or(self.answer),
            _ => {
                if let ComposePart::Value(key) = part {
                    self.value = self.model.rows.iter().position(|r| r.key == key).unwrap_or(self.value);
                }
                self.right = part;
            }
        }
    }

    /// The focus on something the model has (module docs).
    fn settle(&mut self) {
        let (asking, open) = (self.model.question.is_some(), self.model.open);
        let (asked, was) = (std::mem::replace(&mut self.asking, asking), std::mem::replace(&mut self.open, open));
        let there = |part: &ComposePart| self.left_side().contains(part) || self.right_side().contains(part);
        let part = if asking && !asked {
            self.answer = 0;
            self.left()
        } else if open.is_some() && open != was {
            self.value = 0;
            Some(self.value())
        } else {
            match self.focus {
                Some(part) if there(&part) => Some(part),
                Some(ComposePart::Value(_)) if open.is_some() => Some(self.value()),
                Some(ComposePart::Entry(n)) => self.entry(n),
                Some(ComposePart::Value(_) | ComposePart::Done | ComposePart::Remove) => self.entry(was.unwrap_or(0)),
                _ => self.left(),
            }
        };
        self.set_focus(part.or_else(|| self.left()).unwrap_or(ComposePart::Make));
    }

    /// One navigation step (module docs); on a value, left and right are intents.
    pub fn navigate(&mut self, direction: CompassOctant) -> Option<ComposeIntent> {
        self.settle();
        let focus = self.focus?;
        let step = match direction {
            CompassOctant::South => 1,
            CompassOctant::North => -1,
            CompassOctant::East | CompassOctant::West => return self.sideways(focus, direction == CompassOctant::East),
            _ => return None,
        };
        let left = self.left_side();
        let side = if left.contains(&focus) { left } else { self.right_side() };
        let at = side.iter().position(|p| *p == focus)?;
        if let Some(next) = at.checked_add_signed(step).and_then(|at| side.get(at)) {
            self.set_focus(*next);
        }
        None
    }

    fn sideways(&mut self, focus: ComposePart, right: bool) -> Option<ComposeIntent> {
        let to = match (focus, right) {
            (ComposePart::Value(key), _) => return self.step(key, right),
            (ComposePart::Option(_) | ComposePart::Answer(_) | ComposePart::Cancel, true) => {
                let side = self.right_side();
                side.iter().find(|p| **p == self.right).or(side.first()).copied()
            }
            (ComposePart::Done, true) => Some(ComposePart::Remove),
            (ComposePart::Remove, false) => Some(ComposePart::Done),
            (ComposePart::Make, true) => Some(ComposePart::Close),
            (ComposePart::Close, false) => Some(ComposePart::Make),
            (ComposePart::Option(_) | ComposePart::Answer(_) | ComposePart::Cancel, false) | (_, true) => None,
            (_, false) => self.left(),
        };
        if let Some(to) = to {
            self.set_focus(to);
        }
        None
    }

    fn step(&self, key: u64, up: bool) -> Option<ComposeIntent> {
        let by = if up { 1 } else { -1 };
        self.row(key).is_some_and(|r| r.value.moves(up)).then_some(ComposeIntent::Step { row: key, by })
    }

    /// Activating an entry (module docs).
    pub fn activate(&mut self, part: ComposePart) -> Option<ComposeIntent> {
        self.point_at(part);
        match part {
            ComposePart::Option(key) => Some(ComposeIntent::Add(key)),
            ComposePart::Answer(key) => Some(ComposeIntent::Answer(key)),
            ComposePart::Cancel => Some(ComposeIntent::Cancel),
            ComposePart::Entry(n) if self.model.open == Some(n) => Some(ComposeIntent::Done),
            ComposePart::Entry(n) => Some(ComposeIntent::Open(n)),
            ComposePart::Value(key) => self.row(key).filter(|r| matches!(r.value, ComposeValue::Choice { .. })).and_then(|_| self.step(key, true)),
            ComposePart::Less(key) => self.step(key, false),
            ComposePart::More(key) => self.step(key, true),
            ComposePart::Done => Some(ComposeIntent::Done),
            ComposePart::Remove => self.model.open.map(ComposeIntent::Remove),
            ComposePart::Name => {
                self.set_focus(ComposePart::Make);
                None
            }
            ComposePart::Make => self.model.ready.then_some(ComposeIntent::Make),
            ComposePart::Close => Some(ComposeIntent::Close),
        }
    }

    /// The focus where the mouse went.
    fn point_at(&mut self, part: ComposePart) {
        self.set_focus(if let ComposePart::Less(key) | ComposePart::More(key) = part { ComposePart::Value(key) } else { part });
    }

    /// A slider dragged to `value`: the nearest one the row can have, if that is another.
    fn slide(&mut self, key: u64, value: f32) -> Option<ComposeIntent> {
        let ComposeValue::Number { value: now, min, max, step } = self.row(key)?.value else { return None };
        self.set_focus(ComposePart::Value(key));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number of steps, never below 0")]
        let steps = ((f64::from(value) - f64::from(min)) / f64::from(step.max(1))).round().max(0.0) as u32;
        let value = min.saturating_add(steps.saturating_mul(step.max(1))).min(max);
        (value != now).then_some(ComposeIntent::Set { row: key, value })
    }

    /// Back (module docs).
    fn back(&self) -> ComposeIntent {
        match (&self.model.question, self.model.open) {
            (Some(_), _) => ComposeIntent::Cancel,
            (None, Some(_)) => ComposeIntent::Done,
            (None, None) => ComposeIntent::Close,
        }
    }
}

/// A line of the right side's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Line {
    Entry(usize),
    Choice(u64),
    Number(u64),
    /// Done and Remove.
    Buttons,
}

/// A value's line.
#[derive(Clone, Copy, Debug)]
struct RowParts {
    button: Entity,
    less: Entity,
    text: Entity,
    more: Entity,
    /// A number's slider and its thumb.
    slider: Option<(Entity, Entity)>,
}

/// The slider of the value with this key.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct ComposeSlider(u64);

/// The screen's parts.
#[derive(Component, Debug)]
pub struct ComposeScreenParts {
    heading: Entity,
    left_title: Entity,
    left: KeyedChildren<ComposePart>,
    /// Of the options: drawn on one that is in already, so the colour is not the only sign.
    marks: HashMap<ComposePart, Entity>,
    no_options: Entity,
    entries_title: Entity,
    no_entries: Entity,
    lines: KeyedChildren<Line>,
    /// Of the open entry; its lines that are gone are left out.
    rows: HashMap<u64, RowParts>,
    done: Option<Entity>,
    remove: Option<Entity>,
    total_labels: Entity,
    total_values: Entity,
    name_label: Entity,
    name: Entity,
    note: Entity,
    make: Entity,
    close: Entity,
    seen: Option<ComposeScreenModel>,
}

impl ComposeScreenParts {
    #[must_use]
    pub fn entry(&self, part: ComposePart) -> Option<Entity> {
        match part {
            ComposePart::Option(_) | ComposePart::Answer(_) | ComposePart::Cancel => self.left.get(&part),
            ComposePart::Entry(n) => self.lines.get(&Line::Entry(n)),
            ComposePart::Value(key) => self.rows.get(&key).map(|r| r.button),
            ComposePart::Less(key) => self.rows.get(&key).map(|r| r.less),
            ComposePart::More(key) => self.rows.get(&key).map(|r| r.more),
            ComposePart::Done => self.done,
            ComposePart::Remove => self.remove,
            ComposePart::Name => Some(self.name),
            ComposePart::Make => Some(self.make),
            ComposePart::Close => Some(self.close),
        }
    }

    /// The slider of a number.
    #[must_use]
    pub fn slider(&self, key: u64) -> Option<Entity> {
        self.rows.get(&key).and_then(|r| r.slider).map(|(slider, _)| slider)
    }
}

pub(crate) fn spawn_compose_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<ComposeScreen>>) {
    for root in &roots {
        commands.entity(root).insert((
            part("sf-compose"),
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() },
        ));
        let window = Node {
            padding: UiRect::all(Val::Px(16.0)),
            width: text_px(WINDOW.x),
            height: text_px(WINDOW.y),
            max_width: Val::Percent(96.0),
            max_height: Val::Percent(96.0),
            ..column(10.0)
        };
        let window = commands.spawn((part_as("sf-compose-window", role::WINDOW), centred_window(window), BackgroundColor(colors.panel), ChildOf(root))).id();
        let text = |commands: &mut Commands, name, parent| commands.spawn((label(name, "", &colors), ChildOf(parent))).id();
        let heading = text(&mut commands, "sf-compose-heading", window);
        let body = Node { column_gap: Val::Px(14.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..Node::default() };
        let body = commands.spawn((part("sf-compose-body"), body, ChildOf(window))).id();

        let left = commands.spawn((part("sf-compose-left"), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..column(6.0) }, ChildOf(body))).id();
        let left_title = text(&mut commands, "sf-compose-title", left);
        let options = commands.spawn((part_as("sf-compose-options", role::BOX), scroll_box(), ScrollArea, ChildOf(left))).id();
        let no_options = text(&mut commands, "sf-compose-none", options);
        let list = |commands: &mut Commands, parent| commands.spawn((part("sf-compose-list"), Node { flex_shrink: 0.0, ..column(2.0) }, ChildOf(parent))).id();
        let options = list(&mut commands, options);

        let right = commands.spawn((part("sf-compose-right"), Node { width: text_px(RIGHT_WIDTH), flex_shrink: 0.0, ..column(8.0) }, ChildOf(body))).id();
        let entries_title = text(&mut commands, "sf-compose-title", right);
        let entries = commands.spawn((part_as("sf-compose-entries", role::BOX), scroll_box(), ScrollArea, ChildOf(right))).id();
        let no_entries = text(&mut commands, "sf-compose-none", entries);
        let lines = list(&mut commands, entries);
        let totals = commands.spawn((part("sf-compose-totals"), Node { column_gap: Val::Px(24.0), flex_shrink: 0.0, ..Node::default() }, ChildOf(right))).id();
        let total_labels = text(&mut commands, "sf-compose-label", totals);
        let total_values = text(&mut commands, "sf-compose-text", totals);
        let named = commands.spawn((part("sf-compose-named"), line(), ChildOf(right))).id();
        let name_label = text(&mut commands, "sf-compose-label", named);
        let name = text_field(&mut commands, named, "sf-compose-input", NAME_MAX, &colors);
        commands.entity(name).insert(ComposePart::Name);

        let footer = commands.spawn((part("sf-compose-footer"), line(), ChildOf(window))).id();
        let said = commands.spawn((part("sf-compose-said"), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..Node::default() }, ChildOf(footer))).id();
        let note = text(&mut commands, "sf-compose-note", said);
        let make = commands.spawn((framed_button("sf-compose-make", "", &colors), ComposePart::Make, ChildOf(footer))).id();
        let close = commands.spawn((framed_button("sf-compose-close", "", &colors), ComposePart::Close, ChildOf(footer))).id();
        commands.entity(root).insert(ComposeScreenParts {
            heading,
            left_title,
            left: KeyedChildren::new(options),
            marks: HashMap::new(),
            no_options,
            entries_title,
            no_entries,
            lines: KeyedChildren::new(lines),
            rows: HashMap::new(),
            done: None,
            remove: None,
            total_labels,
            total_values,
            name_label,
            name,
            note,
            make,
            close,
            seen: None,
        });
    }
}

/// The slider's widget state and bar, in the widget's unit; `None`: not a number.
#[allow(clippy::cast_precision_loss, reason = "values people set by hand")]
fn slider_of(value: &ComposeValue) -> Option<(StatBar, (SliderRange, SliderStep, SliderValue))> {
    let ComposeValue::Number { value, min, max, step } = *value else { return None };
    let bar = StatBar { current: value.saturating_sub(min) as f32, max: max.saturating_sub(min) as f32, kind: "setting".into() };
    Some((bar, (SliderRange::new(min as f32, max as f32), SliderStep(step as f32), SliderValue(value as f32))))
}

/// A value's line: label, minus, the value in words, a slider for a number, plus.
fn spawn_row(commands: &mut Commands, row: &ComposeRow, colors: &ScreenColors) -> RowParts {
    let node = Node {
        padding: UiRect { left: Val::Px(28.0), ..UiRect::axes(Val::Px(8.0), Val::Px(2.0)) },
        column_gap: Val::Px(16.0),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        flex_shrink: 0.0,
        ..Node::default()
    };
    let button = commands.spawn((button("sf-compose-row", row.label.clone(), colors), ComposePart::Value(row.key))).insert(node).id();
    let controls = commands.spawn((part("sf-compose-controls"), Node { column_gap: Val::Px(GAP), flex_shrink: 0.0, ..line() }, ChildOf(button))).id();
    let slider = slider_of(&row.value);
    let step = |commands: &mut Commands, sign: &str, part| commands.spawn((framed_button("sf-compose-step", sign, colors), part, ChildOf(controls))).id();
    let signs = if slider.is_some() { ["-", "+"] } else { ["<", ">"] };
    let less = step(commands, signs[0], ComposePart::Less(row.key));
    let width = if slider.is_some() { TEXT_WIDTH } else { TEXT_WIDTH + GAP + SLIDER_WIDTH };
    let text = Node { width: text_px(width), flex_shrink: 0.0, overflow: Overflow::clip(), ..Node::default() };
    let text = commands.spawn((label("sf-compose-value", "", colors), TextLayout::no_wrap(), text, ChildOf(controls))).id();
    let slider = slider.map(|(bar, state)| {
        let made = spawn_slider(commands, controls, ["sf-compose-slider", "sf-compose-thumb"], bar, state, colors);
        commands.entity(made.0).insert(ComposeSlider(row.key));
        made
    });
    let more = step(commands, signs[1], ComposePart::More(row.key));
    RowParts { button, less, text, more, slider }
}

/// Model and focus → texts, entries, classes and focus. Writes only what changed.
#[allow(clippy::too_many_arguments, reason = "system parameters")]
pub(crate) fn sync_compose_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    mut screens: Query<(&UiScreenRoot, &mut ComposeScreen, &mut ComposeScreenParts)>,
    mut fields: Query<&mut EditableText>,
    mut bars: Query<&mut StatBar>,
    mut thumbs: Query<&mut Node>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        if parts.seen.as_ref() != Some(&screen.model) {
            screen.settle();
            let model = screen.model.clone();
            write_model(&mut commands, &model, parts, &colors);
            for row in &model.rows {
                let Some(((slider, thumb), (bar, (range, step, value)))) = parts.rows.get(&row.key).and_then(|r| r.slider).zip(slider_of(&row.value)) else { continue };
                commands.entity(slider).insert((range, step, value));
                if let Ok(mut old) = bars.get_mut(slider) {
                    old.set_if_neq(bar);
                }
                if let Ok(mut node) = thumbs.get_mut(thumb) {
                    node.left = thumb_left(range, value);
                }
            }
            // The app's name (a suggestion) → the field; the field's own typing came back equal.
            if let Ok(mut field) = fields.get_mut(parts.name)
                && field.value().to_string() != model.name
            {
                field.editor_mut().set_text(&model.name);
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

fn write_model(commands: &mut Commands, model: &ComposeScreenModel, parts: &mut ComposeScreenParts, colors: &ScreenColors) {
    let question = model.question.as_ref();
    let when = |on: bool, text: &str| if on { text.to_owned() } else { String::new() };
    let totals = |text: fn(&ComposeTotal) -> &str| model.totals.iter().map(text).collect::<Vec<_>>().join("\n");
    for (entity, text, color) in [
        (parts.heading, model.heading.clone(), colors.text),
        (parts.left_title, question.map_or(&model.options_title, |q| &q.title).clone(), if question.is_some() { colors.text } else { colors.muted }),
        (parts.no_options, when(question.is_none() && model.options.is_empty(), &model.no_options), colors.muted),
        (parts.entries_title, model.entries_title.clone(), colors.muted),
        (parts.no_entries, when(model.entries.is_empty(), &model.no_entries), colors.muted),
        (parts.total_labels, totals(|t| &t.label), colors.muted),
        (parts.total_values, totals(|t| &t.value), colors.text),
        (parts.name_label, model.name_label.clone(), colors.muted),
        (parts.note, model.note.clone(), colors.text),
    ] {
        set_label(commands, entity, text, color);
    }
    write_left(commands, model, parts, colors);
    write_lines(commands, model, parts, colors);
    relabel(commands, parts.close, model.close_label.clone(), colors.text);
    relabel(commands, parts.make, model.make_label.clone(), if model.ready { colors.text } else { colors.muted });
    set_disabled(commands, parts.make, !model.ready);
}

/// The options, or the question's answers and its Cancel.
fn write_left(commands: &mut Commands, model: &ComposeScreenModel, parts: &mut ComposeScreenParts, colors: &ScreenColors) {
    let asked = model.question.as_ref();
    let options = asked.map_or(&model.options, |q| &q.options).iter();
    let options = options.map(|o| (if asked.is_some() { ComposePart::Answer(o.key) } else { ComposePart::Option(o.key) }, o));
    let keys = options.clone().map(|(part, _)| part).chain(asked.map(|_| ComposePart::Cancel));
    let keys: Vec<_> = keys.collect();
    parts.marks.retain(|part, _| keys.contains(part));
    let marks = &mut parts.marks;
    parts.left.sync(commands, keys, |commands, part_| {
        if *part_ == ComposePart::Cancel {
            return commands.spawn((framed_button("sf-compose-cancel", "", colors), *part_)).insert(Node { align_self: AlignSelf::FlexStart, max_width: Val::Percent(100.0), padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)), ..Node::default() }).id();
        }
        let option = commands.spawn((button("sf-compose-option", "", colors), *part_)).id();
        // After the name (`relabel` writes the first child), in the option's left padding.
        let mark = Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(2.0), bottom: Val::Px(2.0), width: Val::Px(3.0), ..Node::default() };
        let mark = commands.spawn((part("sf-compose-mark"), mark, BackgroundColor(colors.text), Pickable::IGNORE, ChildOf(option))).id();
        marks.insert(*part_, mark);
        option
    });
    for (part, option) in options {
        let Some(entity) = parts.left.get(&part) else { continue };
        relabel(commands, entity, option.name.clone(), if option.marked { colors.better } else { colors.text });
        commands.entity(entity).insert(classes("sf-compose-option", &[("marked", option.marked)]));
        let shown = if option.marked { Visibility::Inherited } else { Visibility::Hidden };
        if let Some(mark) = parts.marks.get(&part) {
            commands.entity(*mark).insert(shown);
        }
    }
    if let Some((entity, q)) = parts.left.get(&ComposePart::Cancel).zip(asked) {
        relabel(commands, entity, q.cancel_label.clone(), colors.text);
    }
}

/// The entries, and the open one's values and buttons under it.
fn write_lines(commands: &mut Commands, model: &ComposeScreenModel, parts: &mut ComposeScreenParts, colors: &ScreenColors) {
    let of = |row: &ComposeRow| if matches!(row.value, ComposeValue::Choice { .. }) { Line::Choice(row.key) } else { Line::Number(row.key) };
    let mut keys = Vec::new();
    for n in 0..model.entries.len() {
        keys.push(Line::Entry(n));
        if model.open == Some(n) {
            keys.extend(model.rows.iter().map(of));
            keys.push(Line::Buttons);
        }
    }
    let shown = |key: u64| keys.iter().any(|l| matches!(l, Line::Choice(k) | Line::Number(k) if *k == key));
    parts.rows.retain(|key, _| shown(*key));
    if !keys.contains(&Line::Buttons) {
        (parts.done, parts.remove) = (None, None);
    }
    let (rows, done, remove) = (&mut parts.rows, &mut parts.done, &mut parts.remove);
    parts.lines.sync(commands, keys, |commands, line_| match *line_ {
        Line::Entry(n) => commands.spawn((button("sf-compose-entry", "", colors), ComposePart::Entry(n))).id(),
        Line::Choice(key) | Line::Number(key) => {
            let Some(row) = model.rows.iter().find(|r| r.key == key) else { return commands.spawn_empty().id() };
            let made = spawn_row(commands, row, colors);
            rows.insert(key, made);
            made.button
        }
        Line::Buttons => {
            let node = Node { padding: UiRect { left: Val::Px(28.0), ..UiRect::axes(Val::Px(8.0), Val::Px(4.0)) }, ..line() };
            let buttons = commands.spawn((part("sf-compose-buttons"), node)).id();
            *done = Some(commands.spawn((framed_button("sf-compose-done", "", colors), ComposePart::Done, ChildOf(buttons))).id());
            *remove = Some(commands.spawn((framed_button("sf-compose-remove", "", colors), ComposePart::Remove, ChildOf(buttons))).id());
            buttons
        }
    });
    for (n, entry) in model.entries.iter().enumerate() {
        let Some(entity) = parts.lines.get(&Line::Entry(n)) else { continue };
        relabel(commands, entity, entry.clone(), colors.text);
        commands.entity(entity).insert(classes("sf-compose-entry", &[("open", model.open == Some(n))]));
    }
    for row in &model.rows {
        let Some(made) = parts.rows.get(&row.key) else { continue };
        relabel(commands, made.button, row.label.clone(), colors.muted);
        set_label(commands, made.text, row.text.clone(), colors.text);
        set_disabled(commands, made.less, !row.value.moves(false));
        set_disabled(commands, made.more, !row.value.moves(true));
    }
    for (entity, text) in [(parts.done, &model.done_label), (parts.remove, &model.remove_label)] {
        if let Some(entity) = entity {
            relabel(commands, entity, text.clone(), colors.text);
        }
    }
}

impl ComposeScreen {
    /// What the buttons do now (`legend.rs`; checked against [`ComposeScreen::activate`] and [`ComposeScreen::back`]).
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels) -> Words {
        let (live, word) = match self.focus {
            // A number steps with left and right only.
            Some(ComposePart::Value(key)) => {
                (self.row(key).is_some_and(|r| matches!(r.value, ComposeValue::Choice { .. }) && r.value.moves(true)), &own.select)
            }
            // Confirm in the text goes on to Make.
            Some(ComposePart::Name) => (true, &own.next),
            Some(ComposePart::Make) => (self.model.ready, &own.select),
            focus => (focus.is_some(), &own.select),
        };
        let said = match self.back() {
            ComposeIntent::Cancel => self.model.question.as_ref().map_or("", |q| &q.cancel_label),
            ComposeIntent::Done => &self.model.done_label,
            _ => &self.model.close_label,
        };
        words([(live, UiAction::Confirm, word.as_str()), (true, UiAction::Back, if said.is_empty() { &labels.back } else { said })])
    }
}

/// Navigation, Back and the field's typing on the target screen.
pub(crate) fn compose_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut ComposeScreen, &ComposeScreenParts)>,
    fields: Query<&EditableText, Changed<EditableText>>,
    mut out: MessageWriter<ComposeScreenEvent>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let backs: Vec<UiActionEvent> = actions.read().filter(|a| a.action == UiAction::Back).cloned().collect();
    for (entity, root, mut screen, parts) in &mut screens {
        let mut send = |intent| _ = out.write(ComposeScreenEvent { screen: entity, intent });
        // A field the model's name has not reached yet is empty, not emptied.
        if let Ok(field) = fields.get(parts.name)
            && parts.seen.is_some()
        {
            let typed = field.value().to_string();
            if typed != screen.model.name {
                send(ComposeIntent::Name(typed));
            }
        }
        navs.iter().filter(|n| n.screen == root.0).filter_map(|n| screen.navigate(n.direction)).for_each(&mut send);
        if backs.iter().any(|b| b.screen == root.0) {
            send(screen.back());
        }
    }
}

/// An entry activated (confirm, click) → [`ComposeScreen::activate`].
pub(crate) fn on_compose_part(
    activate: On<Activate>,
    kinds: Query<&ComposePart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut ComposeScreen>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<ComposeScreenEvent>,
) {
    let Ok(part) = kinds.get(activate.entity).copied() else { return };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(screen) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else { return };
    if let Ok(Some(intent)) = screens.get_mut(screen).map(|mut s| s.activate(part)) {
        out.write(ComposeScreenEvent { screen, intent });
    }
}

/// A slider dragged or its track clicked.
pub(crate) fn on_compose_slider(
    change: On<ValueChange<f32>>,
    sliders: Query<&ComposeSlider>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut ComposeScreen>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<ComposeScreenEvent>,
) {
    let Ok(ComposeSlider(key)) = sliders.get(change.source).copied() else { return };
    if !on_target(change.source, &parents, &roots, &stack) {
        return;
    }
    let Some(screen) = screen_of(change.source, &parents, |e| screens.contains(e)) else { return };
    if let Ok(Some(intent)) = screens.get_mut(screen).map(|mut s| s.slide(key, change.value)) {
        out.write(ComposeScreenEvent { screen, intent });
    }
}

/// A press on an entry takes the focus there; the name's field has no [`Activate`] on a click.
pub(crate) fn on_compose_press(
    press: On<PointerPress>,
    kinds: Query<&ComposePart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut ComposeScreen>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(part) = kinds.get(press.entity).copied() else { return };
    if on_target(press.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(press.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
    {
        screen.point_at(part);
    }
}
