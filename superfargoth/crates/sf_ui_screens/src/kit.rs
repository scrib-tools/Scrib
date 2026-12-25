//! The shared parts of a full screen (superfargoth/docs/specs/ui-style.md): the frame with its title, body and the free line for the
//! keys, lists, rows, tabs, cells, the place of a tooltip. Built on [`crate::widgets`]; every part carries a [`role`] class, and a theme
//! styles the role, not the screen. A screen takes these and sets no colour, size or gap of its own.

use bevy_ecs::prelude::*;
use bevy_math::{Rect, Vec2};
use bevy_picking::Pickable;
use bevy_text::TextColor;
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Button, ScrollArea};
use sf_ui_bevy::UiFocusable;
use sf_ui_css::UiClass;

use crate::scroll_mark::WholeLines;
use crate::widgets::{ScreenColors, breaks_words, part, part_as, role, text_px};

/// The text sizes as shares of the body size: a title, everything one reads, a side note. There is no fourth.
pub const TITLE: f32 = 1.8; // tunables: const (fallback look; a theme sheet sets the sizes)
/// See [`TITLE`].
pub const SMALL: f32 = 0.85; // tunables: const (fallback look, as above)

/// The four gaps, px at the text size 100 %: inside a part, between parts, between groups, between columns.
pub const GAP: [f32; 4] = [4.0, 8.0, 24.0, 48.0]; // tunables: const (layout grid)

/// The edge of a full screen: percent of the width at the sides, percent of the height at the top.
pub(crate) const EDGE: [f32; 2] = [6.0, 6.0]; // tunables: const (layout grid)
/// The room at the bottom that stays free for the line of keys ([`crate::Legend`]).
pub(crate) const KEYS_ROOM: f32 = 64.0; // tunables: const (layout grid)
/// The least height of a row and of a tab.
const ROW_HEIGHT: f32 = 40.0; // tunables: const (layout grid)
/// The widest a line of running text and a tooltip get.
const LINE_WIDTH: f32 = 640.0; // tunables: const (layout grid)
/// See [`LINE_WIDTH`].
const TIP_WIDTH: f32 = 360.0; // tunables: const (layout grid)

/// What [`full_screen`] makes under a screen's root.
#[derive(Clone, Copy, Debug)]
pub struct FullScreen {
    /// The line at the top: the title at the left; what is spawned under it later stands at the right (tabs, money, a load).
    pub head: Entity,
    /// The title's text.
    pub title: Entity,
    /// Everything between the head and the keys: a line of columns.
    pub body: Entity,
}

/// Makes `root` a full screen named `name` (its class; `sf-screen` is the role): the dark ground, a head with `title`, a body that takes
/// the rest, and a free line at the bottom for the keys. Nothing in the body makes the frame larger: what is longer scrolls ([`list`]).
pub fn full_screen(commands: &mut Commands, root: Entity, name: &'static str, title: impl Into<String>, colors: &ScreenColors) -> FullScreen {
    commands.entity(root).insert((
        part_as(name, role::SCREEN),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            padding: UiRect { left: Val::Vw(EDGE[0]), right: Val::Vw(EDGE[0]), top: Val::Vh(EDGE[1]), bottom: text_px(KEYS_ROOM) },
            row_gap: text_px(GAP[2]),
            ..Node::default()
        },
        BackgroundColor(colors.scrim),
    ));
    let head = Node { flex_shrink: 0.0, flex_wrap: FlexWrap::Wrap, align_items: AlignItems::End, column_gap: text_px(GAP[3]), ..Node::default() };
    let head = commands.spawn((part("sf-screen-head"), head, ChildOf(root))).id();
    let title = commands.spawn((title_text("sf-screen-title", title, colors), ChildOf(head))).id();
    let body = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), column_gap: text_px(GAP[3]), ..Node::default() };
    let body = commands.spawn((part("sf-screen-body"), body, ChildOf(root))).id();
    commands.entity(root).insert(crate::ScreenBody(body));
    FullScreen { head, title, body }
}

/// A text of the largest size.
pub fn title_text(name: &'static str, text: impl Into<String>, colors: &ScreenColors) -> impl Bundle {
    (part_as(name, role::TITLE), Text::new(text), colors.font(TITLE), TextColor(colors.text), breaks_words())
}

/// A text of the smallest size, quiet.
pub fn small_text(name: &'static str, text: impl Into<String>, colors: &ScreenColors) -> impl Bundle {
    (part_as(name, role::SMALL), Text::new(text), colors.font(SMALL), TextColor(colors.muted), breaks_words())
}

/// The node of a running text: never wider than one reads easily.
#[must_use]
pub fn reading_width() -> Node {
    Node { max_width: text_px(LINE_WIDTH), ..Node::default() }
}

/// A column of the body that takes `share` of the width and scrolls when its rows are more than it holds. It stands still at whole rows only.
pub fn list(commands: &mut Commands, parent: Entity, name: &'static str, share: f32) -> Entity {
    let node = Node {
        flex_direction: FlexDirection::Column,
        flex_grow: share,
        flex_basis: Val::Px(0.0),
        min_width: Val::Px(0.0),
        min_height: Val::Px(0.0),
        overflow: Overflow::scroll_y(),
        ..Node::default()
    };
    commands.spawn((part(name), node, ScrollArea, WholeLines::default(), ChildOf(parent))).id()
}

/// The heading over a group of rows.
pub fn group(commands: &mut Commands, parent: Entity, name: &'static str, text: impl Into<String>, colors: &ScreenColors) -> Entity {
    let node = Node { flex_shrink: 0.0, margin: UiRect { top: text_px(GAP[2]), bottom: text_px(GAP[0]), left: text_px(GAP[1]), ..UiRect::ZERO }, ..Node::default() };
    commands.spawn((small_text(name, text, colors), ChildOf(parent))).insert(node).id()
}

/// The entities of a [`row`].
#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// What has the focus and is pressed.
    pub button: Entity,
    /// The words at the left (the button's first child, as `relabel` wants it).
    pub label: Entity,
    /// The value at the right; empty is fine.
    pub value: Entity,
}

/// A line of a list: `text` at the left, which wraps, and one value at the right, which does not.
pub fn row(commands: &mut Commands, parent: Entity, name: &'static str, text: impl Into<String>, value: impl Into<String>, colors: &ScreenColors) -> Row {
    let node = Node {
        width: Val::Percent(100.0),
        min_height: text_px(ROW_HEIGHT),
        flex_shrink: 0.0,
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        padding: UiRect::axes(text_px(GAP[1] * 2.0), text_px(GAP[0])),
        ..Node::default()
    };
    let button = commands.spawn((part_as(name, role::ROW), node, Button, UiFocusable, ChildOf(parent))).id();
    let body = |text: String, node: Node| (Text::new(text), colors.font(1.0), TextColor(colors.text), node, Pickable::IGNORE);
    // All the room the value leaves, from nothing: at its own width a text that may break inside a word is squeezed to one letter a line.
    let words = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..Node::default() };
    let label = commands.spawn((body(text.into(), words), breaks_words(), ChildOf(button))).id();
    let end = Node { flex_shrink: 0.0, margin: UiRect::left(text_px(GAP[2])), ..Node::default() };
    let value = commands.spawn((part("sf-row-value"), body(value.into(), end), ChildOf(button))).id();
    Row { button, label, value }
}

/// The line of a screen's pages; goes into the head or stands first in a column.
pub fn tabs(commands: &mut Commands, parent: Entity, name: &'static str) -> Entity {
    let node = Node { min_width: Val::Px(0.0), max_width: Val::Percent(100.0), flex_wrap: FlexWrap::Wrap, column_gap: text_px(GAP[2]), ..Node::default() };
    commands.spawn((part(name), node, ChildOf(parent))).id()
}

/// One page's name. The open one gets the class `selected` ([`crate::widgets::classes`], with the role among the states).
pub fn tab(commands: &mut Commands, parent: Entity, name: &'static str, text: impl Into<String>, selected: bool, colors: &ScreenColors) -> Entity {
    let node = Node { flex_shrink: 0.0, min_height: text_px(ROW_HEIGHT), align_items: AlignItems::Center, padding: UiRect::axes(text_px(GAP[1]), text_px(GAP[0])), ..Node::default() };
    let words = (Text::new(text), colors.font(1.0), TextColor(colors.text), Pickable::IGNORE);
    let tab = commands.spawn((part(name), node, Button, UiFocusable, ChildOf(parent), children![words])).id();
    commands.entity(tab).insert(tab_class(name, selected));
    tab
}

/// The classes of a [`tab`].
#[must_use]
pub fn tab_class(name: &str, selected: bool) -> UiClass {
    crate::widgets::classes(name, &[(role::TAB, true), ("selected", selected)])
}

/// The box of a tooltip, hidden; the screen fills it and puts it where [`tip_place`] says. It takes no pointer.
pub fn tip(commands: &mut Commands, root: Entity, name: &'static str, colors: &ScreenColors) -> Entity {
    let node = Node {
        display: Display::None,
        position_type: PositionType::Absolute,
        flex_direction: FlexDirection::Column,
        max_width: text_px(TIP_WIDTH),
        padding: UiRect::all(text_px(GAP[1] * 2.0)),
        row_gap: text_px(GAP[1]),
        ..Node::default()
    };
    commands.spawn((part_as(name, role::TIP), node, BackgroundColor(colors.panel), ZIndex(20), Pickable::IGNORE, ChildOf(root))).id()
}

/// Where a tooltip of `size` stands for the thing at `of` on a screen of `screen`: right of it, its top at the thing's top; left of it when
/// there is no room; never over the thing while one side has room, never off the screen. All in the interface's pixels.
#[must_use]
pub fn tip_place(of: Rect, size: Vec2, screen: Vec2) -> Vec2 {
    let gap = GAP[1];
    let (right, left) = (of.max.x + gap, of.min.x - gap - size.x);
    let x = if right + size.x <= screen.x || left < 0.0 { right } else { left };
    Vec2::new(x, of.min.y).min(screen - size).max(Vec2::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tooltip_stands_beside_its_thing_and_on_the_screen() {
        let screen = Vec2::new(1000.0, 600.0);
        let size = Vec2::new(200.0, 300.0);
        let place = |x: f32, y: f32| tip_place(Rect::new(x, y, x + 80.0, y + 80.0), size, screen);
        assert_eq!(place(100.0, 50.0), Vec2::new(188.0, 50.0), "right of it");
        assert_eq!(place(900.0, 50.0), Vec2::new(692.0, 50.0), "left of it at the right edge");
        assert_eq!(place(100.0, 500.0), Vec2::new(188.0, 300.0), "up at the lower edge");
        assert_eq!(tip_place(Rect::new(50.0, 0.0, 950.0, 80.0), size, screen), Vec2::new(800.0, 0.0), "no side has room: on the screen");
    }
}
