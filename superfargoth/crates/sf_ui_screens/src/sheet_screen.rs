//! A window of rows, full screen and quiet (superfargoth/docs/specs/ui-style.md): at the left columns of sections of rows (name,
//! value, a thin progress line), at the right everything about the focused row. The app fills [`SheetScreenModel`] and rewrites it
//! when what it shows changes; the screen knows no stat, no spell and no rule. Up and down move in a column, left and right between
//! columns, the mouse focuses the row under it. A click or confirm on a row with a `key` sends [`SheetRowChosen`]; the app answers
//! by the model (`chosen`, `muted`). Back closes it like any stack screen.

use std::collections::HashMap;

use bevy_asset::AssetServer;
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::PointerOver;
use bevy_picking::pointer::{PointerId, PointerLocation};
use bevy_ui::prelude::*;
use bevy_ui_widgets::Activate;
use sf_ui::ScreenId;
use sf_ui_bevy::{RichImages, ScreenStackRes, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::kit::{self, GAP, Row};
use crate::list_screen::{DetailBlock, ListDetail, Painter, SHARES, write_detail};
use crate::widgets::{ScreenColors, StatBar, breaks_as_measured, classes, part, role, set_label, spawn_bar, text_px};
use crate::{is_target, on_target, screen_of};

/// The height of the progress line under a row.
const LINE: f32 = 2.0; // tunables: const (layout grid)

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
        c.entity(root).insert(SheetScreenParts { heading: frame.title, about, columns, detail, rows: HashMap::new(), seen: None, seen_detail: None });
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
            parts.seen = Some(model);
        }
        if screen.focused().is_none() && screen.focus != SheetPart::default() {
            screen.focus = SheetPart::default();
        }
        let detail = screen.focused().map(detail_of);
        if detail != parts.seen_detail {
            let mut painter = Painter { images: images.as_deref_mut(), server: server.as_deref() };
            let (name, about) = detail.clone().unwrap_or_default();
            write_detail(&mut commands, parts.detail, (&name, None), &about, &mut painter, &colors);
            parts.seen_detail = detail;
        }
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
