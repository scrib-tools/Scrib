//! The talk screen (ui.md "Dialogue window view-model", "Dialogue hyperlinks") over
//! `sf_rpg_ui::DialogueView`.
//!
//! The game spawns a screen root with a [`DialogueScreen`] holding the view, feeds the view
//! from its session (`apply_outputs`, `apply_events`, `refresh`) and applies the
//! [`DialogueRequestEvent`]s this screen sends. Parts, all keyed so a new line, a restyled link
//! or a topic that appears touches only its own entities:
//!
//! - the scrollback: one entry per `Entry` (topic heading, then one `Text` with a `TextSpan`
//!   per run; link spans are clickable and hoverable through span picking), the player's
//!   echoed choices and journal notices;
//! - at the right what one can say: the host's action buttons as a line of words (`disabled`, `submenu` and
//!   `selected` classes), under it the choices and rule options, numbered (keys 1-9 pick them), the topic list
//!   (sorted rows, `new` and `disabled` classes) and Goodbye. An open submenu takes the place of the lists. What
//!   cannot be said now is not there;
//! - beside the speaker's name, how much they like the player ([`DialogueView::standing`]): a bar and its number,
//!   only to look at; nothing, and no gap, without one.
//!
//! The screen fills the window; its ground is dark behind the words (left) and the answers (right) and clear in the
//! middle, where the person stands (`superfargoth/docs/specs/ui-style.md`).
//!
//! Focus is the view's: up/down move in a region, left and right along the buttons, left from there or from the list
//! enters the text's link cursor, right returns to the list. The focused link gets a background (spans have no focus of
//! their own); everything else mirrors into `InputFocus`, so CSS `:focus` and confirm work.

use std::collections::HashMap;

use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_input::ButtonInput;
use bevy_input::keyboard::KeyCode;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_picking::Pickable;
use bevy_picking::events::{PointerClick, PointerOut, PointerOver};
use bevy_text::{TextBackgroundColor, TextColor, TextSpan};
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, ScrollPosition, UiGlobalTransform};
use bevy_ui_widgets::{Activate, ScrollArea};
use sf_rpg::RecordId;
use sf_rpg_ui::{
    ActionId, DialogueAction, DialogueFocus, DialogueMode, DialogueNav, DialogueRequest, DialogueView, Entry,
    EntryId, EntryKind, LinkState, Standing, fill, interjection_line,
};
use sf_ui_bevy::{
    ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiNavEvent, UiOwnsFocus, UiScreenRoot,
};

use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::kit::{GAP, Row, SMALL, full_screen, tab, tabs};
use crate::widgets::{
    ScreenColors, StatBar, breaks_words, classes, label, label_in, line, part, part_as, part_with, relabel, role,
    set_disabled, show, spawn_bar_in, text_px,
};
use crate::{is_target, screen_of};

/// On a screen root: the dialogue window over its view.
#[derive(Component)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct DialogueScreen {
    pub view: DialogueView,
}

impl DialogueScreen {
    pub fn new(view: DialogueView) -> Self {
        Self { view }
    }
}

/// A request from the player for the host (apply it to the session, feed the view).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct DialogueRequestEvent {
    /// The screen root it came from.
    pub screen: Entity,
    pub request: DialogueRequest,
}

/// What activating or hovering a part targets.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct DialogueTarget(pub DialogueFocus);

/// The window's parts and what they show.
#[derive(Component, Debug)]
pub struct DialogueParts {
    speaker: Entity,
    standing: StandingParts,
    log: Entity,
    entries: KeyedChildren<EntryId>,
    shown: HashMap<EntryId, EntryKind>,
    links: HashMap<(EntryId, usize), Entity>,
    /// What scrolls at the right: the buttons, and under them the answers and topics or the open submenu.
    said: Entity,
    actions: KeyedChildren<ActionId>,
    /// Per button: label, live, has a submenu, that is open (what it was last drawn with).
    action_shown: HashMap<ActionId, (String, [bool; 3])>,
    submenu: Option<SubmenuParts>,
    topics: KeyedChildren<RecordId>,
    topic_shown: HashMap<RecordId, (u64, Entity)>,
    choices: KeyedChildren<(usize, String)>,
    /// Rule options (DQ-42): index, text, pickable.
    options: KeyedChildren<(usize, String, bool)>,
    goodbye: Entity,
    lit_link: Option<Entity>,
    seen: Option<u64>,
    scroll_to: Option<EntryId>,
}

impl DialogueParts {
    /// The scrollback entry entity of a view entry.
    pub fn entry(&self, id: EntryId) -> Option<Entity> {
        self.entries.get(&id)
    }

    /// Scrollback entries in order.
    pub fn entries(&self) -> impl Iterator<Item = (EntryId, Entity)> + '_ {
        self.entries.iter().map(|(k, e)| (*k, e))
    }

    /// The span of a link run.
    pub fn link(&self, entry: EntryId, run: usize) -> Option<Entity> {
        self.links.get(&(entry, run)).copied()
    }

    /// The button of an action.
    pub fn action(&self, action: &ActionId) -> Option<Entity> {
        self.actions.get(action)
    }

    /// Action buttons in display order.
    pub fn actions(&self) -> impl Iterator<Item = (&ActionId, Entity)> {
        self.actions.iter()
    }

    /// The page of the open submenu, if one is open.
    pub fn submenu(&self) -> Option<Entity> {
        self.submenu.as_ref().map(|s| s.page)
    }

    /// The row of an option of the open submenu.
    pub fn submenu_option(&self, option: &ActionId) -> Option<Entity> {
        self.submenu
            .as_ref()?
            .options
            .iter()
            .find(|(id, _)| id == option)
            .map(|(_, e)| *e)
    }

    pub fn topic(&self, topic: &RecordId) -> Option<Entity> {
        self.topics.get(topic)
    }

    /// Topic rows in display order.
    pub fn topics(&self) -> impl Iterator<Item = (&RecordId, Entity)> {
        self.topics.iter()
    }

    pub fn choice(&self, index: usize) -> Option<Entity> {
        self.choices
            .iter()
            .find(|((i, _), _)| *i == index)
            .map(|(_, e)| e)
    }

    /// The row of a rule option ([`DialogueView::options`] index).
    pub fn option(&self, index: usize) -> Option<Entity> {
        self.options
            .iter()
            .find(|((i, _, _), _)| *i == index)
            .map(|(_, e)| e)
    }

    pub fn goodbye(&self) -> Entity {
        self.goodbye
    }

    /// The row under the name with the speaker's standing (hidden without one), its bar and its number.
    pub fn standing(&self) -> [Entity; 3] {
        [self.standing.row, self.standing.bar, self.standing.number]
    }

    pub fn log(&self) -> Entity {
        self.log
    }

    /// The part a focus shows on (`None` for a link: spans take no focus).
    fn focus_entity(&self, focus: &DialogueFocus) -> Option<Entity> {
        match focus {
            DialogueFocus::Topic(t) => self.topic(t),
            DialogueFocus::Choice(i) => self.choice(*i),
            DialogueFocus::Option(i) => self.option(*i),
            DialogueFocus::Goodbye => Some(self.goodbye),
            DialogueFocus::Link { .. } => None,
            DialogueFocus::Action(a) => self.action(a),
            DialogueFocus::SubAction(o) => self.submenu_option(o),
        }
    }
}

/// How much the speaker likes the player: a row with a bar and the number in text.
#[derive(Clone, Copy, Debug)]
struct StandingParts {
    row: Entity,
    bar: Entity,
    number: Entity,
}

/// The standing as its bar's value (an empty one while nothing shows).
fn standing_bar(standing: Option<Standing>) -> StatBar {
    #[allow(clippy::cast_precision_loss)] // a scale of points
    let part = |of: fn(Standing) -> u32| standing.map_or(0.0, |s| of(s) as f32);
    StatBar { current: part(Standing::value), max: part(Standing::highest), kind: String::new() }
}

/// Spawns the standing's row under `parent`, hidden. The fill is the text's colour, not a health bar's.
fn spawn_standing(commands: &mut Commands, parent: Entity, colors: &ScreenColors) -> StandingParts {
    let row = commands
        .spawn((
            part("sf-dialogue-standing"),
            Node { display: Display::None, ..line() },
            ChildOf(parent),
        ))
        .id();
    let bar = spawn_bar_in(commands, row, "sf-dialogue-standing-bar", standing_bar(None), colors.text, colors);
    let number = commands.spawn((label("sf-dialogue-standing-number", "", colors), ChildOf(row))).id();
    commands.entity(row).insert_recursive::<Children>(Pickable::IGNORE);
    StandingParts { row, bar, number }
}

/// The open submenu as drawn: the action it shows (options included), redrawn whole when
/// that changes.
#[derive(Debug)]
struct SubmenuParts {
    shown: DialogueAction,
    page: Entity,
    options: Vec<(ActionId, Entity)>,
}

/// Spawns `action`'s options as a page of the right column, where the topics stood: a row each, its value at the right.
fn spawn_submenu(commands: &mut Commands, parent: Entity, action: &DialogueAction, colors: &ScreenColors) -> SubmenuParts {
    let page = commands.spawn((part("sf-dialogue-submenu"), Node { flex_shrink: 0.0, ..stacked(0.0) }, ChildOf(parent))).id();
    let mut options = Vec::with_capacity(action.submenu.len());
    for option in &action.submenu {
        let line = row(commands, page, "sf-dialogue-submenu-option", option.label.clone(), option.value.clone(), colors);
        commands.entity(line.button).insert((
            DialogueTarget(DialogueFocus::SubAction(option.id.clone())),
            classes("sf-dialogue-submenu-option", &[(role::ROW, true), ("disabled", !option.enabled)]),
        ));
        set_disabled(commands, line.button, !option.enabled);
        if !option.enabled {
            relabel(commands, line.button, option.label.clone(), colors.muted);
        }
        options.push((option.id.clone(), line.button));
    }
    SubmenuParts { shown: action.clone(), page, options }
}

/// [`crate::kit::row`], its words as wide as the row leaves them: at their own width words that may break anywhere are measured one
/// letter wide.
fn row(commands: &mut Commands, parent: Entity, name: &'static str, text: impl Into<String>, value: impl Into<String>, colors: &ScreenColors) -> Row {
    let row = crate::kit::row(commands, parent, name, text, value, colors);
    commands.entity(row.label).insert(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..Node::default() });
    row
}

/// A column as high as its rows, less where there is no room: then it scrolls.
fn scrolled() -> Node {
    Node { min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), ..stacked(0.0) }
}

/// A column with `gap` between its parts.
fn stacked(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: text_px(gap), ..Node::default() }
}

/// The width of the words and of what one can say, percent of the body; between them the person one talks to stays in sight.
const SHARES: [f32; 2] = [38.0, 36.0]; // tunables: const (layout)
/// Where the ground ends at the left, is gone, begins again and is whole at the right, percent of the window. A theme draws its own.
const CLEAR: [f32; 4] = [41.0, 47.0, 53.0, 59.0]; // tunables: const (layout, fits `SHARES`)

/// The ground: dark behind both columns, nothing in the middle.
fn ground(color: Color) -> BackgroundGradient {
    let none = color.with_alpha(0.0);
    let stops = [(color, CLEAR[0]), (none, CLEAR[1]), (none, CLEAR[2]), (color, CLEAR[3])];
    let stops = stops.into_iter().map(|(color, at)| ColorStop::new(color, Val::Percent(at))).collect();
    LinearGradient::new(LinearGradient::TO_RIGHT, stops).into()
}

pub(crate) fn spawn_dialogue(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    roots: Query<(Entity, &DialogueScreen), Added<DialogueScreen>>,
) {
    for (root, screen) in &roots {
        let frame = full_screen(&mut commands, root, "sf-dialogue", screen.view.speaker(), &colors);
        commands.entity(root).remove::<BackgroundColor>().insert(ground(colors.scrim));
        // The name stands over the words, not over the person, and takes no height from the answers.
        let main = Node { width: Val::Percent(SHARES[0]), min_height: Val::Px(0.0), ..stacked(GAP[2]) };
        let main = commands.spawn((part("sf-dialogue-main"), main, ChildOf(frame.body))).id();
        let head = Node { flex_shrink: 0.0, flex_wrap: FlexWrap::Wrap, align_items: AlignItems::Center, column_gap: text_px(GAP[2]), ..Node::default() };
        commands.entity(frame.head).insert((head, ChildOf(main)));
        let standing = spawn_standing(&mut commands, frame.head, &colors);
        commands.entity(frame.body).insert(Node {
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_height: Val::Px(0.0),
            justify_content: JustifyContent::SpaceBetween,
            ..Node::default()
        });
        let log = Node { row_gap: text_px(GAP[2]), ..scrolled() };
        let log = commands.spawn((part("sf-dialogue-log"), log, ScrollArea, ChildOf(main))).id();
        let side = Node { width: Val::Percent(SHARES[1]), min_height: Val::Px(0.0), ..stacked(GAP[2]) };
        let side = commands.spawn((part("sf-dialogue-side"), side, ChildOf(frame.body))).id();
        // All but Goodbye scrolls together, so large words leave the topics their room.
        let list = Node { row_gap: text_px(GAP[2]), ..scrolled() };
        let said = commands.spawn((part("sf-dialogue-list"), list, ScrollArea, ScrollPosition::default(), ChildOf(side))).id();
        crate::scroll_mark::spawn(&mut commands, said, &colors);
        // The buttons: a line of words over what one can say, as the pages of a screen.
        let actions = tabs(&mut commands, said, "sf-dialogue-actions");
        commands.entity(actions).entry::<Node>().and_modify(|mut node| node.flex_shrink = 0.0);
        let group = |commands: &mut Commands, name: &'static str| {
            commands.spawn((part(name), Node { flex_shrink: 0.0, ..stacked(0.0) }, ChildOf(said))).id()
        };
        let choices = group(&mut commands, "sf-dialogue-choices");
        let options = group(&mut commands, "sf-dialogue-options");
        let topics = group(&mut commands, "sf-dialogue-topics");
        let goodbye = row(&mut commands, side, "sf-dialogue-goodbye", labels.goodbye.clone(), "", &colors).button;
        commands.entity(goodbye).insert(DialogueTarget(DialogueFocus::Goodbye));
        commands.entity(root).insert(DialogueParts {
            speaker: frame.title,
            standing,
            log,
            entries: KeyedChildren::new(log),
            shown: HashMap::new(),
            links: HashMap::new(),
            said,
            actions: KeyedChildren::new(actions),
            action_shown: HashMap::new(),
            submenu: None,
            topics: KeyedChildren::new(topics),
            topic_shown: HashMap::new(),
            choices: KeyedChildren::new(choices),
            options: KeyedChildren::new(options),
            goodbye,
            lit_link: None,
            seen: None,
            scroll_to: None,
        });
    }
}

fn link_color(state: LinkState, colors: &ScreenColors) -> Color {
    match state {
        LinkState::New => colors.new,
        LinkState::Known => colors.link,
        LinkState::Unavailable => colors.unavailable,
    }
}

/// A side note of the log: the smallest size, in `color`.
fn small(name: &'static str, text: impl Into<String>, color: Color, colors: &ScreenColors) -> impl Bundle {
    (part_as(name, role::SMALL), Text::new(text), colors.font(SMALL), TextColor(color), breaks_words())
}

/// Spawns an entry's content under `parent` (an entry node), recording link spans.
fn spawn_entry_content(
    commands: &mut Commands,
    parent: Entity,
    entry: &Entry,
    colors: &ScreenColors,
    labels: &ScreenLabels,
    links: &mut HashMap<(EntryId, usize), Entity>,
) {
    match &entry.kind {
        EntryKind::Line(line) => {
            if let Some(heading) = &line.heading {
                commands.spawn((
                    small("sf-dialogue-heading", heading.clone(), colors.muted, colors),
                    ChildOf(parent),
                ));
            }
            let text = commands
                .spawn((
                    part("sf-dialogue-text"),
                    Text::new(""),
                    breaks_words(),
                    colors.font(1.0),
                    TextColor(colors.text),
                    ChildOf(parent),
                ))
                .id();
            for (i, run) in line.runs.iter().enumerate() {
                let mut span = commands.spawn((
                    TextSpan::new(run.text.clone()),
                    colors.font(1.0),
                    ChildOf(text),
                ));
                // A name the speaker has nothing on reads as plain text (OpenMW seeds its
                // keyword search with the speaker's topics only, mwgui/dialogue.cpp:634).
                match run.link.as_ref().filter(|l| l.state != LinkState::Unavailable) {
                    Some(topic_link) => {
                        let state = if topic_link.state == LinkState::New {
                            "new"
                        } else {
                            "known"
                        };
                        span.insert((
                            part_with(
                                "sf-dialogue-link",
                                classes("sf-dialogue-link", &[(state, true)]),
                            ),
                            TextColor(link_color(topic_link.state, colors)),
                            DialogueTarget(DialogueFocus::Link {
                                entry: entry.id,
                                run: i,
                            }),
                        ));
                        links.insert((entry.id, i), span.id());
                    }
                    None => {
                        span.insert(TextColor(colors.text));
                    }
                }
            }
        }
        EntryKind::Chosen { label: chosen } => {
            commands.spawn((
                label_in("sf-dialogue-chosen", chosen.clone(), colors.muted, colors),
                breaks_words(),
                ChildOf(parent),
            ));
        }
        EntryKind::JournalUpdated { .. } => {
            commands.spawn((
                small("sf-dialogue-notice", labels.journal_updated.clone(), colors.new, colors),
                ChildOf(parent),
            ));
        }
        EntryKind::Notice { text } => {
            commands.spawn((
                small("sf-dialogue-notice", text.clone(), colors.new, colors),
                ChildOf(parent),
            ));
        }
        EntryKind::Interjection { skill, text } => {
            commands.spawn((
                label_in(
                    "sf-dialogue-interjection",
                    interjection_line(&labels.interjection, skill, text),
                    colors.link,
                    colors,
                ),
                breaks_words(),
                ChildOf(parent),
            ));
        }
    }
}

fn entry_class(kind: &EntryKind) -> &'static str {
    match kind {
        EntryKind::Line(_) => "line",
        EntryKind::Chosen { .. } => "chosen",
        EntryKind::JournalUpdated { .. } | EntryKind::Notice { .. } => "notice",
        EntryKind::Interjection { .. } => "interjection",
    }
}

/// The view → the window, when its version changed: keyed entries, topics and choices, mode
/// classes, the lit link and `InputFocus`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn sync_dialogue(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    stack: Res<ScreenStackRes>,
    mut screens: Query<(
        Entity,
        &UiScreenRoot,
        &mut DialogueScreen,
        &mut DialogueParts,
    )>,
    mut nodes: Query<(&mut Node, Option<&mut StatBar>)>,
    mut focus: ResMut<InputFocus>,
) {
    for (root_entity, root, mut screen, mut parts) in &mut screens {
        // A window taken off the stack this frame (goodbye, Back) may be despawned by the game's
        // commands before ours apply: leave it alone so no command targets a despawned entity.
        if !stack.0.is_open(root.0.as_str()) {
            continue;
        }
        let parts = &mut *parts;
        // The scroll request is taken for `scroll_dialogue` and the topics are put in order: no change of the talk.
        let view = &mut screen.bypass_change_detection().view;
        if let Some(entry) = view.take_scroll_request() {
            parts.scroll_to = Some(entry);
        }
        let version = view.version();
        if parts.seen != Some(version) {
            parts.seen = Some(version);
            let colors = &*colors;
            commands
                .entity(parts.speaker)
                .insert(Text::new(view.speaker()));
            let standing = view.standing();
            if let Ok((mut node, _)) = nodes.get_mut(parts.standing.row) {
                show(&mut node, standing.is_some());
            }
            if let Ok((_, Some(mut bar))) = nodes.get_mut(parts.standing.bar) {
                bar.set_if_neq(standing_bar(standing));
            }
            if let Some(s) = standing {
                let (value, highest) = (s.value().to_string(), s.highest().to_string());
                let text = fill(&labels.standing, &[("value", &value), ("highest", &highest)]);
                commands.entity(parts.standing.number).insert(Text::new(text));
            }
            commands
                .entity(root_entity)
                .insert(classes("sf-dialogue", &[(role::SCREEN, true), (view.mode().as_str(), true)]));
            // Only what can be said now stands there.
            let talking = view.mode() == DialogueMode::Talking;
            let submenu = view.submenu().is_some();
            let shown = [
                (parts.actions.parent(), talking && !view.actions().is_empty()),
                (parts.choices.parent(), !view.choices().is_empty()),
                (parts.options.parent(), talking && !submenu && !view.options().is_empty()),
                (parts.topics.parent(), talking && !submenu),
                (parts.goodbye, view.can_goodbye() && !submenu),
            ];
            for (part, on) in shown {
                if let Ok((mut node, _)) = nodes.get_mut(part) {
                    show(&mut node, on);
                }
            }

            // Scrollback: new entries spawn, trimmed ones go, changed ones redraw inside.
            let ids: Vec<EntryId> = view.entries().map(|e| e.id).collect();
            parts
                .entries
                .sync(&mut commands, ids.iter().copied(), |commands, id| {
                    commands
                        .spawn((
                            part("sf-dialogue-entry"),
                            Node {
                                flex_shrink: 0.0,
                                ..stacked(GAP[0])
                            },
                            DialogueEntry(*id),
                        ))
                        .id()
                });
            parts.shown.retain(|id, _| ids.contains(id));
            parts.links.retain(|(id, _), _| ids.contains(id));
            for entry in view.entries() {
                if parts.shown.get(&entry.id) == Some(&entry.kind) {
                    continue;
                }
                let Some(node) = parts.entries.get(&entry.id) else {
                    continue;
                };
                if parts.shown.contains_key(&entry.id) {
                    commands.entity(node).despawn_related::<Children>();
                    parts.links.retain(|(id, _), _| *id != entry.id);
                }
                commands.entity(node).insert(classes(
                    "sf-dialogue-entry",
                    &[(entry_class(&entry.kind), true)],
                ));
                spawn_entry_content(
                    &mut commands,
                    node,
                    entry,
                    colors,
                    &labels,
                    &mut parts.links,
                );
                parts.shown.insert(entry.id, entry.kind.clone());
            }

            // Action buttons, in the host's order; a button redraws when its label or state
            // changes.
            let action_ids: Vec<ActionId> = view.actions().iter().map(|a| a.id.clone()).collect();
            let actions_line = parts.actions.parent();
            parts
                .actions
                .sync(&mut commands, action_ids.iter().cloned(), |commands, id| {
                    let button = tab(commands, actions_line, "sf-dialogue-action", "", false, colors);
                    // A long word breaks inside the column.
                    commands.entity(button).queue(|mut tab: EntityWorldMut| {
                        if let Some(mut node) = tab.get_mut::<Node>() {
                            (node.flex_shrink, node.min_width) = (1.0, Val::Px(0.0));
                            node.max_width = Val::Percent(100.0);
                        }
                        if let Some(words) = tab.get::<Children>().and_then(|c| c.first().copied()) {
                            tab.world_scope(|world| {
                                world.entity_mut(words).insert(breaks_words());
                            });
                        }
                    });
                    commands
                        .entity(button)
                        .insert(DialogueTarget(DialogueFocus::Action(id.clone())));
                    button
                });
            parts.action_shown.retain(|id, _| action_ids.contains(id));
            for action in view.actions() {
                let Some(button) = parts.actions.get(&action.id) else {
                    continue;
                };
                let live = action.is_live();
                let has_submenu = !action.submenu.is_empty();
                let open = view.submenu().is_some_and(|s| s.id == action.id);
                let shown = (action.label.clone(), [live, has_submenu, open]);
                if parts.action_shown.get(&action.id) == Some(&shown) {
                    continue;
                }
                commands.entity(button).insert(classes(
                    "sf-dialogue-action",
                    &[(role::TAB, true), ("disabled", !live), ("submenu", has_submenu), ("selected", open)],
                ));
                set_disabled(&mut commands, button, !live);
                let color = if live { colors.text } else { colors.muted };
                relabel(&mut commands, button, action.label.clone(), color);
                parts.action_shown.insert(action.id.clone(), shown);
            }

            // The open submenu, redrawn whole when its action or options change.
            let open = view.submenu();
            if parts.submenu.as_ref().map(|s| &s.shown) != open {
                if let Some(old) = parts.submenu.take() {
                    commands.entity(old.page).despawn();
                }
                parts.submenu =
                    open.map(|action| spawn_submenu(&mut commands, parts.said, action, colors));
            }

            // Topic list, sorted by the view; rows redraw on their row version.
            let order = view.topic_order().to_vec();
            let list = parts.topics.parent();
            parts
                .topics
                .sync(&mut commands, order.iter().cloned(), |commands, topic| {
                    let row = row(commands, list, "sf-dialogue-topic", "", "", colors).button;
                    commands
                        .entity(row)
                        .insert(DialogueTarget(DialogueFocus::Topic(topic.clone())));
                    row
                });
            parts.topic_shown.retain(|t, _| order.contains(t));
            for topic in &order {
                let (Some(row), Some(data), Some(row_version)) = (
                    parts.topics.get(topic),
                    view.topics().get(topic),
                    view.topics().row_version(topic),
                ) else {
                    continue;
                };
                if parts
                    .topic_shown
                    .get(topic)
                    .is_some_and(|(v, _)| *v == row_version)
                {
                    continue;
                }
                parts.topic_shown.insert(topic.clone(), (row_version, row));
                commands.entity(row).insert(classes(
                    "sf-dialogue-topic",
                    &[(role::ROW, true), ("new", data.new), ("disabled", !data.enabled)],
                ));
                set_disabled(&mut commands, row, !data.enabled);
                // What was heard steps back, what is new stands out.
                let color = if data.enabled && data.new { colors.text } else { colors.muted };
                relabel(&mut commands, row, data.name.clone(), color);
            }

            // Choices, numbered.
            let list = parts.choices.parent();
            let choices: Vec<(usize, String)> = view
                .choices()
                .iter()
                .enumerate()
                .map(|(i, c)| (i, c.label.clone()))
                .collect();
            parts
                .choices
                .sync(&mut commands, choices, |commands, (i, text)| {
                    let row = row(commands, list, "sf-dialogue-choice", format!("{}. {text}", i + 1), "", colors).button;
                    commands
                        .entity(row)
                        .insert(DialogueTarget(DialogueFocus::Choice(*i)));
                    row
                });
            // Rule options (DQ-42), numbered after any choices; locked ones greyed.
            let list = parts.options.parent();
            let options: Vec<(usize, String, bool)> = if view.mode() == DialogueMode::Talking {
                view.options()
                    .iter()
                    .enumerate()
                    .map(|(i, o)| (i, o.text(), o.enabled))
                    .collect()
            } else {
                Vec::new()
            };
            parts
                .options
                .sync(&mut commands, options, |commands, (i, text, enabled)| {
                    let color = if *enabled { colors.text } else { colors.muted };
                    let row = row(commands, list, "sf-dialogue-option", format!("{}. {text}", i + 1), "", colors).button;
                    commands.entity(row).insert(classes(
                        "sf-dialogue-option",
                        &[(role::ROW, true), ("disabled", !*enabled)],
                    ));
                    set_disabled(commands, row, !*enabled);
                    relabel(commands, row, format!("{}. {text}", i + 1), color);
                    commands
                        .entity(row)
                        .insert(DialogueTarget(DialogueFocus::Option(*i)));
                    row
                });
            set_disabled(&mut commands, parts.goodbye, !view.can_goodbye());
            commands.entity(parts.goodbye).insert(classes(
                "sf-dialogue-goodbye",
                &[(role::ROW, true), ("disabled", !view.can_goodbye())],
            ));
        }

        // The link cursor: a background on its span.
        let lit = match view.focus() {
            Some(DialogueFocus::Link { entry, run }) => parts.link(*entry, *run),
            _ => None,
        };
        if lit != parts.lit_link {
            if let Some(old) = parts.lit_link {
                commands.entity(old).try_remove::<TextBackgroundColor>();
            }
            if let Some(new) = lit {
                commands
                    .entity(new)
                    .insert(TextBackgroundColor(colors.highlight));
            }
            parts.lit_link = lit;
        }
        if is_target(&stack, root) {
            let wanted = view.focus().and_then(|f| parts.focus_entity(f));
            if focus.get() != wanted {
                match wanted {
                    Some(e) => focus.set(e, FocusCause::Navigated),
                    None => focus.clear(),
                }
            }
        }
    }
}

/// On a scrollback entry node.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogueEntry(pub EntryId);

/// Run condition: an entry waits to be scrolled to (until it is laid out).
pub(crate) fn scrolls(screens: Query<&DialogueParts>) -> bool {
    screens.iter().any(|parts| parts.scroll_to.is_some())
}

/// Scrolls the log to a requested entry once it is laid out: its top to the viewport top.
pub(crate) fn scroll_dialogue(
    mut screens: Query<&mut DialogueParts>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut scrolls: Query<&mut ScrollPosition>,
) {
    for mut parts in &mut screens {
        let Some(id) = parts.scroll_to else {
            continue;
        };
        let Some(entry) = parts.entry(id) else {
            parts.scroll_to = None;
            continue;
        };
        let (Ok((node, at)), Ok((log, log_at))) = (nodes.get(entry), nodes.get(parts.log)) else {
            continue;
        };
        if node.size().y <= 0.0 {
            continue; // not laid out yet
        }
        let top = at.translation.y - node.size().y / 2.0;
        let log_top = log_at.translation.y - log.size().y / 2.0;
        if let Ok(mut pos) = scrolls.get_mut(parts.log) {
            // bevy_ui clamps to the content during layout.
            pos.y = (pos.y + (top - log_top) * log.inverse_scale_factor()).max(0.0);
        }
        parts.scroll_to = None;
    }
}

impl DialogueScreen {
    /// What the buttons do now (`legend.rs`; checked against `DialogueView::nav`).
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels) -> Words {
        let submenu = self.view.submenu().is_some();
        words([
            (self.view.focus().is_some(), UiAction::Confirm, &own.select),
            (submenu, UiAction::Back, &labels.back),
            // Not while an answer is due.
            (!submenu && self.view.can_goodbye(), UiAction::Back, &labels.goodbye),
        ])
    }
}

/// Run condition: a digit may answer. Of any key: the input looks which.
pub(crate) fn digit_pressed(keys: Option<Res<ButtonInput<KeyCode>>>) -> bool {
    keys.is_some_and(|keys| keys.get_just_pressed().len() > 0)
}

/// Directions, back, link confirm and the number keys → the view; requests out.
pub(crate) fn dialogue_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    stack: Res<ScreenStackRes>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut DialogueScreen)>,
    mut out: MessageWriter<DialogueRequestEvent>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    for (entity, root, mut screen) in &mut screens {
        let view = &mut screen.view;
        let mut send = |request: Option<DialogueRequest>| {
            if let Some(request) = request {
                out.write(DialogueRequestEvent {
                    screen: entity,
                    request,
                });
            }
        };
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            let nav = match nav.direction {
                CompassOctant::North => DialogueNav::Prev,
                CompassOctant::South => DialogueNav::Next,
                CompassOctant::West => DialogueNav::PrevRegion,
                CompassOctant::East => DialogueNav::NextRegion,
                _ => continue,
            };
            send(view.nav(nav));
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            match action.action {
                UiAction::Back => send(view.nav(DialogueNav::Back)),
                // Other targets are buttons: the router's confirm activates them.
                UiAction::Confirm if matches!(view.focus(), Some(DialogueFocus::Link { .. })) => {
                    send(view.nav(DialogueNav::Confirm));
                }
                _ => {}
            }
        }
        // Numbered choices (BG3, Disco Elysium): 1-9 while choosing, else the rule options.
        if is_target(&stack, root)
            && (!view.choices().is_empty() || !view.options().is_empty())
            && let Some(keys) = &keys
        {
            const DIGITS: [KeyCode; 9] = [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
                KeyCode::Digit6,
                KeyCode::Digit7,
                KeyCode::Digit8,
                KeyCode::Digit9,
            ];
            for (i, key) in DIGITS.iter().enumerate() {
                if keys.just_pressed(*key) {
                    let target = if view.choices().is_empty() {
                        DialogueFocus::Option(i)
                    } else {
                        DialogueFocus::Choice(i)
                    };
                    send(view.activate(target));
                }
            }
        }
    }
}

/// A topic row, choice, goodbye, action button or submenu option activated (click, confirm).
pub(crate) fn on_dialogue_button(
    activate: On<Activate>,
    targets: Query<&DialogueTarget>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut DialogueScreen>,
    mut out: MessageWriter<DialogueRequestEvent>,
) {
    let Ok(DialogueTarget(target)) = targets.get(activate.entity) else {
        return;
    };
    activate_target(activate.entity, target, &parents, &mut screens, &mut out);
}

fn activate_target(
    entity: Entity,
    target: &DialogueFocus,
    parents: &Query<&ChildOf>,
    screens: &mut Query<&mut DialogueScreen>,
    out: &mut MessageWriter<DialogueRequestEvent>,
) {
    let Some(screen) = screen_of(entity, parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut s) = screens.get_mut(screen) else {
        return;
    };
    if let Some(request) = s.view.activate(target.clone()) {
        out.write(DialogueRequestEvent { screen, request });
    }
}

/// A click on a link span (span-level text picking).
pub(crate) fn on_link_click(
    mut click: On<PointerClick>,
    targets: Query<&DialogueTarget>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut DialogueScreen>,
    mut out: MessageWriter<DialogueRequestEvent>,
) {
    let Ok(DialogueTarget(target @ DialogueFocus::Link { .. })) = targets.get(click.entity) else {
        return;
    };
    click.propagate(false);
    activate_target(click.entity, target, &parents, &mut screens, &mut out);
}

/// Hover moves the view's focus (links and rows alike).
pub(crate) fn on_dialogue_hover(
    over: On<PointerOver>,
    targets: Query<&DialogueTarget>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut DialogueScreen>,
) {
    let Ok(DialogueTarget(target)) = targets.get(over.entity) else {
        return;
    };
    let Some(screen) = screen_of(over.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(mut s) = screens.get_mut(screen) {
        s.view.set_focus(target.clone());
    }
}

/// The pointer leaving a lit link puts it out (BG-47): the focus goes back to the list.
pub(crate) fn on_dialogue_unhover(
    out: On<PointerOut>,
    targets: Query<&DialogueTarget>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut DialogueScreen>,
) {
    let Ok(DialogueTarget(target)) = targets.get(out.entity) else {
        return;
    };
    let Some(screen) = screen_of(out.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(mut s) = screens.get_mut(screen) {
        s.view.pointer_left(target);
    }
}
