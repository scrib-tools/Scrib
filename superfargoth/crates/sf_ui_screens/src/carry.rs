//! The Carry view (inventory.md "Two views"): the whole screen for going through the bag. The category icons and the sort
//! control on top, the grid on the left (a cell is an icon, a count and at most one marker, never a name), the focused
//! item on the right (picture, name, one number with its difference, one line) and the footer (its verbs, the load, the
//! money). The only words on the screen belong to the focused item.
//!
//! The grid, the focus and the input are the inventory screen's (`inventory.rs`); this module spawns the layout
//! ([`spawn`]) and fills what is not the grid ([`sync_carry`]). Sizes are shares of the screen's height, so the view looks
//! the same on every resolution; colours and fonts are fallbacks a theme sheet overrides (`.sf-carry-*`).

use bevy_asset::AssetServer;
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_picking::Pickable;
use bevy_text::{FontSize, TextColor, TextFont};
use bevy_ui::prelude::*;
use sf_rpg::StackId;
use sf_ui_bevy::{GamepadFamily, InputMode, RichImages, UiAction, UiKeymap, UiLocalizer};
use sf_ui_inventory::{Comparison, InventoryView, ItemRow, Verb, Verdict};

use crate::inventory::{GridPane, InventoryButton, InventoryLayout, InventoryParts, InventoryScreen};
use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::widgets::{ScreenColors, StatBar, classes, part, show, spawn_bar, spawn_button};

/// The text sizes of the quiet style, percent of the screen's height (a count is the small size, in a cell's corner).
// tunables: const (fallback look; a theme sheet sets the sizes)
pub(crate) const COUNT: f32 = 1.6;
// tunables: const (fallback look, as above)
const SMALL: f32 = 1.9;
// tunables: const (fallback look, as above)
const NAME: f32 = 3.2;
// tunables: const (fallback look, as above)
const NUMBER: f32 = 6.4;

/// The grid's share of the width, percent.
// tunables: const (layout proportion of the shipped screen; a theme sheet may override it)
const GRID_WIDTH: f32 = 61.0;

/// Verbs the footer has room for.
// tunables: const (layout capacity, inventory.md "Footer")
const HINTS: usize = 3;

/// The parts of the Carry view beside the grid.
#[derive(Debug)]
pub(crate) struct CarryParts {
    tab_name: Entity,
    sort: Entity,
    sort_name: Entity,
    detail: Detail,
    hints: [Hint; HINTS],
    /// The keys of the category before and after, at the ends of the band: plate and glyph.
    tab_keys: [(Entity, Entity); 2],
    tab_keys_seen: [String; 2],
    money: Entity,
    tabs_seen: Option<(u64, usize, usize)>,
    sort_seen: Option<String>,
    hints_seen: Vec<(String, String)>,
    money_seen: Option<i64>,
}

/// What the focused item's panel was filled from: the stack, its row version and the comparison.
type DetailKey = (Option<(StackId, u64)>, Option<Comparison>);

/// The focused item.
#[derive(Debug)]
struct Detail {
    picture: Entity,
    name: Entity,
    number: Entity,
    arrow: Entity,
    delta: Entity,
    line: Entity,
    seen: Option<DetailKey>,
}

/// One verb of the footer: the glyph on its plate and the word.
#[derive(Debug)]
struct Hint {
    root: Entity,
    glyph: Entity,
    word: Entity,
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
    pub money: Entity,
    pub hints: [Entity; HINTS],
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
            money: self.money,
            hints: [self.hints[0].root, self.hints[1].root, self.hints[2].root],
            tab_keys: self.tab_keys.map(|k| k.1),
        }
    }
}

pub(crate) fn font(size: f32) -> TextFont {
    TextFont { font_size: FontSize::Vh(size), ..TextFont::default() }
}

fn text(commands: &mut Commands, parent: Entity, name: &'static str, size: f32, color: Color) -> Entity {
    commands.spawn((part(name), Text::new(""), font(size), TextColor(color), Pickable::IGNORE, ChildOf(parent))).id()
}

fn row(commands: &mut Commands, parent: Entity, name: &'static str, node: Node) -> Entity {
    commands.spawn((part(name), Node { align_items: AlignItems::Center, ..node }, ChildOf(parent))).id()
}

/// What [`spawn`] hands back to the inventory screen.
pub(crate) struct Spawned {
    pub tabs: KeyedChildren<usize>,
    pub grid: GridPane,
    pub weight_text: Entity,
    pub weight_bar: Entity,
    pub parts: CarryParts,
}

/// Builds the view under `root`.
pub(crate) fn spawn(commands: &mut Commands, root: Entity, colors: &ScreenColors) -> Spawned {
    commands.entity(root).insert((
        part("sf-carry"),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(Val::Vw(4.0), Val::Vh(4.0)),
            row_gap: Val::Vh(2.5),
            ..Node::default()
        },
        BackgroundColor(colors.scrim),
    ));

    let top = row(
        commands,
        root,
        "sf-carry-top",
        Node { width: Val::Percent(GRID_WIDTH), column_gap: Val::Vh(2.0), flex_shrink: 0.0, ..Node::default() },
    );
    let before = spawn_key(commands, top, colors);
    let tabs = row(commands, top, "sf-carry-tabs", Node { column_gap: Val::Vh(1.0), ..Node::default() });
    let after = spawn_key(commands, top, colors);
    let tab_name = text(commands, top, "sf-carry-tab-name", SMALL, colors.text);
    let (sort, sort_name) = spawn_button(commands, Some(top), "sf-carry-sort", "", colors);
    commands.entity(sort).insert((
        Node { margin: UiRect::left(Val::Auto), flex_shrink: 0.0, ..Node::default() },
        InventoryButton::Sort,
    ));
    commands.entity(sort_name).insert((part("sf-carry-sort-name"), font(SMALL)));

    let body = commands
        .spawn((
            part("sf-carry-body"),
            // The grid scrolls inside it; the view never grows past the screen.
            Node { flex_grow: 1.0, min_height: Val::Px(0.0), column_gap: Val::Vw(3.0), ..Node::default() },
            ChildOf(root),
        ))
        .id();
    let left = commands
        .spawn((
            part("sf-carry-left"),
            Node { width: Val::Percent(GRID_WIDTH), flex_shrink: 0.0, column_gap: Val::Vh(0.8), ..Node::default() },
            ChildOf(body),
        ))
        .id();
    let grid = GridPane::spawn_quiet(commands, left, colors);
    let detail = spawn_detail(commands, body, colors);

    let footer = row(
        commands,
        root,
        "sf-carry-footer",
        Node { column_gap: Val::Vh(3.0), flex_shrink: 0.0, ..Node::default() },
    );
    let hints = std::array::from_fn(|_| spawn_hint(commands, footer, colors));
    let spacer = Node { flex_grow: 1.0, ..Node::default() };
    commands.spawn((part("sf-carry-footer-space"), spacer, ChildOf(footer)));
    let weight_text = text(commands, footer, "sf-carry-weight", SMALL, colors.text);
    let load = StatBar { current: 0.0, max: 0.0, kind: String::new() };
    let weight_bar = spawn_bar(commands, footer, "sf-carry-load", load, colors);
    let money = text(commands, footer, "sf-carry-money", SMALL, colors.text);

    Spawned {
        tabs: KeyedChildren::new(tabs),
        grid,
        weight_text,
        weight_bar,
        parts: CarryParts {
            tab_name,
            sort,
            sort_name,
            detail,
            hints,
            tab_keys: [before, after],
            tab_keys_seen: Default::default(),
            money,
            tabs_seen: None,
            sort_seen: None,
            hints_seen: Vec::new(),
            money_seen: None,
        },
    }
}

fn spawn_detail(commands: &mut Commands, body: Entity, colors: &ScreenColors) -> Detail {
    let root = commands
        .spawn((
            part("sf-carry-detail"),
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_width: Val::Px(0.0),
                row_gap: Val::Vh(1.2),
                ..Node::default()
            },
            ChildOf(body),
        ))
        .id();
    let stage = commands
        .spawn((
            part("sf-carry-stage"),
            Node {
                height: Val::Vh(34.0),
                flex_shrink: 0.0,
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
            Node { width: Val::Vh(26.0), height: Val::Vh(26.0), display: Display::None, ..Node::default() },
            ImageNode::default(),
            Pickable::IGNORE,
            ChildOf(stage),
        ))
        .id();
    let name = text(commands, root, "sf-carry-name", NAME, colors.text);
    let numbers = row(commands, root, "sf-carry-numbers", Node { column_gap: Val::Vh(1.2), ..Node::default() });
    let number = text(commands, numbers, "sf-carry-number", NUMBER, colors.text);
    // Its picture (a triangle up or down) is the theme's; without one the delta's sign says the direction.
    let arrow = commands
        .spawn((
            part("sf-carry-arrow"),
            Node { width: Val::Vh(2.2), height: Val::Vh(2.2), display: Display::None, ..Node::default() },
            ImageNode::default(),
            Pickable::IGNORE,
            ChildOf(numbers),
        ))
        .id();
    let delta = text(commands, numbers, "sf-carry-delta", NAME, colors.text);
    let line = text(commands, root, "sf-carry-line", SMALL, colors.text);
    Detail { picture, name, number, arrow, delta, line, seen: None }
}

/// A key or button on its plate: the plate and the glyph's text.
fn spawn_key(commands: &mut Commands, parent: Entity, colors: &ScreenColors) -> (Entity, Entity) {
    let plate = commands
        .spawn((
            part("sf-carry-key"),
            Node { padding: UiRect::axes(Val::Vh(0.8), Val::Vh(0.2)), flex_shrink: 0.0, ..Node::default() },
            BackgroundColor(colors.text),
            Pickable::IGNORE,
            ChildOf(parent),
        ))
        .id();
    (plate, text(commands, plate, "sf-carry-glyph", SMALL, colors.ink))
}

fn spawn_hint(commands: &mut Commands, footer: Entity, colors: &ScreenColors) -> Hint {
    let root = row(
        commands,
        footer,
        "sf-carry-hint",
        Node { column_gap: Val::Vh(0.9), display: Display::None, ..Node::default() },
    );
    let (_, glyph) = spawn_key(commands, root, colors);
    let word = text(commands, root, "sf-carry-verb", SMALL, colors.text);
    Hint { root, glyph, word }
}

/// A Fluent key's text, or the key itself (already a word).
fn words(localizer: Option<&UiLocalizer>, key: &str) -> String {
    match localizer {
        Some(l) if l.0.has(key) => l.0.format(key, None).into_owned(),
        _ => key.to_owned(),
    }
}

/// A number without a useless fraction.
fn number(value: f64) -> String {
    if (value - value.round()).abs() < 0.05 { format!("{value:.0}") } else { format!("{value:.1}") }
}

/// The focused item's one number, and its difference to what it would displace (`None`: nothing to compare, or worn).
fn headline(screen: &InventoryScreen, stack: StackId) -> Option<(f64, Option<(f64, Verdict)>)> {
    let row = screen.view.row(stack)?;
    let stat = screen.data.category(&row.info.category)?.headline.as_ref()?;
    let value = row.info.stat(stat.as_str())?;
    let delta = screen
        .compare
        .as_ref()
        .filter(|c| c.candidate == stack && !c.worn)
        .and_then(|c| c.stats.iter().find(|d| d.stat == *stat))
        .map(|d| (d.delta, d.verdict));
    Some((value, delta))
}

/// The footer's verbs: the focused item's, then sort and back.
fn verbs(screen: &InventoryScreen, labels: &ScreenLabels, localizer: Option<&UiLocalizer>) -> Vec<(UiAction, String)> {
    let mut out = Vec::new();
    if let Some((stack, verb)) = screen.view.focus().and_then(|s| Some((s, screen.primary(s)?))) {
        let worn = screen.view.row(stack).is_some_and(ItemRow::is_equipped);
        let label = if verb.verb == Verb::Equip && worn { labels.verb_take_off.clone() } else { words(localizer, &verb.label) };
        out.push((UiAction::Confirm, label));
    }
    if screen.data.sorts.len() > 1 {
        out.push((UiAction::Context4, labels.verb_sort.clone()));
    }
    out.push((UiAction::Back, labels.back.clone()));
    out
}

/// The category icons, the sort, the focused item and the footer of every open Carry view.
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
        let InventoryParts { tabs, weight_bar, carry: Some(carry), .. } = &mut *parts else { continue };
        // A load bar needs a limit to fill up to; without one the number alone says the load.
        if let Ok(mut node) = nodes.get_mut(*weight_bar) {
            show(&mut node, screen.view.encumbrance().capacity.is_some());
        }
        let words_for = |key: &str| words(localizer, key);
        sync_tabs(&mut commands, tabs, carry, &screen.view, &colors, &words_for, images.as_deref_mut(), server.as_deref());

        let sort = screen.data.sorts.get(screen.sort()).map(|s| words_for(&s.label)).unwrap_or_default();
        if carry.sort_seen.as_ref() != Some(&sort) {
            commands.entity(carry.sort_name).insert(Text::new(sort.clone()));
            carry.sort_seen = Some(sort);
        }

        sync_detail(&mut commands, &mut carry.detail, screen, &labels, &colors, &mut nodes, images.as_deref_mut(), server.as_deref());

        let glyph = |action: UiAction| {
            let device = mode.as_ref().map(|m| m.0).unwrap_or_default();
            let family = family.as_ref().map(|f| f.0).unwrap_or_default();
            keymap.as_ref().and_then(|k| k.glyph(action, device, family)).map(|g| g.label).unwrap_or_default()
        };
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

        let hints: Vec<(String, String)> =
            verbs(screen, &labels, localizer).into_iter().take(HINTS).map(|(a, word)| (glyph(a), word)).collect();
        // Its nodes are there from the frame after the spawn.
        if carry.hints_seen != hints && nodes.contains(carry.hints[0].root) {
            for (i, hint) in carry.hints.iter().enumerate() {
                if let Ok(mut node) = nodes.get_mut(hint.root) {
                    show(&mut node, i < hints.len());
                }
                if let Some((glyph, word)) = hints.get(i) {
                    commands.entity(hint.glyph).insert(Text::new(glyph.clone()));
                    commands.entity(hint.word).insert(Text::new(word.clone()));
                }
            }
            carry.hints_seen = hints;
        }

        if carry.money_seen != Some(screen.money) {
            carry.money_seen = Some(screen.money);
            commands.entity(carry.money).insert(Text::new(format!("{} {}", labels.money, screen.money)));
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
                    height: Val::Vh(4.6),
                    min_width: Val::Vh(4.6),
                    padding: UiRect::all(Val::Vh(0.6)),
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
                Node { width: Val::Vh(3.0), height: Val::Vh(3.0), ..Node::default() },
                ImageNode::new(image).with_color(color),
                Pickable::IGNORE,
                ChildOf(entity),
            ));
        } else {
            let word = text(commands, entity, "sf-carry-tab-word", SMALL, color);
            commands.entity(word).insert(Text::new(words_for(&tab.label)));
        }
    }
    commands.entity(carry.tab_name).insert(Text::new(words_for(&view.tabs()[view.tab()].label)));
}

/// The focused item, on a change of the item, its row or its comparison.
#[allow(clippy::too_many_arguments)]
fn sync_detail(
    commands: &mut Commands,
    detail: &mut Detail,
    screen: &InventoryScreen,
    labels: &ScreenLabels,
    colors: &ScreenColors,
    nodes: &mut Query<&mut Node>,
    images: Option<&mut RichImages>,
    server: Option<&AssetServer>,
) {
    let focus = screen.view.focus().and_then(|s| Some((s, screen.view.rows().row_version(&s)?)));
    let key = (focus, screen.compare.clone());
    // Its nodes are there from the frame after the spawn.
    if detail.seen.as_ref() == Some(&key) || nodes.get(detail.picture).is_err() {
        return;
    }
    detail.seen = Some(key);
    let row = focus.and_then(|(s, _)| screen.view.row(s));
    let image = row.and_then(|r| r.info.icon.as_ref()).and_then(|icon| images.and_then(|images| images.resolve(icon, server)));
    if let Ok(mut node) = nodes.get_mut(detail.picture) {
        show(&mut node, image.is_some());
    }
    if let Some(image) = image {
        commands.entity(detail.picture).insert(ImageNode::new(image));
    }
    let name = row.map_or_else(|| labels.inventory_empty.clone(), |r| r.info.name.clone());
    commands.entity(detail.name).insert(Text::new(name));
    let line = row.and_then(|r| r.info.line.clone()).unwrap_or_default();
    commands.entity(detail.line).insert(Text::new(line));

    let big = focus.and_then(|(s, _)| headline(screen, s));
    commands.entity(detail.number).insert(Text::new(big.map(|(v, _)| number(v)).unwrap_or_default()));
    let change = big.and_then(|(_, delta)| delta);
    let (class, color) = match change {
        Some((_, Verdict::Better)) => ("better", colors.better),
        Some((_, Verdict::Worse)) => ("worse", colors.worse),
        _ => ("", colors.text),
    };
    let word = match change {
        None => String::new(),
        Some((_, Verdict::Same)) => "=".to_owned(),
        Some((d, _)) => format!("{}{}", if d > 0.0 { "+" } else { "-" }, number(d.abs())),
    };
    let up = change.filter(|(_, v)| *v != Verdict::Same).map(|(d, _)| d > 0.0);
    let state = [("down", up == Some(false)), (class, !class.is_empty())];
    commands.entity(detail.delta).insert((Text::new(word), TextColor(color), classes("sf-carry-delta", &state)));
    commands.entity(detail.arrow).insert(classes("sf-carry-arrow", &state));
    if let Ok(mut node) = nodes.get_mut(detail.arrow) {
        show(&mut node, up.is_some());
    }
}
