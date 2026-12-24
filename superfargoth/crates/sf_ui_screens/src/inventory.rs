//! The inventory screen (ui.md U5) over `sf_ui_inventory`: tabs, a virtual icon grid
//! ([`sf_ui_inventory::InventoryGrid`]), drag and drop with a focus equivalent, the split
//! dialog, tooltips with compare-with-equipped, and the encumbrance bar.
//!
//! The grid keeps a pool of row widgets (a few more than fit the viewport) and rebinds a cell
//! only when its stack, that stack's row version or its focus/held state changes, so a
//! thousand stacks cost a few dozen nodes and scrolling touches only the rows that enter.
//!
//! The game owns the loadout: this screen sends [`InventoryEvent`]s (use, split, merge, focus)
//! and the game answers with commands to its host, a re-sync of the view, the split picker
//! ([`InventoryScreen::open_split`]) or the comparison ([`InventoryScreen::compare`]).
//!
//! Input: the d-pad moves in the grid, LB/RB switch tabs, A uses, X opens the split dialog,
//! Y picks a stack up and A on another stack drops it there (merge), B cancels, then closes.
//! The Carry view (`carry.rs`) takes its verbs from the records instead: A does the item's primary verb, RS sorts.
//! With a mouse: hover focuses, click uses, drag a stack onto another to merge, the wheel
//! scrolls.

use bevy_asset::AssetServer;
use bevy_asset::Handle;
use bevy_color::{Alpha, Color};
use bevy_image::Image;
use bevy_ecs::prelude::*;
use bevy_input::mouse::{MouseScrollUnit, MouseWheel};
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::{
    PointerDrag, PointerDragDrop, PointerDragEnd, PointerDragStart, PointerOut, PointerOver, PointerPress,
    PointerRelease,
};
use bevy_text::{TextColor, TextSpan};
use bevy_time::{Real, Time};
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, UiGlobalTransform, UiScale};
use bevy_enhanced_input::prelude::ActionValue;
use bevy_ui::Pressed;
use bevy_ui_widgets::{Activate, ActivateOnPress};
use sf_rpg::{RecordId, StackId};
use sf_ui_bevy::{
    RichImages, ScreenStackRes, UiAction, UiActionEvent, UiActionTag, UiHandlesBack, UiLocalizer, UiNavEvent, UiOwnsFocus, UiScreenRoot,
    WHEEL_LINE,
};
use sf_ui_inventory::{
    Comparison, Encumbrance, GridFrame, InventoryData, InventoryGrid, InventoryView, ItemInfo, Marker, PictureSubject, QuantityPicker, SideVerb, VerbRow, Verdict,
};

use sf_ui_bevy::motion::{FeelFrom, UiFeel, UiFeelEvent, UiMotion};

use crate::carry::{self, CarryParts, CarryView};
use crate::slide::{self, ViewSlide};
use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::widgets::{
    ScreenColors, StatBar, classes, label, panel_as, part, part_as, place, relabel, role, show,
    spawn_bar, spawn_button, spawn_framed_button, text_px, WINDOW_MAX_HEIGHT, WINDOW_MAX_WIDTH,
};
use crate::wear::{self, WearParts, WearStage, WearState};
use crate::{is_target, screen_of};

/// Grid cell geometry in logical pixels (virtualization needs it up front, as the reader's
/// fonts: a theme sets it here, CSS styles the rest).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct InventoryGridStyle {
    pub cell: Vec2,
    pub gap: f32,
    /// The Carry view's cell side, in pixels of a 1080-pixel-high screen (`ui.inventory.cell_px`).
    pub quiet_cell: f32,
    /// The Carry view's wheel inertia, seconds (`ui.inventory.scroll_ease_s`).
    pub scroll_ease: f32,
    /// Holding the main verb: the pause before it repeats and the time between repeats, seconds
    /// (`ui.inventory.repeat_delay_s`, `ui.inventory.repeat_interval_s`).
    pub repeat: [f32; 2],
    /// How long the pointer rests on a slot of the Wear view before it is focused, seconds (`ui.inventory.slot_hover_s`).
    pub slot_hover: f32,
    /// The scrollbar's glide between thin and wide, seconds (`ui.inventory.scroll_glide_s`); 0 jumps.
    pub scroll_glide: f32,
    /// How far the mouse goes from where it was pressed before that is a drag, in the Wear view, pixels
    /// (`ui.inventory.drag_start_px`).
    pub drag_start: f32,
    /// How far beside the body a piece may be dropped and still go on it, pixels (`ui.inventory.body_slack_px`).
    pub body_slack: f32,
    /// The player's text size (`UiSettings::text_scale`): the windows' cells hold a name, so they grow with it, and never shrink below the icon's room.
    pub text: f32,
}

/// The windows' cells follow the player's text size.
pub(crate) fn follow_text_size(settings: Res<sf_ui_bevy::UiSettings>, mut style: ResMut<InventoryGridStyle>) {
    if style.text.to_bits() != settings.text_scale.to_bits() {
        style.text = settings.text_scale;
    }
}

/// Cells as laid out, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CellSize {
    pub(crate) cell: Vec2,
    pub(crate) gap: f32,
}

impl InventoryGridStyle {
    /// The windows' cells.
    pub(crate) fn window(&self) -> CellSize {
        CellSize {
            cell: self.cell * self.text.max(1.0),
            gap: self.gap,
        }
    }

    /// The Carry view's cells on a screen `height` logical pixels high: the same share of every screen.
    pub(crate) fn quiet(&self, height: f32) -> CellSize {
        let side = (self.quiet_cell * height / 1080.0).round().max(1.0);
        CellSize {
            cell: Vec2::splat(side),
            gap: (side / 12.0).round(),
        }
    }
}

impl Default for InventoryGridStyle {
    fn default() -> Self {
        Self {
            cell: Vec2::new(64.0, 64.0),
            gap: 4.0,
            quiet_cell: sf_ui_inventory::CELL_PX.default_value(),
            scroll_ease: sf_ui_inventory::SCROLL_EASE_S.default_value(),
            repeat: [sf_ui_inventory::REPEAT_DELAY_S.default_value(), sf_ui_inventory::REPEAT_INTERVAL_S.default_value()],
            slot_hover: sf_ui_inventory::SLOT_HOVER_S.default_value(),
            scroll_glide: sf_ui_inventory::SCROLL_GLIDE_S.default_value(),
            drag_start: sf_ui_inventory::DRAG_START_PX.default_value(),
            body_slack: sf_ui_inventory::BODY_SLACK_PX.default_value(),
            text: 1.0,
        }
    }
}

/// What the player asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InventoryIntent {
    /// The focused stack changed (fill [`InventoryScreen::compare`]).
    Focused(Option<StackId>),
    /// Use, equip or read it (the game's call).
    Use(StackId),
    /// Put it on in this slot, or take it off when that slot wears it (the Wear view).
    Wear { stack: StackId, slot: RecordId },
    /// Put `count` pieces of it down in the world.
    Drop { stack: StackId, count: u32 },
    /// Open the split dialog: answer with [`InventoryScreen::open_split`].
    SplitRequested(StackId),
    /// The split dialog was confirmed.
    Split { stack: StackId, count: u32 },
    /// Dropped onto another stack (drag, or pick up and place); `into: None` is the "merge"
    /// action into the first target.
    Merge {
        from: StackId,
        into: Option<StackId>,
    },
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct InventoryEvent {
    pub screen: Entity,
    pub intent: InventoryIntent,
}

/// The host's answer to a [`InventoryIntent::Use`], `Wear` or `Drop` ([`InventoryScreen::answer`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InventoryOutcome {
    Equipped,
    TakenOff,
    Used,
    /// It lies in the world.
    Dropped,
    /// Not done: the reason, a Fluent key or the words themselves.
    Refused(String),
}

/// What the count dialog asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountFor {
    Split,
    Drop,
}

/// How the inventory screen is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InventoryLayout {
    /// A centred window with a floating tooltip (the screen of the first U5 slice).
    #[default]
    Window,
    /// The Carry view (inventory.md "Two views"; `carry.rs`): full screen, a quiet grid of icons and the focused
    /// item beside it. What it shows and offers is [`InventoryScreen::data`].
    Carry,
    /// The Wear view (`wear.rs`): the body, its slots and what fits them.
    Wear,
}

/// On a screen root: the inventory screen over one holder's view.
#[derive(Component)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct InventoryScreen {
    pub view: InventoryView,
    pub grid: InventoryGrid,
    /// Compare-with-equipped of the focused stack, filled by the game on
    /// [`InventoryIntent::Focused`].
    pub compare: Option<Comparison>,
    /// Display names of stats (the catalog's `StatDef` labels, localized).
    pub stat_labels: Vec<(RecordId, String)>,
    /// The layout ([`Self::with_layout`]); [`Self::switch_view`] goes between Carry and Wear.
    pub layout: InventoryLayout,
    /// The money shown in the footer of the [`InventoryLayout::Carry`] layout (the game's currency stack).
    pub money: i64,
    /// Categories, sorts and stats of the Carry view ([`Self::with_data`]).
    pub data: InventoryData,
    /// What the Wear view has focused.
    pub wear: WearState,
    sort: usize,
    /// The open count dialog.
    pub(crate) count: Option<(CountFor, StackId, QuantityPicker)>,
    held: Option<StackId>,
    /// Answers not shown yet, with the feel variant of their item.
    answers: Vec<(StackId, Option<String>, InventoryOutcome)>,
    /// Why the focused stack's last verb was refused.
    pub(crate) refused: Option<(StackId, String)>,
    /// The stack whose main verb is held, and the seconds to its next repeat.
    repeat: Option<(StackId, f32)>,
    /// The grid still glides after the wheel.
    gliding: bool,
}

impl InventoryScreen {
    pub fn new(view: InventoryView) -> Self {
        Self {
            view,
            grid: InventoryGrid::new(1, 1.0, 1.0),
            compare: None,
            stat_labels: Vec::new(),
            layout: InventoryLayout::Window,
            money: 0,
            data: InventoryData::default(),
            wear: WearState::default(),
            sort: 0,
            count: None,
            held: None,
            answers: Vec::new(),
            refused: None,
            repeat: None,
            gliding: false,
        }
    }

    /// What became of a request on `stack`: the screen plays it, and shows a refusal's reason on the item's line. Call it
    /// before the view re-syncs, while the stack still has its row.
    pub fn answer(&mut self, stack: StackId, outcome: InventoryOutcome) {
        self.refused = None;
        if let InventoryOutcome::Refused(reason) = &outcome {
            self.refused = Some((stack, reason.clone()));
            self.repeat = None;
        }
        self.answers.push((stack, self.feel_variant(stack), outcome));
    }

    /// The stack whose last verb was refused and why (a Fluent key or the words), while it is told.
    #[must_use]
    pub fn refusal(&self) -> Option<(StackId, &str)> {
        self.refused.as_ref().map(|(stack, why)| (*stack, why.as_str()))
    }

    pub(crate) fn take_answers(&mut self) -> Vec<(StackId, Option<String>, InventoryOutcome)> {
        std::mem::take(&mut self.answers)
    }

    /// Nothing is held any more.
    pub(crate) fn end_repeat(&mut self) {
        self.repeat = None;
    }

    pub(crate) fn feel_variant(&self, stack: StackId) -> Option<String> {
        let info = &self.view.row(stack)?.info;
        Some(info.feel.as_ref().unwrap_or(&info.category).as_str().to_owned())
    }

    #[must_use]
    pub fn with_stat_labels(mut self, labels: Vec<(RecordId, String)>) -> Self {
        self.stat_labels = labels;
        self
    }

    #[must_use]
    pub fn with_layout(mut self, layout: InventoryLayout) -> Self {
        self.layout = layout;
        self
    }

    /// The inventory records the Carry view works from, sorted by the `sort`-th of their sorts.
    #[must_use]
    pub fn with_data(mut self, data: InventoryData, sort: usize) -> Self {
        self.data = data;
        self.set_sort(sort);
        self
    }

    /// New records for an open screen (a file was saved): its tabs, categories and sorts follow.
    pub fn set_data(&mut self, data: InventoryData) {
        self.view.set_tabs(data.tabs.clone());
        self.data = data;
        self.set_sort(self.sort);
    }

    /// The current entry of `data.sorts`.
    pub fn sort(&self) -> usize {
        self.sort
    }

    /// Sorts by the `index`-th entry of `data.sorts` (wrapping).
    pub fn set_sort(&mut self, index: usize) {
        self.sort = index % self.data.sorts.len().max(1);
        if let Some(sort) = self.data.sorts.get(self.sort) {
            self.view.set_sort_chain(&sort.keys);
        }
    }

    /// The player's sort control: the next sort, shown from its first item.
    pub fn next_sort(&mut self) {
        self.set_sort(self.sort + 1);
        self.view.focus_first();
        self.grid.scroll_to(0.0);
    }

    /// The primary verb of `stack`'s category.
    pub fn primary(&self, stack: StackId) -> Option<&VerbRow> {
        self.data
            .category(&self.view.row(stack)?.info.category)?
            .verbs
            .first()
    }

    /// Opens the split dialog for `stack` (the game's answer to
    /// [`InventoryIntent::SplitRequested`], from `InventoryView::split_picker`).
    pub fn open_split(&mut self, stack: StackId, picker: QuantityPicker) {
        self.count = Some((CountFor::Split, stack, picker));
    }

    /// The "how many?" dialog: what for, the stack and the count picked.
    pub fn count_dialog(&self) -> Option<&(CountFor, StackId, QuantityPicker)> {
        self.count.as_ref()
    }

    /// `verb` as `stack`'s category offers it.
    pub fn side_verb(&self, stack: StackId, verb: SideVerb) -> Option<&VerbRow<SideVerb>> {
        self.data.category(&self.view.row(stack)?.info.category)?.more.iter().find(|v| v.verb == verb)
    }

    /// The drop input on the focused stack: one piece goes at once, a larger stack asks how many (all of it to start with).
    fn ask_drop(&mut self) -> Option<InventoryIntent> {
        let stack = self.focused()?;
        self.side_verb(stack, SideVerb::Drop)?;
        self.end_repeat();
        let count = self.view.row(stack)?.stack.count;
        if count <= 1 {
            return Some(InventoryIntent::Drop { stack, count });
        }
        self.count = QuantityPicker::new(1, count, count).map(|p| (CountFor::Drop, stack, p));
        None
    }

    /// The stack picked up for a move (pad) or being dragged (mouse).
    pub fn held(&self) -> Option<StackId> {
        self.held
    }
}

/// A grid cell (pooled): the stack it shows now.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventoryCell(pub Option<StackId>);

/// On a picture node of the Carry and Wear views (cell, slot, focused item): the item it shows now. The screen puts the
/// item's icon on the node; a host with something better to show replaces the node's image (`sf_item_pictures_bevy`).
#[derive(Component, Clone, Debug, PartialEq)]
pub struct ItemPicture {
    /// `None`: no item (an empty slot), so the image is not the host's.
    pub item: Option<PictureSubject>,
    /// What the node shows until then.
    pub icon: Option<Handle<Image>>,
    pub rank: PictureRank,
}

/// Which picture the player waits for most; the greatest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PictureRank {
    Cell,
    /// The focused item's cell or slot.
    FocusedCell,
    /// The large picture of the focused item.
    Focused,
}

/// Shows `info` on the picture node `node`, whose last one is `seen`. The node's image starts again from the icon only
/// when the item is another one: a picture that is there already does not flicker. Returns whether there is something to show.
pub(crate) fn set_picture(
    commands: &mut Commands,
    node: Entity,
    seen: &mut Option<ItemPicture>,
    info: Option<&ItemInfo>,
    icon: Option<Handle<Image>>,
    (rank, tint): (PictureRank, Color),
) -> bool {
    let next = ItemPicture { item: info.map(PictureSubject::of), icon, rank };
    let shows = next.icon.is_some() || next.item.as_ref().is_some_and(|i| i.model.is_some());
    if seen.as_ref().is_none_or(|s| s.item != next.item || s.icon != next.icon) {
        commands.entity(node).insert(next.icon.clone().map_or_else(ImageNode::default, ImageNode::new).with_color(tint));
    }
    if seen.as_ref() != Some(&next) {
        commands.entity(node).insert(next.clone());
        *seen = Some(next);
    }
    shows
}

/// A button of the inventory screen and what it does.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryButton {
    Tab(usize),
    /// The next sort (the Carry view).
    Sort,
    /// Takes off the cut of the list to one equipment slot (the Carry view).
    ClearFit,
    SplitLess,
    SplitMore,
    SplitOk,
    SplitCancel,
}

#[derive(Debug)]
struct CellSlot {
    entity: Entity,
    icon: Entity,
    /// What its icon node shows (a quiet grid's).
    picture: Option<ItemPicture>,
    /// The name over the icon (not in a quiet grid).
    name: Option<Entity>,
    /// The one marker (a quiet grid's).
    marker: Option<Entity>,
    count: Entity,
    /// (stack, row version, focused, held, marker) bound now.
    bound: Option<(StackId, u64, bool, bool, Option<Marker>)>,
}

#[derive(Debug)]
struct RowSlot {
    entity: Entity,
    cells: Vec<CellSlot>,
    /// Bound to a grid row now; a released row stays hidden with what its cells showed last.
    bound: bool,
}

/// The screen's parts and pools.
#[derive(Component, Debug)]
pub struct InventoryParts {
    pub(crate) tabs: KeyedChildren<usize>,
    tabs_seen: Option<(u64, usize)>,
    grid: GridPane,
    pub(crate) weight_bar: Entity,
    weight_text: Entity,
    /// The window's total value.
    value_text: Option<Entity>,
    totals_seen: Option<(u64, u64)>,
    /// The Carry view's parts beside the grid (`None` in the window).
    pub(crate) carry: Option<CarryParts>,
    /// The window's floating tooltip (the Carry view shows the focused item beside the grid).
    tooltip: Option<Tooltip>,
    count: SplitDialog,
    ghost: Entity,
    /// The focus last reported as [`InventoryIntent::Focused`].
    reported: Option<StackId>,
    reported_once: bool,
}

impl InventoryParts {
    /// The Carry view's parts (`None` in the window).
    pub fn carry(&self) -> Option<CarryView> {
        self.carry.as_ref().map(CarryParts::view)
    }

    #[cfg(test)]
    pub(crate) fn grid_pane(&self) -> &GridPane {
        &self.grid
    }

    /// Row widgets in the pool (spawned so far).
    pub fn pool_len(&self) -> usize {
        self.grid.pool_len()
    }

    /// Every cell widget in the pool.
    pub fn cells(&self) -> impl Iterator<Item = Entity> + '_ {
        self.grid.cells()
    }

    /// The cell showing `stack`, if it is in the window.
    pub fn cell_of(&self, stack: StackId) -> Option<Entity> {
        self.grid.cell_of(stack)
    }

    pub fn tab(&self, index: usize) -> Option<Entity> {
        self.tabs.get(&index)
    }

    /// The window's tooltip.
    pub fn tooltip(&self) -> Option<Entity> {
        self.tooltip.as_ref().map(|t| t.root)
    }

    pub fn split_dialog(&self) -> Entity {
        self.count.root
    }

    pub fn viewport(&self) -> Entity {
        self.grid.viewport
    }
}

// ---------------------------------------------------------------- shared parts
// The icon grid, tooltip, quantity dialog and drag ghost, shared with the container screen.

/// A virtual icon grid over one [`InventoryView`]: the clipped viewport, its scrollbar and the
/// pooled row widgets (one on the inventory screen, two on the container screen).
#[derive(Debug)]
pub(crate) struct GridPane {
    pub(crate) viewport: Entity,
    track: Entity,
    thumb: Entity,
    rows: Vec<RowSlot>,
    /// The focus frame of a quiet grid (the Carry view): its cells show an icon, a count and a marker, no name.
    frame: Option<Entity>,
    /// The cells' size now.
    cells: CellSize,
    /// The focus frame's place.
    frame_at: Option<Vec2>,
    /// Its quiet cells answer the release of a press ([`Self::answer_release`]).
    release: bool,
}

impl GridPane {
    /// Every pooled cell and its icon node.
    #[cfg(test)]
    pub(crate) fn cell_icons(&self) -> impl Iterator<Item = (Entity, Entity)> + '_ {
        self.rows
            .iter()
            .flat_map(|r| r.cells.iter().map(|c| (c.entity, c.icon)))
    }

    /// The pooled row widgets.
    #[cfg(test)]
    pub(crate) fn row_entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.rows.iter().map(|r| r.entity)
    }

    /// Spawns the viewport and its scrollbar under `body` (a row node).
    pub(crate) fn spawn(commands: &mut Commands, body: Entity, colors: &ScreenColors) -> Self {
        Self::spawn_as(commands, body, part_as("sf-inventory-grid", role::BOX), colors)
    }

    /// The Carry view's grid: no box around it, quiet cells and one focus frame.
    pub(crate) fn spawn_quiet(commands: &mut Commands, body: Entity, colors: &ScreenColors) -> Self {
        let mut pane = Self::spawn_as(commands, body, part("sf-carry-grid"), colors);
        // The whole strip takes the mouse; the bar in it is thin until the pointer is on it.
        commands.entity(pane.track).insert((
            part("sf-carry-scroll"),
            Node { width: Val::Vh(SCROLL_STRIP), ..Node::default() },
            BackgroundColor(Color::NONE),
            GridScrollbar::default(),
        ));
        commands.entity(pane.thumb).insert((
            part("sf-carry-scroll-thumb"),
            Node {
                position_type: PositionType::Absolute,
                // Centred on the wide bar, so that it grows to both sides.
                right: Val::Vh((SCROLL_WIDE - SCROLL_THIN) / 2.0),
                width: Val::Vh(SCROLL_THIN),
                ..Node::default()
            },
            Pickable::IGNORE,
        ));
        let frame = commands
            .spawn((
                part("sf-carry-focus"),
                Node {
                    position_type: PositionType::Absolute,
                    border: UiRect::all(Val::Px(3.0)),
                    display: Display::None,
                    ..Node::default()
                },
                BorderColor::all(colors.accent),
                ZIndex(1),
                Pickable::IGNORE,
                ChildOf(pane.viewport),
            ))
            .id();
        pane.frame = Some(frame);
        pane
    }

    /// A row of the Wear view has no scrollbar: the focus moves it.
    pub(crate) fn hide_scrollbar(&self, commands: &mut Commands) {
        commands.entity(self.track).insert(Node { display: Display::None, ..Node::default() });
    }

    /// The "All" entry's grid has the scrollbar, the other entries' row none.
    pub(crate) fn show_scrollbar(&self, nodes: &mut Query<&mut Node>, on: bool) {
        if let Ok(mut node) = nodes.get_mut(self.track) {
            node.display = if on { Display::Flex } else { Display::None };
            node.width = Val::Vh(SCROLL_STRIP);
        }
    }

    /// Its cells answer when a press is let go, not when it begins: it may become a drag.
    pub(crate) fn answer_release(&mut self) {
        self.release = true;
    }

    pub(crate) fn frame_at(&self) -> Option<Vec2> {
        self.frame_at
    }

    pub(crate) fn focus_frame(&self) -> Option<Entity> {
        self.frame
    }

    /// [`Self::fit`] for one row: how many cells it has room for.
    pub(crate) fn fit_row(&mut self, commands: &mut Commands, computed: &Query<&ComputedNode>, style: CellSize) -> usize {
        self.resize(commands, style);
        let width = computed.get(self.viewport).map_or(0.0, |n| n.size().x * n.inverse_scale_factor());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // whole cells that fit
        let room = ((width + style.gap) / (style.cell.x + style.gap)).floor() as usize;
        room.max(1)
    }

    fn resize(&mut self, commands: &mut Commands, style: CellSize) {
        if self.cells != style {
            self.cells = style;
            for row in self.rows.drain(..) {
                commands.entity(row.entity).despawn();
            }
        }
    }

    /// Puts the focus frame of a quiet grid on the focused cell (hidden while that is out of the window).
    fn place_frame(&mut self, nodes: &mut Query<&mut Node>, frame: &GridFrame) {
        let Some(mut node) = self.frame.and_then(|e| nodes.get_mut(e).ok()) else {
            return;
        };
        let CellSize { cell, gap } = self.cells;
        let at = frame.focus.and_then(|(index, _)| {
            let row = frame.rows.iter().find(|r| r.row == index / frame.columns)?;
            #[allow(clippy::cast_precision_loss)] // a column number
            let column = (index % frame.columns) as f32;
            Some((column * (cell.x + gap), row.offset))
        });
        self.frame_at = at.map(Vec2::from);
        show(&mut node, at.is_some());
        if let Some((left, top)) = at {
            let (left, top) = (Some(Val::Px(left)), Some(Val::Px(top)));
            place(&mut node, left, top, Some(Val::Px(cell.x)), Some(Val::Px(cell.y)));
        }
    }

    fn spawn_as(
        commands: &mut Commands,
        body: Entity,
        viewport_part: impl Bundle,
        colors: &ScreenColors,
    ) -> Self {
        let viewport = commands
            .spawn((
                viewport_part,
                Node {
                    flex_grow: 1.0,
                    overflow: Overflow::clip(),
                    ..Node::default()
                },
                ChildOf(body),
            ))
            .id();
        let track = commands
            .spawn((
                part("sf-inventory-scrollbar"),
                Node {
                    width: Val::Px(6.0),
                    ..Node::default()
                },
                BackgroundColor(colors.bar_track),
                ChildOf(body),
            ))
            .id();
        let thumb = commands
            .spawn((
                part("sf-inventory-scrollbar-thumb"),
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    ..Node::default()
                },
                BackgroundColor(colors.text),
                ChildOf(track),
            ))
            .id();
        Self {
            viewport,
            track,
            thumb,
            rows: Vec::new(),
            frame: None,
            cells: CellSize::default(),
            release: false,
            frame_at: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn bound_count(&self) -> usize {
        self.rows.iter().flat_map(|r| &r.cells).filter(|c| c.bound.is_some()).count()
    }

    pub(crate) fn pool_len(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn cells(&self) -> impl Iterator<Item = Entity> + '_ {
        self.rows
            .iter()
            .flat_map(|r| r.cells.iter().map(|c| c.entity))
    }

    pub(crate) fn cell_of(&self, stack: StackId) -> Option<Entity> {
        self.slot_of(stack).map(|c| c.entity)
    }

    /// The picture of `stack`'s cell, if it is in the window.
    pub(crate) fn icon_of(&self, stack: StackId) -> Option<Entity> {
        self.slot_of(stack).map(|c| c.icon)
    }

    fn slot_of(&self, stack: StackId) -> Option<&CellSlot> {
        self.rows.iter().filter(|r| r.bound).flat_map(|r| &r.cells).find(|c| c.bound.is_some_and(|b| b.0 == stack))
    }

    /// The stack `cell` shows now.
    pub(crate) fn stack_of(&self, cell: Entity) -> Option<StackId> {
        self.rows
            .iter()
            .flat_map(|r| &r.cells)
            .find(|c| c.entity == cell)?
            .bound
            .map(|b| b.0)
    }

    /// Columns and viewport extent from the laid-out viewport (logical pixels). A new cell size
    /// drops the pooled rows: the next [`Self::bind`] spawns them in it.
    pub(crate) fn fit(
        &mut self,
        commands: &mut Commands,
        grid: &mut InventoryGrid,
        computed: &Query<&ComputedNode>,
        style: CellSize,
    ) {
        self.resize(commands, style);
        let Ok(node) = computed.get(self.viewport) else {
            return;
        };
        let size = node.size() * node.inverse_scale_factor();
        if size.x > 0.0 && size.y > 0.0 {
            let pitch = style.cell + Vec2::splat(style.gap);
            // Whole cells that fit; at least one.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let columns = (((size.x + style.gap) / pitch.x).floor() as usize).max(1);
            grid.set_columns(columns);
            grid.set_viewport(size.y);
            if (grid.cell_extent() - pitch.y).abs() > f32::EPSILON {
                grid.set_cell_extent(pitch.y);
            }
        }
    }

    /// Binds the grid window `frame` of `view` to the pooled cells (rebinding only changed
    /// cells) and places the scrollbar thumb. Returns the focused stack's cell.
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_lines)]
    pub(crate) fn bind(
        &mut self,
        commands: &mut Commands,
        nodes: &mut Query<&mut Node>,
        mut images: Option<&mut RichImages>,
        server: Option<&AssetServer>,
        colors: &ScreenColors,
        frame: &GridFrame,
        view: &InventoryView,
        held: Option<StackId>,
    ) -> Option<Entity> {
        for slot in &frame.released {
            if let Some(row) = self.rows.get_mut(*slot) {
                row.bound = false;
                if let Ok(mut node) = nodes.get_mut(row.entity) {
                    show(&mut node, false);
                }
            }
        }
        let focused = frame.focus.map(|(_, k)| k);
        let (style, quiet) = (self.cells, self.frame.is_some());
        let mut focus_cell = None;
        for binding in &frame.rows {
            while self.rows.len() <= binding.slot {
                let row = spawn_row(
                    commands,
                    self.viewport,
                    frame.columns,
                    binding.offset,
                    style,
                    quiet,
                    colors,
                );
                self.rows.push(row);
            }
            let row = &mut self.rows[binding.slot];
            row.bound = true;
            if row.cells.len() != frame.columns {
                fit_cells(commands, row, frame.columns, style, quiet, colors);
            }
            if let Ok(mut node) = nodes.get_mut(row.entity) {
                show(&mut node, true);
                let top = Val::Px(binding.offset);
                if node.top != top {
                    node.top = top;
                }
            }
            for (i, cell) in row.cells.iter_mut().enumerate() {
                if self.release && cell.bound.is_none() {
                    commands.entity(cell.entity).try_remove::<ActivateOnPress>();
                }
                let stack = binding.stacks.get(i).copied();
                let state = stack.and_then(|s| {
                    let version = view.rows().row_version(&s)?;
                    let marker = quiet.then(|| view.marker(s)).flatten();
                    Some((s, version, Some(s) == focused, Some(s) == held, marker))
                });
                if focused.is_some() && stack == focused {
                    focus_cell = Some(cell.entity);
                }
                if cell.bound == state {
                    continue;
                }
                // A cell spawned this frame has no `Node` to write yet (its spawn is a pending
                // command): bind it next frame. Binding it blind left its icon hidden until a
                // hover rebound it (owner 2026-11-29, IV-1: "icons only appearing on hover").
                if nodes.get(cell.entity).is_err() || nodes.get(cell.icon).is_err() {
                    continue;
                }
                // A motion belongs to the item, not to the pooled cell.
                if cell.bound.map(|b| b.0) != stack {
                    commands.entity(cell.icon).try_remove::<UiMotion>();
                }
                cell.bound = state;
                commands.entity(cell.entity).insert(InventoryCell(stack));
                // Only the last grid row has empty cells: hiding them shifts nothing.
                if let Ok(mut node) = nodes.get_mut(cell.entity) {
                    show(&mut node, state.is_some());
                }
                let Some((s, _, is_focused, is_held, marker)) = state else {
                    continue;
                };
                let Some(row_data) = view.row(s) else {
                    continue;
                };
                if let Some(dot) = cell.marker {
                    commands
                        .entity(cell.entity)
                        .insert(classes("sf-carry-cell", &[("focused", is_focused)]));
                    set_marker(commands, nodes, dot, marker, colors);
                } else {
                    let look = cell_look(row_data.is_equipped(), is_focused, is_held, colors);
                    commands.entity(cell.entity).insert(look);
                }
                let handle = row_data.info.icon.as_ref().and_then(|icon| {
                    images
                        .as_deref_mut()
                        .and_then(|images| images.resolve(icon, server))
                });
                let shows = if quiet {
                    let rank = if is_focused { PictureRank::FocusedCell } else { PictureRank::Cell };
                    set_picture(commands, cell.icon, &mut cell.picture, Some(&row_data.info), handle, (rank, Color::WHITE))
                } else {
                    let shows = handle.is_some();
                    if let Some(handle) = handle {
                        commands.entity(cell.icon).insert(ImageNode::new(handle));
                    }
                    shows
                };
                if let Ok(mut node) = nodes.get_mut(cell.icon) {
                    show(&mut node, shows);
                }
                if let Some(name) = cell.name {
                    commands.entity(name).insert(Text::new(row_data.info.name.clone()));
                }
                let count = row_data.stack.count;
                commands.entity(cell.count).insert(Text::new(if count > 1 {
                    count.to_string()
                } else {
                    String::new()
                }));
            }
        }
        self.place_frame(nodes, frame);
        if let Ok(mut node) = nodes.get_mut(self.thumb) {
            // Nothing to scroll: no bar.
            let (start, length) = frame.thumb.unwrap_or((0.0, 0.0));
            let (top, height) = (Val::Percent(start * 100.0), Val::Percent(length * 100.0));
            place(&mut node, None, Some(top), None, Some(height));
        }
        focus_cell
    }
}

/// A bound cell's classes and fill. Unthemed, worn or held cells stand out (a theme draws its
/// frame art on `equipped`).
fn cell_look(equipped: bool, focused: bool, held: bool, colors: &ScreenColors) -> impl Bundle {
    (
        classes(
            "sf-inventory-cell",
            &[("equipped", equipped), ("focused", focused), ("held", held)],
        ),
        BackgroundColor(if equipped { colors.highlight } else { colors.cell }),
    )
}

/// The item tooltip: name, weight and value, its text, stats (with deltas when compared), placed beside
/// its cell inside the screen.
#[derive(Debug)]
pub(crate) struct Tooltip {
    pub(crate) root: Entity,
    text: Entity,
    seen: Option<(Entity, StackId, u64, Option<Comparison>)>,
}

impl Tooltip {
    pub(crate) fn spawn(commands: &mut Commands, screen: Entity, colors: &ScreenColors) -> Self {
        let root = commands
            .spawn((
                panel_as(
                    "sf-tooltip",
                    role::BOX,
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        min_width: text_px(180.0),
                        padding: UiRect::all(Val::Px(8.0)),
                        ..Node::default()
                    },
                    colors,
                ),
                ZIndex(20),
                Pickable::IGNORE,
                ChildOf(screen),
            ))
            // Opaque: it lies over other cells.
            .insert(BackgroundColor(colors.panel.with_alpha(1.0)))
            .id();
        let text = commands
            .spawn((
                part("sf-tooltip-text"),
                Text::new(""),
                colors.font(0.9),
                TextColor(colors.text),
                ChildOf(root),
            ))
            .id();
        Self {
            root,
            text,
            seen: None,
        }
    }

    /// Shows the tip for `(cell, stack)` of `view` (hidden for `None`) beside the cell, right
    /// of it or else left, inside `screen`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync(
        &mut self,
        commands: &mut Commands,
        nodes: &mut Query<&mut Node>,
        geometry: &Query<(&ComputedNode, &UiGlobalTransform)>,
        screen: Entity,
        tip: Option<(Entity, StackId)>,
        view: &InventoryView,
        compare: Option<&Comparison>,
        stat_labels: &[(RecordId, String)],
        labels: &ScreenLabels,
        colors: &ScreenColors,
    ) {
        let tip =
            tip.and_then(|(cell, stack)| Some((cell, stack, view.rows().row_version(&stack)?)));
        if let Ok(mut node) = nodes.get_mut(self.root) {
            show(&mut node, tip.is_some());
            if let Some((cell, ..)) = tip
                && let (Ok((c, c_at)), Ok((r, r_at)), Ok((t, _))) = (
                    geometry.get(cell),
                    geometry.get(screen),
                    geometry.get(self.root),
                )
            {
                let scale = r.inverse_scale_factor();
                let cell_min = (c_at.translation - c.size() / 2.0) * scale;
                let root_min = (r_at.translation - r.size() / 2.0) * scale;
                let at = cell_min - root_min;
                let (cell_w, tip_w, root_w) =
                    (c.size().x * scale, t.size().x * scale, r.size().x * scale);
                let right = at.x + cell_w + 4.0;
                let left = if right + tip_w > root_w {
                    (at.x - tip_w - 4.0).max(0.0)
                } else {
                    right
                };
                place(
                    &mut node,
                    Some(Val::Px(left)),
                    Some(Val::Px(at.y)),
                    None,
                    None,
                );
            }
        }
        let Some((cell, stack, version)) = tip else {
            self.seen = None;
            return;
        };
        let compare = compare.filter(|c| c.candidate == stack).cloned();
        let key = (cell, stack, version, compare.clone());
        if self.seen.as_ref() == Some(&key) {
            return;
        }
        commands.entity(self.text).despawn_related::<Children>();
        if let Some(row) = view.row(stack) {
            let mut lines: Vec<(String, Option<Verdict>)> = vec![(row.info.name.clone(), None)];
            lines.push((
                format!(
                    "{} {:.1}  {} {}",
                    labels.weight, row.info.weight, labels.value, row.info.value
                ),
                None,
            ));
            lines.extend(row.info.line.clone().map(|line| (line, None)));
            let stat_name = |id: &RecordId| {
                stat_labels
                    .iter()
                    .find(|(s, _)| s == id)
                    .map_or_else(|| id.as_str().to_owned(), |(_, l)| l.clone())
            };
            match &compare {
                Some(c) => {
                    for d in &c.stats {
                        let value = d.candidate.unwrap_or(0.0);
                        let text = if d.verdict == Verdict::Same {
                            format!("{} {value}", stat_name(&d.stat))
                        } else {
                            format!("{} {value} ({:+})", stat_name(&d.stat), d.delta)
                        };
                        lines.push((text, Some(d.verdict)));
                    }
                }
                None => {
                    for (id, value) in &row.info.stats {
                        lines.push((format!("{} {value}", stat_name(id)), None));
                    }
                }
            }
            for (i, (text, verdict)) in lines.into_iter().enumerate() {
                let text = if i == 0 { text } else { format!("\n{text}") };
                let (class, color) = match verdict {
                    Some(Verdict::Better) => ("better", colors.link),
                    Some(Verdict::Worse) => ("worse", colors.bar_fill),
                    Some(Verdict::Changed) => ("changed", colors.new),
                    Some(Verdict::Same) | None => ("", colors.text),
                };
                commands.spawn((
                    TextSpan::new(text),
                    colors.font(0.9),
                    TextColor(color),
                    classes("sf-tooltip-line", &[(class, !class.is_empty())]),
                    ChildOf(self.text),
                ));
            }
        }
        self.seen = Some(key);
    }
}

/// The quantity dialog (split a stack, move part of one): a title, "value / total", a bar and
/// less / more / OK / cancel buttons tagged with the screen's button components.
#[derive(Debug)]
pub(crate) struct SplitDialog {
    pub(crate) root: Entity,
    title: Entity,
    text: Entity,
    bar: Entity,
    pub(crate) ok: Entity,
    shown: Option<(u32, u32)>,
}

impl SplitDialog {
    /// `buttons`: less, more, OK, cancel.
    pub(crate) fn spawn<B: Component + Copy>(
        commands: &mut Commands,
        screen: Entity,
        title: String,
        buttons: [B; 4],
        labels: &ScreenLabels,
        colors: &ScreenColors,
    ) -> Self {
        let root = commands
            .spawn((
                panel_as(
                    "sf-inventory-split",
                    role::WINDOW,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(25.0),
                        top: Val::Percent(35.0),
                        width: Val::Percent(50.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        row_gap: Val::Px(8.0),
                        flex_direction: FlexDirection::Column,
                        display: Display::None,
                        ..Node::default()
                    },
                    colors,
                ),
                ZIndex(15),
                ChildOf(screen),
            ))
            .id();
        let title = commands.spawn((label("sf-inventory-split-title", title, colors), ChildOf(root))).id();
        let text = commands
            .spawn((label("sf-inventory-split-count", "", colors), ChildOf(root)))
            .id();
        let bar = spawn_bar(
            commands,
            root,
            "sf-inventory-split-bar",
            StatBar {
                current: 0.0,
                max: 1.0,
                kind: String::new(),
            },
            colors,
        );
        let row = commands
            .spawn((
                part("sf-inventory-split-buttons"),
                Node {
                    column_gap: Val::Px(6.0),
                    ..Node::default()
                },
                ChildOf(root),
            ))
            .id();
        let mut ok = Entity::PLACEHOLDER;
        let names = [
            ("sf-inventory-split-less", "-".to_owned()),
            ("sf-inventory-split-more", "+".to_owned()),
            ("sf-inventory-split-ok", labels.ok.clone()),
            ("sf-inventory-split-cancel", labels.cancel.clone()),
        ];
        for (i, ((name, text), b)) in names.into_iter().zip(buttons).enumerate() {
            // OK / Cancel are framed; the -/+ steppers are bare (they become slider arrows).
            let (e, _) = if i >= 2 {
                spawn_framed_button(commands, Some(row), name, text, colors)
            } else {
                spawn_button(commands, Some(row), name, text, colors)
            };
            commands.entity(e).insert(b);
            if i == 2 {
                ok = e;
            }
        }
        Self {
            root,
            title,
            text,
            bar,
            ok,
            shown: None,
        }
    }

    /// Shows `(picker, total)` as "value / total" (hidden for `None`).
    pub(crate) fn sync(
        &mut self,
        commands: &mut Commands,
        nodes: &mut Query<&mut Node>,
        bars: &mut Query<&mut StatBar>,
        picker: Option<(&QuantityPicker, u32)>,
    ) {
        if let Ok(mut node) = nodes.get_mut(self.root) {
            show(&mut node, picker.is_some());
        }
        let key = picker.map(|(p, total)| (p.value(), total));
        if let Some((picker, total)) = picker
            && self.shown != key
        {
            self.shown = key;
            commands
                .entity(self.text)
                .insert(Text::new(format!("{} / {total}", picker.value())));
            if let Ok(mut bar) = bars.get_mut(self.bar) {
                bar.set_if_neq(StatBar {
                    current: picker.fraction(),
                    max: 1.0,
                    kind: String::new(),
                });
            }
        }
    }
}

/// The drag ghost: a window-level node above every screen, below message boxes (its screen
/// despawns it with its parts).
pub(crate) fn spawn_ghost(commands: &mut Commands, colors: &ScreenColors) -> Entity {
    commands
        .spawn((
            part("sf-inventory-drag"),
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                padding: UiRect::all(Val::Px(4.0)),
                ..Node::default()
            },
            BackgroundColor(colors.cell),
            GlobalZIndex(sf_ui_bevy::MESSAGE_BOX_Z - 1),
            Pickable::IGNORE,
            children![(Text::new(""), colors.font(0.9), TextColor(colors.text))],
        ))
        .id()
}

/// The ghost beside the pointer at `at`, in the window's pixels: `UiScale` multiplies a node's, so it is divided out.
fn place_ghost(commands: &mut Commands, ghost: Entity, at: Vec2) {
    commands.queue(move |world: &mut World| {
        let at = at / world.get_resource::<UiScale>().map_or(1.0, |s| s.0);
        if let Some(mut node) = world.get_mut::<Node>(ghost) {
            (node.left, node.top) = (Val::Px(at.x + 8.0), Val::Px(at.y + 8.0));
        }
    });
}

/// Shows the ghost by the pointer at `at`, with `name` (`None`: keeps its text).
pub(crate) fn move_ghost(
    commands: &mut Commands,
    nodes: &mut Query<&mut Node>,
    children: &Query<&Children>,
    ghost: Entity,
    at: Vec2,
    name: Option<String>,
) {
    if let Ok(mut node) = nodes.get_mut(ghost) {
        show(&mut node, true);
    }
    place_ghost(commands, ghost, at);
    if let Some(name) = name
        && let Some(text) = children.get(ghost).ok().and_then(|c| c.first().copied())
    {
        commands.entity(text).insert(Text::new(name));
    }
}

impl SplitDialog {
    /// Shows the inventory screen's count dialog: its title and its total follow what it asks for.
    pub(crate) fn sync_count(
        &mut self,
        commands: &mut Commands,
        nodes: &mut Query<&mut Node>,
        bars: &mut Query<&mut StatBar>,
        screen: &InventoryScreen,
        labels: &ScreenLabels,
    ) {
        let asked = screen.count.as_ref().map(|(what, _, p)| match what {
            // A split leaves one piece behind: its picker stops one short of the stack.
            CountFor::Split => (&labels.split, p, p.max() + 1),
            CountFor::Drop => (&labels.take_count, p, p.max()),
        });
        if let Some((title, ..)) = asked
            && nodes.get(self.root).is_ok_and(|n| n.display == Display::None)
        {
            commands.entity(self.title).insert(Text::new(title.clone()));
            self.shown = None;
        }
        self.sync(commands, nodes, bars, asked.map(|(_, p, total)| (p, total)));
    }
}

/// The inventory screen's count dialog.
pub(crate) fn spawn_split(
    commands: &mut Commands,
    root: Entity,
    labels: &ScreenLabels,
    colors: &ScreenColors,
) -> SplitDialog {
    let buttons = [
        InventoryButton::SplitLess,
        InventoryButton::SplitMore,
        InventoryButton::SplitOk,
        InventoryButton::SplitCancel,
    ];
    SplitDialog::spawn(commands, root, labels.split.clone(), buttons, labels, colors)
}

/// Run condition: the page of the open layout is not there: a new screen, or one that switched its view.
pub(crate) fn page_missing(screens: Query<(&InventoryScreen, Has<InventoryParts>, Has<WearParts>)>) -> bool {
    screens.iter().any(|(screen, built, worn)| if screen.layout == InventoryLayout::Wear { !worn } else { !built })
}

#[allow(clippy::too_many_lines, clippy::type_complexity)]
pub(crate) fn spawn_inventory(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    mut roots: Query<(
        Entity,
        &InventoryScreen,
        Has<InventoryParts>,
        Has<WearParts>,
        Option<&ComputedNode>,
        Option<&mut ViewSlide>,
        Option<&WearStage>,
    )>,
    pages: (Query<&Children>, Query<&UiTransform>, Option<Res<UiFeel>>),
    mut feel: MessageWriter<UiFeelEvent>,
) {
    for (root, screen, built, worn, computed, mut slide, stage) in &mut roots {
        let wear = screen.layout == InventoryLayout::Wear;
        if (wear && worn) || (!wear && built) {
            continue;
        }
        // The other view's parts go: the model, with its tab, sort and focus, stays. Its page slides out first.
        let switched = built || worn;
        let mut from_x = 0.0;
        if switched {
            commands.entity(root).remove::<(InventoryParts, WearParts)>();
            if let Some(slide) = slide.as_mut() {
                let (seconds, _) = slide::seconds_of(pages.2.as_deref());
                let width = computed.map_or(0.0, |n| n.size().x * n.inverse_scale_factor());
                let switch = slide::Switch { root, width, to_wear: wear, seconds, stage: stage.map(|s| s.stage) };
                from_x = slide.retire(&mut commands, &switch, &pages.0, &pages.1);
            }
        }
        // The full-screen node behind both pages, once: the Carry view's scrim, and what the host dims the place with while the
        // Wear view's stage is there. It stays still while the pages slide.
        let dim = match slide.as_ref().and_then(|s| s.dim()) {
            _ if !wear && screen.layout != InventoryLayout::Carry => Entity::PLACEHOLDER,
            Some(dim) => dim,
            None => commands
                .spawn((
                    part("sf-inventory-dim"),
                    Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() },
                    BackgroundColor(colors.scrim),
                    Pickable::IGNORE,
                    ZIndex(-1),
                    ChildOf(root),
                ))
                .id(),
        };
        // The page that shows: the screen's root has the header over it (once) and the record of the pages.
        let mut adopt = |commands: &mut Commands, page: Entity| {
            if let Some(slide) = slide.as_mut() {
                slide.show(page);
            } else {
                let full = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() };
                let header = slide::spawn_header(commands, root, &colors);
                commands.entity(root).insert((full, ViewSlide::new(page, dim), header));
            }
        };
        let mut play = |commands: &mut Commands, moves: Entity| {
            let event = if switched {
                // It starts where the motion will put it: never a frame at its place.
                commands.entity(moves).try_insert(UiTransform::from_translation(Val2::px(from_x, 0.0)));
                let mut event = UiFeelEvent::new(slide::SWITCH_ACTION, Some(moves));
                event.from = FeelFrom::Offset(Vec2::new(from_x, 0.0));
                event
            } else {
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                UiFeelEvent::new("inventory.open", Some(root))
            };
            feel.write(event);
        };
        if wear {
            let (parts, page) = wear::spawn(&mut commands, root, &labels, &colors);
            adopt(&mut commands, page);
            play(&mut commands, page);
            commands.entity(root).insert((WearStage { stage: parts.stage(), dim }, parts));
            continue;
        }
        if screen.layout == InventoryLayout::Carry {
            let view = carry::spawn(&mut commands, root, &colors);
            let split = spawn_split(&mut commands, view.wrapper, &labels, &colors);
            let ghost = spawn_ghost(&mut commands, &colors);
            adopt(&mut commands, view.wrapper);
            play(&mut commands, view.wrapper);
            commands.entity(root).insert(InventoryParts {
                tabs: view.tabs,
                tabs_seen: None,
                grid: view.grid,
                weight_bar: view.parts.footer.weight_bar,
                weight_text: view.parts.footer.weight_text,
                value_text: None,
                totals_seen: None,
                carry: Some(view.parts),
                tooltip: None,
                count: split,
                ghost,
                reported: None,
                reported_once: false,
            });
            continue;
        }
        commands.entity(root).insert((panel_as(
            "sf-inventory",
            role::WINDOW,
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(8.0),
                width: text_px(560.0),
                height: text_px(520.0),
                max_width: WINDOW_MAX_WIDTH,
                max_height: WINDOW_MAX_HEIGHT,
                ..Node::default()
            },
            &colors,
        ),));
        let tabs = commands
            .spawn((
                part("sf-inventory-tabs"),
                Node {
                    column_gap: Val::Px(6.0),
                    ..Node::default()
                },
                ChildOf(root),
            ))
            .id();
        let body = commands
            .spawn((
                part("sf-inventory-body"),
                Node {
                    flex_grow: 1.0,
                    column_gap: Val::Px(4.0),
                    // The grid scrolls inside it; the pane never grows past the screen.
                    min_height: Val::Px(0.0),
                    ..Node::default()
                },
                ChildOf(root),
            ))
            .id();
        let grid = GridPane::spawn(&mut commands, body, &colors);
        let tooltip = Tooltip::spawn(&mut commands, root, &colors);
        let footer = commands
            .spawn((
                part("sf-inventory-footer"),
                Node {
                    column_gap: Val::Px(12.0),
                    align_items: AlignItems::Center,
                    ..Node::default()
                },
                ChildOf(root),
            ))
            .id();
        let weight_text = commands
            .spawn((label("sf-inventory-weight", "", &colors), ChildOf(footer)))
            .id();
        let weight_bar = spawn_bar(
            &mut commands,
            footer,
            "sf-inventory-encumbrance",
            StatBar {
                current: 0.0,
                max: 0.0,
                kind: String::new(),
            },
            &colors,
        );
        let value_text = commands
            .spawn((label("sf-inventory-value", "", &colors), ChildOf(footer)))
            .id();
        let split = spawn_split(&mut commands, root, &labels, &colors);
        let ghost = spawn_ghost(&mut commands, &colors);
        commands.entity(root).insert(InventoryParts {
            tabs: KeyedChildren::new(tabs),
            tabs_seen: None,
            grid,
            weight_bar,
            weight_text,
            value_text: Some(value_text),
            totals_seen: None,
            carry: None,
            tooltip: Some(tooltip),
            count: split,
            ghost,
            reported: None,
            reported_once: false,
        });
    }
}

/// A quiet cell's marker, hidden until it marks something.
fn spawn_marker(commands: &mut Commands, entity: Entity, colors: &ScreenColors) -> Entity {
    commands
        .spawn((
            part("sf-carry-marker"),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(6.0),
                top: Val::Percent(6.0),
                width: Val::Vh(0.9),
                height: Val::Vh(0.9),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::MAX,
                display: Display::None,
                ..Node::default()
            },
            BackgroundColor(Color::NONE),
            BorderColor::all(colors.text),
            Pickable::IGNORE,
            ChildOf(entity),
        ))
        .id()
}

/// New: a filled dot; worn: a ring (told apart without colour).
fn set_marker(
    commands: &mut Commands,
    nodes: &mut Query<&mut Node>,
    dot: Entity,
    marker: Option<Marker>,
    colors: &ScreenColors,
) {
    let (new, worn) = (marker == Some(Marker::New), marker == Some(Marker::Worn));
    commands.entity(dot).insert((
        classes("sf-carry-marker", &[("new", new), ("worn", worn)]),
        BackgroundColor(if new { colors.better } else { Color::NONE }),
        BorderColor::all(if new { colors.better } else { colors.text }),
    ));
    if let Ok(mut node) = nodes.get_mut(dot) {
        show(&mut node, marker.is_some());
    }
}

/// Spawns a pooled row widget under the viewport, `top` px down (its first place, so a new
/// row never shows a frame at the top).
fn spawn_row(
    commands: &mut Commands,
    viewport: Entity,
    columns: usize,
    top: f32,
    style: CellSize,
    quiet: bool,
    colors: &ScreenColors,
) -> RowSlot {
    let entity = commands
        .spawn((
            part("sf-inventory-row"),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(top),
                column_gap: Val::Px(style.gap),
                ..Node::default()
            },
            ChildOf(viewport),
        ))
        .id();
    let mut row = RowSlot {
        entity,
        cells: Vec::new(),
        bound: true,
    };
    fit_cells(commands, &mut row, columns, style, quiet, colors);
    row
}

/// Grows or shrinks a row widget to `columns` cells.
fn fit_cells(
    commands: &mut Commands,
    row: &mut RowSlot,
    columns: usize,
    style: CellSize,
    quiet: bool,
    colors: &ScreenColors,
) {
    while row.cells.len() > columns {
        if let Some(cell) = row.cells.pop() {
            commands.entity(cell.entity).despawn();
        }
    }
    while row.cells.len() < columns {
        let entity = commands
            .spawn((
                part(if quiet { "sf-carry-cell" } else { "sf-inventory-cell" }),
                Node {
                    width: Val::Px(style.cell.x),
                    height: Val::Px(style.cell.y),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    overflow: Overflow::clip(),
                    ..Node::default()
                },
                BackgroundColor(if quiet { colors.plate } else { colors.cell }),
                bevy_ui_widgets::Button,
                sf_ui_bevy::UiFocusable,
                InventoryCell(None),
                ChildOf(row.entity),
            ))
            .id();
        if quiet {
            // It answers the press, not the release, and a held press repeats.
            commands.entity(entity).insert(ActivateOnPress);
        }
        // A quiet cell keeps a margin around its icon: the marker's and the count's corners stay clear.
        let (left, top, size) = if quiet { (18.0, 13.0, 64.0) } else { (0.0, 0.0, 100.0) };
        let icon = commands
            .spawn((
                part(if quiet { "sf-carry-icon" } else { "sf-inventory-icon" }),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(left),
                    top: Val::Percent(top),
                    width: Val::Percent(size),
                    height: Val::Percent(size),
                    display: Display::None,
                    ..Node::default()
                },
                ImageNode::default(),
                Pickable::IGNORE,
                ChildOf(entity),
            ))
            .id();
        let name = (!quiet).then(|| {
            commands
                .spawn((
                    part("sf-inventory-name"),
                    Text::new(""),
                    colors.font(0.6),
                    TextColor(colors.text),
                    Pickable::IGNORE,
                    ChildOf(entity),
                ))
                .id()
        });
        let marker = quiet.then(|| spawn_marker(commands, entity, colors));
        let corner = if quiet {
            Node {
                position_type: PositionType::Absolute,
                right: Val::Percent(6.0),
                bottom: Val::Percent(2.0),
                ..Node::default()
            }
        } else {
            // In its corner whatever room the name takes.
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(0.0),
                bottom: Val::Px(0.0),
                ..Node::default()
            }
        };
        let count = commands
            .spawn((
                part(if quiet { "sf-carry-count" } else { "sf-inventory-count" }),
                Text::new(""),
                if quiet { carry::font(carry::COUNT) } else { colors.font(0.7) },
                TextColor(colors.text),
                corner,
                Pickable::IGNORE,
                ChildOf(entity),
            ))
            .id();
        row.cells.push(CellSlot {
            entity,
            icon,
            picture: None,
            name,
            marker,
            count,
            bound: None,
        });
    }
}

/// The view → tabs, the grid window, totals, the tooltip, the split dialog and `InputFocus`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn sync_inventory(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    style: Res<InventoryGridStyle>,
    stack: Res<ScreenStackRes>,
    server: Option<Res<AssetServer>>,
    mut images: Option<ResMut<RichImages>>,
    computed: Query<&ComputedNode>,
    geometry: Query<(&ComputedNode, &UiGlobalTransform)>,
    localizer: Option<Res<UiLocalizer>>,
    mut screens: Query<(
        Entity,
        &UiScreenRoot,
        &mut InventoryScreen,
        &mut InventoryParts,
    )>,
    mut nodes: Query<&mut Node>,
    mut bars: Query<&mut StatBar>,
    mut focus: ResMut<InputFocus>,
    mut out: MessageWriter<InventoryEvent>,
    mut feel: MessageWriter<UiFeelEvent>,
) {
    let colors = &*colors;
    for (root_entity, root, mut held_screen, mut parts) in &mut screens {
        // Its focus, grid and answers settle and are drawn right here; only a new focus is told on, below.
        let screen = held_screen.bypass_change_detection();
        let parts = &mut *parts;
        let quiet = screen.layout == InventoryLayout::Carry;
        let cells = if quiet {
            let height = computed
                .get(root_entity)
                .map_or(0.0, |n| n.size().y * n.inverse_scale_factor());
            if height <= 0.0 {
                // Not laid out yet: the cells' size comes from the screen's height.
                continue;
            }
            style.quiet(height)
        } else {
            style.window()
        };
        parts
            .grid
            .fit(&mut commands, &mut screen.grid, &computed, cells);

        // Tabs with counts (badges), on list or tab changes only (the Carry view's: `carry.rs`).
        let tabs_key = (screen.view.rows().version(), screen.view.tab());
        if !quiet && parts.tabs_seen != Some(tabs_key) {
            parts.tabs_seen = Some(tabs_key);
            let counts = screen.view.tab_counts();
            parts
                .tabs
                .sync(&mut commands, 0..counts.len(), |commands, i| {
                    let (e, _) = spawn_button(commands, None, "sf-inventory-tab", "", colors);
                    commands.entity(e).insert(InventoryButton::Tab(*i));
                    e
                });
            for (i, count) in counts.iter().enumerate() {
                let Some(tab) = parts.tabs.get(&i) else {
                    continue;
                };
                let selected = i == screen.view.tab();
                commands.entity(tab).insert(classes(
                    "sf-inventory-tab",
                    &[("selected", selected), ("empty", *count == 0)],
                ));
                let key = &screen.view.tabs()[i].label;
                let name = match localizer.as_deref() {
                    Some(l) if l.0.has(key) => l.0.format(key, None).into_owned(),
                    _ => key.clone(),
                };
                let color = if selected { colors.new } else { colors.text };
                relabel(&mut commands, tab, format!("{name} ({count})"), color);
            }
        }

        // The window. Nothing focused yet: the first stack (a pad needs a starting point).
        if screen.view.focus().is_none() {
            screen.view.move_focus(0);
        }
        let frame = screen.grid.frame(&mut screen.view);
        let focused = frame.focus.map(|(_, k)| k);
        let frame_was = parts.grid.frame_at;
        let focus_cell = parts.grid.bind(
            &mut commands,
            &mut nodes,
            images.as_deref_mut(),
            server.as_deref(),
            colors,
            &frame,
            &screen.view,
            screen.held,
        );

        // Totals.
        let totals = screen.view.totals();
        let enc = totals.encumbrance;
        let totals_key = (
            enc.carried.to_bits(),
            enc.capacity.unwrap_or(-1.0).to_bits(),
        );
        if parts.totals_seen != Some(totals_key) {
            parts.totals_seen = Some(totals_key);
            commands
                .entity(parts.weight_text)
                .insert(Text::new(weight_text(&labels, enc)));
            if let Some(value) = parts.value_text {
                commands
                    .entity(value)
                    .insert(Text::new(format!("{} {}", labels.value, totals.value)));
            }
            if let Ok(mut bar) = bars.get_mut(parts.weight_bar) {
                // Bars are f32; carried weights are small.
                #[allow(clippy::cast_possible_truncation)]
                bar.set_if_neq(StatBar {
                    current: enc.carried as f32,
                    max: enc.capacity.unwrap_or(0.0) as f32,
                    kind: "encumbrance".into(),
                });
            }
        }

        // Focus changes go to the game (for the comparison).
        let mut told_on = false;
        if !parts.reported_once || parts.reported != focused {
            if quiet && parts.reported_once {
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                let mut event = UiFeelEvent::new("inventory.focus", parts.grid.frame);
                event.variant = focused.and_then(|s| screen.feel_variant(s));
                if let (Some(was), Some(now)) = (frame_was, parts.grid.frame_at) {
                    event.from = FeelFrom::Offset(was - now);
                }
                feel.write(event);
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                feel.write(UiFeelEvent::new("inventory.picture", parts.carry().map(|c| c.picture)));
            }
            screen.refused.take_if(|(s, _)| Some(*s) != focused);
            parts.reported_once = true;
            parts.reported = focused;
            if let Some(stack) = focused {
                screen.view.seen(stack);
            }
            if screen
                .compare
                .as_ref()
                .is_some_and(|c| Some(c.candidate) != focused)
            {
                screen.compare = None;
            }
            out.write(InventoryEvent {
                screen: root_entity,
                intent: InventoryIntent::Focused(focused),
            });
            told_on = true;
        }

        for (stack, variant, outcome) in screen.answers.drain(..) {
            let action = match outcome {
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                InventoryOutcome::Equipped => "inventory.equip",
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                InventoryOutcome::TakenOff => "inventory.take_off",
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                InventoryOutcome::Used => "inventory.use",
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                InventoryOutcome::Dropped => "inventory.drop",
                // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                InventoryOutcome::Refused(_) => "inventory.refuse",
            };
            let mut event = UiFeelEvent::new(action, parts.grid.icon_of(stack));
            event.variant = variant;
            if let Some(carry) = parts.carry() {
                event.from = FeelFrom::Node(carry.picture);
            }
            feel.write(event);
        }

        // Tooltip: on the focused cell (hover focuses), not over the split dialog.
        if let Some(tooltip) = &mut parts.tooltip {
            let tip = focus_cell
                .filter(|_| screen.count.is_none())
                .and_then(|cell| Some((cell, parts.grid.stack_of(cell)?)));
            tooltip.sync(
                &mut commands,
                &mut nodes,
                &geometry,
                root_entity,
                tip,
                &screen.view,
                screen.compare.as_ref(),
                &screen.stat_labels,
                &labels,
                colors,
            );
        }

        parts.count.sync_count(&mut commands, &mut nodes, &mut bars, screen, &labels);

        // Ghost follows the drag (see the observers); hidden when nothing is dragged.
        if screen.held.is_none()
            && let Ok(mut node) = nodes.get_mut(parts.ghost)
        {
            show(&mut node, false);
        }

        if is_target(&stack, root) {
            let wanted = if screen.count.is_some() {
                Some(parts.count.ok)
            } else {
                focus_cell
            };
            if let Some(wanted) = wanted
                && focus.get() != Some(wanted)
            {
                focus.set(wanted, FocusCause::Navigated);
            }
        }
        if told_on {
            held_screen.set_changed();
        }
    }
}

/// "Weight carried/capacity" (or just carried).
pub(crate) fn weight_text(labels: &ScreenLabels, enc: Encumbrance) -> String {
    match enc.capacity {
        Some(cap) => format!("{} {:.0}/{cap:.0}", labels.weight, enc.carried),
        None => format!("{} {:.0}", labels.weight, enc.carried),
    }
}

impl InventoryScreen {
    /// What the buttons do now in the window (`legend.rs`; checked against [`inventory_input`] and [`on_inventory_button`]).
    /// The Carry and Wear views name theirs in their own footer.
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels) -> Words {
        if self.layout != InventoryLayout::Window {
            return Words::new();
        }
        if self.count.is_some() {
            return words([(true, UiAction::Confirm, &labels.ok), (true, UiAction::Back, &labels.cancel)]);
        }
        let focused = self.view.focus().and_then(|s| self.view.row(s));
        let (tabs, held) = (self.view.tabs().len() > 1, self.held.is_some());
        words([
            (focused.is_some(), UiAction::Confirm, &own.select),
            (tabs, UiAction::TabPrev, &own.previous),
            (tabs, UiAction::TabNext, &own.next),
            (focused.is_some_and(|r| r.stack.count > 1), UiAction::Context1, &labels.split),
            (focused.is_some() && !held, UiAction::Context2, &own.move_item),
            // It puts a held stack back first.
            (true, UiAction::Back, if held { &labels.cancel } else { &labels.back }),
        ])
    }
}

/// Run condition: something of an open inventory runs on time: a held verb, a hovered slot, a scroll that glides.
pub(crate) fn input_live(screens: Query<&InventoryScreen>) -> bool {
    screens.iter().any(|s| s.repeat.is_some() || s.gliding || s.wear.waits())
}

/// Directions, tabs, split, pick up / put down, back, the wheel.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn inventory_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut wheel: MessageReader<MouseWheel>,
    mut stack: ResMut<ScreenStackRes>,
    // Real time: the world is paused behind the screen.
    time: Res<Time<Real>>,
    style: Res<InventoryGridStyle>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut InventoryScreen)>,
    mut out: MessageWriter<InventoryEvent>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    let lines: f32 = wheel
        .read()
        .map(|w| match w.unit {
            MouseScrollUnit::Line => -w.y,
            MouseScrollUnit::Pixel => -w.y / WHEEL_LINE,
        })
        .sum();
    for (entity, root, mut screen) in &mut screens {
        let screen = &mut *screen;
        // A drag leaves everything where it is: Back cancels it, nothing else is heard.
        if screen.dragged().is_some() {
            if actions.iter().any(|a| a.screen == root.0 && a.action == UiAction::Back) {
                screen.cancel_drag();
            }
            continue;
        }
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            let (dx, dy): (isize, isize) = match nav.direction {
                CompassOctant::North => (0, -1),
                CompassOctant::South => (0, 1),
                CompassOctant::East => (1, 0),
                CompassOctant::West => (-1, 0),
                _ => continue,
            };
            if let Some((_, _, picker)) = &mut screen.count {
                picker.step(i64::try_from(dx - 10 * dy).unwrap_or(0));
            } else if screen.layout == InventoryLayout::Wear {
                screen.wear_nav(dx, dy);
            } else {
                screen.grid.move_focus(&mut screen.view, dx, dy);
            }
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            let focused = screen.view.focus();
            let (quiet, window) = (screen.layout == InventoryLayout::Carry, screen.layout == InventoryLayout::Window);
            let intent = match action.action {
                UiAction::TabPrev if (quiet || window) && screen.count.is_none() => {
                    screen.view.cycle_tab(-1);
                    None
                }
                UiAction::TabNext if (quiet || window) && screen.count.is_none() => {
                    screen.view.cycle_tab(1);
                    None
                }
                // The shoulder buttons go through the Character view's entries, as up and down.
                UiAction::TabPrev if screen.layout == InventoryLayout::Wear && screen.count.is_none() => {
                    screen.wear_nav(0, -1);
                    None
                }
                UiAction::TabNext if screen.layout == InventoryLayout::Wear && screen.count.is_none() => {
                    screen.wear_nav(0, 1);
                    None
                }
                UiAction::SwitchView if screen.count.is_none() => {
                    screen.switch_view();
                    None
                }
                // R: on a slot of the Character view, the bag's list cut to what fits it; in the bag, that cut taken off.
                UiAction::Context2 if screen.layout == InventoryLayout::Wear && screen.count.is_none() => {
                    screen.see_all();
                    None
                }
                // X: what the focused slot wears comes off.
                UiAction::Context3 if screen.layout == InventoryLayout::Wear && screen.count.is_none() => screen.take_off_here(),
                UiAction::Context2 if quiet && screen.count.is_none() && screen.view.fit().is_some() => {
                    screen.clear_fit();
                    None
                }
                UiAction::Context4 if quiet && screen.count.is_none() => {
                    screen.next_sort();
                    None
                }
                // Splitting and moving a stack are the window's: the Carry view offers what its records say.
                UiAction::Context1 if !window && screen.count.is_none() => screen.ask_drop(),
                UiAction::Context1 if window && screen.count.is_none() => {
                    focused.map(InventoryIntent::SplitRequested)
                }
                UiAction::Context2 if window && screen.count.is_none() => {
                    screen.held = match screen.held {
                        Some(_) => None,
                        None => focused,
                    };
                    None
                }
                UiAction::Back => {
                    // Cancel the dialog, then the held stack, then close.
                    if screen.count.take().is_none() && screen.held.take().is_none() {
                        stack.0.close(root.0.as_str());
                    }
                    None
                }
                _ => None,
            };
            if let Some(intent) = intent {
                out.write(InventoryEvent {
                    screen: entity,
                    intent,
                });
            }
        }
        if lines != 0.0 && is_target(&stack, root) && screen.count.is_none() {
            let row = screen.grid.cell_extent();
            if screen.layout == InventoryLayout::Wear && screen.on_all() {
                screen.wear.all.glide_lines(lines);
            } else if screen.layout == InventoryLayout::Wear {
                screen.wear_nav(if lines > 0.0 { 1 } else { -1 }, 0);
            } else if screen.layout == InventoryLayout::Carry {
                screen.grid.glide_by(lines * row);
            } else {
                screen.grid.scroll_by(lines * row);
            }
        }
        let was = screen.grid.scroll();
        screen.grid.advance(time.delta_secs(), style.scroll_ease);
        screen.gliding = lines != 0.0 || screen.grid.scroll().to_bits() != was.to_bits() || (screen.gliding && time.delta().is_zero());
        screen.wear.all.advance(time.delta_secs(), style.scroll_ease);
    }
}

/// Holding the main verb does it again on the same stack, after a pause, until the stack is empty, the focus moves, the
/// input is let go or another screen covers this one (its cell never sees the release then).
pub(crate) fn repeat_held_verb(
    time: Res<Time<Real>>,
    style: Res<InventoryGridStyle>,
    confirm: Query<(&UiActionTag, &ActionValue)>,
    pressed: Query<&InventoryCell, With<Pressed>>,
    stack_of: Res<ScreenStackRes>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut InventoryScreen)>,
    mut out: MessageWriter<InventoryEvent>,
) {
    let key = confirm.iter().any(|(tag, value)| tag.0 == UiAction::Confirm && value.as_bool());
    for (entity, root, mut screen) in &mut screens {
        let Some((stack, left)) = screen.repeat else { continue };
        if !is_target(&stack_of, root) {
            screen.repeat = None;
            continue;
        }
        let held = key || pressed.iter().any(|c| c.0 == Some(stack));
        if !held || screen.view.focus() != Some(stack) || screen.view.row(stack).is_none() {
            screen.repeat = None;
            continue;
        }
        let left = left - time.delta_secs();
        if left > 0.0 {
            screen.repeat = Some((stack, left));
        } else {
            screen.repeat = Some((stack, style.repeat[1]));
            out.write(InventoryEvent { screen: entity, intent: InventoryIntent::Use(stack) });
        }
    }
}

/// The strip the Carry view's scrollbar takes the mouse in, and the bar's width at rest and under the pointer, percent of
/// the screen's height.
// tunables: const (fallback look, as the Carry view's text sizes)
const SCROLL_STRIP: f32 = 2.2;
// tunables: const (fallback look, as above)
const SCROLL_THIN: f32 = 0.5;
// tunables: const (fallback look, as above)
const SCROLL_WIDE: f32 = 1.1;

/// On the Carry view's scrollbar strip: drag the bar, or press the strip to bring the bar there.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct GridScrollbar {
    hovered: bool,
    /// How wide the bar is now: 0 thin, 1 wide (it glides toward what `hovered` or `grab` ask).
    mix: f32,
    /// Where on the bar it is held, as a fraction of the strip from the bar's top.
    grab: Option<f32>,
}

/// The pointer's place on `track`, 0 at its top and 1 at its bottom (may be outside while dragging).
fn along(track: (&ComputedNode, &UiGlobalTransform), pointer: Vec2, ui_scale: Option<&UiScale>) -> f32 {
    let (node, at) = track;
    let scale = node.inverse_scale_factor();
    let height = (node.size().y * scale).max(1.0);
    let top = at.translation.y * scale - height / 2.0;
    (pointer.y / ui_scale.map_or(1.0, |s| s.0) - top) / height
}

/// The scrollbar is pressed at `pointer` while its bar covers `thumb` (start and length, fractions of the strip): it is
/// held there. Pressed beside the bar: where the bar goes, its middle under the pointer.
pub(crate) fn press_bar(
    (bar, node, at): (&mut GridScrollbar, &ComputedNode, &UiGlobalTransform),
    pointer: Vec2,
    ui_scale: Option<&UiScale>,
    (start, length): (f32, f32),
) -> Option<f32> {
    let y = along((node, at), pointer, ui_scale);
    let on_bar = (start..=start + length).contains(&y);
    let grab = if on_bar { y - start } else { length / 2.0 };
    bar.grab = Some(grab);
    (!on_bar).then_some(y - grab)
}

/// Where the held scrollbar goes with the pointer at `pointer` (`None`: it is not held).
pub(crate) fn drag_bar(
    (bar, node, at): (&GridScrollbar, &ComputedNode, &UiGlobalTransform),
    pointer: Vec2,
    ui_scale: Option<&UiScale>,
) -> Option<f32> {
    Some(along((node, at), pointer, ui_scale) - bar.grab?)
}

pub(crate) type Tracks<'w, 's> = Query<'w, 's, (&'static mut GridScrollbar, &'static ComputedNode, &'static UiGlobalTransform)>;

pub(crate) fn on_scrollbar_press(
    press: On<PointerPress>,
    mut tracks: Tracks,
    parents: Query<&ChildOf>,
    ui_scale: Option<Res<UiScale>>,
    mut screens: Query<&mut InventoryScreen>,
) {
    let Ok((mut bar, node, at)) = tracks.get_mut(press.entity) else {
        return;
    };
    let Some(root) = screen_of(press.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(root) else {
        return;
    };
    let Some(thumb) = screen.list_thumb() else {
        return;
    };
    if let Some(to) = press_bar((&mut bar, node, at), press.pointer.position, ui_scale.as_deref(), thumb) {
        screen.list_thumb_to(to);
    }
}

pub(crate) fn on_scrollbar_drag(
    drag: On<PointerDrag>,
    tracks: Tracks,
    parents: Query<&ChildOf>,
    ui_scale: Option<Res<UiScale>>,
    mut screens: Query<&mut InventoryScreen>,
) {
    let Some(to) = tracks.get(drag.entity).ok().and_then(|bar| drag_bar(bar, drag.pointer.position, ui_scale.as_deref())) else {
        return;
    };
    let Some(root) = screen_of(drag.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(mut screen) = screens.get_mut(root) {
        screen.list_thumb_to(to);
    }
}

pub(crate) fn on_scrollbar_drag_end(end: On<PointerDragEnd>, mut bars: Query<&mut GridScrollbar>) {
    if let Ok(mut bar) = bars.get_mut(end.entity) {
        bar.grab = None;
    }
}

/// Let go without having moved (a moved one ends as a drag).
pub(crate) fn on_scrollbar_release(release: On<PointerRelease>, mut bars: Query<&mut GridScrollbar>) {
    if let Ok(mut bar) = bars.get_mut(release.entity) {
        bar.grab = None;
    }
}

pub(crate) fn on_scrollbar_over(over: On<PointerOver>, mut bars: Query<&mut GridScrollbar>) {
    if let Ok(mut bar) = bars.get_mut(over.entity) {
        bar.hovered = true;
    }
}

pub(crate) fn on_scrollbar_out(out: On<PointerOut>, mut bars: Query<&mut GridScrollbar>) {
    if let Ok(mut bar) = bars.get_mut(out.entity) {
        bar.hovered = false;
    }
}

/// Run condition: a scrollbar changed, or is not as wide yet as the pointer makes it.
#[allow(clippy::float_cmp)] // the end of the way is written, not computed
pub(crate) fn scrollbar_moves(bars: Query<Ref<GridScrollbar>>) -> bool {
    bars.iter().any(|bar| bar.is_changed() || bar.mix != if bar.hovered || bar.grab.is_some() { 1.0 } else { 0.0 })
}

/// The bar glides to its wide form while the pointer is on it or drags it, and back (`scroll_glide` seconds; reduced motion
/// and 0 jump). The strip keeps its size, so pressing and grabbing work all along the glide.
#[allow(clippy::float_cmp, clippy::needless_pass_by_value)] // the mix is set to exactly its target; system parameters
pub(crate) fn sync_scrollbars(
    mut bars: Query<(&mut GridScrollbar, &Children)>,
    mut nodes: Query<&mut Node>,
    style: Res<InventoryGridStyle>,
    feel: Option<Res<UiFeel>>,
    time: Res<Time<Real>>,
) {
    let jump = style.scroll_glide <= 0.0 || feel.is_some_and(|f| f.style.reduce);
    for (mut bar, children) in &mut bars {
        let target = if bar.hovered || bar.grab.is_some() { 1.0 } else { 0.0 };
        let mix = if jump || bar.mix == target {
            target
        } else {
            let step = time.delta_secs() / style.scroll_glide;
            if target > bar.mix { (bar.mix + step).min(target) } else { (bar.mix - step).max(target) }
        };
        if bar.mix != mix {
            bar.mix = mix;
        } else if !bar.is_changed() {
            continue;
        }
        let eased = mix * mix * (3.0 - 2.0 * mix);
        let width = SCROLL_THIN + (SCROLL_WIDE - SCROLL_THIN) * eased;
        for child in children {
            if let Ok(mut node) = nodes.get_mut(*child) {
                node.width = Val::Vh(width);
                node.right = Val::Vh((SCROLL_WIDE - width) / 2.0);
            }
        }
    }
}

/// A cell activated: use it, or drop the held stack there. Tabs and split buttons too.
pub(crate) fn on_inventory_button(
    activate: On<Activate>,
    cells: Query<&InventoryCell>,
    buttons: Query<&InventoryButton>,
    parents: Query<&ChildOf>,
    style: Res<InventoryGridStyle>,
    mut screens: Query<&mut InventoryScreen>,
    mut out: MessageWriter<InventoryEvent>,
) {
    let entity = activate.entity;
    let (cell, button) = (cells.get(entity).ok(), buttons.get(entity).ok());
    if cell.is_none() && button.is_none() {
        return;
    }
    let Some(root) = screen_of(entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(root) else {
        return;
    };
    let mut send = |intent| {
        out.write(InventoryEvent {
            screen: root,
            intent,
        });
    };
    if let Some(InventoryCell(Some(stack))) = cell {
        if screen.count.is_some() {
            return;
        }
        if screen.layout == InventoryLayout::Wear {
            if screen.drag_spent() {
                return;
            }
            screen.wear_point_at(*stack);
            if let Some(intent) = screen.wear_focused() {
                send(intent);
            }
            return;
        }
        match screen.held.take() {
            Some(held) if held != *stack => send(InventoryIntent::Merge {
                from: held,
                into: Some(*stack),
            }),
            Some(_) => {}
            None => {
                let InventoryScreen { grid, view, .. } = &mut *screen;
                grid.point_at(view, *stack);
                // The Carry view does only what the item's category offers.
                if screen.layout == InventoryLayout::Window {
                    send(InventoryIntent::Use(*stack));
                } else if let Some(verb) = screen.primary(*stack).map(|v| v.verb) {
                    screen.repeat = verb.repeats().then_some((*stack, style.repeat[0]));
                    send(InventoryIntent::Use(*stack));
                } else {
                    // content: code (an action the screen reports; what it plays is its `ui.feel` row)
                    screen.answer(*stack, InventoryOutcome::Refused("inventory-refuse-nothing".to_owned()));
                }
            }
        }
        return;
    }
    match button {
        Some(InventoryButton::Tab(i)) => screen.view.set_tab(*i),
        Some(InventoryButton::Sort) => screen.next_sort(),
        Some(InventoryButton::ClearFit) => screen.clear_fit(),
        Some(InventoryButton::SplitLess) => {
            if let Some((_, _, p)) = &mut screen.count {
                p.step(-1);
            }
        }
        Some(InventoryButton::SplitMore) => {
            if let Some((_, _, p)) = &mut screen.count {
                p.step(1);
            }
        }
        Some(InventoryButton::SplitOk) => {
            if let Some((what, stack, picker)) = screen.count.take() {
                let count = picker.value();
                send(match what {
                    CountFor::Split => InventoryIntent::Split { stack, count },
                    CountFor::Drop => InventoryIntent::Drop { stack, count },
                });
            }
        }
        Some(InventoryButton::SplitCancel) => screen.count = None,
        None => {}
    }
}

/// Hover focuses a cell (and shows its tooltip).
pub(crate) fn on_cell_over(
    over: On<PointerOver>,
    cells: Query<&InventoryCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut InventoryScreen>,
) {
    let Ok(InventoryCell(Some(stack))) = cells.get(over.entity) else {
        return;
    };
    let Some(root) = screen_of(over.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.count.is_none()
        && screen.dragged().is_none()
        && screen.focused() != Some(*stack)
    {
        if screen.layout == InventoryLayout::Wear {
            screen.wear_point_at(*stack);
            return;
        }
        let InventoryScreen { grid, view, .. } = &mut *screen;
        grid.point_at(view, *stack);
    }
}

/// Drag start: the stack is held and its ghost shows.
pub(crate) fn on_cell_drag_start(
    start: On<PointerDragStart>,
    cells: Query<&InventoryCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<(&mut InventoryScreen, &InventoryParts)>,
    mut nodes: Query<&mut Node>,
    children: Query<&Children>,
    mut commands: Commands,
) {
    let Ok(InventoryCell(Some(stack))) = cells.get(start.entity) else {
        return;
    };
    let Some(root) = screen_of(start.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok((mut screen, parts)) = screens.get_mut(root) else {
        return;
    };
    if screen.layout != InventoryLayout::Window {
        return;
    }
    screen.held = Some(*stack);
    let name = screen
        .view
        .row(*stack)
        .map(|r| r.info.name.clone())
        .unwrap_or_default();
    move_ghost(
        &mut commands,
        &mut nodes,
        &children,
        parts.ghost,
        start.pointer.position,
        Some(name),
    );
}

/// The ghost follows the pointer.
pub(crate) fn on_cell_drag(
    drag: On<PointerDrag>,
    cells: Query<&InventoryCell>,
    parents: Query<&ChildOf>,
    screens: Query<&InventoryParts>,
    mut commands: Commands,
) {
    if !cells.contains(drag.entity) {
        return;
    }
    let Some(root) = screen_of(drag.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(parts) = screens.get(root) {
        place_ghost(&mut commands, parts.ghost, drag.pointer.position);
    }
}

/// Dropped on another cell: merge.
pub(crate) fn on_cell_drop(
    drop: On<PointerDragDrop>,
    cells: Query<&InventoryCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut InventoryScreen>,
    mut out: MessageWriter<InventoryEvent>,
) {
    let (Ok(InventoryCell(Some(into))), Ok(InventoryCell(Some(from)))) =
        (cells.get(drop.entity), cells.get(drop.dropped))
    else {
        return;
    };
    let Some(root) = screen_of(drop.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.layout != InventoryLayout::Wear
    {
        screen.held = None;
        if from != into {
            out.write(InventoryEvent {
                screen: root,
                intent: InventoryIntent::Merge {
                    from: *from,
                    into: Some(*into),
                },
            });
        }
    }
}

/// Drag over: nothing held any more.
pub(crate) fn on_cell_drag_end(
    end: On<PointerDragEnd>,
    cells: Query<&InventoryCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut InventoryScreen>,
) {
    if !cells.contains(end.entity) {
        return;
    }
    if let Some(root) = screen_of(end.entity, &parents, |e| screens.contains(e))
        && let Ok(mut screen) = screens.get_mut(root)
    {
        screen.held = None;
    }
}

/// The drag ghost is a window-level node: it goes with its screen.
pub(crate) fn on_inventory_removed(
    removed: On<Remove<InventoryParts>>,
    parts: Query<&InventoryParts>,
    mut commands: Commands,
) {
    if let Ok(parts) = parts.get(removed.entity)
        && let Ok(mut ghost) = commands.get_entity(parts.ghost)
    {
        ghost.despawn();
    }
}

/// A full-screen view closes (a switch to the other one keeps its screen).
pub(crate) fn on_screen_closed(removed: On<Remove<InventoryScreen>>, screens: Query<&InventoryScreen>, mut feel: MessageWriter<UiFeelEvent>) {
    if screens.get(removed.entity).is_ok_and(|s| s.layout != InventoryLayout::Window) {
        // content: code (an action the screen reports; what it plays is its `ui.feel` row)
        feel.write(UiFeelEvent::new("inventory.close", None));
    }
}

#[cfg(test)]
mod ghost_tests {
    use bevy_ecs::system::RunSystemOnce;

    use super::*;

    /// The dragged name stands beside the mouse at every interface size.
    #[test]
    fn the_dragged_name_is_at_the_pointer_at_every_interface_size() {
        for scale in [0.75, 1.0, 1.5] {
            let mut world = World::new();
            world.insert_resource(UiScale(scale));
            let ghost = world.spawn(Node { display: Display::None, ..Node::default() }).id();
            let at = Vec2::new(1200.0, 600.0);
            let drag = move |mut commands: Commands, mut nodes: Query<&mut Node>, children: Query<&Children>| {
                move_ghost(&mut commands, &mut nodes, &children, ghost, at, None);
            };
            world.run_system_once(drag).unwrap();
            let node = world.get::<Node>(ghost).unwrap();
            assert_ne!(node.display, Display::None);
            let (Val::Px(x), Val::Px(y)) = (node.left, node.top) else { panic!("{node:?}") };
            // As drawn: 8 px of the interface to the right and below.
            assert!((Vec2::new(x, y) * scale - at - 8.0 * scale).length() < 0.01, "{scale}: {x} {y}");
        }
    }
}
