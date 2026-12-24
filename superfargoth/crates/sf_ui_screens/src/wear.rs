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
use bevy_picking::events::{PointerOut, PointerOver, PointerPress};
use bevy_picking::pointer::PointerButton;
use bevy_time::{Real, Time};
use bevy_ui::ComputedNode;
use bevy_ui::prelude::*;
use bevy_ui_widgets::Activate;
use sf_rpg::{RecordId, StackId};
use sf_ui_bevy::motion::{FeelFrom, UiFeelEvent};
use sf_ui_bevy::{GamepadFamily, InputMode, RichImages, ScreenStackRes, UiKeymap, UiLocalizer, UiScreenRoot};
use sf_ui_inventory::{GridFrame, GridRowBinding, ItemRow, Verb, VerbRow};

use crate::carry::{self, Detail, Footer, SMALL};
use crate::inventory::{
    ItemPicture, PictureRank, set_picture,
    GridPane, InventoryEvent, InventoryGridStyle, InventoryIntent, InventoryLayout, InventoryOutcome, InventoryScreen, SplitDialog, spawn_split, weight_text,
};
use crate::labels::ScreenLabels;
use crate::wear_drag::Grab;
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
pub(crate) const GAP: f32 = 0.4;

/// The detail panel's picture box and the picture in it, percent of the screen's height: what the panel needs, the "All"
/// entry's grid takes the rest of the column.
// tunables: const (layout proportion, as above)
const DETAIL_STAGE: f32 = 12.0;
// tunables: const (layout proportion, as above)
const DETAIL_PICTURE: f32 = 10.0;
/// The row's height in the other entries.
// tunables: const (layout proportion, as above)
const ROW_HEIGHT: f32 = 8.0;

/// The "All" entry's list of wearables and its scroll: a virtual grid over a plain list, drawn by the same cells and
/// scrollbar as the bag's.
#[derive(Clone, Debug, Default)]
pub(crate) struct AllList {
    /// The members, sorted by id: the list is arranged again only when this changes (or the entry is entered), so wearing a
    /// piece moves none.
    set: Vec<StackId>,
    fresh: bool,
    scroll: f32,
    glide: Option<f32>,
    thumb: Option<(f32, f32)>,
    /// The focus row is brought into view at the next frame (keys, entering).
    follow: bool,
    viewport: f32,
    content: f32,
    pitch: f32,
}

impl AllList {
    pub(crate) fn thumb(&self) -> Option<(f32, f32)> {
        self.thumb
    }

    /// The whole rows the window shows.
    #[cfg(test)]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a row count
    pub(crate) fn rows_in_view(&self) -> usize {
        if self.pitch > 0.0 { (self.viewport / self.pitch).floor() as usize } else { 0 }
    }

    pub(crate) fn scroll_thumb_to(&mut self, start: f32) {
        if let Some((_, length)) = self.thumb {
            self.glide = None;
            self.scroll = start.clamp(0.0, 1.0 - length) * self.content;
        }
    }

    /// The wheel with a little inertia, as the bag's.
    pub(crate) fn glide_lines(&mut self, lines: f32) {
        let max = (self.content - self.viewport).max(0.0);
        self.glide = Some((self.glide.unwrap_or(self.scroll) + lines * self.pitch).clamp(0.0, max));
    }

    /// By `pages` times the window's height, at once (a stick is smooth by itself).
    pub(crate) fn scroll_pages(&mut self, pages: f32) {
        self.glide = None;
        self.scroll = (self.scroll + pages * self.viewport).clamp(0.0, (self.content - self.viewport).max(0.0));
    }

    pub(crate) fn advance(&mut self, dt: f32, ease: f32) {
        let Some(target) = self.glide else { return };
        let left = target - self.scroll;
        if ease <= 0.0 || left.abs() < 0.5 {
            self.glide = None;
            self.scroll = target;
        } else {
            self.scroll += left * (1.0 - (-dt / ease).exp());
        }
    }

    /// The grid rows in the window: only these are bound to cells, however long the list is.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // row counts and offsets
    pub(crate) fn frame(&mut self, list: &[StackId], columns: usize, pitch: f32, focus: Option<(usize, StackId)>) -> GridFrame {
        let columns = columns.max(1);
        let rows = list.len().div_ceil(columns);
        let (viewport, content) = (self.viewport, rows as f32 * pitch);
        (self.pitch, self.content) = (pitch, content);
        let mut frame = GridFrame { rows: Vec::new(), released: Vec::new(), columns, len: list.len(), content_extent: content, scroll: 0.0, focus, thumb: None };
        if pitch <= 0.0 || viewport <= 0.0 {
            return frame;
        }
        if std::mem::take(&mut self.follow)
            && let Some((i, _)) = focus
        {
            let top = (i / columns) as f32 * pitch;
            if top < self.scroll {
                self.scroll = top;
            } else if top + pitch > self.scroll + viewport {
                self.scroll = top + pitch - viewport;
            }
        }
        self.scroll = self.scroll.clamp(0.0, (content - viewport).max(0.0));
        let pool = (viewport / pitch).ceil() as usize + 2;
        let first = (self.scroll / pitch).floor() as usize;
        let end = (((self.scroll + viewport) / pitch).ceil() as usize).min(rows);
        for row in first..end {
            let stacks = list[row * columns..((row + 1) * columns).min(list.len())].to_vec();
            frame.rows.push(GridRowBinding { slot: row % pool, row, offset: row as f32 * pitch - self.scroll, rebind: true, stacks });
        }
        frame.released = (0..pool).filter(|s| !frame.rows.iter().any(|b| b.slot == *s)).collect();
        frame.scroll = self.scroll;
        self.thumb = (content > viewport).then(|| (self.scroll / content, viewport / content));
        frame.thumb = self.thumb;
        frame
    }
}

/// What the Wear view has focused. The Carry view's focus is the list's own: each keeps its place while the other shows.
#[derive(Clone, Debug, Default)]
pub struct WearState {
    pub(crate) slot: usize,
    item: Option<StackId>,
    /// The focused item's place in `fitting`, and the first one shown.
    index: usize,
    first: usize,
    fitting: Vec<StackId>,
    key: Option<(u64, usize)>,
    /// The slot under the pointer and the seconds until it is focused.
    pub(crate) hover: Option<(usize, f32)>,
    /// What the camera looks at: the whole body, or the slot the player chose (keys, pad, a click, the mouse resting on it).
    aim: Aim,
    /// The "All" entry's list.
    pub(crate) all: AllList,
    /// The mouse press that is going on (`wear_drag.rs`), and the pictures of drags that are over.
    pub(crate) grab: Option<Grab>,
    pub(crate) ghosts: Vec<Entity>,
    /// The places the body covers on the stage's node (the host's last answer).
    pub(crate) body: crate::wear_drag::BodyPlaces,
}

impl WearState {
    /// A slot is hovered and not chosen yet, or the long list glides.
    pub(crate) fn waits(&self) -> bool {
        self.hover.is_some() || self.all.glide.is_some()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Aim {
    #[default]
    Body,
    Chosen,
}

impl InventoryScreen {
    /// There are slots to dress: the other view is offered.
    pub fn has_wear(&self) -> bool {
        self.layout != InventoryLayout::Window && self.data.slots.iter().any(|(_, l)| !l.all)
    }

    /// The focused entry is the one that lists every wearable and shows the whole body (`SlotLayout::all`).
    pub fn on_all(&self) -> bool {
        self.data.slots.get(self.wear.slot).is_some_and(|(_, l)| l.all)
    }

    /// The focused stack of the view that shows.
    pub fn focused(&self) -> Option<StackId> {
        if self.layout == InventoryLayout::Wear { self.wear.item } else { self.view.focus() }
    }

    /// The player chose a slot since the view opened, and the camera looks at it. Otherwise the whole body shows.
    pub fn wear_aimed(&self) -> bool {
        self.wear.aim != Aim::Body && !self.on_all()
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
        self.wear.aim = Aim::Chosen;
    }

    /// The items that fit the focused slot, as shown.
    pub fn fitting(&self) -> &[StackId] {
        &self.wear.fitting
    }

    fn worn_in(&self, slot: &RecordId) -> Option<StackId> {
        self.view.rows().iter().find(|(_, r)| r.slots.contains(slot)).map(|(s, _)| *s)
    }

    /// What slot number `index` wears.
    pub(crate) fn worn_at(&self, index: usize) -> Option<StackId> {
        self.worn_in(&self.data.slots.get(index)?.0)
    }

    /// What the focused slot wears; in the "All" entry, the focused piece when it is worn.
    pub fn worn_here(&self) -> Option<StackId> {
        if self.on_all() {
            return self.wear.item.filter(|s| self.view.row(*s).is_some_and(ItemRow::is_equipped));
        }
        self.worn_in(self.wear_slot()?)
    }

    /// The slot `stack` goes to from the "All" entry: the one it is worn in, else the first free slot it fits, else the first.
    pub(crate) fn target_slot(&self, stack: StackId) -> Option<RecordId> {
        let row = self.view.row(stack)?;
        if let Some(slot) = row.slots.first() {
            return Some(slot.clone());
        }
        let fits = || self.data.slots.iter().filter(|(id, l)| !l.all && row.info.fits.contains(id)).map(|(id, _)| id);
        fits().find(|id| self.worn_in(id).is_none()).or_else(|| fits().next()).cloned()
    }

    /// The slot the focused item is for: the focused slot, or in the "All" entry the one the item goes to.
    pub fn wear_target(&self) -> Option<RecordId> {
        if self.on_all() { self.target_slot(self.wear.item?) } else { self.wear_slot().cloned() }
    }

    pub(crate) fn equip_verb(&self, stack: StackId) -> Option<&VerbRow> {
        self.data.category(&self.view.row(stack)?.info.category)?.verbs.iter().find(|v| v.verb == Verb::Equip)
    }

    /// Shows the other view, each on the place it was left.
    pub fn switch_view(&mut self) {
        if self.has_wear() {
            self.layout = if self.layout == InventoryLayout::Wear { InventoryLayout::Carry } else { InventoryLayout::Wear };
            // Each time it opens on the whole body; the focus mark stays on the last slot.
            (self.wear.hover, self.wear.aim) = (None, Aim::Body);
            self.wear.all.fresh = true;
            self.end_repeat();
            self.end_grab();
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
        // The "All" entry is not a slot: R is not offered there.
        if self.on_all() {
            return;
        }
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

    pub(crate) fn focus_slot(&mut self, slot: usize) {
        if slot != self.wear.slot {
            (self.wear.slot, self.wear.item, self.wear.index, self.wear.first) = (slot, None, 0, 0);
            // The "All" entry is arranged again when it is entered, and shows its focus.
            (self.wear.all.fresh, self.wear.all.follow) = (true, true);
        }
    }

    pub(crate) fn wear_nav(&mut self, dx: isize, dy: isize) {
        self.wear.aim = Aim::Chosen;
        self.wear.all.follow = true;
        let last = self.data.slots.len().saturating_sub(1);
        self.focus_slot(self.wear.slot.saturating_add_signed(dy).min(last));
        self.settle_wear();
        let last = self.wear.fitting.len().saturating_sub(1);
        self.wear.index = self.wear.index.saturating_add_signed(dx).min(last);
        self.wear.item = self.wear.fitting.get(self.wear.index).copied();
    }

    /// The focused item of a changed bag or slot: the same one, else the worn one, else the one at its place. The best come
    /// first, and wearing one moves none.
    pub fn settle_wear(&mut self) {
        self.wear.slot = self.wear.slot.min(self.data.slots.len().saturating_sub(1));
        let key = (self.view.rows().version(), self.wear.slot);
        if self.wear.key == Some(key) {
            return;
        }
        self.wear.key = Some(key);
        if self.on_all() {
            self.settle_all();
            return;
        }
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

    /// The "All" entry's list: every wearable of the bag and the body, grouped by the slots in their order, worn pieces first
    /// in each group. It keeps its order while the same pieces are in it (wearing one moves none).
    fn settle_all(&mut self) {
        let slots: Vec<RecordId> = self.data.slots.iter().filter(|(_, l)| !l.all).map(|(id, _)| id.clone()).collect();
        let mut members: Vec<(usize, bool, f64, String, StackId)> = self
            .view
            .rows()
            .iter()
            .filter(|(s, _)| self.equip_verb(**s).is_some())
            .filter_map(|(s, r)| {
                let group = slots.iter().position(|id| r.info.fits.contains(id))?;
                let big = self.data.category(&r.info.category).and_then(|c| r.info.stat(c.headline.as_ref()?.as_str()));
                Some((group, !r.is_equipped(), -big.unwrap_or(0.0), r.info.name.clone(), *s))
            })
            .collect();
        let mut ids: Vec<StackId> = members.iter().map(|m| m.4).collect();
        ids.sort_by_key(|s| s.0);
        let wear = &mut self.wear;
        if wear.all.fresh || wear.all.set != ids {
            members.sort_by(|a, b| {
                (a.0, a.1).cmp(&(b.0, b.1)).then_with(|| a.2.total_cmp(&b.2)).then_with(|| a.3.cmp(&b.3)).then_with(|| a.4.0.cmp(&b.4.0))
            });
            wear.fitting = members.into_iter().map(|m| m.4).collect();
            (wear.all.set, wear.all.fresh) = (ids, false);
        }
        let place = wear.item.and_then(|s| wear.fitting.iter().position(|f| *f == s));
        wear.index = place.unwrap_or(wear.index.min(wear.fitting.len().saturating_sub(1)));
        wear.item = wear.fitting.get(wear.index).copied();
    }

    /// The whole rows the "All" grid shows.
    #[cfg(test)]
    pub(crate) fn all_rows(&self) -> usize {
        self.wear.all.rows_in_view()
    }

    /// The scrollbar's bar of the focused entry's list.
    pub(crate) fn list_thumb(&self) -> Option<(f32, f32)> {
        if self.layout == InventoryLayout::Wear && self.on_all() { self.wear.all.thumb() } else { self.grid.thumb() }
    }

    /// A dragged scrollbar of the focused entry's list.
    pub(crate) fn list_thumb_to(&mut self, start: f32) {
        if self.layout == InventoryLayout::Wear && self.on_all() {
            self.wear.all.scroll_thumb_to(start);
        } else {
            self.grid.scroll_thumb_to(start);
        }
    }

    /// The pointer is on `stack` of the row.
    pub(crate) fn wear_point_at(&mut self, stack: StackId) {
        if let Some(i) = self.wear.fitting.iter().position(|s| *s == stack) {
            (self.wear.index, self.wear.item) = (i, Some(stack));
        }
    }

    /// Takes off what slot number `index` wears: nothing for an empty slot.
    pub(crate) fn take_off_intent(&self, index: usize) -> Option<InventoryIntent> {
        let slot = self.data.slots.get(index)?.0.clone();
        Some(InventoryIntent::Wear { stack: self.worn_in(&slot)?, slot })
    }

    /// Takes off what the focused slot wears (X, pad left stick click).
    pub(crate) fn take_off_here(&self) -> Option<InventoryIntent> {
        if self.on_all() {
            let stack = self.worn_here()?;
            return Some(InventoryIntent::Wear { stack, slot: self.view.row(stack)?.slots.first()?.clone() });
        }
        self.take_off_intent(self.wear.slot)
    }

    /// The main verb on the focused item, for the focused slot.
    pub(crate) fn wear_focused(&self) -> Option<InventoryIntent> {
        let stack = self.wear.item?;
        let slot = if self.on_all() { self.target_slot(stack)? } else { self.wear_slot()?.clone() };
        Some(InventoryIntent::Wear { stack, slot })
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
    /// The screen's full-screen node behind both pages (it stays when they slide): the host dims the place on it.
    pub dim: Entity,
}

/// The Wear view's parts.
#[derive(Component, Debug)]
pub struct WearParts {
    column: Entity,
    slots: Vec<SlotCell>,
    #[allow(clippy::type_complexity)] // what the column shows: version, focused slot, slots, the drag and the slot under it
    slots_seen: Option<(u64, usize, Vec<RecordId>, Option<(StackId, Option<usize>)>)>,
    slot_name: Entity,
    items: GridPane,
    /// The node the row or the "All" grid sits in, and which of the two it is made for.
    strip: Entity,
    /// The list and what it says of the focused item: where a worn piece is dropped to come off.
    right: Entity,
    all_shown: Option<bool>,
    stage: Entity,
    /// The marker on the focused slot, and where it stands: the slot's index, and the side of a slot (percent of the height).
    mark: Entity,
    marked: Option<usize>,
    side: f32,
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

    pub(crate) fn column(&self) -> Entity {
        self.column
    }

    /// The column of the list and the focused item.
    pub(crate) fn list_side(&self) -> Entity {
        self.right
    }

    pub fn cell_of(&self, stack: StackId) -> Option<Entity> {
        self.items.cell_of(stack)
    }

    /// The cells the list has bound to a piece now (a window, however long the list).
    #[cfg(test)]
    pub(crate) fn bound_cells(&self) -> usize {
        self.items.bound_count()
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
}

/// Builds the view under `root`; the second entity is what moves in on a switch.
pub(crate) fn spawn(commands: &mut Commands, root: Entity, labels: &ScreenLabels, colors: &ScreenColors) -> (WearParts, Entity) {
    let full = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() };
    let page = commands.spawn((part("sf-wear"), full.clone(), BackgroundColor(Color::NONE), ChildOf(root))).id();
    let wrapper = page;
    let root = page;
    // The body's stage: the host (`StageView`) draws the live body here.
    let stage = commands
        .spawn((
            part("sf-wear-stage"),
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(STAGE_SHARE * 100.0), height: Val::Percent(100.0), ..Node::default() },
            // The mouse takes worn pieces off the body here (`wear_drag.rs`).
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
            // Its empty left edge lies over the stage, which takes the mouse.
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    let inner = Node { flex_grow: 1.0, min_height: Val::Px(0.0), column_gap: Val::Vw(2.5), ..Node::default() };
    let body = commands.spawn((part("sf-wear-body"), inner, ChildOf(panel))).id();
    let column = commands.spawn((part("sf-wear-slots"), Node { flex_shrink: 0.0, ..column_of(GAP) }, ChildOf(body))).id();
    // The mark of the slot the player is in: one node that moves; its look (colour, width, which sides) is the theme's.
    let mark = commands
        .spawn((
            part("sf-wear-mark"),
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), display: Display::None, ..Node::default() },
            ZIndex(1),
            Pickable::IGNORE,
            ChildOf(column),
        ))
        .id();
    let right = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..column_of(1.6) };
    let right = commands.spawn((part("sf-wear-right"), right, ChildOf(body))).id();
    let slot_name = carry::text(commands, right, "sf-carry-tab-name", SMALL, colors.text);
    let strip = Node { flex_shrink: 0.0, height: Val::Vh(ROW_HEIGHT), ..Node::default() };
    let strip = commands.spawn((part("sf-wear-items"), strip, ChildOf(right))).id();
    let mut items = GridPane::spawn_quiet(commands, strip, colors);
    // A press may become a drag: a piece goes on when the button comes up.
    items.answer_release();
    items.hide_scrollbar(commands);
    let detail = carry::spawn_detail(commands, right, colors);
    carry::compact_detail(commands, &detail, DETAIL_STAGE, DETAIL_PICTURE);
    let footer = Footer::spawn(commands, panel, colors);
    let parts = WearParts {
        column,
        slots: Vec::new(),
        slots_seen: None,
        slot_name,
        items,
        strip,
        right,
        all_shown: None,
        stage,
        mark,
        marked: None,
        side: 0.0,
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
            // The border only keeps the room the mark's bar used to take: the mark is its own node.
            BorderColor::all(Color::NONE),
            bevy_ui_widgets::Button,
            sf_ui_bevy::UiFocusable,
            WearSlotCell(index),
            ChildOf(column),
        ))
        .id();
    let fill = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() };
    let icon = commands.spawn((part("sf-wear-slot-icon"), fill, ImageNode::default(), Pickable::IGNORE, ChildOf(root))).id();
    SlotCell { root, icon, picture: None }
}

/// The pointer resting on a slot chooses it, and it stays chosen when the pointer goes on to its items (owner 2026-12-16).
/// Crossing the column on the way there changes nothing.
pub(crate) fn rest_on_slot(time: Res<Time<Real>>, mut screens: Query<&mut InventoryScreen>) {
    for mut screen in &mut screens {
        // The camera and the list stay as they are during a drag.
        if screen.dragged().is_some() {
            continue;
        }
        if screen.count_dialog().is_some() {
            screen.wear.hover.take();
        }
        let Some((slot, left)) = screen.wear.hover else { continue };
        let left = left - time.delta_secs();
        screen.wear.hover = (left > 0.0).then_some((slot, left));
        if left <= 0.0 {
            screen.wear.aim = Aim::Chosen;
            screen.focus_slot(slot);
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
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.dragged().is_none()
    {
        screen.wear.hover = Some((cell.0, style.slot_hover));
    }
}

pub(crate) fn on_slot_out(
    out: On<PointerOut>,
    cells: Query<&WearSlotCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut InventoryScreen>,
) {
    let Ok(cell) = cells.get(out.entity) else { return };
    let Some(root) = screen_of(out.entity, &parents, |e| screens.contains(e)) else { return };
    if let Ok(mut screen) = screens.get_mut(root) {
        screen.wear.hover.take_if(|(slot, _)| *slot == cell.0);
    }
}

/// A click on a slot selects it, and keeps the camera on it: it never changes what is worn (an item of the row does that).
/// A right press also takes off what the slot wears.
pub(crate) fn on_slot_press(
    press: On<Activate>,
    cells: Query<&WearSlotCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut InventoryScreen>,
) {
    let Ok(cell) = cells.get(press.entity) else { return };
    let Some(root) = screen_of(press.entity, &parents, |e| screens.contains(e)) else { return };
    let Ok(mut screen) = screens.get_mut(root) else { return };
    if screen.count_dialog().is_none() && !screen.drag_spent() {
        screen.wear.hover = None;
        screen.wear.aim = Aim::Chosen;
        screen.focus_slot(cell.0);
    }
}

/// A right press on a slot takes off what it wears.
pub(crate) fn on_slot_right_press(
    press: On<PointerPress>,
    cells: Query<&WearSlotCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut InventoryScreen>,
    mut out: MessageWriter<InventoryEvent>,
) {
    if press.button != PointerButton::Secondary {
        return;
    }
    let Ok(cell) = cells.get(press.entity) else { return };
    let Some(root) = screen_of(press.entity, &parents, |e| screens.contains(e)) else { return };
    let Ok(screen) = screens.get_mut(root) else { return };
    // During a drag the right button only cancels it.
    if screen.count_dialog().is_none()
        && !screen.drag_spent()
        && let Some(intent) = screen.take_off_intent(cell.0)
    {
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
    for (root, screen_root, mut held_screen, mut parts) in &mut screens {
        // Its slot, row and answers settle and are drawn right here; only a new focus is told on, below.
        let (screen, parts) = (held_screen.bypass_change_detection(), &mut *parts);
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
            (parts.side, parts.marked) = (side, None);
        }
        let drag = screen.drag_seen();
        let seen = (screen.view.rows().version(), screen.wear.slot, ids, drag);
        if parts.slots_seen.as_ref() != Some(&seen) {
            for (i, (slot, (id, layout))) in parts.slots.iter_mut().zip(&screen.data.slots).enumerate() {
                let (focused, worn) = (i == screen.wear.slot, screen.worn_in(id));
                let info = worn.and_then(|s| Some(&screen.view.row(s)?.info));
                let icon = info.and_then(|i| i.icon.clone()).or_else(|| layout.icon.clone());
                let image = icon.and_then(|icon| images.as_deref_mut()?.resolve(&icon, server));
                // It keeps its place without a picture too: a flight ends on it.
                let tint = if worn.is_some() || layout.all { Color::WHITE } else { colors.muted };
                let rank = if focused { PictureRank::FocusedCell } else { PictureRank::Cell };
                set_picture(&mut commands, slot.icon, &mut slot.picture, info, image, (rank, tint));
                // During a drag the slots that take the piece stand out, the others step back.
                let fits = drag.and_then(|(s, _)| screen.view.row(s)).map(|row| screen.slot_fits(i, row));
                let (takes, aside) = (fits == Some(true), fits == Some(false));
                let over = takes && drag.is_some_and(|(_, over)| over == Some(i));
                let tint = if aside { colors.muted } else { tint };
                commands.entity(slot.icon).entry::<ImageNode>().and_modify(move |mut image| image.color = tint);
                let states = [("focused", focused), ("worn", worn.is_some()), ("takes", takes), ("aside", aside), ("over", over)];
                commands.entity(slot.root).insert(classes("sf-wear-slot", &states));
            }
            let word = screen.data.slots.get(screen.wear.slot).map(|(_, l)| carry::words(localizer, &l.label));
            commands.entity(parts.slot_name).insert(Text::new(word.unwrap_or_default()));
            parts.slots_seen = Some(seen);
        }

        // The mark stands on the slot the player is in, and glides there from the one it left (its `ui.feel` row).
        let slot = screen.wear.slot;
        if parts.marked != Some(slot) && !parts.slots.is_empty() {
            #[allow(clippy::cast_precision_loss)] // a count of slots
            let (pitch, at) = (parts.side + GAP, slot as f32);
            if let Ok(mut node) = nodes.get_mut(parts.mark) {
                node.display = Display::Flex;
                node.top = Val::Vh(pitch * at);
                (node.width, node.height) = (Val::Vh(parts.side), Val::Vh(parts.side));
            }
            if let Some(was) = parts.marked {
                #[allow(clippy::cast_precision_loss)]
                let step = (was as f32 - at) * pitch / 100.0 * height;
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                let mut event = UiFeelEvent::new("inventory.mark", Some(parts.mark));
                event.from = FeelFrom::Offset(bevy_math::Vec2::new(0.0, step));
                feel.write(event);
            }
            parts.marked = Some(slot);
        }

        // The "All" entry has a grid with the bag's scrollbar where the others have a row.
        let all = screen.on_all();
        if parts.all_shown != Some(all)
            && let Ok(mut node) = nodes.get_mut(parts.strip)
        {
            // The grid grows into what the column has left (never less than the row); the row has its own height.
            if all {
                (node.height, node.min_height, node.flex_grow, node.flex_basis) = (Val::Auto, Val::Vh(ROW_HEIGHT), 1.0, Val::Px(0.0));
            } else {
                (node.height, node.min_height, node.flex_grow, node.flex_basis) = (Val::Vh(ROW_HEIGHT), Val::Auto, 0.0, Val::Auto);
            }
            parts.items.show_scrollbar(&mut nodes, all);
            parts.all_shown = Some(all);
            screen.wear.all.follow = true;
        }
        // The row: as many as fit, with the focused one among them; or the grid's window.
        let room = parts.items.fit_row(&mut commands, &computed, cells);
        let wear = &mut screen.wear;
        let frame = if all {
            wear.all.viewport = computed.get(parts.items.viewport).map_or(0.0, |n| n.size().y * n.inverse_scale_factor());
            wear.all.frame(&wear.fitting, room, cells.cell.y + cells.gap, wear.item.map(|s| (wear.index, s)))
        } else {
            wear.first = wear.first.min(wear.index).max((wear.index + 1).saturating_sub(room)).min(wear.fitting.len().saturating_sub(room));
            let shown: Vec<StackId> = wear.fitting.iter().skip(wear.first).take(room).copied().collect();
            let empty = shown.is_empty();
            GridFrame {
                rows: if empty { Vec::new() } else { vec![GridRowBinding { slot: 0, row: 0, offset: 0.0, rebind: true, stacks: shown }] },
                // The grid's other rows, when the "All" entry had them, go.
                released: (usize::from(!empty)..parts.items.pool_len().max(1)).collect(),
                columns: room,
                len: wear.fitting.len(),
                content_extent: cells.cell.y,
                scroll: 0.0,
                focus: wear.item.map(|s| (wear.index - wear.first, s)),
                thumb: None,
            }
        };
        let frame_was = parts.items.frame_at();
        let cell = parts.items.bind(&mut commands, &mut nodes, images.as_deref_mut(), server, colors, &frame, &screen.view, None);

        let told_on = parts.reported != Some(now);
        if told_on {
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
            // A drop can choose another slot than the one the list is for.
            let worn = screen.view.row(stack).map(|r| r.slots.clone()).unwrap_or_default();
            let target = screen.wear_target().filter(|t| worn.is_empty() || worn.contains(t)).or_else(|| worn.first().cloned()).and_then(|t| screen.data.slots.iter().position(|(id, _)| *id == t)).unwrap_or(screen.wear.slot);
            let slot = parts.slots.get(target).map(|s| s.icon);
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
        parts.detail.sync(&mut commands, &carry::Shown::of(screen, labels), &words_for, labels, colors, &mut nodes, images.as_deref_mut(), server);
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
        if told_on {
            held_screen.set_changed();
        }
    }
}
