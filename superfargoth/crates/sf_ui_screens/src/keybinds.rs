//! The keybinds screen (ui.md "Keybinds screen (U6)") over the player's keymap
//! (`sf_ui_bevy::UiKeymap`) and the capture flow (`sf_ui_bevy::UiRebinder`).
//!
//! A full screen of the kit. A row per action of the context (label, one cell per keyboard/mouse slot, one per gamepad
//! slot, reset), keyed by action, under the groups of the `ui.option_page` record [`KEYBINDS_PAGE`], whose rows are
//! `<context>.<action>` (heading `set-group-<id>`); an action it does not name follows under its context (heading
//! `set-group-<context>`, else the context made readable). Below the list "reset all", which asks first. Confirm on a slot captures the
//! next input (overlay); a conflict asks swap / unbind / keep both / cancel; Context1 clears a
//! slot. An action offering hold / toggle (`sf_ui::PressMode`) gets a cell before reset that
//! switches it. Glyphs follow the last-used pad family. Focus is the screen's own (a grid of
//! cells), so it moves predictably by row and column with the d-pad, stick or arrows.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_text::TextColor;
use bevy_ui::ScrollPosition;
use bevy_ui::prelude::*;
use bevy_ui_widgets::Activate;
use sf_ui::{ActionRef, Device, KeybindRow, KeymapError, Localizer, records::OptionGroupDef, Keymap, PadFamily, PressMode, RebindEvent, Resolution, SlotRef};
use sf_ui_bevy::{
    GamepadFamily, ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiKeymap, UiLocalizer,
    UiNavEvent, UiOwnsFocus, UiRebindEvent, UiRebinder, UiRegistryRes, UiScreenRoot,
};

use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::kit::{self, GAP};
use crate::options::readable;
use crate::widgets::{
    Question, ScreenColors, breaks_words, button, centred_window, classes, framed_button, panel_as, part, role, set_disabled, show,
    spawn_framed_button, text_px,
};
use crate::{is_target, screen_of};

/// On a screen root: the keybinds screen for one keymap context (`None`: every action).
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct KeybindsScreen {
    pub context: Option<String>,
    focus: KeybindsFocus,
    /// Where focus returns after the conflict question.
    resume: KeybindsFocus,
}

impl KeybindsScreen {
    pub fn new(context: Option<&str>) -> Self {
        Self {
            context: context.map(str::to_owned),
            focus: KeybindsFocus::default(),
            resume: KeybindsFocus::default(),
        }
    }

    /// With the "reset all" question up.
    pub(crate) fn asking_reset(mut self) -> Self {
        self.focus = KeybindsFocus::Answer(NO);
        self
    }

    pub fn focus(&self) -> KeybindsFocus {
        self.focus
    }
}

/// Where the screen's focus is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeybindsFocus {
    /// Cell `col` of row `row` (slots, then reset); the footer is the row past the last.
    #[default]
    Start,
    Cell {
        row: usize,
        col: usize,
    },
    /// A button of the conflict question (swap, unbind, keep both, cancel).
    Choice(usize),
    /// An answer of the "reset all" question, which is up while the focus is here: yes, no.
    Answer(usize),
}

/// What a cell does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeybindCellKind {
    Slot(SlotRef),
    /// Switches the action between hold and toggle.
    Press(ActionRef),
    Reset(ActionRef),
    ResetAll,
    /// Yes or no to "reset all".
    Answer(bool),
    /// Leaves the screen: the mouse's way back.
    Back,
    Choice(Option<Resolution>),
}

/// A focusable cell of the keybinds screen.
#[derive(Component, Clone, Debug)]
pub struct KeybindCell(pub KeybindCellKind);

/// The option page whose groups say in what order the actions stand (see the module).
pub const KEYBINDS_PAGE: &str = "keybinds";

/// The least height of a row, as `kit::row`.
const ROW_HEIGHT: f32 = 40.0; // tunables: const (layout grid)
/// Shares of a line: the name, one slot, hold or toggle, reset.
const SHARES: [f32; 4] = [5.0, 3.0, 2.0, 2.0]; // tunables: const (layout grid)
/// The widest a question gets.
const ASK_WIDTH: f32 = 640.0; // tunables: const (layout grid)

/// A part of a line that takes `share` of its width whatever is in it, so the columns are the same in every row and in the heads.
fn share(share: f32) -> Node {
    Node { flex_grow: share, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), column_gap: text_px(GAP[1]), ..Node::default() }
}

/// The room of a device's `count` slots.
#[allow(clippy::cast_precision_loss)] // a handful of columns
fn slots_share(count: usize) -> Node {
    share(count as f32 * SHARES[1])
}

/// A line of the table: a row, or the column heads.
fn table_line() -> Node {
    Node {
        width: Val::Percent(100.0),
        min_height: text_px(ROW_HEIGHT),
        flex_shrink: 0.0,
        align_items: AlignItems::Center,
        column_gap: text_px(GAP[2]),
        padding: UiRect::left(text_px(GAP[1])),
        ..Node::default()
    }
}

/// A cell one presses, as wide as its share.
fn cell_node(grow: f32) -> Node {
    Node { padding: UiRect::axes(text_px(GAP[1]), text_px(GAP[0])), ..share(grow) }
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Line {
    /// Its place and its words.
    Heading(usize, String),
    Row(ActionRef),
}

/// The rows by group: the record's groups in its order, then each context's rows that no group names.
fn grouped(mut rows: Vec<KeybindRow>, groups: &[OptionGroupDef]) -> Vec<(String, Vec<KeybindRow>)> {
    let mut out: Vec<(String, Vec<KeybindRow>)> = Vec::new();
    for group in groups {
        let named = group.rows.iter().filter_map(|key| {
            let at = rows.iter().position(|r| r.action.to_string() == *key)?;
            Some(rows.remove(at))
        });
        out.push((group.id.clone(), named.collect()));
    }
    let named = out.len();
    for row in rows {
        match out[named..].iter_mut().find(|(id, _)| *id == row.action.context) {
            Some((_, rows)) => rows.push(row),
            None => out.push((row.action.context.clone(), vec![row])),
        }
    }
    out.retain(|(_, rows)| !rows.is_empty());
    out
}

const CHOICES: [Option<Resolution>; 4] = [
    Some(Resolution::Swap),
    Some(Resolution::Unbind),
    Some(Resolution::KeepBoth),
    None,
];

/// The answer that changes nothing has the focus first.
const HARMLESS: usize = CHOICES.len() - 1; // tunables: const (an index)

/// No, of the "reset all" question: it has the focus first, a slip costs no keys.
const NO: usize = 1; // tunables: const (an index)

/// A drawn row: what it shows (row, pad family, column layout) and its cells by column.
type RowShown = (KeybindRow, PadFamily, [usize; 2], Vec<Option<Entity>>);

/// The screen's parts and what they show.
#[derive(Component, Debug)]
pub struct KeybindsParts {
    rows: KeyedChildren<Line>,
    /// What each row shows, and its cells by column (`None`: the row has no such slot).
    shown: HashMap<ActionRef, RowShown>,
    /// Slot columns per device: the most slots any row has, so columns line up.
    columns: [usize; 2],
    /// Column headings per device, sized to their columns.
    headings: [Entity; 2],
    overlay_shown: String,
    order: Vec<ActionRef>,
    reset_all: Entity,
    /// Behind the overlay: what is there is dim and takes no click.
    dim: Entity,
    overlay: Entity,
    overlay_text: Entity,
    choices: Entity,
    choice_buttons: Vec<Entity>,
    /// "Reset all": yes, no.
    question: Question,
    /// Whether "reset all" was drawn as something one can press.
    reset_shown: Option<bool>,
    status: Entity,
    back: Entity,
    seen: Option<(u64, PadFamily)>,
}

impl KeybindsParts {
    /// The row entity of an action.
    pub fn row(&self, action: &ActionRef) -> Option<Entity> {
        self.rows.get(&Line::Row(action.clone()))
    }

    /// The cells of an action's row by column: keyboard/mouse slots, gamepad slots, reset.
    pub fn cells(&self, action: &ActionRef) -> &[Option<Entity>] {
        self.shown
            .get(action)
            .map_or(&[], |(_, _, _, c)| c.as_slice())
    }

    /// The cell of one binding slot.
    pub fn slot_cell(&self, action: &ActionRef, device: Device, slot: usize) -> Option<Entity> {
        let col = match device {
            Device::Kbm => slot,
            Device::Gamepad => self.columns[0] + slot,
        };
        self.cells(action).get(col).copied().flatten()
    }

    pub fn reset_all(&self) -> Entity {
        self.reset_all
    }

    /// The "reset all" question (hidden, `Display::None`, until it is asked).
    pub fn question(&self) -> Entity {
        self.question.overlay
    }

    /// Its Yes and No.
    pub fn answers(&self) -> [Entity; 2] {
        self.question.buttons
    }

    /// The mouse's way back.
    pub fn back(&self) -> Entity {
        self.back
    }

    pub fn overlay(&self) -> Entity {
        self.overlay
    }

    pub fn choice_buttons(&self) -> &[Entity] {
        &self.choice_buttons
    }

    /// "Reset all", the row past the last.
    fn last_row(&self) -> KeybindsFocus {
        KeybindsFocus::Cell { row: self.order.len(), col: 0 }
    }

    /// The cell at a column, or the nearest one the row has (columns line up across rows;
    /// a row without that slot lends its neighbour).
    fn cell_at(&self, row: usize, col: usize) -> Option<Entity> {
        if row == self.order.len() {
            return Some(self.reset_all);
        }
        let cells = self.cells(self.order.get(row)?);
        (0..cells.len())
            .filter_map(|c| cells[c].map(|e| (c.abs_diff(col), e)))
            .min_by_key(|(d, _)| *d)
            .map(|(_, e)| e)
    }

    /// The column of the cell [`Self::cell_at`] picks.
    fn resolve_col(&self, row: usize, col: usize) -> usize {
        let Some(e) = self.cell_at(row, col) else {
            return col;
        };
        self.order
            .get(row)
            .and_then(|a| self.cells(a).iter().position(|c| *c == Some(e)))
            .unwrap_or(0)
    }

    /// The next column with a cell from `col` in direction `dx`, if any.
    fn next_col(&self, row: usize, col: usize, dx: isize) -> usize {
        let Some(action) = self.order.get(row) else {
            return 0;
        };
        let cells = self.cells(action);
        let mut c = self.resolve_col(row, col);
        loop {
            match c.checked_add_signed(dx) {
                Some(n) if n < cells.len() => {
                    c = n;
                    if cells[c].is_some() {
                        return c;
                    }
                }
                _ => return self.resolve_col(row, col),
            }
        }
    }
}

pub(crate) fn spawn_keybinds(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    roots: Query<Entity, Added<KeybindsScreen>>,
) {
    for root in &roots {
        let c = &mut commands;
        let screen = kit::full_screen(c, root, "sf-keybinds", labels.keybinds.clone(), &colors);
        let back = kit::tab(c, screen.head, "sf-keybinds-back", labels.back.clone(), false, &colors);
        c.entity(back).insert(KeybindCell(KeybindCellKind::Back));
        c.entity(back).entry::<Node>().and_modify(|mut n| n.margin.left = Val::Auto);

        let table = Node { flex_direction: FlexDirection::Column, row_gap: text_px(GAP[1]), min_height: Val::Px(0.0), ..share(1.0) };
        let table = c.spawn((part("sf-keybinds-table"), table, ChildOf(screen.body))).id();
        // Outside the list, so the heads stay while it scrolls.
        let header = c.spawn((part("sf-keybinds-header"), Node { align_items: AlignItems::End, ..table_line() }, ChildOf(table))).id();
        c.spawn((part("sf-keybinds-header-label"), share(SHARES[0]), ChildOf(header)));
        let headings = [&labels.kbm, &labels.gamepad].map(|text| {
            let head = c.spawn((part("sf-keybinds-column"), slots_share(1), ChildOf(header))).id();
            // As far in as the words of a cell.
            c.spawn((kit::small_text("sf-keybinds-heading", text.clone(), &colors), ChildOf(head))).insert(cell_node(1.0));
            head
        });
        c.spawn((part("sf-keybinds-header-press"), share(SHARES[2]), ChildOf(header)));
        c.spawn((part("sf-keybinds-header-reset"), share(SHARES[3]), ChildOf(header)));
        let rows = kit::list(c, table, "sf-keybinds-rows", 1.0);

        let foot = Node { flex_shrink: 0.0, align_items: AlignItems::Center, column_gap: text_px(GAP[2]), ..Node::default() };
        let foot = c.spawn((part("sf-keybinds-foot"), foot, ChildOf(table))).id();
        let (reset_all, _) = spawn_framed_button(c, Some(foot), "sf-keybinds-reset-all", labels.reset_all.clone(), &colors);
        c.entity(reset_all).insert(KeybindCell(KeybindCellKind::ResetAll));
        let status = c.spawn((kit::small_text("sf-keybinds-status", "", &colors), ChildOf(foot))).id();

        let all = Val::Percent(100.0);
        let whole = Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: all, height: all, display: Display::None, ..Node::default() };
        let dim = c.spawn((part("sf-question-dim"), whole, BackgroundColor(colors.scrim), ZIndex(9), ChildOf(root))).id();
        let ask = centred_window(Node {
            display: Display::None,
            flex_direction: FlexDirection::Column,
            // A width of its own: an absolute node measures itself in the half of the window right of its left edge.
            width: text_px(ASK_WIDTH),
            max_width: Val::Percent(90.0),
            padding: UiRect::all(text_px(GAP[2])),
            row_gap: text_px(GAP[2]),
            ..Node::default()
        });
        let overlay = c.spawn((panel_as("sf-keybinds-overlay", role::WINDOW, ask.0, &colors), ask.1, ZIndex(10), ChildOf(root))).id();
        let text = (part("sf-keybinds-overlay-text"), Text::default(), colors.font(1.0), TextColor(colors.text), breaks_words());
        let overlay_text = c.spawn((text, ChildOf(overlay))).id();
        let choices = Node { flex_wrap: FlexWrap::Wrap, column_gap: text_px(GAP[1]), row_gap: text_px(GAP[1]), ..Node::default() };
        let choices = c.spawn((part("sf-keybinds-choices"), choices, ChildOf(overlay))).id();
        let choice_buttons = CHOICES
            .iter()
            .map(|choice| {
                let text = match choice {
                    Some(Resolution::Swap) => &labels.swap,
                    Some(Resolution::Unbind) => &labels.unbind,
                    Some(Resolution::KeepBoth) => &labels.keep_both,
                    None => &labels.cancel,
                };
                let cell = KeybindCell(KeybindCellKind::Choice(*choice));
                c.spawn((framed_button("sf-keybinds-choice", text.clone(), &colors), cell, ChildOf(choices))).id()
            })
            .collect();
        let answers = [("sf-keybinds-yes", &labels.yes, true), ("sf-keybinds-no", &labels.no, false)]
            .map(|(name, text, yes)| (name, text.clone(), KeybindCell(KeybindCellKind::Answer(yes))));
        let names = ["sf-keybinds-confirm", "sf-keybinds-confirm-text", "sf-keybinds-confirm-choices"];
        let question = Question::spawn(c, root, names, answers, &colors);
        c.entity(root).insert(KeybindsParts {
            rows: KeyedChildren::new(rows),
            shown: HashMap::new(),
            columns: [0, 0],
            headings,
            overlay_shown: String::new(),
            order: Vec::new(),
            reset_all,
            dim,
            overlay,
            overlay_text,
            choices,
            choice_buttons,
            question,
            reset_shown: None,
            status,
            back,
            seen: None,
        });
    }
}

/// The game's string for `id`, else `fallback` made readable, so a missing string still shows something.
fn words_of(id: &str, fallback: &str, localizer: Option<&Localizer>) -> String {
    match localizer {
        Some(l) if !id.is_empty() && l.has(id) => l.format(id, None).into_owned(),
        _ => readable(fallback),
    }
}

/// An action's display name.
fn action_name(action: &ActionRef, keymap: &Keymap, localizer: Option<&UiLocalizer>) -> String {
    let label = keymap.def(action).map_or("", |d| d.label.as_str());
    words_of(label, &action.action, localizer.map(|l| &l.0))
}

/// Why nothing was changed, in the player's words where the player can cause it.
fn refusal(error: &KeymapError, keymap: &Keymap, labels: &ScreenLabels, localizer: Option<&UiLocalizer>) -> String {
    match error {
        KeymapError::Required { action, .. } => labels.needed.replace("{action}", &action_name(action, keymap, localizer)),
        other => other.to_string(),
    }
}

/// What a slot shows: the input's glyph label, or the unbound mark.
fn slot_text(input: Option<&String>, keymap: &Keymap, family: PadFamily, labels: &ScreenLabels) -> String {
    input.map_or_else(
        || labels.unbound.clone(),
        |name| keymap.input_glyph(name, family).map_or_else(|| name.clone(), |g| g.label),
    )
}

/// Keymap, pad family and capture state → rows, overlay and focus.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn sync_keybinds(
    mut commands: Commands,
    keymap: Res<UiKeymap>,
    family: Res<GamepadFamily>,
    rebinder: Res<UiRebinder>,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    localizer: Option<Res<UiLocalizer>>,
    registry: Option<Res<UiRegistryRes>>,
    mut screens: Query<(&UiScreenRoot, &mut KeybindsScreen, &mut KeybindsParts)>,
    mut nodes: Query<&mut Node>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let key = (keymap.0.version(), family.0);
        if parts.seen != Some(key) {
            parts.seen = Some(key);
            let rows = keymap.0.rows(screen.context.as_deref());
            let page = registry.as_ref().and_then(|r| r.0.option_page(KEYBINDS_PAGE));
            let groups = grouped(rows, page.map_or(&[], |p| p.def.groups.as_slice()));
            let mut lines = Vec::new();
            for (at, (id, rows)) in groups.iter().enumerate() {
                let words = words_of(&format!("set-group-{id}"), id, localizer.as_deref().map(|l| &l.0));
                lines.push(Line::Heading(at, words));
                lines.extend(rows.iter().map(|r| Line::Row(r.action.clone())));
            }
            let rows: Vec<KeybindRow> = groups.into_iter().flat_map(|(_, rows)| rows).collect();
            parts.order = rows.iter().map(|r| r.action.clone()).collect();
            parts.columns =
                [0, 1].map(|d| rows.iter().map(|r| r.slots[d].len()).max().unwrap_or(0));
            let columns = parts.columns;
            for (heading, count) in parts.headings.iter().zip(columns) {
                if let Ok(mut node) = nodes.get_mut(*heading) {
                    node.flex_grow = slots_share(count).flex_grow;
                    show(&mut node, count > 0);
                }
            }
            let colors = &*colors;
            let list = parts.rows.parent();
            parts.rows.sync(&mut commands, lines, |commands, line| match line {
                Line::Heading(_, words) => kit::group(commands, list, "sf-keybinds-group", words.clone(), colors),
                Line::Row(_) => commands.spawn((part("sf-keybinds-row"), table_line(), ChildOf(list))).id(),
            });
            parts.shown.retain(|a, _| parts.order.contains(a));
            for row in rows {
                let Some(entity) = parts.row(&row.action) else {
                    continue;
                };
                if parts
                    .shown
                    .get(&row.action)
                    .is_some_and(|(r, f, c, _)| *r == row && *f == family.0 && *c == columns)
                {
                    continue;
                }
                // Changed row: redraw its content in place (the row entity stays).
                commands.entity(entity).despawn_related::<Children>();
                commands.entity(entity).insert(classes(
                    "sf-keybinds-row",
                    &[("conflicted", row.conflicted), ("modified", row.modified)],
                ));
                let name = action_name(&row.action, &keymap.0, localizer.as_deref());
                // Two actions on one input: a sign too, not the colour alone.
                let name = if row.conflicted { format!("{name}  !") } else { name };
                let name = (part("sf-keybinds-label"), Text::new(name), colors.font(1.0), TextColor(colors.text), breaks_words());
                commands.spawn((name, share(SHARES[0]), ChildOf(entity)));
                let mut cells = Vec::new();
                for device in [Device::Kbm, Device::Gamepad] {
                    let slots = &row.slots[device_index(device)];
                    let count = columns[device_index(device)];
                    if count == 0 {
                        continue;
                    }
                    let room = commands.spawn((part("sf-keybinds-column"), slots_share(count), ChildOf(entity))).id();
                    for slot in 0..count {
                        let Some(input) = slots.get(slot) else {
                            // A slot other rows have: its room stays, so the columns are the same.
                            commands.spawn((part("sf-keybinds-spacer"), cell_node(1.0), ChildOf(room)));
                            cells.push(None);
                            continue;
                        };
                        let text = slot_text(input.as_ref(), &keymap.0, family.0, &labels);
                        let slot = SlotRef { action: row.action.clone(), device, slot };
                        let cell = commands
                            .spawn((button("sf-keybinds-slot", text, colors), KeybindCell(KeybindCellKind::Slot(slot)), ChildOf(room)))
                            .insert(cell_node(1.0))
                            .insert(classes("sf-keybinds-slot", &[(device.name(), true), ("unbound", input.is_none())]))
                            .id();
                        cells.push(Some(cell));
                    }
                }
                // Hold or toggle: the room is there in every row, the cell where there is a choice.
                if let Some(mode) = row.press {
                    let cell = KeybindCell(KeybindCellKind::Press(row.action.clone()));
                    let cell = commands
                        .spawn((button("sf-keybinds-press", press_word(mode, &labels), colors), cell, ChildOf(entity)))
                        .insert(cell_node(SHARES[2]))
                        .insert(classes("sf-keybinds-press", &[(mode.name(), true)]))
                        .id();
                    cells.push(Some(cell));
                } else {
                    commands.spawn((part("sf-keybinds-spacer"), cell_node(SHARES[2]), ChildOf(entity)));
                    cells.push(None);
                }
                // Always there, so the focus stays on it after a reset; `off` while there is nothing to reset.
                let cell = KeybindCell(KeybindCellKind::Reset(row.action.clone()));
                let cell = commands
                    .spawn((button("sf-keybinds-reset", labels.reset.clone(), colors), cell, ChildOf(entity)))
                    .insert(cell_node(SHARES[3]))
                    .insert(classes("sf-keybinds-reset", &[("off", !row.modified)]))
                    .id();
                cells.push(Some(cell));
                parts
                    .shown
                    .insert(row.action.clone(), (row, family.0, columns, cells));
            }
        }

        // Nothing changed, nothing to reset: the button keeps its place and the focus, dead.
        let can_reset = any_modified(&keymap.0);
        if parts.reset_shown != Some(can_reset) {
            parts.reset_shown = Some(can_reset);
            set_disabled(&mut commands, parts.reset_all, !can_reset);
            let class = classes("sf-keybinds-reset-all", &[(role::FRAMED, true), ("disabled", !can_reset)]);
            commands.entity(parts.reset_all).insert(class);
        }

        // Overlay: capturing, or a conflict waiting for an answer.
        let capturing = rebinder.0.capturing().is_some();
        let pending = rebinder.0.pending();
        for part in [parts.dim, parts.overlay] {
            if let Ok(mut node) = nodes.get_mut(part) {
                show(&mut node, capturing || pending.is_some());
            }
        }
        if let Ok(mut node) = nodes.get_mut(parts.choices) {
            show(&mut node, pending.is_some());
        }
        let overlay_text = if let Some(p) = pending {
            let other = p.conflicts.first().map(|c| action_name(&c.other, &keymap.0, localizer.as_deref())).unwrap_or_default();
            labels
                .conflict
                .replace("{input}", &slot_text(Some(&p.input), &keymap.0, family.0, &labels))
                .replace("{action}", &other)
        } else {
            // What was asked last stays while nothing is.
            rebinder.0.capturing().map_or_else(
                || parts.overlay_shown.clone(),
                |slot| labels.press_input.replace("{action}", &action_name(&slot.action, &keymap.0, localizer.as_deref())),
            )
        };
        if parts.overlay_shown != overlay_text {
            parts.overlay_shown.clone_from(&overlay_text);
            commands
                .entity(parts.overlay_text)
                .insert((Text::new(overlay_text), TextColor(colors.text)));
        }

        // Focus: a conflict question takes it; otherwise a cell, clamped to the grid.
        if pending.is_some() {
            if !matches!(screen.focus, KeybindsFocus::Choice(_)) {
                screen.resume = screen.focus;
                screen.focus = KeybindsFocus::Choice(HARMLESS);
            }
        } else if let KeybindsFocus::Choice(_) = screen.focus {
            screen.focus = screen.resume;
        }
        if screen.focus == KeybindsFocus::Start {
            screen.focus = KeybindsFocus::Cell { row: 0, col: 0 };
        }
        if let KeybindsFocus::Cell { row, col } = screen.focus {
            let last = parts.order.len();
            if row > last {
                screen.focus = KeybindsFocus::Cell { row: last, col };
            }
        }
        let asks = matches!(screen.focus, KeybindsFocus::Answer(_));
        let question = if asks { labels.confirm_reset_all.clone() } else { String::new() };
        parts.question.set(&mut commands, &mut nodes, question, &colors);
        if !is_target(&stack, root) {
            continue;
        }
        let target = match screen.focus {
            KeybindsFocus::Choice(i) => parts.choice_buttons.get(i).copied(),
            KeybindsFocus::Cell { row, col } => parts.cell_at(row, col),
            KeybindsFocus::Answer(i) => parts.question.buttons.get(i).copied(),
            KeybindsFocus::Start => None,
        };
        if let Some(target) = target
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
            // The heading over the first row takes no focus: it comes back with that row.
            if matches!(screen.focus, KeybindsFocus::Cell { row: 0, .. }) {
                commands.entity(parts.rows.parent()).insert(ScrollPosition::default());
            }
        }
    }
}

/// The name of a press mode.
fn press_word(mode: PressMode, labels: &ScreenLabels) -> String {
    match mode {
        PressMode::Hold => labels.hold.clone(),
        PressMode::Toggle => labels.toggle.clone(),
    }
}

/// Index of a device in [`KeybindRow::slots`].
fn device_index(device: Device) -> usize {
    match device {
        Device::Kbm => 0,
        Device::Gamepad => 1,
    }
}

impl KeybindsScreen {
    /// What the buttons do now (`legend.rs`; checked against [`keybinds_input`] and [`on_keybind_cell`]).
    pub(crate) fn legend(
        &self,
        labels: &ScreenLabels,
        own: &LegendLabels,
        parts: &KeybindsParts,
        cells: &Query<&KeybindCell>,
        keymap: &Keymap,
        conflict: bool,
    ) -> Words {
        let answers = matches!(self.focus, KeybindsFocus::Answer(_));
        let asking = conflict || answers;
        let cell = match self.focus {
            KeybindsFocus::Cell { row, col } => parts.cell_at(row, col).and_then(|e| cells.get(e).ok()),
            _ => None,
        };
        // A slot with an input that may go (not the last one of an action that needs one).
        let clears = matches!(cell, Some(KeybindCell(KeybindCellKind::Slot(slot))) if {
            let bound = keymap.bound(&slot.action, slot.device).len();
            slot.slot < bound && (bound > 1 || keymap.def(&slot.action).is_some_and(|d| !d.required))
        });
        // What it does is said where the cell does not show it: the other mode, what is reset.
        let does = match cell.map(|c| &c.0).filter(|_| !asking) {
            Some(KeybindCellKind::Press(action)) => keymap.press_mode(action).map(|m| press_word(m.flipped(), labels)),
            Some(KeybindCellKind::Reset(action)) => modified(keymap, action).then(|| labels.reset.clone()),
            Some(KeybindCellKind::ResetAll) => any_modified(keymap).then(|| labels.reset_all.clone()),
            other => (asking || other.is_some()).then(|| own.select.clone()),
        };
        words([
            (does.is_some(), UiAction::Confirm, does.as_deref().unwrap_or_default()),
            (clears && !asking, UiAction::Context1, &own.clear),
            (true, UiAction::Back, if answers { &labels.no } else if conflict { &labels.cancel } else { &labels.back }),
        ])
    }
}

/// The player changed the action, so there is something to reset.
fn modified(keymap: &Keymap, action: &ActionRef) -> bool {
    keymap.rows(Some(&action.context)).iter().any(|r| r.action == *action && r.modified)
}

/// The player changed any action, on this screen or not: "reset all" is for all.
fn any_modified(keymap: &Keymap) -> bool {
    keymap.rows(None).iter().any(|r| r.modified)
}

/// Directions move the focus; Back cancels a capture question or closes; Context1 clears the
/// focused slot. Rebind events set the status line.
#[allow(clippy::too_many_arguments)]
pub(crate) fn keybinds_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut rebinds: MessageReader<UiRebindEvent>,
    mut stack: ResMut<ScreenStackRes>,
    mut keymap: ResMut<UiKeymap>,
    mut rebinder: ResMut<UiRebinder>,
    mut screens: Query<(&UiScreenRoot, &mut KeybindsScreen, &KeybindsParts)>,
    cells: Query<&KeybindCell>,
    (labels, localizer): (Res<ScreenLabels>, Option<Res<UiLocalizer>>),
    mut commands: Commands,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    let rebinds: Vec<UiRebindEvent> = rebinds.read().cloned().collect();
    for (root, mut screen, parts) in &mut screens {
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            screen.focus = step(screen.focus, nav.direction, parts);
            commands.entity(parts.status).insert(Text::default());
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            match action.action {
                UiAction::Back => {
                    if rebinder.0.pending().is_some() {
                        rebinder.0.cancel();
                    } else if let KeybindsFocus::Answer(_) = screen.focus {
                        screen.focus = parts.last_row();
                    } else {
                        stack.0.close(root.0.as_str());
                    }
                }
                UiAction::Context1 => {
                    if let KeybindsFocus::Cell { row, col } = screen.focus
                        && let Some(cell) = parts.cell_at(row, col)
                        && let Ok(KeybindCell(KeybindCellKind::Slot(slot))) = cells.get(cell)
                        && let Err(e) = keymap.0.unbind(slot)
                    {
                        commands
                            .entity(parts.status)
                            .insert(Text::new(refusal(&e, &keymap.0, &labels, localizer.as_deref())));
                    }
                }
                _ => {}
            }
        }
        for event in &rebinds {
            let text = match &event.0 {
                RebindEvent::Refused { error, .. } => refusal(error, &keymap.0, &labels, localizer.as_deref()),
                RebindEvent::Applied { .. }
                | RebindEvent::Cancelled { .. }
                | RebindEvent::Conflict(_) => String::new(),
            };
            commands.entity(parts.status).insert(Text::new(text));
        }
    }
}

/// One focus step on the grid (clamped, no wrap) or along the conflict choices.
fn step(focus: KeybindsFocus, direction: CompassOctant, parts: &KeybindsParts) -> KeybindsFocus {
    let (dx, dy): (isize, isize) = match direction {
        CompassOctant::North => (0, -1),
        CompassOctant::South => (0, 1),
        CompassOctant::East => (1, 0),
        CompassOctant::West => (-1, 0),
        _ => (0, 0),
    };
    match focus {
        KeybindsFocus::Choice(i) => {
            KeybindsFocus::Choice(i.saturating_add_signed(dx).min(CHOICES.len() - 1))
        }
        KeybindsFocus::Answer(i) => KeybindsFocus::Answer(i.saturating_add_signed(dx).min(1)),
        KeybindsFocus::Start => KeybindsFocus::Cell { row: 0, col: 0 },
        // Up/down keep the column (rows lacking it lend the nearest cell); left/right skip
        // to the next cell the row has.
        KeybindsFocus::Cell { row, col } if dx == 0 => KeybindsFocus::Cell {
            row: row.saturating_add_signed(dy).min(parts.order.len()),
            col,
        },
        KeybindsFocus::Cell { row, col } => KeybindsFocus::Cell {
            row,
            col: parts.next_col(row, col, dx),
        },
    }
}

/// A cell activated (confirm, click): start a capture, reset, or answer the conflict.
pub(crate) fn on_keybind_cell(
    activate: On<Activate>,
    cells: Query<&KeybindCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<(&UiScreenRoot, &mut KeybindsScreen, &KeybindsParts)>,
    mut stack: ResMut<ScreenStackRes>,
    mut keymap: ResMut<UiKeymap>,
    mut rebinder: ResMut<UiRebinder>,
) {
    let Ok(KeybindCell(kind)) = cells.get(activate.entity) else {
        return;
    };
    let Some(screen) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok((root, mut screen, parts)) = screens.get_mut(screen) else {
        return;
    };
    // Pointer activation moves the focus there too.
    for (row, action) in parts.order.iter().enumerate() {
        if let Some(col) = parts
            .cells(action)
            .iter()
            .position(|c| *c == Some(activate.entity))
        {
            screen.focus = KeybindsFocus::Cell { row, col };
        }
    }
    match kind {
        KeybindCellKind::Slot(slot) => {
            let _ = rebinder.start(&keymap, slot.clone());
        }
        KeybindCellKind::Press(action) => {
            if let Some(mode) = keymap.0.press_mode(action) {
                let _ = keymap.0.set_press_mode(action, mode.flipped());
            }
        }
        KeybindCellKind::Reset(action) => {
            keymap.0.reset(action, None);
        }
        KeybindCellKind::ResetAll => {
            screen.focus = if any_modified(&keymap.0) { KeybindsFocus::Answer(NO) } else { parts.last_row() };
        }
        KeybindCellKind::Answer(yes) => {
            screen.focus = parts.last_row();
            if *yes {
                keymap.0.reset_all(None);
            }
        }
        KeybindCellKind::Back => {
            rebinder.0.cancel();
            stack.0.close(root.0.as_str());
        }
        KeybindCellKind::Choice(choice) => match choice {
            Some(resolution) => {
                rebinder.resolve(&mut keymap, *resolution);
            }
            None => {
                rebinder.0.cancel();
            }
        },
    }
}
