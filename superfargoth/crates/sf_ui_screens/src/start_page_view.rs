//! The start page's systems (`start_page.rs`): its nodes, model to nodes, input.
//!
//! Parts: `sf-start` (the opaque root), `-page`, `-title`, `-version`, `-status`, `-percent`, `-bar`, `-bar-fill`, `-note`, `-top`, `-body`,
//! `-foot`, `-menu`, `-button`, `-play` (the large one), `-part` with `-part-head`, `-part-name`, `-part-state`, `-part-size`, `-part-clock`,
//! `-part-cause`, `-part-without`, `-part-buttons`; `-mod` with `-mod-head`, `-mod-name`, `-mod-mark`,
//! `-mod-buttons`, `-mod-problems`, `-mod-details`; `-folder` with `-folder-head`, `-folder-name`, `-folder-mark` (empty),
//! `-folder-buttons`, `-folder-path`, `-folder-lacks`.

use std::collections::HashMap;

use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_picking::events::PointerPress;
use bevy_text::{DEFAULT_REM_SIZE_PX, RemSize};
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, ScrollPosition};
use bevy_ui_widgets::{Activate, ScrollArea, ScrollIntoView};
use sf_ui::setup_parts::{PartNow, PartState};
use sf_ui_bevy::{ScreenStackRes, UiAction, UiActionEvent, UiNavEvent, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::setup_labels::SetupLabels;
use crate::setup_screen::SetupFolder;
use crate::start_labels::{StartLabels, clock};
use crate::start_mods::{StartMod, StartMods};
use crate::start_page::{PartId, StartAct, StartPage, StartPageEvent, StartPageModel, StartRow, StartView};
use crate::widgets::{ScreenColors, WINDOW_MAX_WIDTH, breaks_words, column, framed_button, label, line, part, part_as, relabel, role, scroll_box, set_disabled, set_label, show, text_px};
use crate::{is_target, on_target, screen_of};

/// The page's width at the text size 100 %; the theme may restyle it.
const PAGE_WIDTH: f32 = 900.0; // tunables: const (UI layout width, px)
/// The least width of a button of the home page.
const MENU_WIDTH: f32 = 300.0; // tunables: const (UI layout width, px)
/// The title, the percentage and the large button, by the size of the other texts; the theme may restyle them.
const TITLE: f32 = 2.5; // tunables: const (type scale)
const LARGE: f32 = 1.5; // tunables: const (type scale)
/// What one press scrolls where there is no more to focus, in lines of 1 rem.
const SCROLL_LINES: f32 = 4.0; // tunables: const (UI layout, lines)

/// The nodes of one part's row.
#[derive(Debug)]
struct PartRow {
    name: Entity,
    state: Entity,
    size: Entity,
    clock: Entity,
    cause: Entity,
    without: Entity,
    acts: KeyedChildren<StartAct>,
}

/// The nodes of one mod's row or one folder's: name, mark and buttons in a line, the lines `under` it.
#[derive(Debug)]
struct PlainRow {
    name: Entity,
    mark: Entity,
    under: [Entity; 2],
    acts: KeyedChildren<StartAct>,
}

#[derive(Debug)]
enum RowNodes {
    Part(PartRow),
    Plain(PlainRow),
}

impl RowNodes {
    fn acts(&self) -> &KeyedChildren<StartAct> {
        match self {
            Self::Part(row) => &row.acts,
            Self::Plain(row) => &row.acts,
        }
    }
}

/// What the nodes were last written from.
#[derive(Debug)]
struct Seen {
    model: StartPageModel,
    view: StartView,
    about: Option<String>,
    lines: Vec<Vec<StartAct>>,
}

/// The page's nodes.
#[derive(Component, Debug)]
pub struct StartPageParts {
    page: Entity,
    title: Entity,
    version: Entity,
    status: Entity,
    percent: Entity,
    bar: Entity,
    fill: Entity,
    body: Entity,
    top: KeyedChildren<StartAct>,
    menu: KeyedChildren<StartAct>,
    foot: KeyedChildren<StartAct>,
    note: Entity,
    rows: KeyedChildren<StartRow>,
    nodes: HashMap<StartRow, RowNodes>,
    seen: Option<Seen>,
    /// The rows changed places: the one with the focus is brought into view once the layout has them.
    follow: bool,
}

impl StartPageParts {
    /// The entity of `act`'s button.
    #[must_use]
    pub fn entry(&self, act: &StartAct) -> Option<Entity> {
        [&self.top, &self.menu, &self.foot].into_iter().chain(self.nodes.values().map(RowNodes::acts)).find_map(|line| line.get(act))
    }

    #[must_use]
    pub fn row(&self, row: &StartRow) -> Option<Entity> {
        self.rows.get(row)
    }

    /// The bar's fill, as wide as the work is done.
    #[must_use]
    pub fn fill(&self) -> Entity {
        self.fill
    }
}

/// A text that is hidden while it says nothing ([`say`]).
fn text(commands: &mut Commands, parent: Entity, name: &'static str, scale: f32, colors: &ScreenColors) -> Entity {
    let node = Node { display: Display::None, flex_shrink: 0.0, max_width: Val::Percent(100.0), ..Node::default() };
    commands.spawn((label(name, "", colors), breaks_words(), node, ChildOf(parent))).insert(colors.font(scale)).id()
}

/// Writes a [`text`], also one spawned in this frame.
fn say(commands: &mut Commands, entity: Entity, words: String, color: Color) {
    let on = !words.is_empty();
    set_label(commands, entity, words, color);
    commands.queue(move |world: &mut World| {
        if let Some(mut node) = world.get_mut::<Node>(entity) {
            show(&mut node, on);
        }
    });
}

/// A line of buttons, more lines where they have no room.
fn buttons() -> Node {
    Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(8.0), ..line() }
}

pub(crate) fn spawn_start_page(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<StartPage>>) {
    for root in &roots {
        let all = Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(Val::Px(0.0), Val::Vh(3.0)),
            ..Node::default()
        };
        commands.entity(root).insert((part("sf-start"), all, BackgroundColor(colors.panel.with_alpha(1.0))));
        let page = Node { width: text_px(PAGE_WIDTH), max_width: WINDOW_MAX_WIDTH, height: Val::Percent(100.0), ..column(16.0) };
        let page = commands.spawn((part("sf-start-page"), page, ChildOf(root))).id();
        let title = text(&mut commands, page, "sf-start-title", TITLE, &colors);
        let version = text(&mut commands, page, "sf-start-version", 1.0, &colors);
        let status = text(&mut commands, page, "sf-start-status", 1.0, &colors);
        let percent = text(&mut commands, page, "sf-start-percent", TITLE, &colors);
        let bar = Node { display: Display::None, height: Val::Px(14.0), flex_shrink: 0.0, overflow: Overflow::clip(), ..Node::default() };
        let bar = commands.spawn((part_as("sf-start-bar", role::BOX), bar, BackgroundColor(colors.bar_track), ChildOf(page))).id();
        let fill = Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(0.0), height: Val::Percent(100.0), ..Node::default() };
        let fill = commands.spawn((part("sf-start-bar-fill"), fill, BackgroundColor(colors.bar_fill), ChildOf(bar))).id();
        let note = text(&mut commands, page, "sf-start-note", 1.0, &colors);
        let top = commands.spawn((part("sf-start-top"), buttons(), ChildOf(page))).id();
        let body = Node { flex_grow: 0.0, flex_basis: Val::Auto, ..scroll_box() };
        let body = commands.spawn((part("sf-start-body"), Node { row_gap: Val::Px(8.0), ..body }, ScrollArea, ScrollPosition::default(), ChildOf(page))).id();
        let foot = commands.spawn((part("sf-start-foot"), buttons(), ChildOf(page))).id();
        let menu = Node { align_items: AlignItems::Center, flex_shrink: 0.0, ..column(8.0) };
        let menu = commands.spawn((part("sf-start-menu"), menu, ChildOf(page))).id();
        commands.entity(root).insert(StartPageParts {
            page, title, version, status, percent, bar, fill, note, body, nodes: HashMap::new(), seen: None, follow: false,
            top: KeyedChildren::new(top), menu: KeyedChildren::new(menu), foot: KeyedChildren::new(foot), rows: KeyedChildren::new(body),
        });
    }
}

/// Brings one line of buttons in line with `acts`.
fn write_acts(commands: &mut Commands, line: &mut KeyedChildren<StartAct>, acts: &[StartAct], model: &StartPageModel, labels: &StartLabels, colors: &ScreenColors, menu: bool) {
    line.sync(commands, acts.iter().cloned(), |commands, act| {
        let large = menu && matches!(act, StartAct::Play | StartAct::Prepare | StartAct::Cancel);
        let name = match act {
            _ if large => "sf-start-play",
            StartAct::Switch(_) => "sf-start-switch",
            _ => "sf-start-button",
        };
        let node = Node {
            max_width: Val::Percent(100.0),
            min_width: if menu { text_px(MENU_WIDTH) } else { Val::Auto },
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            padding: if large { UiRect::axes(Val::Px(24.0), Val::Px(14.0)) } else { UiRect::axes(Val::Px(12.0), Val::Px(6.0)) },
            ..Node::default()
        };
        let entity = commands.spawn((framed_button(name, "", colors), act.clone())).insert(node).id();
        if large {
            let font = colors.font(LARGE);
            commands.queue(move |world: &mut World| {
                if let Some(words) = world.get::<Children>(entity).and_then(|c| c.first().copied()) {
                    world.entity_mut(words).insert(font);
                }
            });
        }
        entity
    });
    for act in acts {
        let Some(entity) = line.get(act) else { continue };
        let off = model.off(act);
        let quiet = off || matches!(act, StartAct::Switch(id) if model.mods.get(id).is_none_or(|m| !m.on));
        relabel(commands, entity, model.act_text(act, labels).to_owned(), if quiet { colors.muted } else { colors.text });
        set_disabled(commands, entity, off);
    }
}

fn spawn_part(commands: &mut Commands, colors: &ScreenColors) -> (Entity, PartRow) {
    let root = Node { padding: UiRect::all(Val::Px(8.0)), flex_shrink: 0.0, ..column(4.0) };
    let root = commands.spawn((part_as("sf-start-part", role::BOX), root)).id();
    let head = commands.spawn((part("sf-start-part-head"), Node { column_gap: Val::Px(20.0), ..buttons() }, ChildOf(root))).id();
    let name = text(commands, head, "sf-start-part-name", 1.0, colors);
    commands.entity(name).entry::<Node>().and_modify(|mut node| node.flex_grow = 1.0);
    let [state, size, clock] = ["sf-start-part-state", "sf-start-part-size", "sf-start-part-clock"].map(|name| text(commands, head, name, 1.0, colors));
    let [cause, without] = ["sf-start-part-cause", "sf-start-part-without"].map(|name| text(commands, root, name, 1.0, colors));
    let acts = commands.spawn((part("sf-start-part-buttons"), buttons(), ChildOf(root))).id();
    (root, PartRow { name, state, size, clock, cause, without, acts: KeyedChildren::new(acts) })
}

fn write_part(commands: &mut Commands, row: &mut PartRow, now: &PartNow, screen: &StartPage, labels: &StartLabels, colors: &ScreenColors) {
    let state = match now.state {
        PartState::Failed => colors.worse,
        PartState::Ready => colors.better,
        PartState::Running => colors.text,
        _ => colors.muted,
    };
    // A part one starts without.
    let lacks = now.can_wait && !now.without.is_empty() && matches!(now.state, PartState::Missing | PartState::Left | PartState::Failed);
    let without = if lacks { labels.without.replace("{what}", &now.without) } else { String::new() };
    for (entity, words, color) in [
        (row.name, now.label.clone(), colors.text),
        (row.state, labels.state(now.state).to_owned(), state),
        (row.size, labels.size(now.stock), colors.muted),
        (row.clock, now.seconds.map(clock).unwrap_or_default(), colors.muted),
        (row.cause, labels.causes(now), colors.worse),
        (row.without, without, colors.muted),
    ] {
        say(commands, entity, words, color);
    }
    let acts = if screen.view() == StartView::Details { screen.model.part_acts(now) } else { Vec::new() };
    write_acts(commands, &mut row.acts, &acts, &screen.model, labels, colors, false);
}

/// The names of a [`PlainRow`]'s nodes: the row, its head, name, mark, buttons, and the two lines under them.
type PlainNames = [&'static str; 7];
const MOD_NAMES: PlainNames = ["sf-start-mod", "sf-start-mod-head", "sf-start-mod-name", "sf-start-mod-mark", "sf-start-mod-buttons", "sf-start-mod-problems", "sf-start-mod-details"];
const FOLDER_NAMES: PlainNames =
    ["sf-start-folder", "sf-start-folder-head", "sf-start-folder-name", "sf-start-folder-mark", "sf-start-folder-buttons", "sf-start-folder-path", "sf-start-folder-lacks"];

fn spawn_plain(commands: &mut Commands, [all, head, name, mark, acts, first, second]: PlainNames, colors: &ScreenColors) -> (Entity, PlainRow) {
    let root = Node { padding: UiRect::all(Val::Px(8.0)), flex_shrink: 0.0, ..column(4.0) };
    let root = commands.spawn((part_as(all, role::BOX), root)).id();
    let head = commands.spawn((part(head), Node { column_gap: Val::Px(20.0), ..buttons() }, ChildOf(root))).id();
    let name = text(commands, head, name, 1.0, colors);
    commands.entity(name).entry::<Node>().and_modify(|mut node| node.flex_grow = 1.0);
    let mark = text(commands, head, mark, 1.0, colors);
    let acts = commands.spawn((part(acts), Node { flex_shrink: 1.0, ..buttons() }, ChildOf(head))).id();
    let under = [first, second].map(|name| text(commands, root, name, 1.0, colors));
    (root, PlainRow { name, mark, under, acts: KeyedChildren::new(acts) })
}

fn write_folder(commands: &mut Commands, row: &mut PlainRow, now: &SetupFolder, screen: &StartPage, labels: &StartLabels, colors: &ScreenColors) {
    let [path, lacks] = row.under;
    for (entity, words, color) in [(row.name, now.label.clone(), colors.text), (path, now.path.display().to_string(), colors.muted), (lacks, labels.lacks(&now.lacks), colors.worse)] {
        say(commands, entity, words, color);
    }
    write_acts(commands, &mut row.acts, &screen.model.folder_acts(now), &screen.model, labels, colors, false);
}

fn write_mod(commands: &mut Commands, row: &mut PlainRow, now: &StartMod, screen: &StartPage, labels: &StartLabels, colors: &ScreenColors) {
    let [problems, about] = row.under;
    let details = if screen.about() == Some(now.id.as_str()) { labels.mod_details(now) } else { String::new() };
    for (entity, words, color) in [
        (row.name, now.name.clone(), if now.on { colors.text } else { colors.muted }),
        (row.mark, labels.mark(now), if now.missing { colors.worse } else { colors.new }),
        (problems, labels.mod_problems(now), colors.worse),
        (about, details, colors.muted),
    ] {
        say(commands, entity, words, color);
    }
    write_acts(commands, &mut row.acts, &StartMods::acts(now), &screen.model, labels, colors, false);
}

/// Model → texts, rows, buttons and focus. Writes only what changed.
#[allow(clippy::too_many_arguments, reason = "system parameters")]
pub(crate) fn sync_start_page(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    labels: Res<StartLabels>,
    setup: Res<SetupLabels>,
    mut screens: Query<(&UiScreenRoot, &mut StartPage, &mut StartPageParts)>,
    mut nodes: Query<&mut Node>,
    mut scrolls: Query<&mut ScrollPosition>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let same = parts.seen.as_ref().is_some_and(|seen| seen.view == screen.view() && seen.about.as_deref() == screen.about() && seen.model == screen.model);
        if labels.is_changed() || setup.is_changed() || !same {
            let before = parts.seen.take();
            screen.settle(before.as_ref().map_or(&[], |seen| &seen.lines));
            if before.is_none_or(|seen| seen.view != screen.view())
                && let Ok(mut scroll) = scrolls.get_mut(parts.body)
            {
                *scroll = ScrollPosition::default();
            }
            parts.follow |= write_page(&mut commands, &screen, parts, &labels, &setup, &colors, &mut nodes);
            parts.seen = Some(Seen { model: screen.model.clone(), view: screen.view(), about: screen.about().map(str::to_owned), lines: screen.lines() });
        } else if std::mem::take(&mut parts.follow)
            && let Some(entity) = screen.focus().and_then(|act| parts.entry(act))
        {
            commands.trigger(ScrollIntoView { entity });
        }
        if is_target(&stack, root)
            && let Some(target) = screen.focus().and_then(|act| parts.entry(act))
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

/// Returns whether rows changed places.
fn write_page(commands: &mut Commands, screen: &StartPage, parts: &mut StartPageParts, labels: &StartLabels, setup: &SetupLabels, colors: &ScreenColors, nodes: &mut Query<&mut Node>) -> bool {
    let model = &screen.model;
    let home = screen.view() == StartView::Home;
    let status = model.status(screen.view(), labels, setup);
    #[allow(clippy::cast_possible_truncation, reason = "0 to 100")]
    let percent = model.run.map(|run| labels.percent.replace("{n}", &((run.fraction.clamp(0.0, 1.0) * 100.0) as i32).to_string()));
    let (title, note) = match screen.view() {
        StartView::Home => (&model.title, ""),
        StartView::Details => (&labels.details, ""),
        StartView::Mods if model.mods.locked => (&labels.mods, ""),
        StartView::Mods if model.mods.rows.is_empty() => (&labels.mods, labels.no_mods.as_str()),
        StartView::Mods => (&labels.mods, labels.mods_note.as_str()),
    };
    for (entity, words, color) in [
        (parts.title, title.clone(), colors.text),
        (parts.version, if home { model.version.clone() } else { String::new() }, colors.muted),
        (parts.status, status.text, if status.bad { colors.worse } else { colors.text }),
        (parts.percent, percent.unwrap_or_default(), colors.text),
        (parts.note, note.to_owned(), colors.muted),
    ] {
        say(commands, entity, words, color);
    }
    if let Ok(mut bar) = nodes.get_mut(parts.bar) {
        show(&mut bar, model.run.is_some());
    }
    if let (Some(run), Ok(mut fill)) = (model.run, nodes.get_mut(parts.fill)) {
        let width = Val::Percent(run.fraction.clamp(0.0, 1.0) * 100.0);
        if fill.width != width {
            fill.width = width;
        }
    }
    // Home stands in the middle; the rows of the other pages take what is left.
    if let Ok(mut page) = nodes.get_mut(parts.page) {
        let to = if home { JustifyContent::Center } else { JustifyContent::Start };
        if page.justify_content != to {
            page.justify_content = to;
        }
    }
    for (entity, on) in [(parts.body, !home || screen.parts().next().is_some()), (parts.top.parent(), !home), (parts.menu.parent(), home), (parts.foot.parent(), !screen.foot().is_empty())] {
        if let Ok(mut node) = nodes.get_mut(entity) {
            show(&mut node, on);
        }
    }
    if let Ok(mut body) = nodes.get_mut(parts.body) {
        let grow = if home { 0.0 } else { 1.0 };
        if body.flex_grow.to_bits() != f32::to_bits(grow) {
            body.flex_grow = grow;
        }
    }
    write_acts(commands, &mut parts.top, &screen.top(), model, labels, colors, false);
    write_acts(commands, &mut parts.menu, &screen.menu(), model, labels, colors, true);
    write_acts(commands, &mut parts.foot, &screen.foot(), model, labels, colors, false);
    let rows = &mut parts.nodes;
    let folders = screen.folders().iter().map(|f| StartRow::Folder(f.step.clone()));
    let ids = folders.chain(screen.parts().map(|p| StartRow::Part(PartId::of(p)))).chain(screen.mods().iter().map(|m| StartRow::Mod(m.id.clone())));
    let synced = parts.rows.sync(commands, ids, |commands, id| {
        let (entity, row) = match id {
            StartRow::Part(_) => {
                let (entity, row) = spawn_part(commands, colors);
                (entity, RowNodes::Part(row))
            }
            StartRow::Mod(_) | StartRow::Folder(_) => {
                let names = if matches!(id, StartRow::Mod(_)) { MOD_NAMES } else { FOLDER_NAMES };
                let (entity, row) = spawn_plain(commands, names, colors);
                (entity, RowNodes::Plain(row))
            }
        };
        rows.insert(id.clone(), row);
        entity
    });
    rows.retain(|id, _| parts.rows.get(id).is_some());
    for now in screen.folders() {
        if let Some(RowNodes::Plain(row)) = rows.get_mut(&StartRow::Folder(now.step.clone())) {
            write_folder(commands, row, now, screen, labels, colors);
        }
    }
    for now in screen.parts() {
        if let Some(RowNodes::Part(row)) = rows.get_mut(&StartRow::Part(PartId::of(now))) {
            write_part(commands, row, now, screen, labels, colors);
        }
    }
    for now in screen.mods() {
        if let Some(RowNodes::Plain(row)) = rows.get_mut(&StartRow::Mod(now.id.clone())) {
            write_mod(commands, row, now, screen, labels, colors);
        }
    }
    synced.reordered
}

/// Navigation and Back, for the target screen.
pub(crate) fn start_page_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    rem: Option<Res<RemSize>>,
    mut screens: Query<(&UiScreenRoot, &mut StartPage, &StartPageParts)>,
    mut bodies: Query<(&ComputedNode, &mut ScrollPosition)>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let backs: Vec<UiActionEvent> = actions.read().filter(|a| a.action == UiAction::Back).cloned().collect();
    for (root, mut screen, parts) in &mut screens {
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            let Some(way) = screen.navigate(nav.direction) else { continue };
            if let Ok((node, mut scroll)) = bodies.get_mut(parts.body) {
                let most = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0);
                let step = SCROLL_LINES * rem.as_ref().map_or(DEFAULT_REM_SIZE_PX, |r| r.0);
                let to = (scroll.y + way * step).clamp(0.0, most);
                if scroll.y.to_bits() != to.to_bits() {
                    scroll.y = to;
                }
            }
        }
        if backs.iter().any(|b| b.screen == root.0) {
            screen.back();
        }
    }
}

/// A button activated (confirm, click) → [`StartPage::activate`].
pub(crate) fn on_start_act(
    activate: On<Activate>,
    acts: Query<&StartAct>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut StartPage>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<StartPageEvent>,
) {
    let Ok(act) = acts.get(activate.entity) else { return };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(root) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else { return };
    let Ok(mut screen) = screens.get_mut(root) else { return };
    if let Some(intent) = screen.activate(act) {
        out.write(StartPageEvent { screen: root, intent });
    }
}

/// A press takes the focus to its button.
pub(crate) fn on_start_press(
    press: On<PointerPress>,
    acts: Query<&StartAct>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut StartPage>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(act) = acts.get(press.entity) else { return };
    if on_target(press.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(press.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
    {
        screen.point_at(act);
    }
}
