//! A making screen (`superfargoth/docs/specs/crafting.md` "UI"), full screen and quiet (`ui-style.md`): what the player carries at the
//! left, those that go with what is chosen first, a notebook's pages last; in the middle everything about the one in question; at the right the places it goes
//! into, what would come of it, a name, an amount and Make. The screen knows no rules and no words: the app fills
//! [`CraftScreenModel`] and answers each [`CraftScreenEvent`] with a new one.
//!
//! - **Up and down** move over the list or over the right side (clamped), **left and right** between the two; on the
//!   amount they change it. The mouse focuses what it is over, but takes the focus out of the name's field only by a click.
//! - **Activating** an item asks to add it, a page to put in what stands on it (nothing while it is not `ready`), a filled
//!   place to empty it. When an item leaves the list, the focus goes to the first that goes with the choice, else to the one
//!   now at its place; a page's follows the pages. Where one kind is all gone it goes to the other.
//! - **A taste** is asked for on a button under what the middle says about the item, a step between the two sides; up and
//!   down go on through the list from there. Once the item offers none, the focus goes back to the item.
//! - **Without** pages their title is gone, without a [`CraftScreenModel::name_label`] the name too.
//! - **The name** is Bevy's own `TextInput`; the framework's router leaves the typing keys to it (`sf_ui_bevy`
//!   "Typing"). Enter or pad confirm there moves on to Make. The app suggests a name, so a pad alone gets through.
//! - **Make** is live while [`CraftScreenModel::ready`]; the note beside it says what is missing. Back closes the screen
//!   like any stack screen.

use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::events::{PointerOver, PointerPress};
use bevy_picking::pointer::{PointerId, PointerLocation};
use bevy_text::EditableText;
use bevy_ui::prelude::*;
use bevy_ui_widgets::Activate;
use sf_ui_bevy::{RichImages, ScreenStackRes, UiAction, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::kit::{self, FullScreen, GAP, Row};
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::list_screen::{ListDetail, ListPicture, Painter, picture_row, write_detail};
use crate::scroll_mark::Section;
use crate::widgets::{ScreenColors, button, classes, framed_button, label, part, relabel, role, set_disabled, set_label, text_field, text_px};
use crate::{is_target, on_target, screen_of};

/// The shares of the width: the list, the one in question, what is made of it.
const SHARES: [f32; 3] = [3.0, 3.0, 4.0]; // tunables: const (layout grid)
/// The least width of the note beside Make.
const NOTE_WIDTH: f32 = 192.0; // tunables: const (layout grid)
/// The longest name (characters).
const NAME_MAX: usize = 48; // tunables: const (field capacity)

/// Something the player carries that can be added, worded by the app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CraftItemView {
    /// The app's own number for it.
    pub key: u64,
    pub picture: Option<ListPicture>,
    pub name: String,
    /// How many there are.
    pub value: String,
    /// What is known of it.
    pub detail: ListDetail,
    /// It goes with what is in the places already: listed first, under [`CraftScreenModel::matches_title`].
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
    /// What stands on it.
    pub text: String,
    /// Everything on it is at hand.
    pub ready: bool,
}

/// A place an item goes into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CraftSlotView {
    pub picture: Option<ListPicture>,
    /// What is in it, or that it is empty.
    pub text: String,
    pub value: String,
    pub detail: ListDetail,
    pub filled: bool,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CraftScreenModel {
    pub heading: String,
    pub matches_title: String,
    pub items_title: String,
    /// Those that match and the rest, each in the order given.
    pub items: Vec<CraftItemView>,
    /// In the list's place while it is empty.
    pub no_items: String,
    /// On the button of an item that can be tasted.
    pub taste_label: String,
    pub pages_title: String,
    /// The notebook, under the items (empty: no title either).
    pub pages: Vec<CraftPageView>,
    pub slots_title: String,
    pub slots: Vec<CraftSlotView>,
    pub result_title: String,
    /// What would come of it.
    pub result: ListDetail,
    /// Empty: what is made here has no name of the player's, and there is no field for it.
    pub name_label: String,
    pub name: String,
    /// Empty: nothing can be made yet, the line is not there.
    pub amount: String,
    /// The amount can go down, up.
    pub less: bool,
    pub more: bool,
    /// What is missing, or what came of the last try.
    pub note: String,
    pub make_label: String,
    /// What confirm does on an item, on a filled place, for the line of keys; empty: "Select".
    pub add_label: String,
    pub remove_label: String,
    /// Nothing is missing.
    pub ready: bool,
}

/// What the player asked for; the app answers with a new model.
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
    /// The button of the shown item, if it can be tasted, by the item's key.
    Taste(u64),
    Slot(usize),
    Name,
    Amount,
    /// The mouse's buttons beside the amount; the focus stays on [`CraftPart::Amount`].
    Less,
    More,
    Make,
}

/// On a screen root: the making screen. The app writes `model` when it changes.
#[derive(Component, Clone, Debug)]
#[require(Node, UiOwnsFocus)]
pub struct CraftScreen {
    pub model: CraftScreenModel,
    focus: Option<CraftPart>,
    /// Where in the list the focus was last: among the pages, else the items, and the place there.
    on_page: bool,
    row: usize,
    /// Where on the right side the focus was last.
    right: CraftPart,
    /// Where the mouse stood when a key or the pad last moved the focus: what comes under it there does not take it.
    still: Option<Vec2>,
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
        Self { model, focus: None, on_page: false, row: 0, right: CraftPart::Make, still: None }
    }

    #[must_use]
    pub fn focus(&self) -> Option<CraftPart> {
        self.focus
    }

    /// The items as they stand in the list: those that match first.
    fn listed(&self) -> impl Iterator<Item = &CraftItemView> {
        let of = |matches| self.model.items.iter().filter(move |i| i.matches == matches);
        of(true).chain(of(false))
    }

    fn listed_at(&self, row: usize) -> Option<&CraftItemView> {
        self.listed().nth(row.min(self.model.items.len().saturating_sub(1)))
    }

    fn item(&self, row: usize) -> Option<CraftPart> {
        self.listed_at(row).map(|i| CraftPart::Item(i.key))
    }

    fn row_of(&self, key: u64) -> Option<usize> {
        self.listed().position(|i| i.key == key)
    }

    /// The list, top to bottom.
    fn left_side(&self) -> Vec<CraftPart> {
        self.listed().map(|i| CraftPart::Item(i.key)).chain(self.model.pages.iter().map(|p| CraftPart::Page(p.key))).collect()
    }

    /// What is now where the list was left: of the same kind, else the nearest of the other.
    fn left(&self) -> Option<CraftPart> {
        let pages = &self.model.pages;
        let page = |row: usize| pages.get(row).or(pages.last()).map(|p| CraftPart::Page(p.key));
        if self.on_page { page(self.row).or_else(|| self.item(usize::MAX)) } else { self.item(self.row).or_else(|| page(0)) }
    }

    /// Whether the item with this key can be tasted.
    fn tastes(&self, key: u64) -> bool {
        self.model.items.iter().any(|i| i.key == key && i.taste)
    }

    fn page_ready(&self, key: u64) -> bool {
        self.model.pages.iter().any(|p| p.key == key && p.ready)
    }

    fn named(&self) -> bool {
        !self.model.name_label.is_empty()
    }

    fn filled(&self) -> Option<&CraftSlotView> {
        let Some(CraftPart::Slot(n)) = self.focus else { return None };
        self.model.slots.get(n).filter(|s| s.filled)
    }

    /// The item in question, if it can be tasted: its button stands under what is said about it.
    fn tasted(&self) -> Option<u64> {
        match self.left() {
            Some(CraftPart::Item(key)) if self.filled().is_none() && self.tastes(key) => Some(key),
            _ => None,
        }
    }

    /// The one in question: what is in the focused place, else what the list was left at; empty in an empty list.
    fn shown(&self) -> Shown {
        if let Some(slot) = self.filled() {
            return (slot.text.clone(), slot.picture.clone(), slot.detail.clone());
        }
        let shown = match self.left() {
            Some(CraftPart::Item(key)) => self.model.items.iter().find(|i| i.key == key).map(|i| (i.name.clone(), i.picture.clone(), i.detail.clone())),
            Some(CraftPart::Page(key)) => {
                let page = self.model.pages.iter().find(|p| p.key == key);
                page.map(|p| (p.name.clone(), None, ListDetail { notes: vec![p.text.clone()], ..ListDetail::default() }))
            }
            _ => None,
        };
        shown.unwrap_or_default()
    }

    /// The right side, top to bottom.
    fn right_side(&self) -> Vec<CraftPart> {
        let slots = (0..self.model.slots.len()).map(CraftPart::Slot);
        let amount = (!self.model.amount.is_empty()).then_some(CraftPart::Amount);
        slots.chain(self.named().then_some(CraftPart::Name)).chain(amount).chain([CraftPart::Make]).collect()
    }

    fn set_focus(&mut self, part: CraftPart) {
        self.focus = Some(part);
        let row = match part {
            CraftPart::Item(key) | CraftPart::Taste(key) => self.row_of(key),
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
            Some(CraftPart::Taste(key)) if self.row_of(key).is_some() => CraftPart::Item(key),
            // With something chosen, on to what goes with it.
            Some(CraftPart::Item(_)) if self.model.items.iter().any(|i| i.matches) => self.item(0).unwrap_or(CraftPart::Make),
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
            // The place, the name or the amount left there may be gone.
            (CraftPart::Item(_) | CraftPart::Page(_) | CraftPart::Taste(_), true) => Some(if self.right_side().contains(&self.right) { self.right } else { CraftPart::Make }),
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
        }
    }

    /// The focus where the mouse went.
    pub(crate) fn point_at(&mut self, part: CraftPart) {
        if part == CraftPart::Name && !self.named() {
            return;
        }
        self.set_focus(if matches!(part, CraftPart::Less | CraftPart::More) { CraftPart::Amount } else { part });
    }
}

/// The name, the picture and the rest of the one in question.
type Shown = (String, Option<ListPicture>, ListDetail);

/// The screen's parts.
#[derive(Component)]
pub struct CraftScreenParts {
    screen: FullScreen,
    list: Entity,
    /// What the middle says, and the taste's button under it.
    detail: Entity,
    taste: Entity,
    slots_title: Entity,
    slots: Entity,
    result_title: Entity,
    result: Entity,
    name_label: Entity,
    /// The line of the name's field.
    named: Entity,
    name: Entity,
    amounts: Entity,
    amount: Entity,
    less: Entity,
    more: Entity,
    make: Entity,
    note: Entity,
    /// The rows of the list and the places.
    rows: Vec<(CraftPart, Entity)>,
    seen: Option<CraftScreenModel>,
    seen_shown: Option<Shown>,
    /// The item the taste's button is for; none: there is no button.
    seen_taste: Option<u64>,
}

impl CraftScreenParts {
    #[must_use]
    pub fn entry(&self, part: CraftPart) -> Option<Entity> {
        match part {
            CraftPart::Taste(key) => (self.seen_taste == Some(key)).then_some(self.taste),
            CraftPart::Item(_) | CraftPart::Page(_) | CraftPart::Slot(_) => self.rows.iter().find(|(p, _)| *p == part).map(|(_, e)| *e),
            CraftPart::Name => Some(self.name),
            CraftPart::Amount => Some(self.amount),
            CraftPart::Less => Some(self.less),
            CraftPart::More => Some(self.more),
            CraftPart::Make => Some(self.make),
        }
    }
}

pub(crate) fn spawn_craft_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<CraftScreen>>) {
    for root in &roots {
        let c = &mut commands;
        let screen = kit::full_screen(c, root, "sf-craft", "", &colors);
        let list = kit::list(c, screen.body, "sf-craft-items", SHARES[0]);
        let middle = kit::list(c, screen.body, "sf-craft-detail", SHARES[1]);
        let (right, end) = column_with_end(c, screen.body, ["sf-craft-right", "sf-craft-made"], SHARES[2]);
        let holder = |c: &mut Commands, name, parent| {
            c.spawn((part(name), Section, Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..Node::default() }, ChildOf(parent))).id()
        };
        let detail = holder(c, "sf-craft-about", middle);
        let taste = c.spawn((framed_button("sf-craft-taste", "", &colors), ChildOf(middle))).id();
        c.entity(taste).entry::<Node>().and_modify(|mut node| {
            (node.flex_shrink, node.align_self, node.max_width) = (0.0, AlignSelf::Start, Val::Percent(100.0));
            (node.margin.top, node.display) = (text_px(GAP[2]), Display::None);
        });
        let slots_title = kit::group(c, right, "sf-craft-title", "", &colors);
        let slots = holder(c, "sf-craft-slots", right);
        let result_title = kit::group(c, right, "sf-craft-title", "", &colors);
        let result = holder(c, "sf-craft-result", right);
        let name_label = kit::group(c, right, "sf-craft-title", "", &colors);
        // In a line of its own: the field grows along its parent.
        let named = c.spawn((part("sf-craft-named"), Node { flex_shrink: 0.0, ..Node::default() }, ChildOf(right))).id();
        let name = text_field(c, named, "sf-craft-input", NAME_MAX, &colors);
        c.entity(name).insert(CraftPart::Name);
        // A group's gap over it.
        let node = Node { flex_shrink: 0.0, align_items: AlignItems::Center, column_gap: text_px(GAP[1]), margin: UiRect::top(text_px(GAP[2])), ..Node::default() };
        let amounts = c.spawn((part("sf-craft-amounts"), node, ChildOf(end))).id();
        let amount = c.spawn((button("sf-craft-amount", "", &colors), CraftPart::Amount, ChildOf(amounts))).id();
        // The words take the room, so the two buttons stand still while the number changes.
        let grows = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), padding: UiRect::axes(text_px(GAP[1]), text_px(GAP[0])), ..Node::default() };
        c.entity(amount).insert(grows);
        let mut step = |words, part| {
            let entity = c.spawn((framed_button("sf-craft-step", words, &colors), part, ChildOf(amounts))).id();
            c.entity(entity).entry::<Node>().and_modify(|mut node| node.flex_shrink = 0.0);
            entity
        };
        let less = step("-", CraftPart::Less);
        let more = step("+", CraftPart::More);
        let (make, said) = make_line(c, end, ["sf-craft-makes", "sf-craft-make", "sf-craft-note"], &colors);
        c.entity(make).insert(CraftPart::Make);
        c.entity(root).insert(CraftScreenParts {
            screen,
            list,
            detail,
            taste,
            slots_title,
            slots,
            result_title,
            result,
            name_label,
            named,
            name,
            amounts,
            amount,
            less,
            more,
            make,
            note: said,
            rows: Vec::new(),
            seen: None,
            seen_shown: None,
            seen_taste: None,
        });
    }
}

/// The column of what is made: a list as high as its lines while there is room, then it scrolls, and what is put into the column after it (the amount, Make)
/// stays in sight below it. `names` the column's and the list's. Returns the list, then the column.
pub(crate) fn column_with_end(c: &mut Commands, body: Entity, names: [&'static str; 2], share: f32) -> (Entity, Entity) {
    let node = Node {
        flex_direction: FlexDirection::Column,
        flex_grow: share,
        flex_basis: Val::Px(0.0),
        min_width: Val::Px(0.0),
        min_height: Val::Px(0.0),
        ..Node::default()
    };
    let column = c.spawn((part(names[0]), node, ChildOf(body))).id();
    let list = kit::list(c, column, names[1], 0.0);
    c.entity(list).entry::<Node>().and_modify(|mut node| node.flex_basis = Val::Auto);
    (list, column)
}

/// The line that ends a making screen, `names` its own, its button's and its note's: the button, beside it what is missing, under it
/// where the column is too narrow for both.
pub(crate) fn make_line(c: &mut Commands, parent: Entity, names: [&'static str; 3], colors: &ScreenColors) -> (Entity, Entity) {
    let across = Node { flex_shrink: 0.0, flex_wrap: FlexWrap::Wrap, align_items: AlignItems::Center, column_gap: text_px(GAP[1]), row_gap: text_px(GAP[1]), margin: UiRect::top(text_px(GAP[2])), ..Node::default() };
    let line = c.spawn((part(names[0]), across, ChildOf(parent))).id();
    let make = c.spawn((framed_button(names[1], "", colors), ChildOf(line))).id();
    let said = c.spawn((label(names[2], "", colors), crate::widgets::breaks_words(), ChildOf(line))).id();
    c.entity(said).insert(Node { flex_grow: 1.0, flex_basis: text_px(NOTE_WIDTH), min_width: Val::Px(0.0), ..Node::default() });
    (make, said)
}

/// Model and focus → texts, entries, classes and focus. Writes only what changed.
pub(crate) fn sync_craft_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    (mut images, server): (Option<ResMut<RichImages>>, Option<Res<AssetServer>>),
    mut screens: Query<(&UiScreenRoot, &mut CraftScreen, &mut CraftScreenParts)>,
    mut fields: Query<&mut EditableText>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let mut painter = Painter { images: images.as_deref_mut(), server: server.as_deref() };
        if parts.seen.as_ref() != Some(&screen.model) {
            screen.settle();
            let model = screen.model.clone();
            write_model(&mut commands, &screen, parts, &mut painter, &colors);
            // The app's name (a suggestion) → the field; the field's own typing came back equal.
            if let Ok(mut field) = fields.get_mut(parts.name)
                && field.value().to_string() != model.name
            {
                field.editor_mut().set_text(&model.name);
            }
            parts.seen = Some(model);
        }
        let shown = screen.shown();
        if parts.seen_shown.as_ref() != Some(&shown) {
            let (name, picture, detail) = &shown;
            write_detail(&mut commands, parts.detail, (name, picture.as_ref()), detail, &mut painter, &colors);
            parts.seen_shown = Some(shown);
        }
        let taste = screen.tasted();
        if parts.seen_taste != taste {
            if let Some(key) = taste {
                commands.entity(parts.taste).insert(CraftPart::Taste(key));
            }
            display(&mut commands, parts.taste, taste.is_some());
            parts.seen_taste = taste;
        }
        if is_target(&stack, root)
            && let Some(target) = screen.focus.and_then(|c| parts.entry(c))
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

fn write_model(c: &mut Commands, screen: &CraftScreen, parts: &mut CraftScreenParts, painter: &mut Painter, colors: &ScreenColors) {
    let (model, seen) = (&screen.model, parts.seen.as_ref());
    for (entity, text, color) in [
        (parts.screen.title, &model.heading, colors.text),
        (parts.slots_title, &model.slots_title, colors.muted),
        (parts.result_title, &model.result_title, colors.muted),
        (parts.name_label, &model.name_label, colors.muted),
        (parts.note, &model.note, colors.text),
    ] {
        set_label(c, entity, text.clone(), color);
    }
    let heads = |m: &CraftScreenModel| [m.items_title.clone(), m.matches_title.clone(), m.no_items.clone(), m.pages_title.clone()];
    if seen.is_none_or(|s| s.items != model.items || s.pages != model.pages || heads(s) != heads(model)) {
        parts.rows.retain(|(part, _)| !matches!(part, CraftPart::Item(_) | CraftPart::Page(_)));
        c.entity(parts.list).despawn_children();
        if model.items.is_empty() {
            c.spawn((label("sf-craft-no-items", model.no_items.clone(), colors), crate::widgets::breaks_words(), ChildOf(parts.list)));
        }
        let mut under = None;
        for item in screen.listed() {
            if under != Some(item.matches) {
                under = Some(item.matches);
                kit::group(c, parts.list, "sf-craft-title", if item.matches { &model.matches_title } else { &model.items_title }, colors);
            }
            let row = thing(c, parts.list, "sf-craft-item", (item.picture.as_ref(), &item.name, &item.value), painter, colors);
            c.entity(row.button).insert((CraftPart::Item(item.key), classes("sf-craft-item", &[(role::ROW, true), ("matches", item.matches)])));
            parts.rows.push((CraftPart::Item(item.key), row.button));
        }
        if !model.pages.is_empty() {
            kit::group(c, parts.list, "sf-craft-title", &model.pages_title, colors);
        }
        for page in &model.pages {
            let row = thing(c, parts.list, "sf-craft-page", (None, &page.name, ""), painter, colors);
            c.entity(row.button).insert((CraftPart::Page(page.key), classes("sf-craft-page", &[(role::ROW, true), ("muted", !page.ready)])));
            if !page.ready {
                set_label(c, row.label, page.name.clone(), colors.muted);
                set_disabled(c, row.button, true);
            }
            parts.rows.push((CraftPart::Page(page.key), row.button));
        }
    }
    if seen.is_none_or(|s| s.slots != model.slots) {
        parts.rows.retain(|(part, _)| !matches!(part, CraftPart::Slot(_)));
        c.entity(parts.slots).despawn_children();
        for (n, slot) in model.slots.iter().enumerate() {
            // An empty place keeps the room of a picture, so the names stand in one line.
            let picture = slot.picture.clone().unwrap_or_default();
            let row = thing(c, parts.slots, "sf-craft-slot", (Some(&picture), &slot.text, &slot.value), painter, colors);
            c.entity(row.button).insert((CraftPart::Slot(n), classes("sf-craft-slot", &[(role::ROW, true), ("filled", slot.filled)])));
            if !slot.filled {
                set_label(c, row.label, slot.text.clone(), colors.muted);
            }
            parts.rows.push((CraftPart::Slot(n), row.button));
        }
    }
    if seen.is_none_or(|s| s.result != model.result) {
        write_detail(c, parts.result, ("", None), &model.result, painter, colors);
    }
    for (entity, on) in [(parts.amounts, !model.amount.is_empty()), (parts.name_label, screen.named()), (parts.named, screen.named())] {
        display(c, entity, on);
    }
    relabel(c, parts.taste, model.taste_label.clone(), colors.text);
    relabel(c, parts.amount, model.amount.clone(), colors.text);
    relabel(c, parts.make, model.make_label.clone(), if model.ready { colors.text } else { colors.muted });
    for (entity, on) in [(parts.less, model.less), (parts.more, model.more), (parts.make, model.ready)] {
        set_disabled(c, entity, !on);
    }
}

/// Whether `entity` is there at all.
fn display(c: &mut Commands, entity: Entity, on: bool) {
    let shown = if on { Display::Flex } else { Display::None };
    c.entity(entity).entry::<Node>().and_modify(move |mut node| {
        if node.display != shown {
            node.display = shown;
        }
    });
}

/// A row with a picture, a name and a count.
fn thing(c: &mut Commands, parent: Entity, name: &'static str, (picture, words, value): (Option<&ListPicture>, &str, &str), painter: &mut Painter, colors: &ScreenColors) -> Row {
    let (row, _) = picture_row(c, parent, name, picture, painter, colors);
    set_label(c, row.label, words.to_owned(), colors.text);
    set_label(c, row.value, value.to_owned(), colors.muted);
    row
}

impl CraftScreen {
    /// What the buttons do now (`legend.rs`; checked against [`CraftScreen::activate`]; the router's Back closes it).
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels) -> Words {
        let or_select = |word| if String::is_empty(word) { &own.select } else { word };
        let (live, word) = match self.focus {
            Some(CraftPart::Item(_)) => (true, or_select(&self.model.add_label)),
            Some(CraftPart::Page(key)) => (self.page_ready(key), or_select(&self.model.add_label)),
            Some(CraftPart::Taste(_)) => (true, or_select(&self.model.taste_label)),
            Some(CraftPart::Slot(n)) => (self.model.slots.get(n).is_some_and(|s| s.filled), or_select(&self.model.remove_label)),
            // Confirm in the text or on the amount goes on to Make.
            Some(CraftPart::Name | CraftPart::Amount) => (true, &own.next),
            Some(CraftPart::Make) => (self.model.ready, or_select(&self.model.make_label)),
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
    pointers: Query<(&PointerId, &PointerLocation)>,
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
            screen.still = pointers.iter().find(|(id, _)| id.is_mouse()).and_then(|(_, at)| at.location()).map(|l| l.position);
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

/// The mouse focuses what it comes over (module docs).
pub(crate) fn on_craft_over(
    over: On<PointerOver>,
    kinds: Query<&CraftPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut CraftScreen>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(part) = kinds.get(over.entity).copied() else { return };
    if on_target(over.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(over.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
        && screen.focus != Some(part)
        && screen.focus != Some(CraftPart::Name)
        && part != CraftPart::Name
        && screen.still != Some(over.pointer.position)
    {
        screen.point_at(part);
        screen.still = None;
    }
}
