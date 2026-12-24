//! The container (loot) screen (inventory.md "Container and barter"), full screen in the Carry view's quiet style: the
//! container's grid on the left, the player's on the right, each under its name, and between them the focused item's
//! panel (`carry.rs`, compared with what the player wears). One footer: the keys with their words, each on its own fixed
//! place. The player's load stands under their name. Only the panel names an item; every part has a fixed share of the width, so nothing
//! moves on hover. Two [`InventoryView`]s with the inventory screen's grid, quantity dialog and drag ghost.
//!
//! The app owns both holders: this screen sends [`ContainerEvent`]s (move part or all of a
//! stack to the other side, take all) and the app applies them and re-syncs the views. A focus change is reported too
//! ([`ContainerIntent::Focused`]): the app answers with the [`Comparison`].
//!
//! Input (behaviour after Morrowind's container window and Skyrim's two-pane transfer): the
//! d-pad moves in a grid and crosses to the other pane at the side edge, LB/RB pick the
//! container or the player pane, A moves the focused stack whole, X asks how many first
//! (stacks of more than one), Y takes all, B cancels the dialog, then closes. With a mouse:
//! hover focuses (and never scrolls), click moves a stack, drag one onto the other pane to move it,
//! the wheel glides through the pane in use, each pane's scrollbar drags its own list.

use bevy_asset::AssetServer;
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_input::mouse::{MouseScrollUnit, MouseWheel};
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_picking::Pickable;
use bevy_picking::events::{
    PointerDrag, PointerDragDrop, PointerDragEnd, PointerDragStart, PointerOver, PointerPress,
};
use bevy_text::TextColor;
use bevy_ui::prelude::*;
use bevy_time::{Real, Time};
use bevy_ui::{ComputedNode, ComputedUiRenderTargetInfo, UiScale};
use bevy_ui_widgets::Activate;
use sf_rpg::{Holder, StackId};
use sf_ui_bevy::{
    GamepadFamily, InputMode, RichImages, ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiKeymap, UiLocalizer,
    UiNavEvent, UiOwnsFocus, UiScreenRoot, WHEEL_LINE,
};
use sf_ui_inventory::{Comparison, Encumbrance, InventoryData, InventoryGrid, InventoryView, QuantityPicker};

use crate::carry::{self, Detail, HINTS, Hint, Shown};
use crate::inventory::{
    GridPane, InventoryCell, InventoryGridStyle, SplitDialog, Tracks, drag_bar, move_ghost,
    press_bar, spawn_ghost, weight_text,
};
use crate::kit::{self, GAP};
use crate::labels::ScreenLabels;
use crate::legend::{Words, words};
use crate::widgets::{ScreenColors, StatBar, classes, part, role, show, spawn_bar, spawn_button, text_px};
use crate::{is_target, screen_of};

/// Which pane: the container (left) or the player (right).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContainerSide {
    Container,
    Player,
}

impl ContainerSide {
    pub const BOTH: [Self; 2] = [Self::Container, Self::Player];

    #[must_use]
    pub fn other(self) -> Self {
        match self {
            Self::Container => Self::Player,
            Self::Player => Self::Container,
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Container => 0,
            Self::Player => 1,
        }
    }
}

/// What the player asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContainerIntent {
    /// Move `count` pieces of `stack` from holder `from` to holder `to` (the other pane).
    Move {
        from: Holder,
        to: Holder,
        stack: StackId,
        count: u32,
    },
    /// Move every stack of the container to the player.
    TakeAll { from: Holder, to: Holder },
    /// The pane in use or its focused stack changed: fill [`ContainerScreen::compare`] for it. A stack id belongs to one
    /// holder, so the side is part of the question.
    Focused { side: ContainerSide, stack: Option<StackId> },
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ContainerEvent {
    pub screen: Entity,
    pub intent: ContainerIntent,
}

/// On a screen root: the container screen over the container's and the player's views.
#[derive(Component)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct ContainerScreen {
    /// The container's stacks (left pane).
    pub container: InventoryView,
    /// The player's stacks (right pane).
    pub player: InventoryView,
    /// The container pane's grid and the player pane's.
    pub grids: [InventoryGrid; 2],
    /// The container's display name (its pane's heading).
    pub title: String,
    /// Taking from it is a crime in the app's rules: the pane and Take all get the `owned` class, colour and words
    /// ([`ScreenLabels::container_owned`]); the screen itself treats it like any other.
    pub owned: bool,
    /// The bag's records: which number a category shows, the facts under an item.
    pub data: InventoryData,
    /// The focused stack against what the player wears, filled by the app on [`ContainerIntent::Focused`].
    pub compare: Option<Comparison>,
    pub(crate) active: ContainerSide,
    pub(crate) count: Option<(ContainerSide, StackId, QuantityPicker)>,
    held: Option<(ContainerSide, StackId)>,
    /// A pane still glides after the wheel.
    gliding: bool,
}

impl ContainerScreen {
    pub fn new(container: InventoryView, player: InventoryView) -> Self {
        Self {
            container,
            player,
            grids: [
                InventoryGrid::new(1, 1.0, 1.0),
                InventoryGrid::new(1, 1.0, 1.0),
            ],
            title: String::new(),
            owned: false,
            data: InventoryData::default(),
            compare: None,
            active: ContainerSide::Container,
            count: None,
            held: None,
            gliding: false,
        }
    }

    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    #[must_use]
    pub fn with_owned(mut self, owned: bool) -> Self {
        self.owned = owned;
        self
    }

    #[must_use]
    pub fn with_data(mut self, data: InventoryData) -> Self {
        self.data = data;
        self
    }

    pub fn view(&self, side: ContainerSide) -> &InventoryView {
        match side {
            ContainerSide::Container => &self.container,
            ContainerSide::Player => &self.player,
        }
    }

    pub fn view_mut(&mut self, side: ContainerSide) -> &mut InventoryView {
        match side {
            ContainerSide::Container => &mut self.container,
            ContainerSide::Player => &mut self.player,
        }
    }

    /// The pointer is on `stack` of `side`: focused, its pane the one in use, without scrolling.
    fn point_at(&mut self, side: ContainerSide, stack: StackId) {
        self.active = side;
        let view = match side {
            ContainerSide::Container => &mut self.container,
            ContainerSide::Player => &mut self.player,
        };
        if view.focus() != Some(stack) {
            self.grids[side.index()].point_at(view, stack);
        }
    }

    /// The pane the pad and the wheel act on.
    pub fn active(&self) -> ContainerSide {
        self.active
    }

    pub fn set_active(&mut self, side: ContainerSide) {
        self.active = side;
    }

    /// The "how many?" dialog: the stack it moves, from which side, and the count picked.
    pub fn count_dialog(&self) -> Option<&(ContainerSide, StackId, QuantityPicker)> {
        self.count.as_ref()
    }

    /// The stack the panel is about: the pane in use's.
    pub fn focused(&self) -> (ContainerSide, Option<StackId>) {
        (self.active, self.view(self.active).focus())
    }

    /// The stack being dragged.
    pub fn held(&self) -> Option<(ContainerSide, StackId)> {
        self.held
    }

    /// The move of `count` pieces of `stack` from `side` to the other.
    fn move_intent(&self, side: ContainerSide, stack: StackId, count: u32) -> ContainerIntent {
        ContainerIntent::Move {
            from: self.view(side).holder(),
            to: self.view(side.other()).holder(),
            stack,
            count,
        }
    }

    /// Moves the whole stack (A, click, drop on the other pane).
    fn move_whole(&self, side: ContainerSide, stack: StackId) -> Option<ContainerIntent> {
        let count = self.view(side).row(stack)?.stack.count;
        Some(self.move_intent(side, stack, count))
    }

    /// X: one piece moves at once, a larger stack asks how many (all of it to start with).
    fn ask_count(&mut self, side: ContainerSide, stack: StackId) -> Option<ContainerIntent> {
        let count = self.view(side).row(stack)?.stack.count;
        if count <= 1 {
            return Some(self.move_intent(side, stack, count));
        }
        self.count = QuantityPicker::new(1, count, count).map(|p| (side, stack, p));
        None
    }

    fn take_all(&self) -> Option<ContainerIntent> {
        (!self.container.rows().is_empty()).then(|| ContainerIntent::TakeAll {
            from: self.container.holder(),
            to: self.player.holder(),
        })
    }
}

/// On a pane's root: which side it shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerPane(pub ContainerSide);

/// A button of the container screen and what it does.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerButton {
    TakeAll,
    Close,
    CountLess,
    CountMore,
    CountOk,
    CountCancel,
}

#[derive(Debug)]
struct PaneParts {
    root: Entity,
    title: Entity,
    /// The words of a pane without stacks, and whether they show.
    empty: Entity,
    empty_seen: bool,
    grid: GridPane,
    /// (active, owned, title) shown now.
    seen: Option<(bool, bool, String)>,
}

/// The screen's parts and pools.
#[derive(Component, Debug)]
pub struct ContainerParts {
    panes: [PaneParts; 2],
    /// The container's contents over its limit, then the player's load.
    capacity_text: Entity,
    capacity_seen: Option<(u64, u64)>,
    weight_text: Entity,
    weight_bar: Entity,
    weight_seen: Option<(u64, u64)>,
    detail: Detail,
    /// The focus last reported as [`ContainerIntent::Focused`].
    reported: Option<(ContainerSide, Option<StackId>)>,
    hints: [Hint; HINTS],
    hints_seen: Option<[Said; HINTS]>,
    count: SplitDialog,
    ghost: Entity,
}

/// A footer hint: whether it holds now, its key's glyph, its word.
type Said = (bool, String, String);

/// The footer's places, in order.
const TAKE_ALL: usize = 2;
const CLOSE: usize = 4;

impl ContainerParts {
    /// The pane widget of `side`.
    pub fn pane(&self, side: ContainerSide) -> Entity {
        self.panes[side.index()].root
    }

    /// Every cell widget in `side`'s pool.
    pub fn cells(&self, side: ContainerSide) -> impl Iterator<Item = Entity> + '_ {
        self.panes[side.index()].grid.cells()
    }

    /// The cell showing `stack` on `side`, if it is in the window.
    pub fn cell_of(&self, side: ContainerSide, stack: StackId) -> Option<Entity> {
        self.panes[side.index()].grid.cell_of(stack)
    }

    pub fn take_all(&self) -> Entity {
        self.hints[TAKE_ALL].root
    }

    /// The Take all button's words, and `side`'s heading.
    pub fn take_all_text(&self) -> Entity {
        self.hints[TAKE_ALL].word
    }

    /// The container's contents over its limit, empty for one without.
    pub fn capacity_text(&self) -> Entity {
        self.capacity_text
    }

    pub fn title(&self, side: ContainerSide) -> Entity {
        self.panes[side.index()].title
    }

    pub fn close(&self) -> Entity {
        self.hints[CLOSE].root
    }

    /// The words that stand in `side`'s pane while it is empty.
    pub fn empty(&self, side: ContainerSide) -> Entity {
        self.panes[side.index()].empty
    }

    /// The focused item's panel: its root, name, number, difference and line.
    pub fn detail(&self) -> [Entity; 5] {
        [self.detail.root, self.detail.name, self.detail.number, self.detail.delta, self.detail.line]
    }

    /// The footer's hints in their places: Take or Put, How many, Take all, the other side, Back. One that does not hold
    /// now is hidden and keeps its place.
    pub fn hints(&self) -> [Entity; HINTS] {
        std::array::from_fn(|i| self.hints[i].root)
    }

    pub fn count_dialog(&self) -> Entity {
        self.count.root
    }
}

/// A pane's share of the width; the panel between them takes the rest.
// tunables: const (fallback look; a theme sheet sets the sizes)
const PANE_WIDTH: f32 = 35.0;
/// A footer hint's place, percent of the width: an equal share for each of the [`HINTS`].
// tunables: const (as above)
const HINT_WIDTH: f32 = 20.0;
/// The footer's least height. With the gap under it, it is the room the shared frame leaves for the line of keys.
// tunables: const (as above)
const FOOTER_HEIGHT: f32 = 40.0;

/// One pane under `body`: its grid, and the words for an empty one. Its name is `title`, in the head.
fn spawn_pane(commands: &mut Commands, body: Entity, title: Entity, side: ContainerSide, colors: &ScreenColors) -> PaneParts {
    let root = commands
        .spawn((
            part("sf-container-pane"),
            // The grid scrolls inside it.
            Node { width: Val::Percent(PANE_WIDTH), flex_shrink: 0.0, min_height: Val::Px(0.0), column_gap: text_px(GAP[1]), ..Node::default() },
            ContainerPane(side),
            ChildOf(body),
        ))
        .id();
    let mut grid = GridPane::spawn_quiet(commands, root, colors);
    // A press may become a drag to the other pane.
    grid.answer_release();
    let nothing = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), display: Display::None, ..Node::default() };
    let empty = commands
        .spawn((part("sf-container-empty"), Text::new(""), colors.font(1.0), TextColor(colors.muted), nothing, Pickable::IGNORE, ChildOf(root)))
        .id();
    PaneParts { root, title, empty, empty_seen: false, grid, seen: None }
}

/// A side's place in the head, over its grid: its name, and what is said under it. The container's reaches over the panel in the middle
/// too: a long name takes few lines there, and leaves the grids their height on a small window.
fn spawn_head(commands: &mut Commands, head: Entity, title: Entity, side: ContainerSide) -> Entity {
    let column = Node { flex_direction: FlexDirection::Column, row_gap: text_px(GAP[0]), ..Node::default() };
    let node = match side {
        ContainerSide::Container => Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..column },
        ContainerSide::Player => Node { width: Val::Percent(PANE_WIDTH), flex_shrink: 0.0, ..column },
    };
    let place = commands.spawn((part("sf-container-head"), node, ChildOf(head))).id();
    commands.entity(place).add_child(title);
    place
}

/// A hint in its place: a word that has no room beside its key (large text, a long key's name) goes under it.
fn hint_node() -> Node {
    Node { max_width: Val::Percent(100.0), flex_wrap: FlexWrap::Wrap, column_gap: text_px(GAP[1]), align_items: AlignItems::Center, ..Node::default() }
}

/// A footer hint that is clicked too.
fn spawn_hint_button(commands: &mut Commands, place: Entity, name: &'static str, does: ContainerButton, colors: &ScreenColors) -> Hint {
    let (root, word) = spawn_button(commands, Some(place), name, "", colors);
    commands.entity(root).insert((hint_node(), does));
    commands.entity(word).insert(part("sf-carry-verb"));
    let (key, glyph) = carry::spawn_key(commands, root, colors);
    commands.entity(root).insert_children(0, &[key]);
    Hint { root, glyph, word }
}

pub(crate) fn spawn_container(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    roots: Query<Entity, Added<ContainerScreen>>,
) {
    for root in &roots {
        let screen = kit::full_screen(&mut commands, root, "sf-container", "", &colors);
        // The footer stands in the room for the keys: its verbs are clicked too, and hold with any device.
        commands.entity(root).entry::<Node>().and_modify(|mut n| n.padding.bottom = text_px(GAP[2]));
        // One head over both panes, so that both grids start at one height however long a name is.
        commands.entity(screen.head).entry::<Node>().and_modify(|mut n| {
            (n.flex_wrap, n.align_items) = (FlexWrap::NoWrap, AlignItems::Start);
        });
        let their_head = spawn_head(&mut commands, screen.head, screen.title, ContainerSide::Container);
        let capacity_text = commands.spawn((kit::small_text("sf-container-capacity", "", &colors), ChildOf(their_head))).id();
        let my_title = commands.spawn(kit::title_text("sf-container-pane-title", "", &colors)).id();
        let my_head = spawn_head(&mut commands, screen.head, my_title, ContainerSide::Player);
        let load = Node { flex_wrap: FlexWrap::Wrap, column_gap: text_px(GAP[1]), ..Node::default() };
        let load = carry::row(&mut commands, my_head, "sf-container-load", load);
        let weight_text = commands.spawn((kit::small_text("sf-container-weight", "", &colors), ChildOf(load))).id();
        let bar = StatBar { current: 0.0, max: 0.0, kind: String::new() };
        let weight_bar = spawn_bar(&mut commands, load, "sf-carry-load", bar, &colors);

        let body = screen.body;
        let theirs = spawn_pane(&mut commands, body, screen.title, ContainerSide::Container, &colors);
        let detail = carry::spawn_detail(&mut commands, body, &colors);
        carry::steady_detail(&mut commands, &detail, &colors);
        let mine = spawn_pane(&mut commands, body, my_title, ContainerSide::Player, &colors);

        let footer = Node { width: Val::Percent(100.0), min_height: text_px(FOOTER_HEIGHT), flex_shrink: 0.0, ..Node::default() };
        let footer = carry::row(&mut commands, root, "sf-container-footer", footer);
        // Each hint has its own place, so that one that does not hold now moves none of the others.
        let hints = std::array::from_fn(|i| {
            let place = Node { width: Val::Percent(HINT_WIDTH), padding: UiRect::right(text_px(GAP[1])), flex_shrink: 0.0, ..Node::default() };
            let place = carry::row(&mut commands, footer, "sf-container-hint", place);
            let hint = match i {
                TAKE_ALL => spawn_hint_button(&mut commands, place, "sf-container-take-all", ContainerButton::TakeAll, &colors),
                CLOSE => spawn_hint_button(&mut commands, place, "sf-container-close", ContainerButton::Close, &colors),
                _ => {
                    let hint = carry::spawn_hint(&mut commands, place, &colors);
                    commands.entity(hint.root).insert(hint_node());
                    hint
                }
            };
            for text in [hint.glyph, hint.word] {
                commands.entity(text).insert(colors.font(1.0));
            }
            hint
        });

        let count = SplitDialog::spawn(
            &mut commands,
            root,
            labels.take_count.clone(),
            [
                ContainerButton::CountLess,
                ContainerButton::CountMore,
                ContainerButton::CountOk,
                ContainerButton::CountCancel,
            ],
            &labels,
            &colors,
        );
        let ghost = spawn_ghost(&mut commands, &colors);
        commands.entity(root).insert(ContainerParts {
            panes: [theirs, mine],
            capacity_text,
            capacity_seen: None,
            weight_text,
            weight_bar,
            weight_seen: None,
            detail,
            reported: None,
            hints,
            hints_seen: None,
            count,
            ghost,
        });
    }
}

/// What the keys are called: their bindings, the device in use, the pad's family.
type Keys<'w> = (Option<Res<'w, UiKeymap>>, Option<Res<'w, InputMode>>, Option<Res<'w, GamepadFamily>>);

/// The views → both grids, headings, the focused item's panel, the footer, the count dialog and
/// `InputFocus`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn sync_container(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    style: Res<InventoryGridStyle>,
    stack: Res<ScreenStackRes>,
    server: Option<Res<AssetServer>>,
    mut images: Option<ResMut<RichImages>>,
    computed: Query<&ComputedNode>,
    localizer: Option<Res<UiLocalizer>>,
    keys: Keys,
    mut screens: Query<(
        Entity,
        &UiScreenRoot,
        &ComputedUiRenderTargetInfo,
        &mut ContainerScreen,
        &mut ContainerParts,
    )>,
    mut nodes: Query<&mut Node>,
    mut hidden: Query<&mut Visibility>,
    mut bars: Query<&mut StatBar>,
    mut focus: ResMut<InputFocus>,
    mut out: MessageWriter<ContainerEvent>,
) {
    let colors = &*colors;
    let glyph = carry::glyphs(keys.0.as_deref(), keys.1.as_deref(), keys.2.as_deref());
    for (root_entity, root, target, mut screen, mut parts) in &mut screens {
        // No screen known yet (the first frame): the reference height, fitted again once it is.
        let height = Some(target.logical_size().y).filter(|h| *h > 0.0).unwrap_or(1080.0);
        let cells = style.quiet(height);
        // The focus and the grids settle and are drawn right here: no change that anyone waits for.
        let screen = screen.bypass_change_detection();
        let parts = &mut *parts;
        // An emptied pane hands the pad to the other one.
        let active = screen.active;
        if screen.view(active).rows().is_empty() && !screen.view(active.other()).rows().is_empty() {
            screen.active = active.other();
        }

        let mut focus_cell = None;
        for side in ContainerSide::BOTH {
            let i = side.index();
            let is_active = side == screen.active;
            let pane = &mut parts.panes[i];
            pane.grid
                .fit(&mut commands, &mut screen.grids[i], &computed, cells);

            let owned = screen.owned && side == ContainerSide::Container;
            let title = match side {
                ContainerSide::Container if owned => labels.container_owned.replace("{name}", &screen.title),
                ContainerSide::Container => screen.title.clone(),
                ContainerSide::Player => labels.inventory.clone(),
            };
            let key = (is_active, owned, title);
            if pane.seen.as_ref() != Some(&key) {
                commands.entity(pane.root).insert(classes(
                    "sf-container-pane",
                    &[("active", is_active), ("owned", owned)],
                ));
                // The pane in use is told as an open tab is: light, the other one quiet. The accent is the focused cell's alone.
                let color = if owned {
                    colors.owned
                } else if is_active {
                    colors.text
                } else {
                    colors.muted
                };
                let class = classes("sf-container-pane-title", &[(role::TITLE, true), ("active", is_active), ("owned", owned)]);
                commands.entity(pane.title).insert((Text::new(key.2.clone()), TextColor(color), class));
                if side == ContainerSide::Container {
                    let button = &parts.hints[TAKE_ALL];
                    commands.entity(button.word).insert(TextColor(if owned { colors.owned } else { colors.text }));
                    commands.entity(button.root).insert(classes("sf-container-take-all", &[("owned", owned)]));
                }
                pane.seen = Some(key);
            }

            let held = screen.held.filter(|(s, _)| *s == side).map(|(_, k)| k);
            let view = match side {
                ContainerSide::Container => &mut screen.container,
                ContainerSide::Player => &mut screen.player,
            };
            let empty = view.rows().is_empty();
            if pane.empty_seen != empty
                && let Ok(mut node) = nodes.get_mut(pane.empty)
            {
                show(&mut node, empty);
                commands.entity(pane.empty).insert(Text::new(labels.inventory_empty.clone()));
                pane.empty_seen = empty;
            }
            // Nothing focused yet: the first stack (a pad needs a starting point).
            if view.focus().is_none() {
                view.move_focus(0);
            }
            let mut frame = screen.grids[i].frame(view);
            if !is_active {
                // Only the pane in use shows a focused cell.
                frame.focus = None;
            }
            let cell = pane.grid.bind(
                &mut commands,
                &mut nodes,
                images.as_deref_mut(),
                server.as_deref(),
                colors,
                &frame,
                view,
                held,
            );
            if is_active {
                // A focused cell that is clipped away is not there for Confirm either.
                let index = frame.focus.map(|(index, _)| index);
                focus_cell = cell.filter(|_| index.is_some_and(|index| screen.grids[i].shows(index)));
            }
        }

        // What the container holds of what it can; nothing for one without a limit.
        let held = screen.container.encumbrance();
        let held_key = (held.carried.to_bits(), held.capacity.unwrap_or(-1.0).to_bits());
        if parts.capacity_seen != Some(held_key) {
            parts.capacity_seen = Some(held_key);
            let words = held.capacity.map(|_| limit_text(&labels, held)).unwrap_or_default();
            commands.entity(parts.capacity_text).insert(Text::new(words));
        }

        // The player's load: what taking more would cost.
        let enc = screen.player.encumbrance();
        let weight_key = (
            enc.carried.to_bits(),
            enc.capacity.unwrap_or(-1.0).to_bits(),
        );
        if parts.weight_seen != Some(weight_key) {
            parts.weight_seen = Some(weight_key);
            commands
                .entity(parts.weight_text)
                .insert(Text::new(weight_text(&labels, enc)));
            if let Ok(mut bar) = bars.get_mut(parts.weight_bar) {
                #[allow(clippy::cast_possible_truncation)] // bars are f32; carried weights are small
                let (current, max) = (enc.carried as f32, enc.capacity.unwrap_or(0.0) as f32);
                bar.set_if_neq(StatBar { current, max, kind: "encumbrance".into() });
            }
            // Without a limit there is nothing to fill up to: the number alone says it.
            if let Ok(mut node) = nodes.get_mut(parts.weight_bar) {
                show(&mut node, enc.capacity.is_some());
            }
        }

        // Focus changes go to the app (for the comparison); an answer for the stack before says nothing about this one.
        let focused = screen.focused();
        if parts.reported != Some(focused) {
            parts.reported = Some(focused);
            screen.compare = None;
            let (side, stack) = focused;
            out.write(ContainerEvent { screen: root_entity, intent: ContainerIntent::Focused { side, stack } });
        }
        let (active, focused) = focused;
        let shown = Shown {
            view: screen.view(active),
            data: &screen.data,
            focus: focused,
            compare: screen.compare.as_ref(),
            refused: None,
            // Both panes are empty, and each says so itself.
            nothing: "",
        };
        let words_for = |key: &str| carry::words(localizer.as_deref(), key);
        parts.detail.sync(&mut commands, &shown, &words_for, &labels, colors, &mut nodes, images.as_deref_mut(), server.as_deref());

        let hints = screen.hints(&labels, focus_cell.is_some()).map(|(holds, action, word)| (holds, glyph(action), word.clone()));
        // Their nodes are there from the frame after the spawn.
        if parts.hints_seen.as_ref() != Some(&hints) && parts.hints.iter().all(|h| hidden.contains(h.root)) {
            for (hint, (holds, glyph, word)) in parts.hints.iter().zip(&hints) {
                if let Ok(mut visibility) = hidden.get_mut(hint.root) {
                    visibility.set_if_neq(if *holds { Visibility::Inherited } else { Visibility::Hidden });
                }
                commands.entity(hint.glyph).insert(Text::new(glyph.clone()));
                commands.entity(hint.word).insert(Text::new(word.clone()));
            }
            parts.hints_seen = Some(hints);
        }

        parts.count.sync(
            &mut commands,
            &mut nodes,
            &mut bars,
            screen.count.as_ref().map(|(_, _, p)| (p, p.max())),
        );

        if screen.held.is_none()
            && let Ok(mut node) = nodes.get_mut(parts.ghost)
        {
            show(&mut node, false);
        }

        if is_target(&stack, root) {
            let wanted = if screen.count.is_some() {
                parts.count.ok
            } else {
                // Scrolled out of view: its pane, where Confirm does nothing. Both panes empty: the close button.
                let away = screen.view(active).focus().map(|_| parts.panes[active.index()].root);
                focus_cell.or(away).unwrap_or(parts.close())
            };
            if focus.get() != Some(wanted) {
                focus.set(wanted, FocusCause::Navigated);
            }
        }
    }
}

impl ContainerScreen {
    /// What the footer's hints say, in their places, and whether each holds now (checked against [`container_input`] and
    /// [`on_container_button`]). `shown`: the focused stack's cell is in view.
    fn hints<'a>(&self, labels: &'a ScreenLabels, shown: bool) -> [(bool, UiAction, &'a String); HINTS] {
        let (side, stack) = self.focused();
        let row = stack.filter(|_| shown).and_then(|s| self.view(side).row(s));
        // While it asks how many, the legend says the box's own keys.
        let free = self.count.is_none();
        let theirs = side == ContainerSide::Container;
        [
            (free && row.is_some(), UiAction::Confirm, if theirs { &labels.verb_take } else { &labels.verb_put }),
            // A single piece moves whole, as with Confirm.
            (free && row.is_some_and(|r| r.stack.count > 1), UiAction::Context1, &labels.take_count),
            (free && !self.container.rows().is_empty(), UiAction::Context2, if self.owned { &labels.take_all_owned } else { &labels.take_all }),
            // An emptied pane is never the one in use.
            (free && !self.view(side.other()).rows().is_empty(), if theirs { UiAction::TabNext } else { UiAction::TabPrev }, &labels.container_other_side),
            (free, UiAction::Back, if self.held.is_some() { &labels.cancel } else { &labels.back }),
        ]
    }

    /// The keys of the "how many?" box; the panes' are in the footer.
    pub(crate) fn legend(&self, labels: &ScreenLabels) -> Words {
        if self.count.is_none() {
            return Words::new();
        }
        words([(true, UiAction::Confirm, &labels.ok), (true, UiAction::Back, &labels.cancel)])
    }
}

/// Run condition: a pane glides on after the wheel.
pub(crate) fn glides(screens: Query<&ContainerScreen>) -> bool {
    screens.iter().any(|s| s.gliding)
}

/// Run condition: the screen it is drawn on has another size; its cells are a share of the height.
pub(crate) fn screen_resized(screens: Query<(), (With<ContainerScreen>, Changed<ComputedUiRenderTargetInfo>)>) -> bool {
    !screens.is_empty()
}

/// Directions (crossing panes at the side edge), pane switch, count, take all, back, the wheel.
#[allow(clippy::too_many_arguments)]
pub(crate) fn container_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut wheel: MessageReader<MouseWheel>,
    mut stack: ResMut<ScreenStackRes>,
    style: Res<InventoryGridStyle>,
    time: Res<Time<Real>>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut ContainerScreen)>,
    mut out: MessageWriter<ContainerEvent>,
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
                continue;
            }
            let side = screen.active;
            let i = side.index();
            let view = match side {
                ContainerSide::Container => &mut screen.container,
                ContainerSide::Player => &mut screen.player,
            };
            let before = view.focus();
            screen.grids[i].move_focus(view, dx, dy);
            // At the side edge towards the other pane: cross over.
            let towards_other = match side {
                ContainerSide::Container => dx > 0,
                ContainerSide::Player => dx < 0,
            };
            if towards_other
                && view.focus() == before
                && !screen.view(side.other()).rows().is_empty()
            {
                screen.active = side.other();
            }
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            let side = screen.active;
            let focused = screen.view(side).focus();
            let intent = match action.action {
                UiAction::TabPrev if screen.count.is_none() => {
                    screen.active = ContainerSide::Container;
                    None
                }
                UiAction::TabNext if screen.count.is_none() => {
                    screen.active = ContainerSide::Player;
                    None
                }
                UiAction::Context1 if screen.count.is_none() => {
                    // As Confirm: nothing for a stack that is scrolled out of view.
                    let index = screen.view_mut(side).settle_focus();
                    let shown = index.is_some_and(|index| screen.grids[side.index()].shows(index));
                    focused.filter(|_| shown).and_then(|stack| screen.ask_count(side, stack))
                }
                UiAction::Context2 if screen.count.is_none() => screen.take_all(),
                UiAction::Back => {
                    // Cancel the dialog, then the drag, then close.
                    if screen.count.take().is_none() && screen.held.take().is_none() {
                        stack.0.close(root.0.as_str());
                    }
                    None
                }
                _ => None,
            };
            if let Some(intent) = intent {
                out.write(ContainerEvent {
                    screen: entity,
                    intent,
                });
            }
        }
        if lines != 0.0 && is_target(&stack, root) && screen.count.is_none() {
            let grid = &mut screen.grids[screen.active.index()];
            grid.glide_by(lines * grid.cell_extent());
        }
        let mut moved = lines != 0.0 || (screen.gliding && time.delta().is_zero());
        for grid in &mut screen.grids {
            let was = grid.scroll();
            grid.advance(time.delta_secs(), style.scroll_ease);
            moved |= grid.scroll().to_bits() != was.to_bits();
        }
        screen.gliding = moved;
    }
}

/// The pane `entity` is in (a cell, or the pane's empty space).
fn pane_of(
    entity: Entity,
    parents: &Query<&ChildOf>,
    panes: &Query<&ContainerPane>,
) -> Option<ContainerSide> {
    let pane = screen_of(entity, parents, |e| panes.contains(e))?;
    panes.get(pane).ok().map(|p| p.0)
}

/// A cell activated: move its stack whole. The footer and count dialog buttons too.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_container_button(
    activate: On<Activate>,
    cells: Query<&InventoryCell>,
    buttons: Query<&ContainerButton>,
    panes: Query<&ContainerPane>,
    parents: Query<&ChildOf>,
    mut screens: Query<(&UiScreenRoot, &mut ContainerScreen)>,
    mut stack: ResMut<ScreenStackRes>,
    mut out: MessageWriter<ContainerEvent>,
) {
    let entity = activate.entity;
    let (cell, button) = (cells.get(entity).ok(), buttons.get(entity).ok());
    if cell.is_none() && button.is_none() {
        return;
    }
    let Some(root) = screen_of(entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok((id, mut screen)) = screens.get_mut(root) else {
        return;
    };
    let intent = if let Some(InventoryCell(Some(stack))) = cell {
        let Some(side) = pane_of(entity, &parents, &panes) else {
            return;
        };
        if screen.count.is_some() {
            return;
        }
        screen.point_at(side, *stack);
        screen.move_whole(side, *stack)
    } else {
        match button {
            Some(ContainerButton::TakeAll) if screen.count.is_none() => screen.take_all(),
            Some(ContainerButton::Close) => {
                stack.0.close(id.0.as_str());
                None
            }
            Some(ContainerButton::CountLess) => {
                if let Some((_, _, p)) = &mut screen.count {
                    p.step(-1);
                }
                None
            }
            Some(ContainerButton::CountMore) => {
                if let Some((_, _, p)) = &mut screen.count {
                    p.step(1);
                }
                None
            }
            Some(ContainerButton::CountOk) => screen
                .count
                .take()
                .map(|(side, stack, picker)| screen.move_intent(side, stack, picker.value())),
            Some(ContainerButton::CountCancel) => {
                screen.count = None;
                None
            }
            _ => None,
        }
    };
    if let Some(intent) = intent {
        out.write(ContainerEvent {
            screen: root,
            intent,
        });
    }
}

/// Hover focuses a cell and makes its pane the one in use.
pub(crate) fn on_container_cell_over(
    over: On<PointerOver>,
    cells: Query<&InventoryCell>,
    panes: Query<&ContainerPane>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut ContainerScreen>,
) {
    let Ok(InventoryCell(Some(stack))) = cells.get(over.entity) else {
        return;
    };
    let Some(root) = screen_of(over.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Some(side) = pane_of(over.entity, &parents, &panes) else {
        return;
    };
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.count.is_none()
    {
        screen.point_at(side, *stack);
    }
}

/// A pane's scrollbar pressed: held, or brought there. It scrolls its own pane only.
pub(crate) fn on_container_scrollbar_press(
    press: On<PointerPress>,
    mut tracks: Tracks,
    panes: Query<&ContainerPane>,
    parents: Query<&ChildOf>,
    ui_scale: Option<Res<UiScale>>,
    mut screens: Query<&mut ContainerScreen>,
) {
    let Ok((mut bar, node, at)) = tracks.get_mut(press.entity) else {
        return;
    };
    let Some(root) = screen_of(press.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let (Ok(mut screen), Some(side)) = (screens.get_mut(root), pane_of(press.entity, &parents, &panes)) else {
        return;
    };
    let Some(thumb) = screen.grids[side.index()].thumb() else {
        return;
    };
    if let Some(to) = press_bar((&mut bar, node, at), press.pointer.position, ui_scale.as_deref(), thumb) {
        screen.grids[side.index()].scroll_thumb_to(to);
    }
}

pub(crate) fn on_container_scrollbar_drag(
    drag: On<PointerDrag>,
    tracks: Tracks,
    panes: Query<&ContainerPane>,
    parents: Query<&ChildOf>,
    ui_scale: Option<Res<UiScale>>,
    mut screens: Query<&mut ContainerScreen>,
) {
    let Some(to) = tracks.get(drag.entity).ok().and_then(|bar| drag_bar(bar, drag.pointer.position, ui_scale.as_deref())) else {
        return;
    };
    let Some(root) = screen_of(drag.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let (Ok(mut screen), Some(side)) = (screens.get_mut(root), pane_of(drag.entity, &parents, &panes)) {
        screen.grids[side.index()].scroll_thumb_to(to);
    }
}

/// Drag start: the stack is held and its ghost shows.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_container_drag_start(
    start: On<PointerDragStart>,
    cells: Query<&InventoryCell>,
    panes: Query<&ContainerPane>,
    parents: Query<&ChildOf>,
    mut screens: Query<(&mut ContainerScreen, &ContainerParts)>,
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
    let Some(side) = pane_of(start.entity, &parents, &panes) else {
        return;
    };
    let Ok((mut screen, parts)) = screens.get_mut(root) else {
        return;
    };
    screen.held = Some((side, *stack));
    let name = screen
        .view(side)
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
pub(crate) fn on_container_drag(
    drag: On<PointerDrag>,
    cells: Query<&InventoryCell>,
    parents: Query<&ChildOf>,
    screens: Query<&ContainerParts>,
    mut nodes: Query<&mut Node>,
    children: Query<&Children>,
    mut commands: Commands,
) {
    if !cells.contains(drag.entity) {
        return;
    }
    let Some(root) = screen_of(drag.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(parts) = screens.get(root) {
        move_ghost(
            &mut commands,
            &mut nodes,
            &children,
            parts.ghost,
            drag.pointer.position,
            None,
        );
    }
}

/// Dropped on the other pane (a cell or its empty space): move the stack whole.
pub(crate) fn on_container_drop(
    drop: On<PointerDragDrop>,
    cells: Query<&InventoryCell>,
    panes: Query<&ContainerPane>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut ContainerScreen>,
    mut out: MessageWriter<ContainerEvent>,
) {
    if !cells.contains(drop.dropped) {
        return;
    }
    let Some(root) = screen_of(drop.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Some(onto) = pane_of(drop.entity, &parents, &panes) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(root) else {
        return;
    };
    let Some((from, stack)) = screen.held.take() else {
        return;
    };
    if from != onto
        && let Some(intent) = screen.move_whole(from, stack)
    {
        out.write(ContainerEvent {
            screen: root,
            intent,
        });
    }
}

/// "Weight held/limit". A container is small: the held weight keeps a decimal, so that "9.7/10" says why the next thing is refused.
fn limit_text(labels: &ScreenLabels, held: Encumbrance) -> String {
    let tenths = format!("{:.1}", held.carried);
    let carried = tenths.strip_suffix(".0").unwrap_or(&tenths);
    format!("{} {carried}/{:.0}", labels.weight, held.capacity.unwrap_or_default())
}

/// Drag over: nothing held any more.
pub(crate) fn on_container_drag_end(
    end: On<PointerDragEnd>,
    cells: Query<&InventoryCell>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut ContainerScreen>,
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
pub(crate) fn on_container_removed(
    removed: On<Remove<ContainerParts>>,
    parts: Query<&ContainerParts>,
    mut commands: Commands,
) {
    if let Ok(parts) = parts.get(removed.entity)
        && let Ok(mut ghost) = commands.get_entity(parts.ghost)
    {
        ghost.despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nearly_full_container_does_not_read_as_full() {
        let labels = ScreenLabels::default();
        let said = |carried| limit_text(&labels, Encumbrance { carried, capacity: Some(10.0) });
        assert!(said(9.7).ends_with(" 9.7/10"), "{}", said(9.7));
        assert!(said(10.0).ends_with(" 10/10") && said(0.0).ends_with(" 0/10"));
    }
}
