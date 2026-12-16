//! The Wear view (inventory.md "Two views"): the player's own body in the world on the left third, which stays uncovered; a
//! column of equipment slots (`inv.slot_layout` rows) beside it; the items that fit the focused slot in a row; then the Carry
//! view's focused item and footer (`carry.rs`). Up and down go through the slots, left and right through the items; the main
//! verb wears the focused item in the focused slot, or takes it off there. The camera is the host's
//! ([`InventoryScreen::wear_slot`]).

use bevy_asset::AssetServer;
use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_picking::Pickable;
use bevy_picking::events::{PointerOut, PointerOver};
use bevy_time::{Real, Time};
use bevy_ui::ComputedNode;
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ActivateOnPress};
use sf_rpg::{RecordId, StackId};
use sf_ui_bevy::motion::{FeelFrom, UiFeelEvent};
use sf_ui_bevy::{GamepadFamily, InputMode, RichImages, ScreenStackRes, UiKeymap, UiLocalizer, UiScreenRoot};
use sf_ui_inventory::{GridFrame, GridRowBinding, Verb, VerbRow};

use crate::carry::{self, Detail, Footer, SMALL};
use crate::inventory::{
    ItemPicture, PictureRank, set_picture,
    GridPane, InventoryEvent, InventoryGridStyle, InventoryIntent, InventoryLayout, InventoryOutcome, InventoryScreen, SplitDialog, spawn_split, weight_text,
};
use crate::labels::ScreenLabels;
use crate::widgets::{ScreenColors, StatBar, classes, part};
use crate::{is_target, screen_of};

/// Where the slots start, percent of the width: the body has what is left of it.
// tunables: const (layout proportion of the shipped screen, as the Carry view's)
const BODY_WIDTH: f32 = 34.0;
/// The stage's node, its share of the screen's width: it reaches under the panel, whose scrim shades its right edge.
// tunables: const (layout proportion, as above)
pub const STAGE_SHARE: f32 = 0.55;
/// The height the column of slots shares out, and the gap in it, percent of the screen's height.
// tunables: const (layout proportion, as above)
const COLUMN: f32 = 84.0;
// tunables: const (layout proportion, as above)
const GAP: f32 = 0.4;

/// What the Wear view has focused. The Carry view's focus is the list's own: each keeps its place while the other shows.
#[derive(Clone, Debug, Default)]
pub struct WearState {
    slot: usize,
    item: Option<StackId>,
    /// The focused item's place in `fitting`, and the first one shown.
    index: usize,
    first: usize,
    fitting: Vec<StackId>,
    key: Option<(u64, usize)>,
    /// The slot under the pointer and the seconds until it is focused.
    hover: Option<(usize, f32)>,
    /// What moves the camera: nothing (the whole body), the mouse resting on a slot, or a slot the player chose.
    aim: Aim,
    /// The pointer left the slots: the seconds until the camera goes back to the whole body.
    leave: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Aim {
    #[default]
    Body,
    Mouse,
    Chosen,
}

impl InventoryScreen {
    /// There are slots to dress: the other view is offered.
    pub fn has_wear(&self) -> bool {
        self.layout != InventoryLayout::Window && !self.data.slots.is_empty()
    }

    /// The focused stack of the view that shows.
    pub fn focused(&self) -> Option<StackId> {
        if self.layout == InventoryLayout::Wear { self.wear.item } else { self.view.focus() }
    }

    /// A slot moves the camera: the mouse rests on it, or the player chose it with keys or pad. Otherwise the whole body shows.
    pub fn wear_aimed(&self) -> bool {
        self.wear.aim != Aim::Body
    }

    /// The focused slot's name (its `inv.slot_layout` id).
    pub fn wear_slot(&self) -> Option<&RecordId> {
        self.data.slots.get(self.wear.slot).map(|(id, _)| id)
    }

    /// Focuses the slot `id`, if there is one.
    pub fn focus_wear_slot(&mut self, id: &RecordId) {
        if let Some(i) = self.data.slots.iter().position(|(s, _)| s == id) {
            self.focus_slot(i);
        }
    }

    /// The player chose the slot `id` (as with keys or pad): it is focused and the camera goes to it.
    pub fn choose_wear_slot(&mut self, id: &RecordId) {
        self.focus_wear_slot(id);
        (self.wear.aim, self.wear.leave) = (Aim::Chosen, None);
    }

    /// The items that fit the focused slot, as shown.
    pub fn fitting(&self) -> &[StackId] {
        &self.wear.fitting
    }

    fn worn_in(&self, slot: &RecordId) -> Option<StackId> {
        self.view.rows().iter().find(|(_, r)| r.slots.contains(slot)).map(|(s, _)| *s)
    }

    /// What the focused slot wears.
    pub fn worn_here(&self) -> Option<StackId> {
        self.worn_in(self.wear_slot()?)
    }

    pub(crate) fn equip_verb(&self, stack: StackId) -> Option<&VerbRow> {
        self.data.category(&self.view.row(stack)?.info.category)?.verbs.iter().find(|v| v.verb == Verb::Equip)
    }

    /// Shows the other view, each on the place it was left.
    pub fn switch_view(&mut self) {
        if self.has_wear() {
            self.layout = if self.layout == InventoryLayout::Wear { InventoryLayout::Carry } else { InventoryLayout::Wear };
            // Each time it opens on the whole body; the focus mark stays on the last slot.
            (self.wear.hover, self.wear.leave, self.wear.aim) = (None, None, Aim::Body);
            self.end_repeat();
            // Back from "see all" of a slot: the character view returns to that slot.
            if self.layout == InventoryLayout::Wear
                && let Some(slot) = self.view.fit().cloned()
            {
                self.choose_wear_slot(&slot);
                self.view.set_fit(None);
            }
        }
    }

    /// "See all" on the focused slot of the Wear view: the bag opens showing only what fits that slot.
    pub fn see_all(&mut self) {
        if self.layout != InventoryLayout::Wear {
            return;
        }
        let Some(slot) = self.wear_slot().cloned() else { return };
        self.switch_view();
        self.view.set_fit(Some(slot));
    }

    /// Takes the slot's cut off the bag's list.
    pub fn clear_fit(&mut self) {
        self.view.set_fit(None);
    }

    /// The slot the bag is cut to and the word of it (`inv.slot_layout` label), if any.
    pub fn fit_slot(&self) -> Option<(&RecordId, &str)> {
        let slot = self.view.fit()?;
        let label = self.data.slots.iter().find(|(id, _)| id == slot).map_or("", |(_, l)| l.label.as_str());
        Some((slot, label))
    }

    fn focus_slot(&mut self, slot: usize) {
        if slot != self.wear.slot {
            (self.wear.slot, self.wear.item, self.wear.index, self.wear.first) = (slot, None, 0, 0);
        }
    }

    pub(crate) fn wear_nav(&mut self, dx: isize, dy: isize) {
        self.wear.aim = Aim::Chosen;
        self.wear.leave = None;
        let last = self.data.slots.len().saturating_sub(1);
        self.focus_slot(self.wear.slot.saturating_add_signed(dy).min(last));
        self.settle_wear();
        let last = self.wear.fitting.len().saturating_sub(1);
        self.wear.index = self.wear.index.saturating_add_signed(dx).min(last);
        self.wear.item = self.wear.fitting.get(self.wear.index).copied();
    }

    /// The focused item of a changed bag or slot: the same one, else the worn one, else the one at its place. The best come
    /// first, and wearing one moves none.
    pub(crate) fn settle_wear(&mut self) {
        self.wear.slot = self.wear.slot.min(self.data.slots.len().saturating_sub(1));
        let key = (self.view.rows().version(), self.wear.slot);
        if self.wear.key == Some(key) {
            return;
        }
        self.wear.key = Some(key);
        let Some(slot) = self.wear_slot().cloned() else { return };
        let mut fitting: Vec<(f64, String, StackId)> = self
            .view
            .rows()
            .iter()
            .filter(|(s, r)| r.info.fits.contains(&slot) && self.equip_verb(**s).is_some())
            .map(|(s, r)| {
                let big = self.data.category(&r.info.category).and_then(|c| r.info.stat(c.headline.as_ref()?.as_str()));
                (big.unwrap_or(0.0), r.info.name.clone(), *s)
            })
            .collect();
        fitting.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.0.cmp(&b.2.0)));
        let worn = self.worn_in(&slot);
        let wear = &mut self.wear;
        wear.fitting = fitting.into_iter().map(|f| f.2).collect();
        let item = wear.item.filter(|s| wear.fitting.contains(s)).or(worn);
        let place = item.and_then(|s| wear.fitting.iter().position(|f| *f == s));
        wear.index = place.unwrap_or(wear.index.min(wear.fitting.len().saturating_sub(1)));
        wear.item = wear.fitting.get(wear.index).copied();
    }

    /// The pointer is on `stack` of the row.
    pub(crate) fn wear_point_at(&mut self, stack: StackId) {
        if let Some(i) = self.wear.fitting.iter().position(|s| *s == stack) {
            (self.wear.index, self.wear.item) = (i, Some(stack));
        }
    }

    /// The main verb on the focused item, for the focused slot.
    pub(crate) fn wear_focused(&self) -> Option<InventoryIntent> {
        Some(InventoryIntent::Wear { stack: self.wear.item?, slot: self.wear_slot()?.clone() })
    }
}

/// A slot of the column.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WearSlotCell(pub usize);

#[derive(Debug)]
struct SlotCell {
    root: Entity,
    icon: Entity,
    /// What its icon node shows.
    picture: Option<ItemPicture>,
}

/// On the inventory's root while the Wear view shows: the nodes the host puts the body's stage and the dimming of the place on.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WearStage {
    /// Left of the screen, [`STAGE_SHARE`] of its width, full height, behind the panel.
    pub stage: Entity,
    /// Full screen, behind the stage's node.
    pub dim: Entity,
}

/// The Wear view's parts.
#[derive(Component, Debug)]
pub struct WearParts {
    column: Entity,
    slots: Vec<SlotCell>,
    slots_seen: Option<(u64, usize, Vec<RecordId>)>,
    slot_name: Entity,
    items: GridPane,
    stage: Entity,
    dim: Entity,
    detail: Detail,
    footer: Footer,
    load_seen: Option<u64>,
    reported: Option<(usize, Option<StackId>)>,
    count: SplitDialog,
}

impl WearParts {
    pub fn slot(&self, index: usize) -> Option<Entity> {
        self.slots.get(index).map(|s| s.root)
    }

    pub fn cell_of(&self, stack: StackId) -> Option<Entity> {
        self.items.cell_of(stack)
    }

    /// The focused item's name.
    pub fn name(&self) -> Entity {
        self.detail.name
    }

    pub fn hints(&self) -> [Entity; carry::HINTS] {
        self.footer.hint_roots()
    }

    /// The count dialog's panel.
    pub fn count_dialog(&self) -> Entity {
        self.count.root
    }

    /// The node the host puts the body's stage on: the left of the screen, full height, behind the panel.
    pub fn stage(&self) -> Entity {
        self.stage
    }

    /// The full-screen node behind the stage's, for the host to dim the place with.
    pub fn dim(&self) -> Entity {
        self.dim
    }
}

/// Builds the view under `root`; the second entity is what moves in on a switch.
pub(crate) fn spawn(commands: &mut Commands, root: Entity, labels: &ScreenLabels, colors: &ScreenColors) -> (WearParts, Entity) {
    let full = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() };
    let page = commands.spawn((part("sf-wear"), full.clone(), BackgroundColor(Color::NONE), ChildOf(root))).id();
    let wrapper = page;
    let root = page;
    let dim = commands.spawn((part("sf-wear-dim"), full.clone(), BackgroundColor(Color::NONE), Pickable::IGNORE, ChildOf(root))).id();
    // The body's stage: the host (`StageView`) draws the live body here.
    let stage = commands
        .spawn((
            part("sf-wear-stage"),
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(STAGE_SHARE * 100.0), height: Val::Percent(100.0), ..Node::default() },
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    // The dimming starts beside the body, with a soft edge.
    let edge = LinearGradient::to_right(vec![
        ColorStop::percent(colors.scrim.with_alpha(0.0), 0.0),
        ColorStop::percent(colors.scrim, 12.0),
        ColorStop::percent(colors.scrim, 100.0),
    ]);
    let column_of = |gap| Node { flex_direction: FlexDirection::Column, row_gap: Val::Vh(gap), ..Node::default() };
    let panel = commands
        .spawn((
            part("sf-wear-panel"),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(BODY_WIDTH),
                width: Val::Percent(100.0 - BODY_WIDTH),
                height: Val::Percent(100.0),
                padding: UiRect { left: Val::Vw(4.0), right: Val::Vw(4.0), top: Val::Vh(crate::slide::HEADER_ROOM), bottom: Val::Vh(4.0) },
                ..column_of(2.5)
            },
            BackgroundGradient::from(edge),
            ChildOf(root),
        ))
        .id();
    let inner = Node { flex_grow: 1.0, min_height: Val::Px(0.0), column_gap: Val::Vw(2.5), ..Node::default() };
    let body = commands.spawn((part("sf-wear-body"), inner, ChildOf(panel))).id();
    let column = commands.spawn((part("sf-wear-slots"), Node { flex_shrink: 0.0, ..column_of(GAP) }, ChildOf(body))).id();
    let right = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..column_of(1.6) };
    let right = commands.spawn((part("sf-wear-right"), right, ChildOf(body))).id();
    let slot_name = carry::text(commands, right, "sf-carry-tab-name", SMALL, colors.text);
    let strip = Node { flex_shrink: 0.0, height: Val::Vh(8.0), ..Node::default() };
    let strip = commands.spawn((part("sf-wear-items"), strip, ChildOf(right))).id();
    let items = GridPane::spawn_quiet(commands, strip, colors);
    items.hide_scrollbar(commands);
    let detail = carry::spawn_detail(commands, right, colors);
    let footer = Footer::spawn(commands, panel, colors);
    let parts = WearParts {
        column,
        slots: Vec::new(),
        slots_seen: None,
        slot_name,
        items,
        stage,
        dim,
        detail,
        footer,
        load_seen: None,
        reported: None,
        count: spawn_split(commands, root, labels, colors),
    };
    (parts, wrapper)
}

fn spawn_slot(commands: &mut Commands, column: Entity, index: usize, side: f32, colors: &ScreenColors) -> SlotCell {
    let root = commands
        .spawn((
            part("sf-wear-slot"),
            Node {
                width: Val::Vh(side),
                height: Val::Vh(side),
                padding: UiRect::all(Val::Vh(side * 0.12)),
                border: UiRect::left(Val::Px(3.0)),
                ..Node::default()
            },
            BackgroundColor(colors.plate),
            BorderColor::all(Color::NONE),
            bevy_ui_widgets::Button,
            ActivateOnPress,
            sf_ui_bevy::UiFocusable,
            WearSlotCell(index),
            ChildOf(column),
        ))
        .id();
    let fill = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() };
    let icon = commands.spawn((part("sf-wear-slot-icon"), fill, ImageNode::default(), Pickable::IGNORE, ChildOf(root))).id();
    SlotCell { root, icon, picture: None }
}

/// The pointer resting on a slot focuses it: crossing the column on the way to an item changes nothing.
pub(crate) fn rest_on_slot(time: Res<Time<Real>>, mut screens: Query<&mut InventoryScreen>) {
    for mut screen in &mut screens {
        if screen.count_dialog().is_some() {
            screen.wear.hover.take();
        }
        if let Some(left) = screen.wear.leave {
            let left = left - time.delta_secs();
            screen.wear.leave = (left > 0.0).then_some(left);
            if left <= 0.0 && screen.wear.aim == Aim::Mouse {
                screen.wear.aim = Aim::Body;
            }
        }
        let Some((slot, left)) = screen.wear.hover else { continue };
        let left = left - time.delta_secs();
        screen.wear.hover = (left > 0.0).then_some((slot, left));
        if left <= 0.0 {
            screen.focus_slot(slot);
            if screen.wear.aim == Aim::Body {
                screen.wear.aim = Aim::Mouse;
            }
        }
    }
}

pub(crate) fn on_slot_over(
    over: On<PointerOver>,
    cells: Query<&WearSlotCell>,
    parents: Query<&ChildOf>,
    style: Res<InventoryGridStyle>,
    mut screens: Query<&mut InventoryScreen>,
) {
    let Ok(cell) = cells.get(over.entity) else { return };
    let Some(root) = screen_of(over.entity, &parents, |e| screens.contains(e)) else { return };
    if let Ok(mut screen) = screens.get_mut(root) {
        screen.wear.hover = Some((cell.0, style.slot_hover));
        screen.wear.leave = None;
    }
}

pub(crate) fn on_slot_out(
    out: On<PointerOut>,
    cells: Query<&WearSlotCell>,
    parents: Query<&ChildOf>,
    style: Res<InventoryGridStyle>,
    mut screens: Query<&mut InventoryScreen>,
) {
    let Ok(cell) = cells.get(out.entity) else { return };
    let Some(root) = screen_of(out.entity, &parents, |e| screens.contains(e)) else { return };
    if let Ok(mut screen) = screens.get_mut(root) {
        screen.wear.hover.take_if(|(slot, _)| *slot == cell.0);
        // Over the next slot soon, or the camera goes back to the whole body.
        if screen.wear.aim == Aim::Mouse {
            screen.wear.leave = Some(style.slot_hover);
        }
    }
}

/// A press on the focused slot does what the footer says; on another one it focuses that one.
pub(crate) fn on_slot_press(
    press: On<Activate>,
    cells: Query<&WearSlotCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut InventoryScreen>,
    mut out: MessageWriter<InventoryEvent>,
) {
    let Ok(cell) = cells.get(press.entity) else { return };
    let Some(root) = screen_of(press.entity, &parents, |e| screens.contains(e)) else { return };
    let Ok(mut screen) = screens.get_mut(root) else { return };
    if screen.count_dialog().is_some() {
        return;
    }
    if screen.wear.slot != cell.0 {
        screen.wear.hover = None;
        (screen.wear.aim, screen.wear.leave) = (Aim::Chosen, None);
        screen.focus_slot(cell.0);
    } else if let Some(intent) = screen.wear_focused() {
        out.write(InventoryEvent { screen: root, intent });
    }
}

/// The slots, the row of items, the focused item and the footer of every open Wear view.
#[allow(clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)] // system parameters
pub(crate) fn sync_wear(
    mut commands: Commands,
    looks: (Res<ScreenColors>, Res<ScreenLabels>, Res<InventoryGridStyle>, Res<ScreenStackRes>),
    server: Option<Res<AssetServer>>,
    mut images: Option<ResMut<RichImages>>,
    localizer: Option<Res<UiLocalizer>>,
    keys: (Option<Res<UiKeymap>>, Option<Res<InputMode>>, Option<Res<GamepadFamily>>),
    computed: Query<&ComputedNode>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut InventoryScreen, &mut WearParts)>,
    mut nodes: Query<&mut Node>,
    mut bars: Query<&mut StatBar>,
    mut focus: ResMut<InputFocus>,
    mut out: MessageWriter<InventoryEvent>,
    mut feel: MessageWriter<UiFeelEvent>,
) {
    let (colors, labels, style, stack) = (&*looks.0, &*looks.1, &*looks.2, &*looks.3);
    let (server, localizer) = (server.as_deref(), localizer.as_deref());
    for (root, screen_root, mut screen, mut parts) in &mut screens {
        let (screen, parts) = (&mut *screen, &mut *parts);
        let height = computed.get(root).map_or(0.0, |n| n.size().y * n.inverse_scale_factor());
        if height <= 0.0 || screen.layout != InventoryLayout::Wear {
            continue;
        }
        let cells = style.quiet(height);
        screen.settle_wear();
        let now = (screen.wear.slot, screen.wear.item);

        // The column.
        let ids: Vec<RecordId> = screen.data.slots.iter().map(|(id, _)| id.clone()).collect();
        if parts.slots_seen.as_ref().is_none_or(|s| s.2 != ids) {
            for slot in parts.slots.drain(..) {
                commands.entity(slot.root).despawn();
            }
            #[allow(clippy::cast_precision_loss)] // a count of slots
            let n = ids.len().max(1) as f32;
            let side = ((COLUMN - GAP * (n - 1.0)) / n).min(cells.cell.y / height * 100.0);
            parts.slots = (0..ids.len()).map(|i| spawn_slot(&mut commands, parts.column, i, side, colors)).collect();
        }
        let seen = (screen.view.rows().version(), screen.wear.slot, ids);
        if parts.slots_seen.as_ref() != Some(&seen) {
            for (i, (slot, (id, layout))) in parts.slots.iter_mut().zip(&screen.data.slots).enumerate() {
                let (focused, worn) = (i == screen.wear.slot, screen.worn_in(id));
                let info = worn.and_then(|s| Some(&screen.view.row(s)?.info));
                let icon = info.and_then(|i| i.icon.clone()).or_else(|| layout.icon.clone());
                let image = icon.and_then(|icon| images.as_deref_mut()?.resolve(&icon, server));
                // It keeps its place without a picture too: a flight ends on it.
                let tint = if worn.is_some() { Color::WHITE } else { colors.muted };
                let rank = if focused { PictureRank::FocusedCell } else { PictureRank::Cell };
                set_picture(&mut commands, slot.icon, &mut slot.picture, info, image, (rank, tint));
                commands.entity(slot.root).insert((
                    classes("sf-wear-slot", &[("focused", focused), ("worn", worn.is_some())]),
                    BorderColor::all(if focused { colors.text } else { Color::NONE }),
                ));
            }
            let word = screen.data.slots.get(screen.wear.slot).map(|(_, l)| carry::words(localizer, &l.label));
            commands.entity(parts.slot_name).insert(Text::new(word.unwrap_or_default()));
            parts.slots_seen = Some(seen);
        }

        // The row: as many as fit, with the focused one among them.
        let room = parts.items.fit_row(&mut commands, &computed, cells);
        let wear = &mut screen.wear;
        wear.first = wear.first.min(wear.index).max((wear.index + 1).saturating_sub(room)).min(wear.fitting.len().saturating_sub(room));
        let shown: Vec<StackId> = wear.fitting.iter().skip(wear.first).take(room).copied().collect();
        let empty = shown.is_empty();
        let frame = GridFrame {
            rows: if empty { Vec::new() } else { vec![GridRowBinding { slot: 0, row: 0, offset: 0.0, rebind: true, stacks: shown }] },
            released: if empty { vec![0] } else { Vec::new() },
            columns: room,
            len: wear.fitting.len(),
            content_extent: cells.cell.y,
            scroll: 0.0,
            focus: wear.item.map(|s| (wear.index - wear.first, s)),
            thumb: None,
        };
        let frame_was = parts.items.frame_at();
        let cell = parts.items.bind(&mut commands, &mut nodes, images.as_deref_mut(), server, colors, &frame, &screen.view, None);

        if parts.reported != Some(now) {
            if let Some((slot, _)) = parts.reported {
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                let mut event = UiFeelEvent::new("inventory.focus", parts.items.focus_frame());
                event.variant = now.1.and_then(|s| screen.feel_variant(s));
                if let (true, Some(was), Some(at)) = (slot == now.0, frame_was, parts.items.frame_at()) {
                    event.from = FeelFrom::Offset(was - at);
                }
                feel.write(event);
            }
            parts.reported = Some(now);
            screen.refused.take_if(|(s, _)| Some(*s) != now.1);
            screen.compare = None;
            if let Some(stack) = now.1 {
                screen.view.seen(stack);
            }
            out.write(InventoryEvent { screen: root, intent: InventoryIntent::Focused(now.1) });
        }
        for (stack, variant, outcome) in screen.take_answers() {
            let item = parts.items.icon_of(stack);
            let slot = parts.slots.get(screen.wear.slot).map(|s| s.icon);
            let (action, on) = match outcome {
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                InventoryOutcome::Equipped => ("inventory.equip", slot),
                // content: code (as above)
                InventoryOutcome::TakenOff => ("inventory.take_off", item),
                // content: code (as above)
                InventoryOutcome::Used => ("inventory.use", item),
                // content: code (as above)
                InventoryOutcome::Dropped => ("inventory.drop", item),
                // content: code (as above)
                InventoryOutcome::Refused(_) => ("inventory.refuse", item),
            };
            let mut event = UiFeelEvent::new(action, on);
            event.variant = variant;
            event.from = FeelFrom::Node(item.unwrap_or(parts.detail.picture));
            feel.write(event);
        }

        let words_for = |key: &str| carry::words(localizer, key);
        parts.detail.sync(&mut commands, screen, &words_for, labels, colors, &mut nodes, images.as_deref_mut(), server);
        let load = screen.view.encumbrance();
        if parts.load_seen != Some(load.carried.to_bits()) {
            parts.load_seen = Some(load.carried.to_bits());
            commands.entity(parts.footer.weight_text).insert(Text::new(weight_text(labels, load)));
            if let Ok(mut bar) = bars.get_mut(parts.footer.weight_bar) {
                #[allow(clippy::cast_possible_truncation)] // bars are f32; carried weights are small
                let (current, max) = (load.carried as f32, load.capacity.unwrap_or(0.0) as f32);
                bar.set_if_neq(StatBar { current, max, kind: "encumbrance".into() });
            }
        }
        parts.count.sync_count(&mut commands, &mut nodes, &mut bars, screen, labels);
        let glyph = carry::glyphs(keys.0.as_deref(), keys.1.as_deref(), keys.2.as_deref());
        parts.footer.sync(&mut commands, &mut nodes, screen, labels, localizer, &glyph);

        if is_target(stack, screen_root)
            && let Some(wanted) = if screen.count_dialog().is_some() { Some(parts.count.ok) } else { cell.or_else(|| parts.slot(screen.wear.slot)) }
            && focus.get() != Some(wanted)
        {
            focus.set(wanted, FocusCause::Navigated);
        }
    }
}
