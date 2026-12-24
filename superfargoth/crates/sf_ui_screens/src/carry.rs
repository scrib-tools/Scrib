//! The Carry view (inventory.md "Two views"): the whole screen for going through the bag. The category icons and the sort
//! control on top, the grid on the left (a cell is an icon, a count and at most one marker, never a name), the focused
//! item on the right (picture, name, one number with its difference, one line). The load and the money stand in the head
//! (`slide.rs`), the verbs ([`verbs`]) in the line of keys (`legend.rs`).
//!
//! The focused item ([`Detail`]) is the Wear view's and the container's too (`wear.rs`, `container.rs`).
//!
//! The grid, the focus and the input are the inventory screen's (`inventory.rs`); this module spawns the layout
//! ([`spawn`]) and fills what is not the grid ([`sync_carry`]). Edges, gaps and text sizes are the kit's (`kit.rs`), the cells
//! a share of the screen's height; colours and fonts are fallbacks a theme sheet overrides (`.sf-carry-*`).

use bevy_asset::AssetServer;
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_picking::Pickable;
use bevy_text::{FontSize, TextColor, TextFont};
use bevy_ui::prelude::*;
use bevy_ui_widgets::ScrollArea;
use sf_rpg::{Holder, RecordId, StackId};
use sf_ui_bevy::{GamepadFamily, InputMode, RichImages, UiAction, UiKeymap, UiLocalizer};
use sf_ui_inventory::{Comparison, InventoryData, InventoryView, ItemRow, SideVerb, Verb, Verdict};

use crate::inventory::{GridPane, InventoryButton, InventoryLayout, InventoryParts, InventoryScreen, ItemPicture, PictureRank, set_picture};
use crate::keyed::KeyedChildren;
use crate::kit::{self, EDGE, GAP};
use crate::labels::ScreenLabels;
use crate::widgets::{ScreenColors, breaks_words, classes, part, part_as, role, show, spawn_button, text_px};

/// The least side of a category's tab, px at the text size 100 %, as the kit's.
// tunables: const (layout grid)
const TAB: f32 = 40.0;
/// The grid's share of the width, percent.
// tunables: const (layout proportion of the shipped screen; a theme sheet may override it)
const GRID_WIDTH: f32 = 61.0;

/// An item's headline number, px at the text size 100 %, twice the title (ui-style.md has no size for it yet).
// tunables: const (fallback look; a theme sheet sets the sizes)
const NUMBER: f32 = 72.0;
/// Room for a name of two lines, and for the number, px as above. A line is 1.2 times its size (Bevy's default line height).
// tunables: const (as above)
const NAME_ROOM: f32 = 88.0;
/// Room for what is said under the number, a line and two of facts, px as above: the picture is as small for an item of few words.
// tunables: const (as above)
const WORDS_ROOM: f32 = 80.0;
/// The picture's height in the Carry view and the container screen, percent of the screen's.
// tunables: const (as above)
pub(crate) const PICTURE: f32 = 26.0;

/// The parts of the Carry view beside the grid.
#[derive(Debug)]
pub(crate) struct CarryParts {
    tab_name: Entity,
    sort: Entity,
    sort_name: Entity,
    /// The chip of a cut to one slot, and its word.
    fit: (Entity, Entity),
    fit_seen: Option<String>,
    detail: Detail,
    /// The keys of the category before and after, at the ends of the band: plate and glyph.
    tab_keys: [(Entity, Entity); 2],
    tab_keys_seen: [String; 2],
    tabs_seen: Option<(u64, usize, usize)>,
    sort_seen: Option<String>,
}

/// What the focused item's panel was filled from: whose stack (an id belongs to one holder), its row version, the
/// comparison, and the words: why it was refused, and what stands there without an item.
type DetailKey = (Option<(Holder, StackId, u64)>, Option<Comparison>, Option<String>, String);

/// What the focused item's panel shows, borrowed from whichever screen has it.
#[derive(Clone, Copy)]
pub(crate) struct Shown<'a> {
    pub(crate) view: &'a InventoryView,
    pub(crate) data: &'a InventoryData,
    pub(crate) focus: Option<StackId>,
    pub(crate) compare: Option<&'a Comparison>,
    /// Why the host refused the focused stack.
    pub(crate) refused: Option<&'a str>,
    /// The words in place of a name when nothing is focused.
    pub(crate) nothing: &'a str,
}

impl<'a> Shown<'a> {
    /// The inventory screen's focused item, in either view.
    pub(crate) fn of(screen: &'a InventoryScreen, labels: &'a ScreenLabels) -> Self {
        let focus = screen.focused();
        Self {
            view: &screen.view,
            data: &screen.data,
            focus,
            compare: screen.compare.as_ref(),
            refused: screen.refused.as_ref().filter(|(s, _)| Some(*s) == focus).map(|(_, why)| why.as_str()),
            nothing: if screen.layout == InventoryLayout::Wear { &labels.wear_nothing } else { &labels.inventory_empty },
        }
    }
}

/// The focused item.
#[derive(Debug)]
pub(crate) struct Detail {
    pub(crate) root: Entity,
    pub(crate) picture: Entity,
    pub(crate) name: Entity,
    pub(crate) number: Entity,
    arrow: Entity,
    pub(crate) delta: Entity,
    pub(crate) line: Entity,
    /// The facts line under the item's text: weight, value, the stats whose row shows them, the owner.
    pub(crate) facts: Entity,
    seen: Option<DetailKey>,
    /// What the picture node shows.
    shown: Option<ItemPicture>,
}

/// One verb of the line of keys: the glyph on its plate and the word.
#[derive(Debug)]
pub(crate) struct Hint {
    pub(crate) root: Entity,
    pub(crate) glyph: Entity,
    pub(crate) word: Entity,
}

/// What the Carry view shows, as entities (tests, a game's own decoration).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarryView {
    pub tab_name: Entity,
    pub sort: Entity,
    pub picture: Entity,
    pub name: Entity,
    pub number: Entity,
    pub arrow: Entity,
    pub delta: Entity,
    pub line: Entity,
    /// The facts line's text.
    pub facts: Entity,
    /// The glyphs of the previous and next category keys.
    pub tab_keys: [Entity; 2],
}

impl CarryParts {
    pub(crate) fn view(&self) -> CarryView {
        let d = &self.detail;
        CarryView {
            tab_name: self.tab_name,
            sort: self.sort,
            picture: d.picture,
            name: d.name,
            number: d.number,
            arrow: d.arrow,
            delta: d.delta,
            line: d.line,
            facts: d.facts,
            tab_keys: self.tab_keys.map(|k| k.1),
        }
    }
}

/// A text of `share` times the body size (`kit.rs`: `TITLE`, 1, `SMALL`), empty yet.
pub(crate) fn text(commands: &mut Commands, parent: Entity, name: &'static str, share: f32, color: Color, colors: &ScreenColors) -> Entity {
    commands.spawn((part(name), Text::new(""), colors.font(share), TextColor(color), Pickable::IGNORE, ChildOf(parent))).id()
}

pub(crate) fn row(commands: &mut Commands, parent: Entity, name: &'static str, node: Node) -> Entity {
    commands.spawn((part(name), Node { align_items: AlignItems::Center, ..node }, ChildOf(parent))).id()
}

/// What [`spawn`] hands back to the inventory screen.
pub(crate) struct Spawned {
    /// The page: what slides on a change of view.
    pub wrapper: Entity,
    pub tabs: KeyedChildren<usize>,
    pub grid: GridPane,
    pub parts: CarryParts,
}

/// Builds the view under `root`.
pub(crate) fn spawn(commands: &mut Commands, root: Entity, colors: &ScreenColors) -> Spawned {
    let wrapper = commands
        .spawn((
            // Its ground comes and goes with the page; the screen's dim stays still behind both.
            part_as("sf-carry", role::SCREEN),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: crate::slide::page_edges(Val::Vw(EDGE[0])),
                row_gap: text_px(GAP[2]),
                ..Node::default()
            },
            BackgroundColor(Color::NONE),
            ChildOf(root),
        ))
        .id();
    let root = wrapper;
    crate::slide::spawn_head_room(commands, root);

    let top = row(
        commands,
        root,
        "sf-carry-top",
        Node { width: Val::Percent(GRID_WIDTH), flex_wrap: FlexWrap::Wrap, column_gap: text_px(GAP[2]), row_gap: text_px(GAP[0]), flex_shrink: 0.0, ..Node::default() },
    );
    let before = spawn_key(commands, top, colors);
    let tabs = row(commands, top, "sf-carry-tabs", Node { column_gap: text_px(GAP[1]), ..Node::default() });
    let after = spawn_key(commands, top, colors);
    let tab_name = text(commands, top, "sf-carry-tab-name", 1.0, colors.text, colors);
    let (sort, sort_name) = spawn_button(commands, Some(top), "sf-carry-sort", "", colors);
    commands.entity(sort).insert((
        Node { margin: UiRect::left(Val::Auto), flex_shrink: 0.0, ..Node::default() },
        InventoryButton::Sort,
    ));
    commands.entity(sort_name).insert((part("sf-carry-sort-name"), colors.font(1.0)));
    // The cut of the list to one slot ("see all" of the Character view): shown only while there is one; a click takes it off.
    let (chip, chip_name) = spawn_button(commands, Some(top), "sf-carry-fit", "", colors);
    commands.entity(chip).insert((
        Node { display: Display::None, flex_shrink: 0.0, ..Node::default() },
        InventoryButton::ClearFit,
    ));
    commands.entity(chip_name).insert((part("sf-carry-fit-name"), colors.font(1.0)));

    let body = commands
        .spawn((
            part("sf-carry-body"),
            // The grid scrolls inside it; the view never grows past the screen.
            Node { flex_grow: 1.0, min_height: Val::Px(0.0), column_gap: text_px(GAP[3]), ..Node::default() },
            ChildOf(root),
        ))
        .id();
    let left = commands
        .spawn((
            part("sf-carry-left"),
            Node { width: Val::Percent(GRID_WIDTH), flex_shrink: 0.0, column_gap: text_px(GAP[1]), ..Node::default() },
            ChildOf(body),
        ))
        .id();
    let grid = GridPane::spawn_quiet(commands, left, colors);
    let detail = spawn_detail(commands, body, colors, PICTURE);

    Spawned {
        wrapper,
        tabs: KeyedChildren::new(tabs),
        grid,
        parts: CarryParts {
            tab_name,
            sort,
            sort_name,
            fit: (chip, chip_name),
            fit_seen: None,
            detail,
            tab_keys: [before, after],
            tab_keys_seen: Default::default(),
            tabs_seen: None,
            sort_seen: None,
        },
    }
}

/// Writes the glyphs and words into `hints` and hides the ones left over, on a change (`seen`: what they show).
pub(crate) fn write_hints(
    commands: &mut Commands,
    nodes: &mut Query<&mut Node>,
    hints: &[Hint],
    seen: &mut Vec<(String, String)>,
    words: Vec<(String, String)>,
) {
    // Their nodes are there from the frame after the spawn.
    if *seen == words || !hints.iter().all(|h| nodes.contains(h.root)) {
        return;
    }
    for (i, hint) in hints.iter().enumerate() {
        if let Ok(mut node) = nodes.get_mut(hint.root) {
            show(&mut node, i < words.len());
        }
        if let Some((glyph, word)) = words.get(i) {
            commands.entity(hint.glyph).insert(Text::new(glyph.clone()));
            commands.entity(hint.word).insert(Text::new(word.clone()));
        }
    }
    *seen = words;
}

/// The glyph of an action's key on the device in use.
pub(crate) fn glyphs(
    keymap: Option<&UiKeymap>,
    mode: Option<&InputMode>,
    family: Option<&GamepadFamily>,
) -> impl Fn(UiAction) -> String {
    let device = mode.map(|m| m.0).unwrap_or_default();
    let family = family.map(|f| f.0).unwrap_or_default();
    move |action| keymap.and_then(|k| k.glyph(action, device, family)).map(|g| g.label).unwrap_or_default()
}

/// The focused item's panel; the picture's box is `picture` percent of the screen's height, less where the words need the room.
pub(crate) fn spawn_detail(commands: &mut Commands, body: Entity, colors: &ScreenColors, picture_height: f32) -> Detail {
    let root = commands
        .spawn((
            part("sf-carry-detail"),
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_width: Val::Px(0.0),
                row_gap: text_px(GAP[1]),
                // What does not fit scrolls, as every column of a full screen does; it never runs over the line of keys.
                min_height: Val::Px(0.0),
                overflow: Overflow::scroll_y(),
                ..Node::default()
            },
            ScrollArea,
            ChildOf(body),
        ))
        .id();
    let stage = commands
        .spawn((
            part("sf-carry-stage"),
            Node {
                // A small window with large text has no room for all of it: the picture gives way, never the words.
                height: Val::Vh(picture_height),
                min_height: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..Node::default()
            },
            ChildOf(root),
        ))
        .id();
    let picture = commands
        .spawn((
            part("sf-carry-picture"),
            Node { height: Val::Percent(100.0), aspect_ratio: Some(1.0), display: Display::None, ..Node::default() },
            ImageNode::default(),
            Pickable::IGNORE,
            ChildOf(stage),
        ))
        .id();
    // Room for a name of two lines and for the number of an item that has none, so that what stands below keeps its place from item to
    // item. A box around the text: a least height on the text itself cuts larger text.
    let boxed = |height| Node { min_height: text_px(height), flex_direction: FlexDirection::Column, row_gap: text_px(GAP[1]), flex_shrink: 0.0, ..Node::default() };
    let name_room = commands.spawn((part("sf-carry-name-room"), boxed(NAME_ROOM), ChildOf(root))).id();
    let name = text(commands, name_room, "sf-carry-name", kit::TITLE, colors.text, colors);
    let numbers = Node { min_height: text_px(NAME_ROOM), flex_shrink: 0.0, column_gap: text_px(GAP[1]), ..Node::default() };
    let numbers = row(commands, root, "sf-carry-numbers", numbers);
    let number = text(commands, numbers, "sf-carry-number", 1.0, colors.text, colors);
    commands.entity(number).insert(TextFont { font_size: FontSize::Px(NUMBER), ..TextFont::default() });
    // Its picture (a triangle up or down) is the theme's; without one the delta's sign says the direction.
    let arrow = commands
        .spawn((
            part("sf-carry-arrow"),
            Node { width: text_px(GAP[2]), height: text_px(GAP[2]), display: Display::None, ..Node::default() },
            ImageNode::default(),
            Pickable::IGNORE,
            ChildOf(numbers),
        ))
        .id();
    let delta = text(commands, numbers, "sf-carry-delta", kit::TITLE, colors.text, colors);
    let words = commands.spawn((part("sf-carry-words-room"), boxed(WORDS_ROOM), ChildOf(root))).id();
    let line = text(commands, words, "sf-carry-line", 1.0, colors.text, colors);
    let facts = text(commands, words, "sf-carry-facts", 1.0, colors.text, colors);
    for text in [name, number, delta, line, facts] {
        commands.entity(text).insert((Node { flex_shrink: 0.0, ..Node::default() }, breaks_words()));
    }
    Detail { root, picture, name, number, arrow, delta, line, facts, seen: None, shown: None }
}

/// A key or button on its plate: the plate and the glyph's text.
pub(crate) fn spawn_key(commands: &mut Commands, parent: Entity, colors: &ScreenColors) -> (Entity, Entity) {
    let plate = commands
        .spawn((
            part("sf-carry-key"),
            Node { padding: UiRect::horizontal(text_px(GAP[1])), flex_shrink: 0.0, ..Node::default() },
            BackgroundColor(colors.text),
            Pickable::IGNORE,
            ChildOf(parent),
        ))
        .id();
    (plate, text(commands, plate, "sf-carry-glyph", kit::SMALL, colors.ink, colors))
}

pub(crate) fn spawn_hint(commands: &mut Commands, line: Entity, colors: &ScreenColors) -> Hint {
    let root = row(
        commands,
        line,
        "sf-carry-hint",
        Node { column_gap: text_px(GAP[1]), display: Display::None, ..Node::default() },
    );
    let (_, glyph) = spawn_key(commands, root, colors);
    let word = text(commands, root, "sf-carry-verb", kit::SMALL, colors.text, colors);
    Hint { root, glyph, word }
}

/// A Fluent key's text, or the key itself (already a word).
pub(crate) fn words(localizer: Option<&UiLocalizer>, key: &str) -> String {
    match localizer {
        Some(l) if l.0.has(key) => l.0.format(key, None).into_owned(),
        _ => key.to_owned(),
    }
}

/// A number without a useless fraction.
pub(crate) fn number(value: f64) -> String {
    if (value - value.round()).abs() < 0.05 { format!("{value:.0}") } else { format!("{value:.1}") }
}

/// The stat whose value is `stack`'s one number, by its category.
pub(crate) fn headline_stat<'a>(shown: &Shown<'a>, stack: StackId) -> Option<&'a RecordId> {
    shown.data.category(&shown.view.row(stack)?.info.category)?.headline.as_ref()
}

/// A difference in words, with its sign, and the class and colour that say whether it is a gain.
pub(crate) fn change_words(change: Option<(f64, Verdict)>, colors: &ScreenColors) -> (String, &'static str, Color) {
    let word = match change {
        None => String::new(),
        Some((_, Verdict::Same)) => "=".to_owned(),
        Some((d, _)) => format!("{}{}", if d > 0.0 { "+" } else { "-" }, number(d.abs())),
    };
    match change {
        Some((_, Verdict::Better)) => (word, "better", colors.better),
        Some((_, Verdict::Worse)) => (word, "worse", colors.worse),
        _ => (word, "", colors.text),
    }
}

/// The focused item's one number, and its difference to what it would displace (`None`: nothing to compare, or worn).
pub(crate) fn headline(shown: &Shown, stack: StackId) -> Option<(f64, Option<(f64, Verdict)>)> {
    let row = shown.view.row(stack)?;
    let stat = headline_stat(shown, stack)?;
    let value = row.info.stat(stat.as_str())?;
    let delta = shown
        .compare
        .filter(|c| c.candidate == stack && !c.worn)
        .and_then(|c| c.stats.iter().find(|d| d.stat == *stat))
        .map(|d| (d.delta, d.verdict));
    Some((value, delta))
}

/// The facts line of `stack` (inventory.md "Carry"): its [`facts`] in small type under its text; no key opens it.
pub(crate) fn facts_line(shown: &Shown, stack: StackId, labels: &ScreenLabels, words_for: &dyn Fn(&str) -> String) -> String {
    let words: Vec<String> = facts(shown, stack, labels, words_for).into_iter().map(|(_, name, value)| format!("{name} {value}")).collect();
    words.join("   ")
}

/// The facts of `stack`, a name and a value each: the `inv.stat` rows whose `facts` show at the item's value (record order,
/// with their stat), then its weight, value and owner.
pub(crate) fn facts<'a>(shown: &Shown<'a>, stack: StackId, labels: &ScreenLabels, words_for: &dyn Fn(&str) -> String) -> Vec<(Option<&'a RecordId>, String, String)> {
    let Some(row) = shown.view.row(stack) else { return Vec::new() };
    let info = &row.info;
    let mut out: Vec<_> = shown
        .data
        .stats
        .iter()
        .filter_map(|def| info.stat(def.id.as_str()).filter(|v| def.facts.shows(*v)).map(|v| (Some(&def.id), words_for(&def.label), number(v))))
        .collect();
    out.push((None, labels.weight.clone(), number(f64::from(info.weight))));
    out.push((None, labels.value.clone(), info.value.to_string()));
    if let Some(owner) = &info.owner {
        out.push((None, labels.owner.clone(), owner.clone()));
    }
    out
}

/// What the keys do now in both views (checked against [`crate::inventory::inventory_input`]): the focused item's verbs, then sort and
/// back.
pub(crate) fn verbs(screen: &InventoryScreen, labels: &ScreenLabels, localizer: Option<&UiLocalizer>) -> Vec<(UiAction, String)> {
    let mut out = Vec::new();
    let wear = screen.layout == InventoryLayout::Wear;
    if let Some((stack, verb)) = screen.focused().and_then(|s| Some((s, if wear { screen.equip_verb(s) } else { screen.primary(s) }?))) {
        // In the Wear view it comes off the slot it is worn on; a ring of the other hand goes over to this one.
        let worn = if wear { screen.worn_here() == Some(stack) } else { screen.view.row(stack).is_some_and(ItemRow::is_equipped) };
        let label = if verb.verb == Verb::Equip && worn { labels.verb_take_off.clone() } else { words(localizer, &verb.label) };
        out.push((UiAction::Confirm, label));
    }
    if let Some(row) = screen.focused().and_then(|s| screen.side_verb(s, SideVerb::Drop)) {
        out.push((UiAction::Context1, words(localizer, &row.label)));
    }
    if wear && screen.wear_slot().is_some() && !screen.on_all() {
        out.push((UiAction::Context2, labels.verb_see_all.clone()));
    }
    // Only when the focused slot wears something, and not that very item: then the main verb says it already.
    if wear && screen.worn_here().is_some_and(|worn| screen.focused() != Some(worn)) {
        out.push((UiAction::Context3, labels.verb_take_off.clone()));
    }
    if !wear && screen.view.fit().is_some() {
        out.push((UiAction::Context2, labels.verb_clear_fit.clone()));
    }
    if !wear && screen.data.sorts.len() > 1 {
        out.push((UiAction::Context4, labels.verb_sort.clone()));
    }
    // The other view is the header's (its tabs and the key's glyph), not a verb of the item.
    out.push((UiAction::Back, labels.back.clone()));
    out
}

/// The category icons, the sort and the focused item of every open Carry view.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn sync_carry(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    server: Option<Res<AssetServer>>,
    mut images: Option<ResMut<RichImages>>,
    localizer: Option<Res<UiLocalizer>>,
    keymap: Option<Res<UiKeymap>>,
    mode: Option<Res<InputMode>>,
    family: Option<Res<GamepadFamily>>,
    mut screens: Query<(&InventoryScreen, &mut InventoryParts)>,
    mut nodes: Query<&mut Node>,
) {
    let localizer = localizer.as_deref();
    for (screen, mut parts) in &mut screens {
        if screen.layout != InventoryLayout::Carry {
            continue;
        }
        let InventoryParts { tabs, carry: Some(carry), .. } = &mut *parts else { continue };
        let words_for = |key: &str| words(localizer, key);
        sync_tabs(&mut commands, tabs, carry, &screen.view, &colors, &words_for, images.as_deref_mut(), server.as_deref());

        let sort = screen.data.sorts.get(screen.sort()).map(|s| words_for(&s.label)).unwrap_or_default();
        if carry.sort_seen.as_ref() != Some(&sort) {
            commands.entity(carry.sort_name).insert(Text::new(sort.clone()));
            carry.sort_seen = Some(sort);
        }

        let fit = screen.fit_slot().map(|(_, label)| format!("{}: {} - {}", labels.fit_only, words_for(label), labels.verb_clear_fit));
        if carry.fit_seen != fit {
            if let Ok(mut node) = nodes.get_mut(carry.fit.0) {
                show(&mut node, fit.is_some());
            }
            commands.entity(carry.fit.1).insert(Text::new(fit.clone().unwrap_or_default()));
            carry.fit_seen = fit;
        }

        carry.detail.sync(&mut commands, &Shown::of(screen, &labels), &words_for, &labels, &colors, &mut nodes, images.as_deref_mut(), server.as_deref());

        let glyph = glyphs(keymap.as_deref(), mode.as_deref(), family.as_deref());
        let tab_keys = [glyph(UiAction::TabPrev), glyph(UiAction::TabNext)];
        if carry.tab_keys_seen != tab_keys && nodes.contains(carry.tab_keys[0].0) {
            for ((plate, text), label) in carry.tab_keys.iter().zip(&tab_keys) {
                if let Ok(mut node) = nodes.get_mut(*plate) {
                    show(&mut node, !label.is_empty());
                }
                commands.entity(*text).insert(Text::new(label.clone()));
            }
            carry.tab_keys_seen = tab_keys;
        }
    }
}

/// The category icons (the tab's word stands in for a missing one) and the selected tab's word.
#[allow(clippy::too_many_arguments)]
fn sync_tabs(
    commands: &mut Commands,
    tabs: &mut KeyedChildren<usize>,
    carry: &mut CarryParts,
    view: &InventoryView,
    colors: &ScreenColors,
    words_for: &dyn Fn(&str) -> String,
    mut images: Option<&mut RichImages>,
    server: Option<&AssetServer>,
) {
    let key = (view.rows().version(), view.tab(), view.tabs().len());
    if carry.tabs_seen == Some(key) {
        return;
    }
    carry.tabs_seen = Some(key);
    let counts = view.tab_counts();
    tabs.sync(commands, 0..counts.len(), |commands, i| {
        commands
            .spawn((
                part("sf-carry-tab"),
                Node {
                    min_height: text_px(TAB),
                    min_width: text_px(TAB),
                    padding: UiRect::all(text_px(GAP[0])),
                    border: UiRect::bottom(Val::Px(2.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..Node::default()
                },
                bevy_ui_widgets::Button,
                sf_ui_bevy::UiFocusable,
                InventoryButton::Tab(*i),
            ))
            .id()
    });
    for (i, tab) in view.tabs().iter().enumerate() {
        let Some(entity) = tabs.get(&i) else { continue };
        let selected = i == view.tab();
        let color = if selected { colors.text } else { colors.muted };
        commands
            .entity(entity)
            .insert((
                classes("sf-carry-tab", &[("selected", selected), ("empty", counts[i] == 0)]),
                BorderColor::all(if selected { colors.text } else { Color::NONE }),
            ))
            .despawn_related::<Children>();
        let image = tab.icon.as_ref().and_then(|icon| images.as_deref_mut().and_then(|images| images.resolve(icon, server)));
        if let Some(image) = image {
            commands.spawn((
                part("sf-carry-tab-icon"),
                Node { width: text_px(GAP[2]), height: text_px(GAP[2]), ..Node::default() },
                ImageNode::new(image).with_color(color),
                Pickable::IGNORE,
                ChildOf(entity),
            ));
        } else {
            let word = text(commands, entity, "sf-carry-tab-word", 1.0, color, colors);
            commands.entity(word).insert(Text::new(words_for(&tab.label)));
        }
    }
    commands.entity(carry.tab_name).insert(Text::new(words_for(&view.tabs()[view.tab()].label)));
}

impl Detail {
    /// Fills it, on a change of the item, its row or its comparison.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync(
        &mut self,
        commands: &mut Commands,
        shown: &Shown,
        words_for: &dyn Fn(&str) -> String,
        labels: &ScreenLabels,
        colors: &ScreenColors,
        nodes: &mut Query<&mut Node>,
        images: Option<&mut RichImages>,
        server: Option<&AssetServer>,
    ) {
        let focus = shown.focus.filter(|s| shown.view.row(*s).is_some());
        let seen = focus.and_then(|s| Some((shown.view.holder(), s, shown.view.rows().row_version(&s)?)));
        let refused = shown.refused.filter(|_| focus.is_some()).map(words_for);
        let key = (seen, shown.compare.cloned(), refused.clone(), shown.nothing.to_owned());
        // Its nodes are there from the frame after the spawn.
        if self.seen.as_ref() == Some(&key) || nodes.get(self.picture).is_err() {
            return;
        }
        self.seen = Some(key);
        let row = focus.and_then(|s| shown.view.row(s));
        let image = row.and_then(|r| r.info.icon.as_ref()).and_then(|icon| images.and_then(|images| images.resolve(icon, server)));
        let pictured = set_picture(commands, self.picture, &mut self.shown, row.map(|r| &r.info), image, (PictureRank::Focused, Color::WHITE));
        if let Ok(mut node) = nodes.get_mut(self.picture) {
            show(&mut node, pictured);
        }
        let name = row.map_or_else(|| shown.nothing.to_owned(), |r| r.info.name.clone());
        commands.entity(self.name).insert(Text::new(name));
        let line = refused.or_else(|| row.and_then(|r| r.info.line.clone())).unwrap_or_default();
        commands.entity(self.line).insert(Text::new(line));

        let facts = focus.map(|s| facts_line(shown, s, labels, words_for)).unwrap_or_default();
        commands.entity(self.facts).insert(Text::new(facts));

        let big = focus.and_then(|s| headline(shown, s));
        commands.entity(self.number).insert(Text::new(big.map(|(v, _)| number(v)).unwrap_or_default()));
        let change = big.and_then(|(_, delta)| delta);
        let (word, class, color) = change_words(change, colors);
        let up = change.filter(|(_, v)| *v != Verdict::Same).map(|(d, _)| d > 0.0);
        let state = [("down", up == Some(false)), (class, !class.is_empty())];
        commands.entity(self.delta).insert((Text::new(word), TextColor(color), classes("sf-carry-delta", &state)));
        commands.entity(self.arrow).insert(classes("sf-carry-arrow", &state));
        if let Ok(mut node) = nodes.get_mut(self.arrow) {
            show(&mut node, up.is_some());
        }
    }
}
