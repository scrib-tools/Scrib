//! The journal's open book: two leaves with a foot each, and three ways to look at it (diary, quests, topics). An open list lies
//! on the left leaf and what is read on the right one, a page at a time. On a page in the world ([`super::JournalLayout::Book`])
//! it fills the page, draws no ground of its own and has the three as ribbons on its right edge. On the screen
//! ([`super::JournalLayout::Screen`]) a dark ground covers the game, the three are tabs above the book beside the way out, and
//! the book is a share of the screen's height, so it is as large on every screen.

use std::collections::HashMap;

use bevy_color::Alpha;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::Vec2;
use bevy_text::TextColor;
use bevy_ui_widgets::Activate;
use bevy_ui::ScrollPosition;
use bevy_ui::prelude::*;
use bevy_ui_widgets::ScrollArea;
use sf_rpg_ui::{BookContent, JournalScreen};
use sf_ui_bevy::{ScreenStackRes, UiDefaultFocus, UiScreenRoot, spawn_sheet_probe};

use super::{JournalButton, JournalFragment, JournalIntent, JournalLayout, JournalPageBody, JournalPanel, JournalParts, JournalUi, spawn_filters};
use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::screen_of;
use crate::widgets::{ScreenColors, classes, label, part, part_with, show, spawn_button, text_px};

// The shares of the page's width: two leaves, the gap after each, the ribbons. The body text is wherever they leave room.
const LEAF: Val = Val::Percent(44.0); // tunables: const (layout)
const GAP: Val = Val::Percent(1.0); // tunables: const (layout)
const RIBBONS: Val = Val::Percent(10.0); // tunables: const (layout)
const MARGIN: Val = Val::Percent(2.5); // tunables: const (layout)
/// The screen's book, in shares of the screen's height, and never wider than the screen.
const BOOK_WIDTH: Val = Val::Vh(122.0); // tunables: const (layout)
const BOOK_MAX_WIDTH: Val = Val::Vw(96.0); // tunables: const (layout)
/// Around the screen's book; the lower one is the room of the line of buttons.
const EDGE: Val = Val::Vh(3.0); // tunables: const (layout)
const BELOW: Val = Val::Px(64.0); // tunables: const (layout)
/// One line of buttons.
const FOOT_PX: f32 = 36.0; // tunables: const (layout)
/// The two bodies are as wide, but each edge is rounded by itself: lines are cut for a width both have.
const ROUNDING_PX: f32 = 1.0; // tunables: const (rounding)
/// Each block is drawn a part of a pixel taller than its lines add up to; the blocks of a page together stay below this.
const BLOCKS_PX: f32 = 4.0; // tunables: const (rounding)

/// What a ribbon opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ribbon {
    Journal,
    Quests,
    Topics,
}

/// What only the book has.
#[derive(Debug)]
pub(super) struct BookParts {
    /// Lies on the left leaf in place of its body while a list is open.
    index: Entity,
    ribbon_name: &'static str,
    ribbons: [(Ribbon, Entity); 3],
    /// Said on an empty list.
    none: Entity,
    none_shown: bool,
    selected: Option<Ribbon>,
    numbers: [Entity; 2],
}

/// The unthemed colours on paper: the defaults are for a dark panel.
pub(super) fn ink(colors: &ScreenColors) -> ScreenColors {
    ScreenColors { text: colors.ink, muted: colors.ink.with_alpha(0.6), new: colors.map_pin, ..colors.clone() }
}

/// What a page is cut for in a body of `size` physical pixels.
pub(super) fn page_size(size: Vec2) -> Vec2 {
    (size.floor() - Vec2::new(ROUNDING_PX, BLOCKS_PX)).max(Vec2::ONE)
}

/// Takes what a leaf's foot leaves.
fn body(display: Display) -> Node {
    Node {
        display,
        flex_direction: FlexDirection::Column,
        flex_grow: 1.0,
        flex_basis: Val::Px(0.0),
        min_height: Val::Px(0.0),
        width: Val::Percent(100.0),
        ..Node::default()
    }
}

/// Closes the journal it stands in, as Back does.
#[derive(Component)]
pub(crate) struct JournalClose;

pub(crate) fn on_close(activate: On<Activate>, buttons: Query<(), With<JournalClose>>, parents: Query<&ChildOf>, roots: Query<&UiScreenRoot>, stack: Option<ResMut<ScreenStackRes>>) {
    if buttons.contains(activate.entity)
        && let Some(root) = screen_of(activate.entity, &parents, |e| roots.contains(e))
        && let (Ok(screen), Some(mut stack)) = (roots.get(root), stack)
    {
        stack.0.close(screen.0.as_str());
    }
}

/// The screen's ground, its tabs with the way out, and the book's box.
fn spawn_screen(commands: &mut Commands, root: Entity, labels: &ScreenLabels, colors: &ScreenColors) -> (Entity, Entity) {
    let ground = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: Val::Vh(1.0),
        padding: UiRect { top: EDGE, bottom: BELOW, ..UiRect::default() },
        ..Node::default()
    };
    commands.entity(root).insert((part("sf-journal"), ground, BackgroundColor(colors.scrim)));
    let head = Node { width: BOOK_WIDTH, max_width: BOOK_MAX_WIDTH, flex_shrink: 0.0, align_items: AlignItems::End, column_gap: Val::Px(16.0), ..Node::default() };
    let head = commands.spawn((part("sf-journal-head"), head, ChildOf(root))).id();
    let tabs = Node { flex_wrap: FlexWrap::Wrap, flex_grow: 1.0, flex_basis: Val::Px(0.0), column_gap: Val::Px(16.0), ..Node::default() };
    let tabs = commands.spawn((part("sf-journal-tabs"), tabs, ChildOf(head))).id();
    let (close, _) = spawn_button(commands, Some(head), "sf-journal-close", labels.back.clone(), colors);
    commands.entity(close).insert(JournalClose).entry::<Node>().and_modify(|mut n| n.max_width = Val::Percent(40.0));
    let spread = Node {
        width: BOOK_WIDTH,
        max_width: BOOK_MAX_WIDTH,
        flex_grow: 1.0,
        flex_basis: Val::Px(0.0),
        min_height: Val::Px(0.0),
        ..Node::default()
    };
    // The paper of a bare engine; a theme draws its own. `sf-journal-open`: what a theme writes in ink.
    let spread = commands.spawn((part_with("sf-journal-spread", classes("sf-journal-spread", &[("sf-journal-open", true)])), spread, BackgroundColor(colors.map_cover), ChildOf(root))).id();
    (tabs, spread)
}

#[allow(clippy::too_many_lines)] // one page of nodes
pub(super) fn spawn(commands: &mut Commands, screen: Entity, layout: JournalLayout, labels: &ScreenLabels, on_dark: &ScreenColors) -> JournalParts {
    let colors = &ink(on_dark);
    let (tabs, root) = match layout {
        JournalLayout::Screen => {
            let (tabs, spread) = spawn_screen(commands, screen, labels, on_dark);
            (Some(tabs), spread)
        }
        JournalLayout::Book => {
            let whole = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), column_gap: GAP, ..Node::default() };
            commands.entity(screen).insert((part("sf-journal-open"), whole));
            (None, screen)
        }
    };
    let leaf_width = if tabs.is_some() { Val::Percent(50.0) } else { LEAF };
    let mut bodies = [Entity::PLACEHOLDER; 2];
    let mut feet = bodies;
    let mut numbers = bodies;
    let mut index = Entity::PLACEHOLDER;
    for side in 0..2 {
        let leaf = Node { flex_direction: FlexDirection::Column, width: leaf_width, height: Val::Percent(100.0), padding: UiRect::all(MARGIN), flex_shrink: 0.0, ..Node::default() };
        let leaf = commands.spawn((part("sf-journal-leaf"), leaf, ChildOf(root))).id();
        bodies[side] = commands.spawn((part("sf-journal-leaf-body"), body(Display::Flex), JournalPageBody(side), ChildOf(leaf))).id();
        spawn_sheet_probe(commands, bodies[side]);
        if side == 0 {
            index = commands.spawn((part("sf-journal-leaf-list"), Node { row_gap: Val::Px(6.0), ..body(Display::None) }, ChildOf(leaf))).id();
        }
        // As high with the Follow button as without it, so that one moves no line of the page; higher only for words that need two lines.
        let foot = Node { min_height: text_px(FOOT_PX), flex_shrink: 0.0, align_items: AlignItems::End, column_gap: Val::Px(8.0), ..Node::default() };
        feet[side] = commands.spawn((part("sf-journal-foot"), foot, ChildOf(leaf))).id();
    }
    // The corners turn the pages; each number stands beside its corner.
    let number = |commands: &mut Commands, foot, margin| {
        let node = Node { margin, padding: UiRect::axes(Val::ZERO, Val::Px(4.0)), ..Node::default() };
        commands.spawn((part("sf-journal-page-number"), Text::new(""), colors.font(1.0), TextColor(colors.text), node, ChildOf(foot))).id()
    };
    let (prev, _) = spawn_button(commands, Some(feet[0]), "sf-reader-prev", labels.prev.clone(), colors);
    commands.entity(prev).insert(JournalButton(JournalIntent::Prev)).entry::<Node>().and_modify(|mut n| n.flex_shrink = 1.0);
    numbers[0] = number(commands, feet[0], UiRect::ZERO);
    let (track, _) = spawn_button(commands, Some(feet[1]), "sf-journal-track", "", colors);
    commands.entity(track).entry::<Node>().and_modify(|mut n| (n.display, n.flex_shrink) = (Display::None, 1.0));
    numbers[1] = number(commands, feet[1], UiRect::left(Val::Auto));
    let (next, _) = spawn_button(commands, Some(feet[1]), "sf-reader-next", labels.next.clone(), colors);
    commands.entity(next).insert((JournalButton(JournalIntent::Next), UiDefaultFocus)).entry::<Node>().and_modify(|mut n| n.flex_shrink = 1.0);

    let row = |gap| Node { flex_wrap: FlexWrap::Wrap, flex_shrink: 0.0, column_gap: Val::Px(gap), ..Node::default() };
    let filters = commands.spawn((part("sf-journal-filters"), row(4.0), ChildOf(index))).id();
    spawn_filters(commands, filters, labels, colors);
    let letters_box = commands.spawn((part("sf-journal-letters"), Node { display: Display::None, ..row(2.0) }, ChildOf(index))).id();
    let list = commands
        .spawn((
            part("sf-journal-list"),
            Node { overflow: Overflow::scroll_y(), ..body(Display::Flex) },
            ScrollPosition::default(),
            ScrollArea,
            ChildOf(index),
        ))
        .id();

    let none = commands.spawn((label("sf-journal-none", "", colors), Node { display: Display::None, ..Node::default() }, ChildOf(index))).id();

    let (ribbon_name, edge, colors) = if let Some(tabs) = tabs {
        ("sf-journal-tab", tabs, on_dark)
    } else {
        let edge = Node { flex_direction: FlexDirection::Column, width: RIBBONS, padding: UiRect::top(MARGIN), row_gap: Val::Px(6.0), ..Node::default() };
        ("sf-journal-ribbon", commands.spawn((part("sf-journal-ribbons"), edge, ChildOf(root))).id(), colors)
    };
    let ribbons = [
        (Ribbon::Journal, &labels.journal, JournalIntent::Open(BookContent::Journal)),
        (Ribbon::Quests, &labels.quests, JournalIntent::Panel(JournalPanel::Quests)),
        (Ribbon::Topics, &labels.topics, JournalIntent::Panel(JournalPanel::Topics)),
    ]
    .map(|(ribbon, text, intent)| {
        let (e, _) = spawn_button(commands, Some(edge), ribbon_name, text.clone(), colors);
        commands.entity(e).insert(JournalButton(intent));
        if tabs.is_none() {
            commands.entity(e).entry::<Node>().and_modify(|mut n| n.padding = UiRect::axes(Val::Px(4.0), Val::Px(6.0)));
        }
        (ribbon, e)
    });

    JournalParts {
        bodies,
        book: BookParts { index, ribbon_name, ribbons, none, none_shown: false, selected: None, numbers },
        prev,
        next,
        filters,
        letters: KeyedChildren::new(letters_box),
        letters_box,
        rows: KeyedChildren::new(list),
        row_shown: HashMap::new(),
        track,
        rows_for: None,
        index_seen: None,
        made_for: None,
        data: None,
        shown: None,
        generation: 0,
    }
}

impl BookParts {
    /// The number of each page that is shown, the first at `first`.
    pub(super) fn number(&self, commands: &mut Commands, screen: &JournalScreen, list_open: bool) {
        for (side, number) in self.numbers.into_iter().enumerate() {
            let shown = if list_open { side.checked_sub(1) } else { Some(side) };
            let page = shown.filter(|i| *i < screen.visible_pages().len()).map(|i| screen.first_visible_page() + i + 1);
            commands.entity(number).insert(Text::new(page.map(|p| p.to_string()).unwrap_or_default()));
        }
    }

    /// The left leaf shows the list or a page, and the ribbon of what is open is marked.
    pub(super) fn sync(&mut self, commands: &mut Commands, ui: &mut JournalUi, labels: &ScreenLabels, left_body: Entity, nodes: &mut Query<&mut Node>) {
        for (entity, shown) in [(self.index, ui.list_open), (left_body, !ui.list_open)] {
            if let Ok(mut node) = nodes.get_mut(entity) {
                show(&mut node, shown);
            }
        }
        let empty = ui.list_open && match ui.panel { JournalPanel::Quests => ui.screen.quest_list().is_empty(), JournalPanel::Topics => ui.screen.topic_list().is_empty() };
        if self.none_shown != empty {
            self.none_shown = empty;
            commands.entity(self.none).insert(Text::new(labels.journal_none.clone()));
            if let Ok(mut node) = nodes.get_mut(self.none) {
                show(&mut node, empty);
            }
        }
        let selected = ui.ribbon();
        if self.selected != selected {
            self.selected = selected;
            for (ribbon, entity) in self.ribbons {
                commands.entity(entity).insert(classes(self.ribbon_name, &[("selected", selected == Some(ribbon))]));
            }
        }
    }
}

/// A journal nobody wrote in says so on its first page.
pub(super) fn say_empty(commands: &mut Commands, body: Entity, labels: &ScreenLabels, colors: &ScreenColors) {
    commands.spawn((part("sf-journal-none"), JournalFragment(0), Node::default(), ChildOf(body))).with_child((Text::new(labels.journal_empty.clone()), colors.font(1.0), TextColor(colors.muted)));
}

/// A focused button of `root` that went out of sight (a row of a list that closed, Follow) gives the focus to `next`.
pub(super) fn keep_focus_in_sight(focus: &mut ResMut<InputFocus>, root: Entity, next: Entity, parents: &Query<&ChildOf>, nodes: &Query<&mut Node>) {
    let Some(focused) = focus.get() else { return };
    let mut hidden = false;
    let mut at = focused;
    while at != root {
        hidden |= nodes.get(at).is_ok_and(|n| n.display == Display::None);
        let Ok(up) = parents.get(at) else { return };
        at = up.parent();
    }
    if hidden {
        focus.set(next, FocusCause::Navigated);
    }
}
