//! The amount box: "how many?" of one stack, over the bag, the worn view, a container or a trade. The screen behind it holds the
//! picker and answers the four buttons; the box draws it. Its slider and its words work the same for every screen that asks
//! ([`Counts`]), so a screen only spawns it and calls [`SplitDialog::sync`].

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_camera::visibility::Visibility;
use bevy_color::Alpha;
use bevy_text::{Justify, LineBreak, TextColor, TextLayout};
use bevy_ui::prelude::*;
use bevy_ui_widgets::{ScrollArea, SliderRange, SliderStep, SliderValue, ValueChange};
use sf_rpg_ui::{CountTarget, TradePane};
use sf_ui_bevy::{ScreenStackRes, UiScreenRoot};
use sf_ui_css::UiClass;
use sf_ui_inventory::QuantityPicker;

use super::{CountFor, InventoryButton, InventoryScreen, screen_corner};
use crate::container::{ContainerScreen, ContainerSide};
use crate::kit::{self, GAP};
use crate::labels::ScreenLabels;
use crate::trade::TradeScreen;
use crate::widgets::{
    ScreenColors, StatBar, WINDOW_MAX_HEIGHT, WINDOW_MAX_WIDTH, breaks_words, label, part, part_as, part_with, role, show, spawn_button,
    spawn_framed_button, spawn_slider, text_px, thumb_left,
};
use crate::{on_target, screen_of};

/// The box's width: fixed, so that no name, number or button changes it.
const WIDTH: f32 = 480.0; // tunables: const (layout grid)
/// The side of `-` and `+`, a row's height.
const STEP: f32 = 40.0; // tunables: const (layout grid)
/// The number, as a share of the body size: twice the title, as an item's headline number.
const NUMBER: f32 = kit::TITLE * 2.0; // tunables: const (fallback look; a theme sheet sets the sizes)

/// The box: the item's name, what is asked, "value of total", a slider between less and more, OK and cancel. The buttons carry
/// the screen's own button components.
#[derive(Debug)]
pub(crate) struct SplitDialog {
    /// What is behind the box: over the whole screen, dim, and it takes every click.
    pub(crate) root: Entity,
    item: Entity,
    title: Entity,
    number: Entity,
    /// As wide as the total: the number's room.
    room: Entity,
    total: Entity,
    slider: Entity,
    thumb: Entity,
    pub(crate) ok: Entity,
    shown: Option<(QuantityPicker, u32)>,
}

impl SplitDialog {
    /// `title`: what is asked, until the screen has better words ([`Counts::asked`]). `buttons`: less, more, OK, cancel.
    pub(crate) fn spawn<B: Component + Copy>(
        commands: &mut Commands,
        screen: Entity,
        title: String,
        buttons: [B; 4],
        labels: &ScreenLabels,
        colors: &ScreenColors,
    ) -> Self {
        let centred = Node { justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..Node::default() };
        let back = Node {
            position_type: PositionType::Absolute,
            width: Val::Vw(100.0),
            height: Val::Vh(100.0),
            display: Display::None,
            ..centred.clone()
        };
        let root = commands.spawn((part_as("sf-inventory-split-dim", "sf-question-dim"), back, BackgroundColor(colors.scrim), ZIndex(15), ChildOf(screen))).id();
        let window = Node {
            width: text_px(WIDTH),
            max_width: WINDOW_MAX_WIDTH,
            max_height: WINDOW_MAX_HEIGHT,
            flex_direction: FlexDirection::Column,
            ..Node::default()
        };
        let window = commands.spawn((part_as("sf-inventory-split", role::WINDOW), window, BackgroundColor(colors.panel.with_alpha(1.0)), ChildOf(root))).id();
        // The edge is the box's own, not the padding of a theme's window: the same under every theme. Its ground is solid:
        // a theme's window lets the words behind it through.
        let body = Node { flex_direction: FlexDirection::Column, min_height: Val::Px(0.0), row_gap: text_px(GAP[2]), padding: UiRect::all(text_px(GAP[2])), ..Node::default() };
        let body = commands.spawn((part("sf-inventory-split-body"), body, BackgroundColor(colors.panel.with_alpha(1.0)), ChildOf(window))).id();

        // A name of many lines on a small screen scrolls; the rest keeps its size.
        let words = Node { flex_direction: FlexDirection::Column, row_gap: text_px(GAP[0]), min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), ..Node::default() };
        let words = commands.spawn((part("sf-inventory-split-words"), words, ScrollArea, ChildOf(body))).id();
        let middle = breaks_words().with_justify(Justify::Center);
        let fixed = Node { flex_shrink: 0.0, ..Node::default() };
        let item = commands.spawn((kit::title_text("sf-inventory-split-item", "", colors), ChildOf(words))).insert((middle, Node { display: Display::None, ..fixed.clone() })).id();
        let title = commands.spawn((kit::small_text("sf-inventory-split-title", title, colors), ChildOf(words))).insert((middle, fixed)).id();

        let line = Node { flex_shrink: 0.0, column_gap: text_px(GAP[1]), ..centred.clone() };
        let numbers = commands.spawn((part("sf-inventory-split-numbers"), line.clone(), ChildOf(body))).id();
        let place = commands.spawn((Node { flex_shrink: 0.0, ..Node::default() }, ChildOf(numbers))).id();
        // The total in zeros, unseen: another digit moves nothing.
        let large = || (colors.font(NUMBER), TextColor(colors.text), TextLayout::linebreak(LineBreak::NoWrap));
        let class = UiClass("sf-inventory-split-room sf-inventory-split-count".to_owned());
        let widest = commands.spawn((part_with("sf-inventory-split-room", class), Text::new(""), large(), Visibility::Hidden, ChildOf(place))).id();
        let right = Node { position_type: PositionType::Absolute, right: Val::Px(0.0), top: Val::Px(0.0), ..Node::default() };
        let number = commands.spawn((part("sf-inventory-split-count"), Text::new(""), large(), right, ChildOf(place))).id();
        let total = commands.spawn((label("sf-inventory-split-total", "", colors), ChildOf(numbers))).id();

        let [less, more, yes, no] = buttons;
        let bar = commands.spawn((part("sf-inventory-split-steps"), line.clone(), ChildOf(body))).id();
        let step = |commands: &mut Commands, name, sign, does: B| {
            let (e, _) = spawn_button(commands, Some(bar), name, sign, colors);
            commands.entity(e).insert((Node { width: text_px(STEP), height: text_px(STEP), flex_shrink: 0.0, ..centred.clone() }, does));
        };
        step(commands, "sf-inventory-split-less", "-", less);
        let value = (SliderRange::new(1.0, 1.0), SliderStep(1.0), SliderValue(1.0));
        let nothing = StatBar { current: 0.0, max: 1.0, kind: String::new() };
        let (slider, thumb) = spawn_slider(commands, bar, ["sf-inventory-split-bar", "sf-inventory-split-thumb"], nothing, value, colors);
        commands.entity(slider).observe(on_count_slider).entry::<Node>().and_modify(|mut n| {
            (n.width, n.flex_grow, n.flex_basis, n.min_width) = (Val::Auto, 1.0, Val::Px(0.0), Val::Px(0.0));
        });
        step(commands, "sf-inventory-split-more", "+", more);

        let row = commands.spawn((part("sf-inventory-split-buttons"), line, ChildOf(body))).id();
        let [ok, _] = [("sf-inventory-split-ok", &labels.ok, yes), ("sf-inventory-split-cancel", &labels.cancel, no)].map(|(name, text, does)| {
            let (e, _) = spawn_framed_button(commands, Some(row), name, text.clone(), colors);
            // Half of the line each.
            let half = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: text_px(STEP), ..centred.clone() };
            commands.entity(e).insert((half, does));
            e
        });
        Self { root, item, title, number, room: widest, total, slider, thumb, ok, shown: None }
    }

    /// Shows `(picker, total)` as "value of total" (hidden for `None`).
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
        let Some((picker, total)) = picker else {
            self.shown = None;
            return;
        };
        let root = self.root;
        commands.queue(move |world: &mut World| cover_screen(world, root));
        if self.shown.is_none() {
            commands.run_system_cached_with(say_what_is_asked, [root, self.item, self.title]);
        }
        let now = Some((*picker, total));
        if self.shown == now {
            return;
        }
        self.shown = now;
        let digits = total.to_string();
        commands.entity(self.room).insert(Text::new("0".repeat(digits.len())));
        commands.entity(self.number).insert(Text::new(picker.value().to_string()));
        commands.run_system_cached_with(say_total, (self.total, digits));
        // A stack is far below what an f32 counts exactly.
        #[allow(clippy::cast_precision_loss)]
        let (range, value) = (SliderRange::new(picker.min() as f32, picker.max() as f32), SliderValue(picker.value() as f32));
        commands.entity(self.slider).insert((range, value));
        if let Ok(mut thumb) = nodes.get_mut(self.thumb) {
            // One piece is all there is to pick: the full end, as the bar.
            thumb.left = if picker.min() == picker.max() { Val::Percent(100.0) } else { thumb_left(range, value) };
        }
        if let Ok(mut bar) = bars.get_mut(self.slider) {
            bar.set_if_neq(StatBar { current: picker.fraction(), max: 1.0, kind: String::new() });
        }
    }

    /// The inventory screen's: a split leaves one piece behind, so its picker stops one short of the stack.
    pub(crate) fn sync_count(&mut self, commands: &mut Commands, nodes: &mut Query<&mut Node>, bars: &mut Query<&mut StatBar>, screen: &InventoryScreen, _labels: &ScreenLabels) {
        let asked = screen.count.as_ref().map(|(what, _, p)| (p, p.max() + u32::from(*what == CountFor::Split)));
        self.sync(commands, nodes, bars, asked);
    }
}

/// The inventory screen's amount box.
pub(crate) fn spawn_split(commands: &mut Commands, root: Entity, labels: &ScreenLabels, colors: &ScreenColors) -> SplitDialog {
    let buttons = [InventoryButton::SplitLess, InventoryButton::SplitMore, InventoryButton::SplitOk, InventoryButton::SplitCancel];
    SplitDialog::spawn(commands, root, labels.count_split.clone(), buttons, labels, colors)
}

/// The box's ground starts at the corner of the whole screen, wherever the window it belongs to stands.
fn cover_screen(world: &mut World, root: Entity) {
    let Some(corner) = screen_corner(world, root) else { return };
    let (left, top) = (Val::Px(corner.x), Val::Px(corner.y));
    if let Some(mut node) = world.get_mut::<Node>(root)
        && (node.left, node.top) != (left, top)
    {
        (node.left, node.top) = (left, top);
    }
}

/// "of 12".
fn say_total(In((text, total)): In<(Entity, String)>, labels: Res<ScreenLabels>, mut commands: Commands) {
    commands.entity(text).insert(Text::new(labels.count_of.replace("{total}", &total)));
}

/// The box just opened: the item's name and the question. Given the box, the name's text and the question's.
fn say_what_is_asked(In([dialog, item, title]): In<[Entity; 3]>, counts: Counts, labels: Res<ScreenLabels>, mut nodes: Query<&mut Node>, mut commands: Commands) {
    let Some((name, question)) = counts.asked(dialog, &labels) else { return };
    if let Ok(mut node) = nodes.get_mut(item) {
        // No empty line for an item without a name.
        show(&mut node, !name.is_empty());
    }
    commands.entity(item).insert(Text::new(name));
    if let Some(question) = question {
        commands.entity(title).insert(Text::new(question));
    }
}

/// The screens that ask how many.
#[derive(SystemParam)]
struct Counts<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    roots: Query<'w, 's, &'static UiScreenRoot>,
    stack: Res<'w, ScreenStackRes>,
    bags: Query<'w, 's, &'static mut InventoryScreen>,
    containers: Query<'w, 's, &'static mut ContainerScreen>,
    trades: Query<'w, 's, &'static mut TradeScreen>,
}

impl Counts<'_, '_> {
    /// The screen that `part` is on.
    fn screen(&self, part: Entity) -> Option<Entity> {
        screen_of(part, &self.parents, |e| self.bags.contains(e) || self.containers.contains(e) || self.trades.contains(e))
    }

    /// The name of the item it is about, and the question (`None`: the screen's own words stay).
    fn asked(&self, part: Entity, labels: &ScreenLabels) -> Option<(String, Option<String>)> {
        let screen = self.screen(part)?;
        if let Ok(bag) = self.bags.get(screen) {
            let (what, stack, _) = bag.count.as_ref()?;
            let question = match what {
                CountFor::Split => &labels.count_split,
                CountFor::Drop => &labels.count_drop,
            };
            return Some((bag.view.row(*stack)?.info.name.clone(), Some(question.clone())));
        }
        if let Ok(container) = self.containers.get(screen) {
            let (side, stack, _) = container.count.as_ref()?;
            let question = match side {
                ContainerSide::Container => &labels.count_take,
                ContainerSide::Player => &labels.count_put,
            };
            return Some((container.view(*side).row(*stack)?.info.name.clone(), Some(question.clone())));
        }
        let view = &self.trades.get(screen).ok()?.view;
        let (pane, stack) = match view.count_dialog()?.target {
            CountTarget::Stage { pane, stack } => (pane, stack),
            CountTarget::Unstage { line } => {
                let line = view.lines().get(usize::try_from(line).ok()?)?;
                (TradePane::of_side(line.side), line.stack)
            }
        };
        Some((view.pane(pane).row(stack).map(|r| r.info.name.clone()).unwrap_or_default(), None))
    }

    /// Sets the amount asked for on `part`'s screen, within its range; what it is now.
    fn set(&mut self, part: Entity, to: u32) -> Option<u32> {
        if !on_target(part, &self.parents, &self.roots, &self.stack) {
            return None;
        }
        let screen = self.screen(part)?;
        let picker = if let Ok(bag) = self.bags.get_mut(screen) {
            &mut bag.into_inner().count.as_mut()?.2
        } else if let Ok(container) = self.containers.get_mut(screen) {
            &mut container.into_inner().count.as_mut()?.2
        } else {
            // The trade's picker is moved by steps only.
            let view = &mut self.trades.get_mut(screen).ok()?.into_inner().view;
            let picker = view.count_dialog()?.picker;
            let _ = view.nav(sf_rpg_ui::TradeNav::Step(i64::from(to) - i64::from(picker.value())));
            return Some(view.count_dialog()?.picker.value());
        };
        picker.set(to);
        Some(picker.value())
    }
}

/// The slider dragged, or its track pressed.
fn on_count_slider(change: On<ValueChange<f32>>, mut counts: Counts, mut commands: Commands) {
    // The picker keeps it in its range.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let to = change.value.round() as u32;
    if let Some(now) = counts.set(change.source, to) {
        // At once, not at the next sync: a drag starts from the widget's value.
        #[allow(clippy::cast_precision_loss)]
        commands.entity(change.source).insert(SliderValue(now as f32));
    }
}
