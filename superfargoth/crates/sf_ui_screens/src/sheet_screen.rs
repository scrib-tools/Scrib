//! A window of rows, full screen and quiet: columns of sections of rows (name, value, a thin progress line) and a few
//! lines about the focused row. The app fills [`SheetScreenModel`] and rewrites it when what it shows changes; the screen
//! knows no stat, no spell and no rule. Up and down move in a column, left and right between columns, the mouse focuses
//! the row under it. A click or confirm on a row with a `key` sends [`SheetRowChosen`]; the app answers by the model
//! (`chosen`, `muted`). Back closes it like any stack screen.

use std::collections::HashMap;

use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::PointerOver;
use bevy_picking::pointer::{PointerId, PointerLocation};
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ScrollArea};
use sf_ui::ScreenId;
use sf_ui_bevy::{ScreenStackRes, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::widgets::{ScreenColors, StatBar, button, classes, label, part, relabel, set_label, spawn_bar, text_px};
use crate::{is_target, on_target, screen_of};

/// The lines the detail keeps free under the rows, so they stay where they are from row to row.
const DETAIL_LINES: f32 = 4.0; // tunables: const (UI layout, lines of text)
/// A line's height in font sizes.
const LINE_HEIGHT: f32 = 1.2; // tunables: const (UI layout, Bevy's default line height)

/// How a value stands to its base.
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
    /// Shown while the row has the focus; may hold several lines.
    pub detail: String,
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

/// What the app shows; every string is the app's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetScreenModel {
    pub heading: String,
    pub about: String,
    pub columns: Vec<Vec<SheetSectionView>>,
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

/// On a screen root: a window of rows.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus)]
pub struct SheetScreen {
    pub model: SheetScreenModel,
    focus: SheetPart,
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

    /// The focused row.
    #[must_use]
    pub fn focused(&self) -> Option<&SheetRow> {
        self.model.rows(self.focus.column).nth(self.focus.row)
    }

    /// Focuses the row with this key, if there is one.
    pub fn focus_key(&mut self, key: &str) {
        let at = (0..self.model.columns.len()).find_map(|column| self.model.rows(column).position(|r| r.key == key).map(|row| SheetPart { column, row }));
        if let Some(at) = at.filter(|_| !key.is_empty()) {
            self.focus = at;
        }
    }

    /// One step; clamped, and a column without rows is never entered.
    pub fn navigate(&mut self, direction: CompassOctant) {
        let SheetPart { column, row } = self.focus;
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
}

struct RowParts {
    button: Entity,
    mark: Entity,
    value: Entity,
    bar: Option<Entity>,
}

/// The screen's parts.
#[derive(Component)]
pub struct SheetScreenParts {
    heading: Entity,
    about: Entity,
    body: Entity,
    detail: Entity,
    rows: HashMap<SheetPart, RowParts>,
    seen: Option<SheetScreenModel>,
}

impl SheetScreenParts {
    /// The entity of a row.
    #[must_use]
    pub fn row(&self, part: SheetPart) -> Option<Entity> {
        self.rows.get(&part).map(|r| r.button)
    }

    /// The mark at the start of a row, visible on the chosen one.
    #[must_use]
    pub fn mark(&self, part: SheetPart) -> Option<Entity> {
        self.rows.get(&part).map(|r| r.mark)
    }

    /// The text entity of a row's value.
    #[must_use]
    pub fn value(&self, part: SheetPart) -> Option<Entity> {
        self.rows.get(&part).map(|r| r.value)
    }
}

pub(crate) fn spawn_sheet_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<SheetScreen>>) {
    for root in &roots {
        commands.entity(root).insert((
            part("sf-sheet"),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Percent(8.0), Val::Percent(5.0)),
                row_gap: Val::Px(12.0),
                ..Node::default()
            },
            BackgroundColor(colors.scrim),
        ));
        let mut line = |name| commands.spawn((label(name, "", &colors), ChildOf(root))).id();
        let (heading, about) = (line("sf-sheet-heading"), line("sf-sheet-about"));
        let grow = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), column_gap: Val::Percent(4.0), ..Node::default() };
        let body = commands.spawn((part("sf-sheet-body"), grow, ChildOf(root))).id();
        let detail = commands.spawn((label("sf-sheet-detail", "", &colors), ChildOf(root))).id();
        commands.entity(detail).insert(Node { flex_shrink: 0.0, min_height: text_px(colors.font_size * LINE_HEIGHT * DETAIL_LINES), ..Node::default() });
        commands.entity(root).insert(SheetScreenParts { heading, about, body, detail, rows: HashMap::new(), seen: None });
    }
}

/// The sections and rows of `model` under `body`, anew.
fn build(commands: &mut Commands, body: Entity, model: &SheetScreenModel, colors: &ScreenColors) -> HashMap<SheetPart, RowParts> {
    commands.entity(body).despawn_children();
    let mut rows = HashMap::new();
    for (column, sections) in model.columns.iter().enumerate() {
        let node = Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), ..Node::default() };
        let holder = commands.spawn((part("sf-sheet-column"), node, ScrollArea, ChildOf(body))).id();
        let mut row = 0;
        for section in sections {
            let title = commands.spawn((label("sf-sheet-section", "", colors), ChildOf(holder))).id();
            set_label(commands, title, section.title.clone(), colors.muted);
            for view in &section.rows {
                let at = SheetPart { column, row };
                let button = commands.spawn((button("sf-sheet-row", "", colors), at, ChildOf(holder))).id();
                commands.entity(button).insert(Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)), ..Node::default() });
                // After the name (`relabel` writes a row's first child), drawn in the row's left padding.
                let line = Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(2.0), bottom: Val::Px(2.0), width: Val::Px(3.0), ..Node::default() };
                let mark = commands.spawn((part("sf-sheet-mark"), line, BackgroundColor(colors.text), Visibility::Hidden, Pickable::IGNORE, ChildOf(button))).id();
                let value = commands.spawn((label("sf-sheet-value", "", colors), ChildOf(button))).id();
                let bar = view.progress.map(|_| {
                    let bar = spawn_bar(commands, button, "sf-sheet-progress", StatBar { current: 0.0, max: 1.0, kind: String::new() }, colors);
                    commands.entity(bar).insert(Node { position_type: PositionType::Absolute, bottom: Val::Px(0.0), left: Val::Px(8.0), right: Val::Px(8.0), height: Val::Px(2.0), ..Node::default() });
                    bar
                });
                rows.insert(at, RowParts { button, mark, value, bar });
                row += 1;
            }
        }
    }
    rows
}

/// Which rows there are and which have a line: a change builds them anew.
fn shape(model: &SheetScreenModel) -> Vec<Vec<(&str, Vec<bool>)>> {
    model.columns.iter().map(|c| c.iter().map(|s| (s.title.as_str(), s.rows.iter().map(|r| r.progress.is_some()).collect())).collect()).collect()
}

/// Model and focus → texts, lines and focus. Writes only what changed.
pub(crate) fn sync_sheet_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    mut screens: Query<(&UiScreenRoot, &mut SheetScreen, &mut SheetScreenParts)>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        if parts.seen.as_ref() != Some(&screen.model) {
            let model = screen.model.clone();
            if parts.seen.as_ref().is_none_or(|s| shape(s) != shape(&model)) {
                parts.rows = build(&mut commands, parts.body, &model, &colors);
            }
            set_label(&mut commands, parts.heading, model.heading.clone(), colors.text);
            set_label(&mut commands, parts.about, model.about.clone(), colors.muted);
            for column in 0..model.columns.len() {
                for (row, view) in model.rows(column).enumerate() {
                    let Some(at) = parts.rows.get(&SheetPart { column, row }) else { continue };
                    let plain = if view.muted { colors.unavailable } else { colors.text };
                    let color = match view.tone {
                        SheetTone::Plain => plain,
                        SheetTone::Better => colors.better,
                        SheetTone::Worse => colors.worse,
                    };
                    commands.entity(at.button).insert(classes("sf-sheet-row", &[("chosen", view.chosen), ("muted", view.muted)]));
                    commands.entity(at.mark).insert(if view.chosen { Visibility::Inherited } else { Visibility::Hidden });
                    relabel(&mut commands, at.button, view.name.clone(), plain);
                    set_label(&mut commands, at.value, view.value.clone(), color);
                    if let (Some(bar), Some(current)) = (at.bar, view.progress) {
                        commands.entity(bar).insert(StatBar { current, max: 1.0, kind: String::new() });
                    }
                }
            }
            parts.seen = Some(model);
        }
        if screen.focused().is_none() && screen.focus != SheetPart::default() {
            screen.focus = SheetPart::default();
        }
        set_label(&mut commands, parts.detail, screen.focused().map_or_else(String::new, |r| r.detail.clone()), colors.muted);
        if is_target(&stack, root)
            && let Some(target) = parts.row(screen.focus)
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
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
        screen.focus = at;
        if let Some(key) = screen.focused().map(|r| &r.key).filter(|k| !k.is_empty()) {
            chosen.write(SheetRowChosen { screen: id.0.clone(), key: key.clone() });
        }
    }
}

/// The mouse focuses the row it comes over (not a row that scrolls under a mouse at rest).
pub(crate) fn on_sheet_row_over(
    over: On<PointerOver>,
    kinds: Query<&SheetPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut SheetScreen>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(at) = kinds.get(over.entity).copied() else { return };
    if on_target(over.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(over.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
        && screen.focus != at
        && screen.still != Some(over.pointer.position)
    {
        screen.focus = at;
        screen.still = None;
    }
}
