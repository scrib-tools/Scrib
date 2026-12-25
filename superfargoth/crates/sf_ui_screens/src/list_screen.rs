//! A list and what is chosen in it, full screen and quiet (superfargoth/docs/specs/ui-style.md): groups of rows at the left, at the
//! right everything about the focused row, its picture, its name, what stops it, its numbers and parts. The app fills
//! [`ListScreenModel`] and rewrites it when what it shows changes; the screen knows no spell, no item and no rule.
//!
//! Up and down move over all rows, left and right from group to group, the mouse focuses the row under it. A click or confirm on a
//! row with a `key` sends [`ListRowChosen`]; the app answers by the model (`chosen`, `muted`). Back closes it like any stack screen.

use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::PointerOver;
use bevy_picking::pointer::{PointerId, PointerLocation};
use bevy_text::TextColor;
use bevy_ui::prelude::*;
use bevy_ui::widget::ImageNode;
use bevy_ui_widgets::Activate;
use sf_ui::ScreenId;
use sf_ui_bevy::{RichImages, ScreenStackRes, UiNavEvent, UiOwnsFocus, UiScreenRoot};
use sf_ui_inventory::{ItemInfo, PictureSubject, Verdict};

use crate::carry::change_words;
use crate::inventory::{ItemPicture, PictureRank};
use crate::kit::{self, FullScreen, GAP, Row};
use crate::scroll_mark::Section;
use crate::widgets::{ScreenColors, StatBar, breaks_as_measured, breaks_words, classes, label, part, part_as, role, set_label, show, spawn_bar, text_px};
use crate::{is_target, on_target, screen_of};

/// The side of a small picture: at the start of a row, of a line.
pub(crate) const SMALL_PICTURE: f32 = 32.0; // tunables: const (layout grid: a row less its padding)
/// The side of the large picture of the focused thing.
const LARGE_PICTURE: f32 = 192.0; // tunables: const (layout grid)
/// The height of a bar under a line.
const BAR: f32 = 4.0; // tunables: const (layout grid: the smallest gap)
/// The shares of the width: the list, what is chosen.
pub(crate) const SHARES: [f32; 2] = [2.0, 3.0]; // tunables: const (layout grid)

/// A picture of the content: an item's own, drawn from its model where there is one, or an image as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListPicture {
    /// The image's path in the VFS. Never drawn larger than a row.
    pub icon: Option<String>,
    /// The item, for the picture drawn from its model (`sf_item_pictures_bevy`): the only one that is shown large.
    pub item: Option<PictureSubject>,
}

impl ListPicture {
    /// The picture of an item.
    #[must_use]
    pub fn of(info: &ItemInfo) -> Self {
        Self { icon: info.icon.clone(), item: Some(PictureSubject::of(info)) }
    }

    /// An image that belongs to no item.
    #[must_use]
    pub fn image(path: impl Into<String>) -> Self {
        Self { icon: Some(path.into()), item: None }
    }

    /// Whether there is something to show at the size of a row.
    fn shows(&self) -> bool {
        self.icon.is_some() || self.large().is_some()
    }

    /// The item, when it has a model a large picture can be drawn from.
    fn large(&self) -> Option<&PictureSubject> {
        self.item.as_ref().filter(|i| i.model.is_some())
    }
}

/// A line about the focused row: what it is at the left, one value at the right, a bar under it, a side note under its name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetailLine {
    pub picture: Option<ListPicture>,
    pub name: String,
    pub value: String,
    pub about: String,
    /// 0 to 1: the bar.
    pub fraction: Option<f32>,
    /// After the value: how much it is over (or under) what one has, and whether that is a gain.
    pub change: Option<(f64, Verdict)>,
}

/// Lines that belong together, under a heading (empty: none).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetailBlock {
    pub title: String,
    pub lines: Vec<DetailLine>,
}

/// What stands at the right.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListDetail {
    /// A few small words over the name: what kind of thing it is.
    pub over: String,
    /// Why nothing would come of it, what came of the last try: a line each, directly under the name.
    pub notes: Vec<String>,
    pub blocks: Vec<DetailBlock>,
    /// A remark about the thing that is no news: small and quiet, under everything else.
    pub aside: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListRow {
    /// The app's id of the row, sent when it is chosen; empty: the row cannot be chosen.
    pub key: String,
    pub picture: Option<ListPicture>,
    pub name: String,
    pub value: String,
    /// The one in use: class `selected`.
    pub chosen: bool,
    /// Nothing would come of it now: quiet, class `muted`. It can still be chosen: the app says why not.
    pub muted: bool,
    /// What choosing this row does, for the line of keys, when it is not what the others do ([`ListScreenModel::act`]).
    pub act: String,
    pub detail: ListDetail,
}

/// Rows under a heading.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListGroup {
    pub title: String,
    /// What the rows' values are ("Cost"), over them.
    pub value_title: String,
    pub rows: Vec<ListRow>,
}

/// What the app shows; every string is the app's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListScreenModel {
    pub title: String,
    /// A line beside the title.
    pub about: String,
    pub groups: Vec<ListGroup>,
    /// Stands in the list's place when there is no row: `empty`, then `rest`.
    pub empty: String,
    pub rest: ListDetail,
    /// What choosing a row does, for the line of keys; empty: "Select".
    pub act: String,
}

impl ListScreenModel {
    /// Every row, over all groups.
    pub fn rows(&self) -> impl Iterator<Item = &ListRow> {
        self.groups.iter().flat_map(|g| &g.rows)
    }

    /// The place of each group's first row, of those that have one.
    fn starts(&self) -> Vec<usize> {
        let mut at = 0;
        let mut out = Vec::new();
        for group in self.groups.iter().filter(|g| !g.rows.is_empty()) {
            out.push(at);
            at += group.rows.len();
        }
        out
    }
}

/// A focusable row: its place over all groups.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListPart(pub usize);

/// A click or confirm on a row that has a key.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ListRowChosen {
    pub screen: ScreenId,
    pub key: String,
}

/// On a screen root: a list and what is chosen in it.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus)]
pub struct ListScreen {
    pub model: ListScreenModel,
    focus: usize,
    /// Where the mouse stood when a key or the pad last moved the focus: rows that scroll under it there don't take it.
    still: Option<Vec2>,
}

impl ListScreen {
    #[must_use]
    pub fn new(model: ListScreenModel) -> Self {
        Self { model, ..Self::default() }
    }

    /// The focused row's place over all groups.
    #[must_use]
    pub fn focus(&self) -> usize {
        self.focus
    }

    /// The focused row; `None` in an empty list.
    #[must_use]
    pub fn focused(&self) -> Option<&ListRow> {
        self.model.rows().nth(self.focus)
    }

    /// Focuses the row at this place, the last one when there are fewer.
    pub fn focus_at(&mut self, row: usize) {
        self.focus = row.min(self.model.rows().count().saturating_sub(1));
    }

    /// Focuses the row with this key, if there is one, and says whether there is.
    pub fn focus_key(&mut self, key: &str) -> bool {
        let at = self.model.rows().position(|r| r.key == key).filter(|_| !key.is_empty());
        self.focus = at.unwrap_or(self.focus);
        at.is_some()
    }

    /// One step: a row, or to the start of a group.
    pub fn navigate(&mut self, direction: CompassOctant) {
        let starts = self.model.starts();
        let to = match direction {
            CompassOctant::North => self.focus.saturating_sub(1),
            CompassOctant::South => self.focus + 1,
            CompassOctant::East => starts.into_iter().find(|s| *s > self.focus).unwrap_or(self.focus),
            CompassOctant::West => starts.into_iter().rev().find(|s| *s < self.focus).unwrap_or(0),
            _ => return,
        };
        self.focus_at(to);
    }
}

struct RowParts {
    row: Row,
    picture: Option<Entity>,
}

/// The screen's parts.
#[derive(Component)]
pub struct ListScreenParts {
    screen: FullScreen,
    about: Entity,
    list: Entity,
    detail: Entity,
    rows: Vec<RowParts>,
    seen: Option<ListScreenModel>,
    seen_focus: Option<usize>,
}

impl ListScreenParts {
    /// The entity of the row at this place.
    #[must_use]
    pub fn row(&self, at: usize) -> Option<Entity> {
        self.rows.get(at).map(|r| r.row.button)
    }

    /// The column at the right.
    #[must_use]
    pub fn detail(&self) -> Entity {
        self.detail
    }
}

pub(crate) fn spawn_list_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<ListScreen>>) {
    for root in &roots {
        let c = &mut commands;
        let screen = kit::full_screen(c, root, "sf-list", "", &colors);
        let about = c.spawn((kit::small_text("sf-list-about", "", &colors), ChildOf(screen.head))).insert(kit::reading_width()).id();
        let list = kit::list(c, screen.body, "sf-list-rows", SHARES[0]);
        let detail = kit::list(c, screen.body, "sf-list-detail", SHARES[1]);
        c.entity(root).insert(ListScreenParts { screen, about, list, detail, rows: Vec::new(), seen: None, seen_focus: None });
    }
}

/// Puts pictures on nodes.
pub(crate) struct Painter<'a> {
    pub images: Option<&'a mut RichImages>,
    pub server: Option<&'a AssetServer>,
}

impl Painter<'_> {
    fn image(&mut self, icon: Option<&String>) -> Option<bevy_asset::Handle<bevy_image::Image>> {
        self.images.as_deref_mut()?.resolve(icon?, self.server)
    }

    /// A small picture under `parent`.
    pub(crate) fn small(&mut self, c: &mut Commands, parent: Entity, name: &'static str, picture: &ListPicture) -> Entity {
        let side = text_px(SMALL_PICTURE);
        let node = Node { width: side, height: side, flex_shrink: 0.0, margin: UiRect::right(text_px(GAP[1])), ..Node::default() };
        let entity = c.spawn((part(name), node, Pickable::IGNORE, ChildOf(parent))).id();
        self.write(c, entity, picture);
        entity
    }

    /// Another picture on a node of [`Painter::small`].
    pub(crate) fn write(&mut self, c: &mut Commands, node: Entity, picture: &ListPicture) {
        let icon = self.image(picture.icon.as_ref());
        c.entity(node).insert(icon.clone().map_or_else(ImageNode::default, ImageNode::new));
        c.entity(node).insert(ItemPicture { item: picture.item.clone(), icon, rank: PictureRank::Cell });
    }

    /// The large picture of an item, on its plate. The icon is not enlarged in its place: until the picture is drawn the plate is empty.
    pub(crate) fn large(c: &mut Commands, parent: Entity, name: &'static str, picture: &ListPicture) {
        let Some(item) = picture.large() else { return };
        let side = text_px(LARGE_PICTURE);
        let node = Node { width: side, height: side, flex_shrink: 0.0, ..Node::default() };
        let shown = ItemPicture { item: Some(item.clone()), icon: None, rank: PictureRank::Focused };
        c.spawn((part_as(name, role::CELL), node, ImageNode::default(), shown, Pickable::IGNORE, ChildOf(parent)));
    }
}

/// A [`kit::row`] whose picture, if any, stands before its words.
pub(crate) fn picture_row(
    c: &mut Commands,
    parent: Entity,
    name: &'static str,
    picture: Option<&ListPicture>,
    painter: &mut Painter,
    colors: &ScreenColors,
) -> (Row, Option<Entity>) {
    let row = kit::row(c, parent, name, "", "", colors);
    let picture = picture.map(|picture| {
        // Out of the line, so the words stay the row's first child, which `relabel` writes.
        let entity = painter.small(c, row.button, "sf-list-picture", picture);
        let side = text_px(SMALL_PICTURE);
        c.entity(entity).insert(Node { position_type: PositionType::Absolute, left: text_px(GAP[1]), top: text_px(GAP[0]), width: side, height: side, ..Node::default() });
        entity
    });
    // The words take all the room there is: at their own width, a name written after the row was made broke letter by letter.
    let margin = UiRect::left(if picture.is_some() { text_px(SMALL_PICTURE) } else { Val::ZERO });
    let node = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), margin, ..Node::default() };
    c.entity(row.label).insert((node, breaks_as_measured()));
    (row, picture)
}

/// The heading over a group, with what its rows' values are at the right.
fn group_head(c: &mut Commands, parent: Entity, group: &ListGroup, colors: &ScreenColors) {
    let node = Node {
        flex_shrink: 0.0,
        justify_content: JustifyContent::SpaceBetween,
        column_gap: text_px(GAP[2]),
        margin: UiRect { top: text_px(GAP[2]), bottom: text_px(GAP[0]), ..UiRect::ZERO },
        padding: UiRect::axes(text_px(GAP[1] * 2.0), Val::Px(0.0)),
        ..Node::default()
    };
    let line = c.spawn((part("sf-list-group"), node, ChildOf(parent))).id();
    for words in [&group.title, &group.value_title] {
        c.spawn((kit::small_text("sf-list-heading", words.clone(), colors), ChildOf(line)));
    }
}

/// Which rows there are and which have a picture: a change builds them anew.
fn shape(model: &ListScreenModel) -> Vec<(&str, &str, Vec<bool>)> {
    model.groups.iter().map(|g| (g.title.as_str(), g.value_title.as_str(), g.rows.iter().map(|r| r.picture.is_some()).collect())).collect()
}

fn build_rows(c: &mut Commands, list: Entity, model: &ListScreenModel, painter: &mut Painter, colors: &ScreenColors) -> Vec<RowParts> {
    c.entity(list).despawn_children();
    let mut rows = Vec::new();
    for group in model.groups.iter().filter(|g| !g.rows.is_empty()) {
        if !(group.title.is_empty() && group.value_title.is_empty()) {
            group_head(c, list, group, colors);
        }
        for view in &group.rows {
            let (row, picture) = picture_row(c, list, "sf-list-row", view.picture.as_ref(), painter, colors);
            c.entity(row.button).insert(ListPart(rows.len()));
            rows.push(RowParts { row, picture });
        }
    }
    rows
}

/// Everything about one thing under `parent`, anew: its name (may be empty), its picture, its notes, its blocks.
pub(crate) fn write_detail(
    c: &mut Commands,
    parent: Entity,
    (name, picture): (&str, Option<&ListPicture>),
    detail: &ListDetail,
    painter: &mut Painter,
    colors: &ScreenColors,
) {
    c.entity(parent).despawn_children();
    let gap = |i: usize| text_px(GAP[i]);
    let head = c.spawn((part("sf-list-head"), Node { flex_shrink: 0.0, flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::SpaceBetween, column_gap: gap(2), row_gap: gap(1), ..Node::default() }, ChildOf(parent))).id();
    // In a column too narrow for both the picture stands under the words.
    let words = Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: text_px(LARGE_PICTURE), min_width: Val::Px(0.0), row_gap: gap(1), ..Node::default() };
    let words = c.spawn((part("sf-list-words"), words, ChildOf(head))).id();
    if !detail.over.is_empty() {
        c.spawn((kit::small_text("sf-list-over", detail.over.clone(), colors), ChildOf(words)));
    }
    if !name.is_empty() {
        c.spawn((kit::title_text("sf-list-name", name, colors), ChildOf(words)));
    }
    for note in &detail.notes {
        c.spawn((label("sf-list-note", note.clone(), colors), breaks_words(), ChildOf(words))).insert(kit::reading_width());
    }
    if let Some(picture) = picture {
        Painter::large(c, head, "sf-list-large", picture);
    }
    for block in &detail.blocks {
        let node = Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, margin: UiRect::top(gap(2)), row_gap: gap(1), max_width: kit::reading_width().max_width, ..Node::default() };
        let holder = c.spawn((part("sf-list-block"), Section, node, ChildOf(parent))).id();
        if !block.title.is_empty() {
            c.spawn((kit::small_text("sf-list-heading", block.title.clone(), colors), ChildOf(holder)));
        }
        for line in &block.lines {
            write_line(c, holder, line, painter, colors);
        }
    }
    if !detail.aside.is_empty() {
        let node = Node { flex_shrink: 0.0, margin: UiRect::top(gap(2)), ..kit::reading_width() };
        c.spawn((kit::small_text("sf-list-aside", detail.aside.clone(), colors), ChildOf(parent))).insert(node);
    }
}

fn write_line(c: &mut Commands, holder: Entity, line: &DetailLine, painter: &mut Painter, colors: &ScreenColors) {
    let whole = c.spawn((part("sf-list-line"), Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, row_gap: text_px(GAP[0]), ..Node::default() }, ChildOf(holder))).id();
    let top = c.spawn((part("sf-list-line-top"), Node { flex_shrink: 0.0, ..Node::default() }, ChildOf(whole))).id();
    if let Some(picture) = line.picture.as_ref().filter(|p| p.shows()) {
        painter.small(c, top, "sf-list-picture", picture);
    }
    let words = Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..Node::default() };
    let words = c.spawn((part("sf-list-words"), words, ChildOf(top))).id();
    c.spawn((label("sf-list-fact", line.name.clone(), colors), breaks_words(), ChildOf(words)));
    if !line.about.is_empty() {
        c.spawn((kit::small_text("sf-list-side", line.about.clone(), colors), ChildOf(words)));
    }
    if !line.value.is_empty() {
        c.spawn((label("sf-list-value", line.value.clone(), colors), ChildOf(top))).insert(Node { flex_shrink: 0.0, margin: UiRect::left(text_px(GAP[2])), ..Node::default() });
    }
    if line.change.is_some() {
        let (word, class, color) = change_words(line.change, colors);
        let node = Node { flex_shrink: 0.0, margin: UiRect::left(text_px(GAP[1])), ..Node::default() };
        c.spawn((label("sf-list-change", word, colors), ChildOf(top)))
            .insert((node, TextColor(color), classes("sf-list-change", &[(class, !class.is_empty())])));
    }
    if let Some(current) = line.fraction {
        let bar = spawn_bar(c, whole, "sf-list-bar", StatBar { current, max: 1.0, kind: String::new() }, colors);
        c.entity(bar).insert(Node { width: Val::Percent(100.0), height: text_px(BAR), flex_shrink: 0.0, ..Node::default() });
    }
}

/// Model and focus → rows, what is chosen, and focus. Writes only what changed.
pub(crate) fn sync_list_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    (mut images, server): (Option<ResMut<RichImages>>, Option<Res<AssetServer>>),
    mut screens: Query<(&UiScreenRoot, &mut ListScreen, &mut ListScreenParts)>,
    mut nodes: Query<&mut Node>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let at = screen.focus.min(screen.model.rows().count().saturating_sub(1));
        if at != screen.focus {
            screen.focus = at;
        }
        let new = parts.seen.as_ref() != Some(&screen.model);
        if new || parts.seen_focus != Some(at) {
            let mut painter = Painter { images: images.as_deref_mut(), server: server.as_deref() };
            let row = screen.model.rows().nth(at);
            let was = parts.seen.as_ref().and_then(|s| s.rows().nth(parts.seen_focus?));
            if row != was || row.is_none() || parts.seen.is_none() {
                if let Some(row) = row {
                    write_detail(&mut commands, parts.detail, (&row.name, row.picture.as_ref()), &row.detail, &mut painter, &colors);
                } else {
                    let mut rest = screen.model.rest.clone();
                    rest.notes.insert(0, screen.model.empty.clone());
                    write_detail(&mut commands, parts.detail, ("", None), &rest, &mut painter, &colors);
                }
                if let Ok(mut node) = nodes.get_mut(parts.list) {
                    show(&mut node, row.is_some());
                }
            }
            parts.seen_focus = Some(at);
        }
        if new {
            let model = screen.model.clone();
            let mut painter = Painter { images: images.as_deref_mut(), server: server.as_deref() };
            let rebuilt = parts.seen.as_ref().is_none_or(|s| shape(s) != shape(&model));
            if rebuilt {
                parts.rows = build_rows(&mut commands, parts.list, &model, &mut painter, &colors);
            }
            set_label(&mut commands, parts.screen.title, model.title.clone(), colors.text);
            set_label(&mut commands, parts.about, model.about.clone(), colors.muted);
            for (at, (view, drawn)) in model.rows().zip(&parts.rows).enumerate() {
                let before = parts.seen.as_ref().filter(|_| !rebuilt).and_then(|s| s.rows().nth(at));
                if before == Some(view) {
                    continue;
                }
                let color = if view.muted { colors.unavailable } else { colors.text };
                commands.entity(drawn.row.button).insert(classes("sf-list-row", &[(role::ROW, true), ("selected", view.chosen), ("muted", view.muted)]));
                set_label(&mut commands, drawn.row.label, view.name.clone(), color);
                set_label(&mut commands, drawn.row.value, view.value.clone(), colors.muted);
                if let (Some(node), Some(picture)) = (drawn.picture, &view.picture)
                    && before.is_some_and(|b| b.picture.as_ref() != Some(picture))
                {
                    painter.write(&mut commands, node, picture);
                }
            }
            parts.seen = Some(model);
        }
        if is_target(&stack, root) && focus.get() != parts.row(at) {
            match parts.row(at) {
                Some(target) => focus.set(target, FocusCause::Navigated),
                None => focus.clear(),
            }
        }
    }
}

pub(crate) fn list_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut screens: Query<(&UiScreenRoot, &mut ListScreen)>,
    pointers: Query<(&PointerId, &PointerLocation)>,
) {
    for nav in navs.read() {
        for (_, mut screen) in screens.iter_mut().filter(|(root, _)| nav.screen == root.0) {
            screen.navigate(nav.direction);
            screen.still = pointers.iter().find(|(id, _)| id.is_mouse()).and_then(|(_, at)| at.location()).map(|l| l.position);
        }
    }
}

/// A click or confirm on a row focuses it, and chooses it when it has a key.
pub(crate) fn on_list_part(
    activate: On<Activate>,
    kinds: Query<&ListPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut ListScreen>,
    stack: Res<ScreenStackRes>,
    mut chosen: MessageWriter<ListRowChosen>,
) {
    let Ok(at) = kinds.get(activate.entity).copied() else { return };
    if on_target(activate.entity, &parents, &roots, &stack)
        && let Some(root) = screen_of(activate.entity, &parents, |e| screens.contains(e))
        && let (Ok(mut screen), Ok(id)) = (screens.get_mut(root), roots.get(root))
    {
        screen.focus_at(at.0);
        if let Some(key) = screen.focused().map(|r| &r.key).filter(|k| !k.is_empty()) {
            chosen.write(ListRowChosen { screen: id.0.clone(), key: key.clone() });
        }
    }
}

/// The mouse focuses the row it comes over (not a row that scrolls under a mouse at rest).
pub(crate) fn on_list_row_over(
    over: On<PointerOver>,
    kinds: Query<&ListPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut ListScreen>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(at) = kinds.get(over.entity).copied() else { return };
    if on_target(over.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(over.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
        && screen.focus != at.0
        && screen.still != Some(over.pointer.position)
    {
        screen.focus_at(at.0);
        screen.still = None;
    }
}
