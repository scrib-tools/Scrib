//! A making screen (`superfargoth/docs/specs/crafting.md` "UI"): what the player carries on the left with a notebook's
//! pages under it, on the right the places it goes into, what would come of it, a name, an amount, Make and Close. The
//! screen knows no rules and no words: the app fills [`CraftScreenModel`] and answers each [`CraftScreenEvent`] with a new one.
//!
//! - **Up and down** move over the left column (items, then pages) or over the right side (clamped), **left and right**
//!   between the two; on the amount they change it, and Make and Close stand side by side. An item that can be tasted has a
//!   button for it at its right, a step between the two sides; from there up and down keep to such buttons where there is one.
//! - **Activating** an item asks to add it, a page to put in what it says (nothing while it is not `ready`), a filled place
//!   to empty it. When an item or a page leaves its list, the focus goes to the one now at its place, then to the other list.
//! - **A taste** is asked for on that button; once the item offers none, the focus goes back to the item.
//! - **Without** pages their title and box are gone, without a [`CraftScreenModel::name_label`] the whole name row.
//! - **The name** is Bevy's own `TextInput`; the framework's router leaves the typing keys to it (`sf_ui_bevy`
//!   "Typing"). Enter or pad confirm there moves on to Make. The app suggests a name, so a pad alone gets through.
//! - **Make** is live while [`CraftScreenModel::ready`]; the note beside it says what is missing. Back closes the screen
//!   like any stack screen.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::events::PointerPress;
use bevy_text::EditableText;
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ScrollArea};
use sf_ui_bevy::{ScreenStackRes, UiAction, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::widgets::{ScreenColors, button, centred_window, classes, column, framed_button, label, line, part, part_as, relabel, role, scroll_box, set_disabled, set_label, show, text_field, text_px};
use crate::{is_target, on_target, screen_of};

/// The window and its right side (px at the text size 100 %); layout constants, a theme may restyle them.
const WINDOW: Vec2 = Vec2::new(1080.0, 680.0); // tunables: const (UI layout size, px)
const RIGHT_WIDTH: f32 = 520.0; // tunables: const (UI layout width, px)
/// The most of the left column the pages take (percent); fewer pages take less, the items have the rest.
const PAGES_HEIGHT: f32 = 45.0; // tunables: const (UI layout share, percent)
/// The share of an item's line its taste button takes at most (percent).
const TASTE_WIDTH: f32 = 40.0; // tunables: const (UI layout share, percent)
/// The longest name (characters).
const NAME_MAX: usize = 48; // tunables: const (field capacity)

/// Something the player carries that can be added, worded by the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CraftItemView {
    /// The app's own number for it.
    pub key: u64,
    pub name: String,
    /// What is known of it, under the name (empty: no such line).
    pub text: String,
    /// It goes with what is in the places already (class `matches`).
    pub matches: bool,
    /// A piece can be tried ([`CraftScreenModel::taste_label`]); false: no button for it.
    pub taste: bool,
}

/// A page of the notebook, worded by the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CraftPageView {
    /// The app's own number for it.
    pub key: u64,
    pub name: String,
    /// What stands on it, under the name (empty: no such line).
    pub text: String,
    /// Everything on it is at hand.
    pub ready: bool,
}

/// A place an item goes into.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CraftSlotView {
    pub text: String,
    pub filled: bool,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CraftScreenModel {
    pub heading: String,
    pub items_title: String,
    pub items: Vec<CraftItemView>,
    /// In the list's place while it is empty.
    pub no_items: String,
    /// On the button of every item that can be tasted.
    pub taste_label: String,
    pub pages_title: String,
    /// The notebook, under the items (empty: neither title nor box).
    pub pages: Vec<CraftPageView>,
    pub slots: Vec<CraftSlotView>,
    pub result_title: String,
    /// What would come of it, a line each.
    pub result: Vec<String>,
    /// Empty: what is made here has no name of the player's, and there is no name row.
    pub name_label: String,
    pub name: String,
    pub amount: String,
    /// The amount can go down, up.
    pub less: bool,
    pub more: bool,
    /// What is missing, or what came of the last try.
    pub note: String,
    pub make_label: String,
    pub close_label: String,
    /// Nothing is missing.
    pub ready: bool,
}

/// What the player asked for; the app answers with a new model (or closes the screen).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CraftIntent {
    /// The item with this key into the first free place.
    Add(u64),
    /// What stands on the page with this key into the places.
    Page(u64),
    /// A piece of the item with this key is tried.
    Taste(u64),
    /// Place `n` empty again.
    Remove(usize),
    Name(String),
    Less,
    More,
    Make,
    Close,
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct CraftScreenEvent {
    pub screen: Entity,
    pub intent: CraftIntent,
}

/// An activatable entry.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CraftPart {
    /// An item of the list, by its key.
    Item(u64),
    /// A page of the notebook, by its key.
    Page(u64),
    /// The button beside an item that can be tasted, by the item's key.
    Taste(u64),
    Slot(usize),
    Name,
    Amount,
    /// The mouse's buttons beside the amount; the focus stays on [`CraftPart::Amount`].
    Less,
    More,
    Make,
    Close,
}

/// On a screen root: the making screen. The app writes `model` when it changes.
#[derive(Component, Clone, Debug)]
#[require(Node, UiOwnsFocus)]
pub struct CraftScreen {
    pub model: CraftScreenModel,
    focus: Option<CraftPart>,
    /// Where in the left column the focus was last: among the pages, else the items, and the place there.
    on_page: bool,
    row: usize,
    /// Where on the right side the focus was last.
    right: CraftPart,
}

impl Default for CraftScreen {
    fn default() -> Self {
        Self::new(CraftScreenModel::default())
    }
}

impl CraftScreen {
    /// Focus on the first item once the screen shows.
    #[must_use]
    pub fn new(model: CraftScreenModel) -> Self {
        Self { model, focus: None, on_page: false, row: 0, right: CraftPart::Make }
    }

    #[must_use]
    pub fn focus(&self) -> Option<CraftPart> {
        self.focus
    }

    /// The left column, top to bottom.
    fn left_side(&self) -> Vec<CraftPart> {
        let items = self.model.items.iter().map(|i| CraftPart::Item(i.key));
        items.chain(self.model.pages.iter().map(|p| CraftPart::Page(p.key))).collect()
    }

    /// Whether the item with this key can be tasted.
    fn tastes(&self, key: u64) -> bool {
        self.model.items.iter().any(|i| i.key == key && i.taste)
    }

    /// What is now where the focus was last in the left column: in the same list, else the nearest of the other.
    fn left(&self) -> Option<CraftPart> {
        let (items, pages) = (&self.model.items, &self.model.pages);
        let item = |row: usize| items.get(row).or(items.last()).map(|i| CraftPart::Item(i.key));
        let page = |row: usize| pages.get(row).or(pages.last()).map(|p| CraftPart::Page(p.key));
        if self.on_page { page(self.row).or_else(|| item(usize::MAX)) } else { item(self.row).or_else(|| page(0)) }
    }

    fn named(&self) -> bool {
        !self.model.name_label.is_empty()
    }

    /// The right side, top to bottom.
    fn right_side(&self) -> Vec<CraftPart> {
        let slots = (0..self.model.slots.len()).map(CraftPart::Slot);
        let name = self.named().then_some(CraftPart::Name);
        slots.chain(name).chain([CraftPart::Amount, CraftPart::Make, CraftPart::Close]).collect()
    }

    fn set_focus(&mut self, part: CraftPart) {
        self.focus = Some(part);
        let row = match part {
            CraftPart::Item(key) | CraftPart::Taste(key) => self.model.items.iter().position(|i| i.key == key),
            CraftPart::Page(key) => self.model.pages.iter().position(|p| p.key == key),
            _ => {
                self.right = part;
                return;
            }
        };
        self.on_page = matches!(part, CraftPart::Page(_));
        self.row = row.unwrap_or(self.row);
    }

    /// The focus on something the model still has (module docs).
    fn settle(&mut self) {
        let part = match self.focus {
            Some(part @ (CraftPart::Item(_) | CraftPart::Page(_))) if self.left_side().contains(&part) => part,
            Some(CraftPart::Taste(key)) if self.tastes(key) => CraftPart::Taste(key),
            Some(CraftPart::Taste(key)) if self.left_side().contains(&CraftPart::Item(key)) => CraftPart::Item(key),
            Some(CraftPart::Item(_) | CraftPart::Page(_) | CraftPart::Taste(_)) | None => self.left().unwrap_or(CraftPart::Make),
            Some(part) if self.right_side().contains(&part) => part,
            Some(_) => CraftPart::Make,
        };
        if self.focus != Some(part) || matches!(part, CraftPart::Item(_) | CraftPart::Page(_) | CraftPart::Taste(_)) {
            self.set_focus(part);
        }
    }

    /// One navigation step (module docs); on the amount, left and right are intents.
    pub fn navigate(&mut self, direction: CompassOctant) -> Option<CraftIntent> {
        self.settle();
        let focus = self.focus?;
        let step = match direction {
            CompassOctant::South => 1,
            CompassOctant::North => -1,
            CompassOctant::East | CompassOctant::West => return self.sideways(focus, direction == CompassOctant::East),
            _ => return None,
        };
        let row = if let CraftPart::Taste(key) = focus { CraftPart::Item(key) } else { focus };
        let order = if matches!(row, CraftPart::Item(_) | CraftPart::Page(_)) { self.left_side() } else { self.right_side() };
        let at = order.iter().position(|p| *p == row)?;
        if let Some(next) = at.checked_add_signed(step).and_then(|n| order.get(n)) {
            self.set_focus(match *next {
                CraftPart::Item(key) if row != focus && self.tastes(key) => CraftPart::Taste(key),
                next => next,
            });
        }
        None
    }

    fn sideways(&mut self, focus: CraftPart, right: bool) -> Option<CraftIntent> {
        let to = match (focus, right) {
            (CraftPart::Amount, true) => return self.model.more.then_some(CraftIntent::More),
            (CraftPart::Amount, false) => return self.model.less.then_some(CraftIntent::Less),
            (CraftPart::Item(key), true) if self.tastes(key) => Some(CraftPart::Taste(key)),
            (CraftPart::Taste(key), false) => Some(CraftPart::Item(key)),
            // The place or the name left there may be gone.
            (CraftPart::Item(_) | CraftPart::Page(_) | CraftPart::Taste(_), true) => Some(if self.right_side().contains(&self.right) { self.right } else { CraftPart::Make }),
            (CraftPart::Make, true) => Some(CraftPart::Close),
            (CraftPart::Close, false) => Some(CraftPart::Make),
            (CraftPart::Item(_) | CraftPart::Page(_), false) | (_, true) => None,
            (_, false) => self.left(),
        };
        if let Some(to) = to {
            self.set_focus(to);
        }
        None
    }

    /// Activating an entry (module docs).
    pub fn activate(&mut self, part: CraftPart) -> Option<CraftIntent> {
        self.point_at(part);
        match part {
            CraftPart::Item(key) => Some(CraftIntent::Add(key)),
            CraftPart::Page(key) => self.page_ready(key).then_some(CraftIntent::Page(key)),
            CraftPart::Taste(key) => self.tastes(key).then_some(CraftIntent::Taste(key)),
            CraftPart::Slot(n) => self.model.slots.get(n).is_some_and(|s| s.filled).then_some(CraftIntent::Remove(n)),
            CraftPart::Name if !self.named() => None,
            CraftPart::Name | CraftPart::Amount => {
                self.set_focus(CraftPart::Make);
                None
            }
            CraftPart::Less => self.model.less.then_some(CraftIntent::Less),
            CraftPart::More => self.model.more.then_some(CraftIntent::More),
            CraftPart::Make => self.model.ready.then_some(CraftIntent::Make),
            CraftPart::Close => Some(CraftIntent::Close),
        }
    }

    fn page_ready(&self, key: u64) -> bool {
        self.model.pages.iter().any(|p| p.key == key && p.ready)
    }

    /// The focus where the mouse went.
    fn point_at(&mut self, part: CraftPart) {
        if part == CraftPart::Name && !self.named() {
            return;
        }
        self.set_focus(if matches!(part, CraftPart::Less | CraftPart::More) { CraftPart::Amount } else { part });
    }
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct CraftScreenParts {
    heading: Entity,
    items_title: Entity,
    /// A line for each item.
    items: KeyedChildren<u64>,
    /// What stands in those lines: the item, and its taste if it has one.
    in_items: HashMap<CraftPart, Entity>,
    no_items: Entity,
    pages_title: Entity,
    pages_box: Entity,
    pages: KeyedChildren<CraftPart>,
    slots: KeyedChildren<CraftPart>,
    result_title: Entity,
    result: Entity,
    name_row: Entity,
    name_label: Entity,
    name: Entity,
    less: Entity,
    amount: Entity,
    more: Entity,
    note: Entity,
    make: Entity,
    close: Entity,
    seen: Option<CraftScreenModel>,
}

impl CraftScreenParts {
    #[must_use]
    pub fn entry(&self, part: CraftPart) -> Option<Entity> {
        match part {
            CraftPart::Item(_) | CraftPart::Taste(_) => self.in_items.get(&part).copied(),
            CraftPart::Page(_) => self.pages.get(&part),
            CraftPart::Slot(_) => self.slots.get(&part),
            CraftPart::Name => Some(self.name),
            CraftPart::Amount => Some(self.amount),
            CraftPart::Less => Some(self.less),
            CraftPart::More => Some(self.more),
            CraftPart::Make => Some(self.make),
            CraftPart::Close => Some(self.close),
        }
    }
}

pub(crate) fn spawn_craft_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<CraftScreen>>) {
    for root in &roots {
        commands.entity(root).insert((
            part("sf-craft"),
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
        let window = commands.spawn((part_as("sf-craft-window", role::WINDOW), centred_window(window), BackgroundColor(colors.panel), ChildOf(root))).id();
        let text = |commands: &mut Commands, name, parent| commands.spawn((label(name, "", &colors), ChildOf(parent))).id();
        let heading = text(&mut commands, "sf-craft-heading", window);
        let body = Node { column_gap: Val::Px(14.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..Node::default() };
        let body = commands.spawn((part("sf-craft-body"), body, ChildOf(window))).id();

        let left = commands.spawn((part("sf-craft-left"), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..column(6.0) }, ChildOf(body))).id();
        let items_title = text(&mut commands, "sf-craft-title", left);
        let list = commands.spawn((part_as("sf-craft-items", role::BOX), scroll_box(), ScrollArea, ChildOf(left))).id();
        let no_items = text(&mut commands, "sf-craft-no-items", list);
        let items = commands.spawn((part("sf-craft-list"), Node { flex_shrink: 0.0, ..column(2.0) }, ChildOf(list))).id();
        let pages_title = text(&mut commands, "sf-craft-title", left);
        // As high as its pages, up to its share; from there it scrolls.
        let pages_box = Node { flex_grow: 0.0, flex_basis: Val::Auto, max_height: Val::Percent(PAGES_HEIGHT), ..scroll_box() };
        let pages_box = commands.spawn((part_as("sf-craft-pages", role::BOX), pages_box, ScrollArea, ChildOf(left))).id();
        let pages = commands.spawn((part("sf-craft-list"), Node { flex_shrink: 0.0, ..column(2.0) }, ChildOf(pages_box))).id();

        let right = commands.spawn((part("sf-craft-right"), Node { width: text_px(RIGHT_WIDTH), flex_shrink: 0.0, ..column(8.0) }, ChildOf(body))).id();
        let slots = commands.spawn((part("sf-craft-slots"), Node { flex_shrink: 0.0, ..column(4.0) }, ChildOf(right))).id();
        let result_title = text(&mut commands, "sf-craft-title", right);
        let results = commands.spawn((part_as("sf-craft-result", role::BOX), scroll_box(), ScrollArea, ChildOf(right))).id();
        let result = text(&mut commands, "sf-craft-text", results);
        let name_row = commands.spawn((part("sf-craft-row"), line(), ChildOf(right))).id();
        let name_label = text(&mut commands, "sf-craft-label", name_row);
        let name = text_field(&mut commands, name_row, "sf-craft-input", NAME_MAX, &colors);
        commands.entity(name).insert(CraftPart::Name);
        let amounts = commands.spawn((part("sf-craft-row"), line(), ChildOf(right))).id();
        let less = commands.spawn((framed_button("sf-craft-step", "-", &colors), CraftPart::Less, ChildOf(amounts))).id();
        let amount = commands.spawn((button("sf-craft-amount", "", &colors), CraftPart::Amount, ChildOf(amounts))).id();
        let more = commands.spawn((framed_button("sf-craft-step", "+", &colors), CraftPart::More, ChildOf(amounts))).id();

        let footer = commands.spawn((part("sf-craft-footer"), line(), ChildOf(window))).id();
        let said = commands.spawn((part("sf-craft-said"), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..Node::default() }, ChildOf(footer))).id();
        let note = text(&mut commands, "sf-craft-note", said);
        let make = commands.spawn((framed_button("sf-craft-make", "", &colors), CraftPart::Make, ChildOf(footer))).id();
        let close = commands.spawn((framed_button("sf-craft-close", "", &colors), CraftPart::Close, ChildOf(footer))).id();
        commands.entity(root).insert(CraftScreenParts {
            heading,
            items_title,
            items: KeyedChildren::new(items),
            in_items: HashMap::new(),
            no_items,
            pages_title,
            pages_box,
            pages: KeyedChildren::new(pages),
            slots: KeyedChildren::new(slots),
            result_title,
            result,
            name_row,
            name_label,
            name,
            less,
            amount,
            more,
            note,
            make,
            close,
            seen: None,
        });
    }
}

/// Model and focus → texts, entries, classes and focus. Writes only what changed.
pub(crate) fn sync_craft_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    mut screens: Query<(&UiScreenRoot, &mut CraftScreen, &mut CraftScreenParts)>,
    mut fields: Query<&mut EditableText>,
    mut nodes: Query<&mut Node>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        if parts.seen.as_ref() != Some(&screen.model) {
            screen.settle();
            let model = screen.model.clone();
            write_model(&mut commands, &model, parts, &colors);
            let paged = !model.pages.is_empty();
            for (entity, shown) in [(parts.pages_title, paged), (parts.pages_box, paged), (parts.name_row, screen.named())] {
                if let Ok(mut node) = nodes.get_mut(entity) {
                    show(&mut node, shown);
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

fn write_model(commands: &mut Commands, model: &CraftScreenModel, parts: &mut CraftScreenParts, colors: &ScreenColors) {
    let no_items = if model.items.is_empty() { model.no_items.clone() } else { String::new() };
    for (entity, text, color) in [
        (parts.heading, model.heading.clone(), colors.text),
        (parts.items_title, model.items_title.clone(), colors.muted),
        (parts.no_items, no_items, colors.muted),
        (parts.pages_title, model.pages_title.clone(), colors.muted),
        (parts.result_title, model.result_title.clone(), colors.muted),
        (parts.result, model.result.join("\n"), colors.text),
        (parts.name_label, model.name_label.clone(), colors.muted),
        (parts.note, model.note.clone(), colors.text),
    ] {
        set_label(commands, entity, text, color);
    }
    let in_items = &mut parts.in_items;
    parts.items.sync(commands, model.items.iter().map(|i| i.key), |commands, key| {
        let line = commands.spawn((part("sf-craft-item-line"), Node { column_gap: Val::Px(4.0), ..line() })).id();
        let item = commands.spawn((button("sf-craft-item", "", colors), CraftPart::Item(*key), ChildOf(line))).id();
        // All of the line but the taste's button.
        commands.entity(item).entry::<Node>().and_modify(|mut node| (node.flex_grow, node.flex_basis) = (1.0, Val::Px(0.0)));
        in_items.insert(CraftPart::Item(*key), item);
        line
    });
    in_items.retain(|part, _| matches!(part, CraftPart::Item(key) | CraftPart::Taste(key) if parts.items.get(key).is_some()));
    for item in &model.items {
        let taste = CraftPart::Taste(item.key);
        match (item.taste, in_items.get(&taste).copied(), parts.items.get(&item.key)) {
            (true, None, Some(line)) => {
                let button = commands.spawn((button("sf-craft-taste", "", colors), taste, ChildOf(line))).id();
                commands.entity(button).entry::<Node>().and_modify(|mut node| (node.flex_shrink, node.max_width) = (0.0, Val::Percent(TASTE_WIDTH)));
                in_items.insert(taste, button);
            }
            (false, Some(button), _) => {
                commands.entity(button).despawn();
                in_items.remove(&taste);
            }
            _ => {}
        }
        if let Some(button) = in_items.get(&taste) {
            relabel(commands, *button, model.taste_label.clone(), colors.muted);
        }
        let Some(&entity) = in_items.get(&CraftPart::Item(item.key)) else { continue };
        relabel(commands, entity, two_lines(&item.name, &item.text), if item.matches { colors.better } else { colors.text });
        commands.entity(entity).insert(classes("sf-craft-item", &[("matches", item.matches)]));
    }
    let keys = model.pages.iter().map(|p| CraftPart::Page(p.key));
    parts.pages.sync(commands, keys, |commands, part| commands.spawn((button("sf-craft-page", "", colors), *part)).id());
    for page in &model.pages {
        let Some(entity) = parts.pages.get(&CraftPart::Page(page.key)) else { continue };
        relabel(commands, entity, two_lines(&page.name, &page.text), if page.ready { colors.text } else { colors.muted });
        set_disabled(commands, entity, !page.ready);
    }
    let slots = (0..model.slots.len()).map(CraftPart::Slot);
    parts.slots.sync(commands, slots, |commands, part| commands.spawn((framed_button("sf-craft-slot", "", colors), *part)).id());
    for (n, slot) in model.slots.iter().enumerate() {
        let Some(entity) = parts.slots.get(&CraftPart::Slot(n)) else { continue };
        relabel(commands, entity, slot.text.clone(), if slot.filled { colors.text } else { colors.muted });
        commands.entity(entity).insert(classes("sf-craft-slot", &[(role::FRAMED, true), ("filled", slot.filled)]));
    }
    relabel(commands, parts.amount, model.amount.clone(), colors.text);
    relabel(commands, parts.close, model.close_label.clone(), colors.text);
    relabel(commands, parts.make, model.make_label.clone(), if model.ready { colors.text } else { colors.muted });
    for (entity, on) in [(parts.less, model.less), (parts.more, model.more), (parts.make, model.ready)] {
        set_disabled(commands, entity, !on);
    }
}

fn two_lines(name: &str, text: &str) -> String {
    if text.is_empty() { name.into() } else { format!("{name}\n{text}") }
}

impl CraftScreen {
    /// What the buttons do now (`legend.rs`; checked against [`CraftScreen::activate`]; the router's Back closes it).
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels) -> Words {
        let (live, word) = match self.focus {
            Some(CraftPart::Page(key)) => (self.page_ready(key), &own.select),
            Some(CraftPart::Slot(n)) => (self.model.slots.get(n).is_some_and(|s| s.filled), &own.select),
            // Confirm in the text or on the amount goes on to Make.
            Some(CraftPart::Name | CraftPart::Amount) => (true, &own.next),
            Some(CraftPart::Make) => (self.model.ready, &own.select),
            focus => (focus.is_some(), &own.select),
        };
        words([(live, UiAction::Confirm, word), (true, UiAction::Back, &labels.back)])
    }
}

/// Navigation and the field's typing on the target screen.
pub(crate) fn craft_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut CraftScreen, &CraftScreenParts)>,
    fields: Query<&EditableText, Changed<EditableText>>,
    mut out: MessageWriter<CraftScreenEvent>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    for (entity, root, mut screen, parts) in &mut screens {
        // A field the model's name has not reached yet is empty, not emptied.
        if let Ok(field) = fields.get(parts.name)
            && parts.seen.is_some()
            && screen.named()
        {
            let typed = field.value().to_string();
            if typed != screen.model.name {
                out.write(CraftScreenEvent { screen: entity, intent: CraftIntent::Name(typed) });
            }
        }
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            if let Some(intent) = screen.navigate(nav.direction) {
                out.write(CraftScreenEvent { screen: entity, intent });
            }
        }
    }
}

/// An entry activated (confirm, click) → [`CraftScreen::activate`].
pub(crate) fn on_craft_part(
    activate: On<Activate>,
    kinds: Query<&CraftPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut CraftScreen>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<CraftScreenEvent>,
) {
    let Ok(part) = kinds.get(activate.entity).copied() else { return };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(screen) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else { return };
    if let Ok(Some(intent)) = screens.get_mut(screen).map(|mut s| s.activate(part)) {
        out.write(CraftScreenEvent { screen, intent });
    }
}

/// A press on an entry takes the focus there; the name's field has no [`Activate`] on a click.
pub(crate) fn on_craft_press(
    press: On<PointerPress>,
    kinds: Query<&CraftPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut CraftScreen>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(part) = kinds.get(press.entity).copied() else { return };
    if on_target(press.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(press.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
    {
        screen.point_at(part);
    }
}
