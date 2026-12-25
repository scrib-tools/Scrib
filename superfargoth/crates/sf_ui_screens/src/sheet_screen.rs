//! A window of rows, full screen and quiet (superfargoth/docs/specs/ui-style.md): at the left columns of sections of rows (name,
//! value, a thin progress line), at the right everything about the focused row. The app fills [`SheetScreenModel`] and rewrites it
//! when what it shows changes; the screen knows no stat, no spell and no rule. Up and down move in a column, left and right between
//! columns, the mouse focuses the row under it. A click or confirm on a row with a `key` sends [`SheetRowChosen`]; the app answers
//! by the model (`chosen`, `muted`). Back closes it like any stack screen.
//!
//! With a [`SheetField`] a line to type into stands under the rows: down from the last row goes to it, up back; without any row the
//! focus begins there. Confirm in it, or its button, sends [`SheetTyped`].

use std::collections::HashMap;

use bevy_asset::AssetServer;
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::{PointerOver, PointerPress};
use bevy_picking::pointer::{PointerId, PointerLocation};
use bevy_text::{EditableText, TextEdit, TextLayout};
use bevy_ui::prelude::*;
use bevy_ui_widgets::Activate;
use sf_ui::ScreenId;
use sf_ui_bevy::{RichImages, ScreenStackRes, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::kit::{self, GAP, Row};
use crate::list_screen::{DetailBlock, ListDetail, Painter, SHARES, write_detail};
use crate::widgets::{ScreenColors, StatBar, breaks_as_measured, classes, column, framed_button, line, part, relabel, role, set_label, show, spawn_bar, text_field, text_px};
use crate::{is_target, on_target, screen_of};

/// The height of the progress line under a row.
const LINE: f32 = 2.0; // tunables: const (layout grid)
/// The longest text one can type.
const FIELD_MAX: usize = 256; // tunables: const (field capacity)

/// How a value stands to its base: the class `better` or `worse` on it. The app's words say it too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetTone {
    #[default]
    Plain,
    Better,
    Worse,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetRow {
    pub name: String,
    pub value: String,
    pub tone: SheetTone,
    /// 0 to 1: the line under the row.
    pub progress: Option<f32>,
    /// At the right while the row has the focus, a few small words over its name: what kind of thing it is.
    pub over: String,
    /// Under its name; may hold several lines.
    pub detail: String,
    /// Then its numbers and parts.
    pub blocks: Vec<DetailBlock>,
    /// The app's id of the row, sent when it is chosen; empty: the row cannot be chosen.
    pub key: String,
    /// The one in use: a mark at its start, class `chosen`.
    pub chosen: bool,
    /// Nothing would come of it now: quiet, class `muted`. It can still be chosen: the app says why not.
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetSectionView {
    pub title: String,
    pub rows: Vec<SheetRow>,
}

/// A line to type into, under the rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetField {
    /// Over it: what goes in.
    pub label: String,
    /// What its button does.
    pub button: String,
    /// What it is to say; what is typed stays until this changes.
    pub value: String,
}

/// What the app shows; every string is the app's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetScreenModel {
    pub heading: String,
    pub about: String,
    pub columns: Vec<Vec<SheetSectionView>>,
    pub field: Option<SheetField>,
}

impl SheetScreenModel {
    fn rows(&self, column: usize) -> impl Iterator<Item = &SheetRow> {
        self.columns.get(column).into_iter().flatten().flat_map(|s| &s.rows)
    }
}

/// A focusable row: its column, and its place in the column over all sections.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SheetPart {
    pub column: usize,
    pub row: usize,
}

/// A click or confirm on a row that has a key.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct SheetRowChosen {
    pub screen: ScreenId,
    pub key: String,
}

/// The screen's field was confirmed with this in it: trimmed, never empty.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct SheetTyped {
    pub screen: ScreenId,
    pub text: String,
}

/// The [`SheetField`]'s parts.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetFieldPart {
    Text,
    Button,
}

/// On a screen root: a window of rows.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus)]
pub struct SheetScreen {
    pub model: SheetScreenModel,
    focus: SheetPart,
    /// The field has the focus; `focus` is where it was before.
    typing: bool,
    /// Where the mouse stood when a key or the pad last moved the focus: rows that scroll under it there don't take it.
    still: Option<Vec2>,
}

impl SheetScreen {
    #[must_use]
    pub fn new(model: SheetScreenModel) -> Self {
        Self { model, ..Self::default() }
    }

    #[must_use]
    pub fn focus(&self) -> SheetPart {
        self.focus
    }

    /// Whether the field has the focus, not a row.
    #[must_use]
    pub fn typing(&self) -> bool {
        self.typing
    }

    /// The focused row; none while the field has the focus.
    #[must_use]
    pub fn focused(&self) -> Option<&SheetRow> {
        if self.typing {
            return None;
        }
        self.model.rows(self.focus.column).nth(self.focus.row)
    }

    /// Focuses the row with this key, if there is one.
    pub fn focus_key(&mut self, key: &str) {
        let at = (0..self.model.columns.len()).find_map(|column| self.model.rows(column).position(|r| r.key == key).map(|row| SheetPart { column, row }));
        if let Some(at) = at.filter(|_| !key.is_empty()) {
            (self.focus, self.typing) = (at, false);
        }
    }

    /// One step; clamped, and a column without rows is never entered.
    pub fn navigate(&mut self, direction: CompassOctant) {
        let SheetPart { column, row } = self.focus;
        if self.typing {
            self.typing = direction != CompassOctant::North || self.model.rows(column).next().is_none();
            return;
        }
        if direction == CompassOctant::South && self.model.field.is_some() && row + 1 >= self.model.rows(column).count() {
            self.typing = true;
            return;
        }
        let to = match direction {
            CompassOctant::North => SheetPart { column, row: row.saturating_sub(1) },
            CompassOctant::South => SheetPart { column, row: row + 1 },
            CompassOctant::East => SheetPart { column: column + 1, row },
            CompassOctant::West => SheetPart { column: column.saturating_sub(1), row },
            _ => return,
        };
        let count = self.model.rows(to.column).count();
        if count > 0 {
            self.focus = SheetPart { column: to.column, row: to.row.min(count - 1) };
        }
    }

    /// The focus where the model has something for it.
    fn settle(&mut self) {
        let empty = (0..self.model.columns.len()).all(|c| self.model.rows(c).next().is_none());
        let typing = self.model.field.is_some() && (self.typing || empty);
        if typing != self.typing {
            self.typing = typing;
        }
        if self.model.rows(self.focus.column).nth(self.focus.row).is_none() && self.focus != SheetPart::default() {
            self.focus = SheetPart::default();
        }
    }
}

struct RowParts {
    row: Row,
    mark: Entity,
    bar: Option<Entity>,
}

/// The screen's parts.
#[derive(Component)]
pub struct SheetScreenParts {
    heading: Entity,
    about: Entity,
    columns: Entity,
    detail: Entity,
    /// The field with its label and button, hidden without a [`SheetField`].
    foot: Entity,
    label: Entity,
    text: Entity,
    button: Entity,
    /// What the field was last given.
    written: String,
    rows: HashMap<SheetPart, RowParts>,
    seen: Option<SheetScreenModel>,
    /// What stands at the right: the row's name and the rest.
    seen_detail: Option<(String, ListDetail)>,
}

impl SheetScreenParts {
    /// The entity of a row.
    #[must_use]
    pub fn row(&self, part: SheetPart) -> Option<Entity> {
        self.rows.get(&part).map(|r| r.row.button)
    }

    /// The mark at the start of a row, visible on the chosen one.
    #[must_use]
    pub fn mark(&self, part: SheetPart) -> Option<Entity> {
        self.rows.get(&part).map(|r| r.mark)
    }

    /// What stands at the right about the focused row.
    #[must_use]
    pub fn detail(&self) -> Entity {
        self.detail
    }

    /// The entity of the field's text or button.
    #[must_use]
    pub fn field(&self, part: SheetFieldPart) -> Entity {
        match part {
            SheetFieldPart::Text => self.text,
            SheetFieldPart::Button => self.button,
        }
    }

    /// The text entity of a row's value.
    #[must_use]
    pub fn value(&self, part: SheetPart) -> Option<Entity> {
        self.rows.get(&part).map(|r| r.row.value)
    }
}

pub(crate) fn spawn_sheet_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<SheetScreen>>) {
    for root in &roots {
        let c = &mut commands;
        let frame = kit::full_screen(c, root, "sf-sheet", "", &colors);
        let about = c.spawn((kit::small_text("sf-sheet-about", "", &colors), ChildOf(frame.head))).insert(kit::reading_width()).id();
        let columns = c.spawn((part("sf-sheet-columns"), columns_node(1), ChildOf(frame.body))).id();
        let side = kit::list(c, frame.body, "sf-sheet-side", SHARES[1]);
        let detail = Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..Node::default() };
        let detail = c.spawn((part("sf-sheet-detail"), detail, ChildOf(side))).id();
        let foot = Node { display: Display::None, flex_shrink: 0.0, max_width: kit::reading_width().max_width, ..column(GAP[0]) };
        let foot = c.spawn((part("sf-sheet-foot"), foot, ChildOf(root))).id();
        let label = c.spawn((kit::small_text("sf-sheet-field-label", "", &colors), ChildOf(foot))).id();
        let field = c.spawn((part("sf-sheet-field-line"), Node { column_gap: text_px(GAP[1]), ..line() }, ChildOf(foot))).id();
        let text = text_field(c, field, "sf-sheet-field", FIELD_MAX, &colors);
        c.entity(text).insert((SheetFieldPart::Text, TextLayout::no_wrap()));
        let button = Node { flex_shrink: 0.0, padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)), ..Node::default() };
        let button = c.spawn((framed_button("sf-sheet-field-button", "", &colors), SheetFieldPart::Button, ChildOf(field))).insert(button).id();
        c.entity(root).insert(SheetScreenParts {
            heading: frame.title, about, columns, detail, foot, label, text, button, written: String::new(), rows: HashMap::new(), seen: None, seen_detail: None,
        });
    }
}

/// The holder of `count` columns: each as wide as the list of a screen with one.
#[allow(clippy::cast_precision_loss, reason = "a few columns")]
fn columns_node(count: usize) -> Node {
    let share = SHARES[0] * count.max(1) as f32;
    Node { flex_grow: share, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), min_height: Val::Px(0.0), column_gap: text_px(GAP[2]), ..Node::default() }
}

/// The sections and rows of `model` under `holder`, anew.
fn build(c: &mut Commands, holder: Entity, model: &SheetScreenModel, colors: &ScreenColors) -> HashMap<SheetPart, RowParts> {
    c.entity(holder).despawn_children().insert(columns_node(model.columns.len()));
    let mut rows = HashMap::new();
    for (column, sections) in model.columns.iter().enumerate() {
        let list = kit::list(c, holder, "sf-sheet-column", 1.0);
        let mut place = 0;
        for section in sections {
            if !section.title.is_empty() {
                kit::group(c, list, "sf-sheet-section", section.title.clone(), colors);
            }
            for view in &section.rows {
                let at = SheetPart { column, row: place };
                let row = kit::row(c, list, "sf-sheet-row", "", "", colors);
                c.entity(row.button).insert(at);
                c.entity(row.label).insert(breaks_as_measured());
                // In the row's padding, right of the bar the focus draws at the edge.
                let (gap, side) = (text_px(GAP[0]), text_px(GAP[1]));
                let mark = Node { position_type: PositionType::Absolute, left: side, top: Val::Percent(50.0), margin: UiRect::top(text_px(-GAP[0] / 2.0)), width: gap, height: gap, ..Node::default() };
                let mark = c.spawn((part("sf-sheet-mark"), mark, BackgroundColor(colors.text), Visibility::Hidden, Pickable::IGNORE, ChildOf(row.button))).id();
                let bar = view.progress.map(|_| {
                    let bar = spawn_bar(c, row.button, "sf-sheet-progress", StatBar { current: 0.0, max: 1.0, kind: String::new() }, colors);
                    let side = text_px(GAP[1] * 2.0);
                    c.entity(bar).insert(Node { position_type: PositionType::Absolute, bottom: Val::Px(0.0), left: side, right: side, height: text_px(LINE), ..Node::default() });
                    bar
                });
                rows.insert(at, RowParts { row, mark, bar });
                place += 1;
            }
        }
    }
    rows
}

/// Which rows there are and which have a line: a change builds them anew.
fn shape(model: &SheetScreenModel) -> Vec<Vec<(&str, Vec<bool>)>> {
    model.columns.iter().map(|c| c.iter().map(|s| (s.title.as_str(), s.rows.iter().map(|r| r.progress.is_some()).collect())).collect()).collect()
}

/// Everything about a row, for the right side.
fn detail_of(row: &SheetRow) -> (String, ListDetail) {
    let notes = row.detail.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect();
    (row.name.clone(), ListDetail { over: row.over.clone(), notes, blocks: row.blocks.clone(), ..ListDetail::default() })
}

/// Model and focus → texts, lines, the right side and focus. Writes only what changed.
pub(crate) fn sync_sheet_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    (mut images, server): (Option<ResMut<RichImages>>, Option<Res<AssetServer>>),
    mut screens: Query<(&UiScreenRoot, &mut SheetScreen, &mut SheetScreenParts)>,
    (mut fields, mut nodes): (Query<&mut EditableText>, Query<&mut Node>),
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        if parts.seen.as_ref() != Some(&screen.model) {
            let model = screen.model.clone();
            if parts.seen.as_ref().is_none_or(|s| shape(s) != shape(&model)) {
                parts.rows = build(&mut commands, parts.columns, &model, &colors);
            }
            set_label(&mut commands, parts.heading, model.heading.clone(), colors.text);
            set_label(&mut commands, parts.about, model.about.clone(), colors.muted);
            for column in 0..model.columns.len() {
                for (row, view) in model.rows(column).enumerate() {
                    let Some(at) = parts.rows.get(&SheetPart { column, row }) else { continue };
                    let (name, plain) = if view.muted { (colors.unavailable, colors.unavailable) } else { (colors.text, colors.muted) };
                    let value = match view.tone {
                        SheetTone::Plain => plain,
                        SheetTone::Better => colors.better,
                        SheetTone::Worse => colors.worse,
                    };
                    let states = [(role::ROW, true), ("chosen", view.chosen), ("selected", view.chosen), ("muted", view.muted)];
                    commands.entity(at.row.button).insert(classes("sf-sheet-row", &states));
                    commands.entity(at.row.value).insert(classes("sf-row-value", &[("better", view.tone == SheetTone::Better), ("worse", view.tone == SheetTone::Worse)]));
                    commands.entity(at.mark).insert(if view.chosen { Visibility::Inherited } else { Visibility::Hidden });
                    set_label(&mut commands, at.row.label, view.name.clone(), name);
                    set_label(&mut commands, at.row.value, view.value.clone(), value);
                    if let (Some(bar), Some(current)) = (at.bar, view.progress) {
                        commands.entity(bar).insert(StatBar { current, max: 1.0, kind: String::new() });
                    }
                }
            }
            if parts.seen.as_ref().is_none_or(|s| s.field != model.field) {
                write_field(&mut commands, parts, model.field.as_ref(), &colors, &mut fields, &mut nodes);
            }
            parts.seen = Some(model);
            screen.settle();
        }
        let detail = screen.focused().map(detail_of);
        if detail != parts.seen_detail {
            let mut painter = Painter { images: images.as_deref_mut(), server: server.as_deref() };
            let (name, about) = detail.clone().unwrap_or_default();
            write_detail(&mut commands, parts.detail, (&name, None), &about, &mut painter, &colors);
            parts.seen_detail = detail;
        }
        if is_target(&stack, root)
            && let Some(target) = if screen.typing { Some(parts.text) } else { parts.row(screen.focus) }
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

fn write_field(commands: &mut Commands, parts: &mut SheetScreenParts, field: Option<&SheetField>, colors: &ScreenColors, fields: &mut Query<&mut EditableText>, nodes: &mut Query<&mut Node>) {
    if let Ok(mut node) = nodes.get_mut(parts.foot) {
        show(&mut node, field.is_some());
    }
    let Some(SheetField { label, button, value }) = field else { return };
    set_label(commands, parts.label, label.clone(), colors.muted);
    relabel(commands, parts.button, button.clone(), colors.text);
    if *value != parts.written
        && let Ok(mut text) = fields.get_mut(parts.text)
    {
        parts.written.clone_from(value);
        // Chosen whole: what is typed or pasted takes its place.
        text.editor_mut().set_text(value);
        text.queue_edit(TextEdit::SelectAll);
    }
}

pub(crate) fn sheet_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut screens: Query<(&UiScreenRoot, &mut SheetScreen)>,
    pointers: Query<(&PointerId, &PointerLocation)>,
) {
    for nav in navs.read() {
        for (_, mut screen) in screens.iter_mut().filter(|(root, _)| nav.screen == root.0) {
            screen.navigate(nav.direction);
            screen.still = pointers.iter().find(|(id, _)| id.is_mouse()).and_then(|(_, at)| at.location()).map(|l| l.position);
        }
    }
}

/// A click or confirm on a row focuses it, and chooses it when it has a key.
pub(crate) fn on_sheet_part(
    activate: On<Activate>,
    kinds: Query<&SheetPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut SheetScreen>,
    stack: Res<ScreenStackRes>,
    mut chosen: MessageWriter<SheetRowChosen>,
) {
    let Ok(at) = kinds.get(activate.entity).copied() else { return };
    if on_target(activate.entity, &parents, &roots, &stack)
        && let Some(root) = screen_of(activate.entity, &parents, |e| screens.contains(e))
        && let (Ok(mut screen), Ok(id)) = (screens.get_mut(root), roots.get(root))
    {
        (screen.focus, screen.typing) = (at, false);
        if let Some(key) = screen.focused().map(|r| &r.key).filter(|k| !k.is_empty()) {
            chosen.write(SheetRowChosen { screen: id.0.clone(), key: key.clone() });
        }
    }
}

/// Confirm in the field or a click on its button.
#[allow(clippy::too_many_arguments, reason = "system parameters")]
pub(crate) fn on_sheet_field(
    activate: On<Activate>,
    kinds: Query<&SheetFieldPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<(&mut SheetScreen, &SheetScreenParts)>,
    fields: Query<&EditableText>,
    stack: Res<ScreenStackRes>,
    mut typed: MessageWriter<SheetTyped>,
) {
    if kinds.contains(activate.entity)
        && on_target(activate.entity, &parents, &roots, &stack)
        && let Some(root) = screen_of(activate.entity, &parents, |e| screens.contains(e))
        && let (Ok((mut screen, parts)), Ok(id)) = (screens.get_mut(root), roots.get(root))
    {
        screen.typing = true;
        let text = fields.get(parts.text).map(|f| f.value().to_string().trim().to_owned()).unwrap_or_default();
        if !text.is_empty() {
            typed.write(SheetTyped { screen: id.0.clone(), text });
        }
    }
}

/// A press takes the focus to the field: it has no [`Activate`] on a click.
pub(crate) fn on_sheet_press(
    press: On<PointerPress>,
    kinds: Query<&SheetFieldPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut SheetScreen>,
    stack: Res<ScreenStackRes>,
) {
    if kinds.contains(press.entity)
        && on_target(press.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(press.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
    {
        screen.typing = true;
    }
}

/// The mouse focuses the row it comes over (not a row that scrolls under a mouse at rest, and not while something is typed).
pub(crate) fn on_sheet_row_over(
    over: On<PointerOver>,
    kinds: Query<&SheetPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<(&mut SheetScreen, &SheetScreenParts)>,
    fields: Query<&EditableText>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(at) = kinds.get(over.entity).copied() else { return };
    if on_target(over.entity, &parents, &roots, &stack)
        && let Some((mut screen, parts)) = screen_of(over.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
        && (if screen.typing { fields.get(parts.text).is_ok_and(|f| f.value().to_string() == parts.written) } else { screen.focus != at })
        && screen.still != Some(over.pointer.position)
    {
        (screen.focus, screen.typing) = (at, false);
        screen.still = None;
    }
}
