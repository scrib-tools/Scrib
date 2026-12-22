//! A making screen (`superfargoth/docs/specs/crafting.md` "UI"): what the player carries on the left, on the right the
//! places it goes into, what would come of it, a name, an amount, Make and Close. The screen knows no rules and no words:
//! the app fills [`CraftScreenModel`] and answers each [`CraftScreenEvent`] with a new one.
//!
//! - **Up and down** move over the list or over the right side (clamped), **left and right** between the two; on the
//!   amount they change it, and Make and Close stand side by side.
//! - **Activating** an item asks to add it, a filled place to empty it. When an item leaves the list, the focus goes to
//!   the one now at its place.
//! - **The name** is Bevy's own `TextInput`; the framework's router leaves the typing keys to it (`sf_ui_bevy`
//!   "Typing"). Enter or pad confirm there moves on to Make. The app suggests a name, so a pad alone gets through.
//! - **Make** is live while [`CraftScreenModel::ready`]; the note beside it says what is missing. Back closes the screen
//!   like any stack screen.

use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::events::PointerPress;
use bevy_text::{EditableText, TextColor};
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ScrollArea, TextInput};
use sf_ui_bevy::{ScreenStackRes, UiFocusable, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::widgets::{ScreenColors, button, centred_window, classes, framed_button, label, part, part_as, relabel, role, set_disabled, set_label};
use crate::{is_target, on_target, screen_of};

/// The window and its right side (px); layout constants, a theme may restyle them.
const WINDOW: Vec2 = Vec2::new(1080.0, 680.0); // tunables: const (UI layout size, px)
const RIGHT_WIDTH: f32 = 520.0; // tunables: const (UI layout width, px)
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
    pub slots: Vec<CraftSlotView>,
    pub result_title: String,
    /// What would come of it, a line each.
    pub result: Vec<String>,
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
    /// Where in the list the focus was last.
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
        Self { model, focus: None, row: 0, right: CraftPart::Make }
    }

    #[must_use]
    pub fn focus(&self) -> Option<CraftPart> {
        self.focus
    }

    fn item(&self, row: usize) -> Option<CraftPart> {
        self.model.items.get(row.min(self.model.items.len().saturating_sub(1))).map(|i| CraftPart::Item(i.key))
    }

    fn row_of(&self, key: u64) -> Option<usize> {
        self.model.items.iter().position(|i| i.key == key)
    }

    /// The right side, top to bottom.
    fn right_side(&self) -> Vec<CraftPart> {
        let slots = (0..self.model.slots.len()).map(CraftPart::Slot);
        slots.chain([CraftPart::Name, CraftPart::Amount, CraftPart::Make, CraftPart::Close]).collect()
    }

    fn set_focus(&mut self, part: CraftPart) {
        self.focus = Some(part);
        if let CraftPart::Item(key) = part {
            self.row = self.row_of(key).unwrap_or(self.row);
        } else {
            self.right = part;
        }
    }

    /// The focus on something the model still has (module docs).
    fn settle(&mut self) {
        let part = match self.focus {
            Some(CraftPart::Item(key)) if self.row_of(key).is_some() => CraftPart::Item(key),
            Some(CraftPart::Item(_)) | None => self.item(self.row).unwrap_or(CraftPart::Make),
            Some(part) if self.right_side().contains(&part) => part,
            Some(_) => CraftPart::Make,
        };
        if self.focus != Some(part) || matches!(part, CraftPart::Item(_)) {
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
        if let CraftPart::Item(_) = focus {
            let next = self.item(self.row.saturating_add_signed(step))?;
            self.set_focus(next);
        } else {
            let order = self.right_side();
            let at = order.iter().position(|p| *p == focus)?;
            if let Some(next) = order.get(at.saturating_add_signed(step)) {
                self.set_focus(*next);
            }
        }
        None
    }

    fn sideways(&mut self, focus: CraftPart, right: bool) -> Option<CraftIntent> {
        let to = match (focus, right) {
            (CraftPart::Amount, true) => return self.model.more.then_some(CraftIntent::More),
            (CraftPart::Amount, false) => return self.model.less.then_some(CraftIntent::Less),
            (CraftPart::Item(_), true) => Some(self.right),
            (CraftPart::Make, true) => Some(CraftPart::Close),
            (CraftPart::Close, false) => Some(CraftPart::Make),
            (CraftPart::Item(_), false) | (_, true) => None,
            (_, false) => self.item(self.row),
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
            CraftPart::Slot(n) => self.model.slots.get(n).is_some_and(|s| s.filled).then_some(CraftIntent::Remove(n)),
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

    /// The focus where the mouse went.
    fn point_at(&mut self, part: CraftPart) {
        self.set_focus(if matches!(part, CraftPart::Less | CraftPart::More) { CraftPart::Amount } else { part });
    }
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct CraftScreenParts {
    heading: Entity,
    items_title: Entity,
    items: KeyedChildren<CraftPart>,
    no_items: Entity,
    slots: KeyedChildren<CraftPart>,
    result_title: Entity,
    result: Entity,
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
            CraftPart::Item(_) => self.items.get(&part),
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

fn column(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(gap), min_height: Val::Px(0.0), ..Node::default() }
}

fn line() -> Node {
    Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), flex_shrink: 0.0, ..Node::default() }
}

/// A framed area that takes what is left and scrolls.
fn scroll_box() -> Node {
    Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), overflow: Overflow::scroll_y(), padding: UiRect::all(Val::Px(8.0)), ..column(4.0) }
}

pub(crate) fn spawn_craft_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<CraftScreen>>) {
    for root in &roots {
        commands.entity(root).insert((
            part("sf-craft"),
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() },
        ));
        let window = Node {
            padding: UiRect::all(Val::Px(16.0)),
            width: Val::Px(WINDOW.x),
            height: Val::Px(WINDOW.y),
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

        let right = commands.spawn((part("sf-craft-right"), Node { width: Val::Px(RIGHT_WIDTH), flex_shrink: 0.0, ..column(8.0) }, ChildOf(body))).id();
        let slots = commands.spawn((part("sf-craft-slots"), Node { flex_shrink: 0.0, ..column(4.0) }, ChildOf(right))).id();
        let result_title = text(&mut commands, "sf-craft-title", right);
        let results = commands.spawn((part_as("sf-craft-result", role::BOX), scroll_box(), ScrollArea, ChildOf(right))).id();
        let result = text(&mut commands, "sf-craft-text", results);
        let named = commands.spawn((part("sf-craft-row"), line(), ChildOf(right))).id();
        let name_label = text(&mut commands, "sf-craft-label", named);
        let name = name_field(&mut commands, &colors);
        commands.entity(name).insert(ChildOf(named));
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
            no_items,
            slots: KeyedChildren::new(slots),
            result_title,
            result,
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

/// The name's field: Bevy's, one line.
fn name_field(commands: &mut Commands, colors: &ScreenColors) -> Entity {
    let mut text = EditableText::new("");
    text.max_characters = Some(NAME_MAX);
    commands
        .spawn((
            part_as("sf-craft-input", role::BOX),
            Node { flex_grow: 1.0, padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), ..Node::default() },
            BorderColor::all(colors.muted),
            TextInput,
            text,
            colors.font(1.0),
            TextColor(colors.text),
            UiFocusable,
            CraftPart::Name,
        ))
        .id()
}

/// Model and focus → texts, entries, classes and focus. Writes only what changed.
pub(crate) fn sync_craft_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    mut screens: Query<(&UiScreenRoot, &mut CraftScreen, &mut CraftScreenParts)>,
    mut fields: Query<&mut EditableText>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        if parts.seen.as_ref() != Some(&screen.model) {
            screen.settle();
            let model = screen.model.clone();
            write_model(&mut commands, &model, parts, &colors);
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
        (parts.result_title, model.result_title.clone(), colors.muted),
        (parts.result, model.result.join("\n"), colors.text),
        (parts.name_label, model.name_label.clone(), colors.muted),
        (parts.note, model.note.clone(), colors.text),
    ] {
        set_label(commands, entity, text, color);
    }
    let keys = model.items.iter().map(|i| CraftPart::Item(i.key));
    parts.items.sync(commands, keys, |commands, part| commands.spawn((button("sf-craft-item", "", colors), *part)).id());
    for item in &model.items {
        let Some(entity) = parts.items.get(&CraftPart::Item(item.key)) else { continue };
        let text = if item.text.is_empty() { item.name.clone() } else { format!("{}\n{}", item.name, item.text) };
        relabel(commands, entity, text, if item.matches { colors.better } else { colors.text });
        commands.entity(entity).insert(classes("sf-craft-item", &[("matches", item.matches)]));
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
