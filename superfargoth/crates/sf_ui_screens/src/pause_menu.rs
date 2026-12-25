//! The pause (escape) menu (ui.md "Stock screens") over a view-model the app fills:
//! [`PauseMenuModel`], the entries in order, each enabled or not (the app disables Save during
//! combat, for example). The screen knows nothing about saving, options or quitting: it sends
//! [`PauseMenuEvent`]s and the app opens the save/load or options screen on top, or quits.
//!
//! A column of entries (keyed by [`PauseChoice`]): focus starts on Resume (else the first
//! enabled entry), up and down skip disabled entries (clamped, no wrap), confirm or a click
//! chooses. Main menu and Quit ask first (No focused, the question names the entry); No or Back
//! answers no and returns focus to the entry that asked. Back otherwise means Resume. Resume, chosen or by Back, sends [`PauseChoice::Resume`] and closes
//! the screen; the other choices leave it open (the app closes it when it quits or returns to
//! its main menu, and the save/load or options screen it opens covers it until closed). An app
//! with no main menu leaves Main menu out of its model.
//!
//! The screen covers the whole view, its entries in one column at the left. Under them, smaller and apart, stand the
//! model's [`PauseMenuModel::aside`]: windows of the app the player has no other way to right now (no key or button for the
//! device in hand). What has a key of its own does not belong in this menu.
//!
//! Pause policy: the screen record declares `pause = "WhileOpen"` (ui.md "Screen" records; the
//! demo's `ui.screen` "pause"), so `ScreenStack::pauses_game` is true while it is open; the app
//! pauses its simulation on that, not on this component.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_ui::ScrollPosition;
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ScrollArea};
use sf_ui_bevy::{
    ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiNavEvent, UiOwnsFocus, UiScreenRoot,
};

use crate::keyed::KeyedChildren;
use crate::kit::{EDGE, KEYS_ROOM, small_text};
use crate::labels::ScreenLabels;
use crate::widgets::{
    Question, ScreenColors, button, classes, part, relabel, set_disabled, show, text_px,
};
use crate::{is_target, on_target, screen_of};

/// The column's width (px at the text size 100 %); it stands on the grid of a full screen (`kit`), free of the line of keys.
const COLUMN_WIDTH: f32 = 340.0; // tunables: const (UI layout width, px)
/// Between the entries and those aside, and between the title and the entries (px).
const GROUP_GAP: f32 = 24.0; // tunables: const (UI layout, px)

/// An entry of the pause menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PauseChoice {
    Resume,
    /// Opens the app's level-up screen. Not in [`PauseChoice::ALL`]: the app lists it only while a level is ready
    /// (and its offer rule allows the menu), right after Resume.
    LevelUp,
    /// Opens the app's character window. Not in [`PauseChoice::ALL`]: an app that has one lists it.
    Character,
    /// Opens the app's magic window. Not in [`PauseChoice::ALL`]: an app that has one lists it.
    Magic,
    /// Opens the app's journal. Not in [`PauseChoice::ALL`]: an app that has one lists it.
    Journal,
    /// Opens the app's rest / wait screen (the app closes this menu, then opens it). Not in [`PauseChoice::ALL`]: an app
    /// that has one lists it.
    Rest,
    Save,
    Load,
    /// Opens the app's window of who plays along. Not in [`PauseChoice::ALL`]: an app that has one lists it.
    Others,
    Options,
    /// Back to the app's front end (after a yes/no: unsaved progress is lost).
    MainMenu,
    Quit,
}

impl PauseChoice {
    /// Every always-listed entry, in the default order (the ways out last): what one does with a paused game.
    pub const ALL: [Self; 6] = [
        Self::Resume,
        Self::Save,
        Self::Load,
        Self::Options,
        Self::MainMenu,
        Self::Quit,
    ];

    /// Every entry there is, for [`Self::named`]: one more variant is one more line here.
    const EVERY: [Self; 12] = [
        Self::Resume,
        Self::LevelUp,
        Self::Character,
        Self::Magic,
        Self::Journal,
        Self::Rest,
        Self::Save,
        Self::Load,
        Self::Others,
        Self::Options,
        Self::MainMenu,
        Self::Quit,
    ];

    /// The entry a `ui.menu_entry` record names by its word, which is also its class (`level-up`).
    pub fn named(word: &str) -> Option<Self> {
        Self::EVERY.into_iter().find(|c| c.class() == word)
    }

    /// Choosing it asks yes/no first.
    pub fn asks(self) -> bool {
        matches!(self, Self::MainMenu | Self::Quit)
    }

    fn label(self, labels: &ScreenLabels) -> &str {
        match self {
            Self::Resume => &labels.resume,
            Self::LevelUp => &labels.pause_level_up,
            Self::Character => &labels.pause_character,
            Self::Magic => &labels.pause_magic,
            Self::Journal => &labels.pause_journal,
            Self::Rest => &labels.pause_rest,
            Self::Save => &labels.pause_save,
            Self::Load => &labels.pause_load,
            Self::Others => &labels.pause_others,
            Self::Options => &labels.options,
            Self::MainMenu => &labels.main_menu,
            Self::Quit => &labels.quit,
        }
    }

    /// The entry's own class (`.sf-pause-entry.quit`).
    fn class(self) -> &'static str {
        match self {
            Self::Resume => "resume",
            Self::LevelUp => "level-up",
            Self::Character => "character",
            Self::Magic => "magic",
            Self::Journal => "journal",
            Self::Rest => "rest",
            Self::Save => "save",
            Self::Load => "load",
            Self::Others => "others",
            Self::Options => "options",
            Self::MainMenu => "main-menu",
            Self::Quit => "quit",
        }
    }

    /// The question its choice asks ([`Self::asks`]).
    fn question(self, labels: &ScreenLabels) -> &str {
        match self {
            Self::MainMenu => &labels.confirm_main_menu,
            _ => &labels.confirm_quit,
        }
    }
}

/// One entry as the app lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PauseEntry {
    pub choice: PauseChoice,
    /// Disabled entries are shown (class `disabled`), skipped by navigation and not chosen.
    pub enabled: bool,
}

impl PauseEntry {
    pub fn new(choice: PauseChoice) -> Self {
        Self {
            choice,
            enabled: true,
        }
    }
}

/// The screen's view-model: the entries in display order (a repeated choice is listed once, where it stands first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PauseMenuModel {
    pub entries: Vec<PauseEntry>,
    /// The windows that have no other way in right now, smaller, under the entries. Empty in an app whose windows all have
    /// a key or a button.
    pub aside: Vec<PauseEntry>,
}

impl Default for PauseMenuModel {
    /// Every entry, enabled.
    fn default() -> Self {
        Self {
            entries: PauseChoice::ALL.map(PauseEntry::new).to_vec(),
            aside: Vec::new(),
        }
    }
}

impl PauseMenuModel {
    /// Enables or disables a listed entry.
    pub fn set_enabled(&mut self, choice: PauseChoice, enabled: bool) -> &mut Self {
        for entry in self.entries.iter_mut().chain(&mut self.aside).filter(|e| e.choice == choice) {
            entry.enabled = enabled;
        }
        self
    }

    /// The entry is listed and enabled.
    pub fn is_enabled(&self, choice: PauseChoice) -> bool {
        self.listed()
            .find(|e| e.choice == choice)
            .is_some_and(|e| e.enabled)
    }

    /// Every entry, those aside last.
    fn listed(&self) -> impl Iterator<Item = &PauseEntry> {
        self.entries.iter().chain(&self.aside)
    }

    /// The listed choices in order, each once; those aside last.
    pub fn choices(&self) -> Vec<PauseChoice> {
        let mut out = Vec::with_capacity(self.entries.len() + self.aside.len());
        for entry in self.listed() {
            if !out.contains(&entry.choice) {
                out.push(entry.choice);
            }
        }
        out
    }
}

/// A choice, for the app to carry out. Resume has already closed the screen.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PauseMenuEvent {
    pub screen: Entity,
    pub choice: PauseChoice,
}

/// Where the screen's focus is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PauseMenuFocus {
    #[default]
    Start,
    Entry(PauseChoice),
    /// An answer of the question (Main menu, Quit): yes, no.
    Confirm(usize),
}

/// On a screen root: the pause menu. The app may replace `model` at any time (entries are
/// keyed by choice).
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct PauseMenuScreen {
    pub model: PauseMenuModel,
    focus: PauseMenuFocus,
    /// The entry whose question is up (Main menu, Quit).
    asking: Option<PauseChoice>,
}

impl PauseMenuScreen {
    pub fn new(model: PauseMenuModel) -> Self {
        Self {
            model,
            ..Self::default()
        }
    }

    pub fn focus(&self) -> PauseMenuFocus {
        self.focus
    }

    /// The entry whose question is up, if one is.
    pub fn asking(&self) -> Option<PauseChoice> {
        self.asking
    }

    /// The quit question is up.
    pub fn asking_quit(&self) -> bool {
        self.asking == Some(PauseChoice::Quit)
    }

    /// Choosing an entry: Main menu and Quit ask first; a disabled entry does nothing.
    pub(crate) fn choose(&mut self, choice: PauseChoice) -> Option<PauseChoice> {
        if !self.model.is_enabled(choice) {
            return None;
        }
        if choice.asks() {
            self.asking = Some(choice);
            // No first: a stray confirm never leaves the game.
            self.focus = PauseMenuFocus::Confirm(1);
            return None;
        }
        Some(choice)
    }

    /// Closes the question, focus back on the entry that asked; returns that entry.
    fn answer(&mut self) -> Option<PauseChoice> {
        let asked = self.asking.take();
        if let Some(choice) = asked {
            self.focus = PauseMenuFocus::Entry(choice);
        }
        asked
    }

    /// Where focus lands: Resume, else the first enabled entry.
    fn home(&self) -> PauseMenuFocus {
        if self.model.is_enabled(PauseChoice::Resume) {
            return PauseMenuFocus::Entry(PauseChoice::Resume);
        }
        self.model
            .listed()
            .find(|e| e.enabled)
            .map_or(PauseMenuFocus::Start, |e| PauseMenuFocus::Entry(e.choice))
    }

    /// One focus step: up and down to the next enabled entry, left and right in the question.
    fn step(&self, direction: CompassOctant) -> PauseMenuFocus {
        match (self.focus, direction) {
            (PauseMenuFocus::Confirm(_), CompassOctant::West) => PauseMenuFocus::Confirm(0),
            (PauseMenuFocus::Confirm(_), CompassOctant::East) => PauseMenuFocus::Confirm(1),
            (PauseMenuFocus::Entry(current), CompassOctant::North | CompassOctant::South) => {
                let choices = self.model.choices();
                let Some(at) = choices.iter().position(|c| *c == current) else {
                    return self.focus;
                };
                let enabled = |c: &&PauseChoice| self.model.is_enabled(**c);
                let next = if direction == CompassOctant::South {
                    choices[at + 1..].iter().find(enabled)
                } else {
                    choices[..at].iter().rev().find(enabled)
                };
                next.map_or(self.focus, |c| PauseMenuFocus::Entry(*c))
            }
            _ => self.focus,
        }
    }
}

/// A focusable part of the pause menu.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseMenuPart {
    Entry(PauseChoice),
    Yes,
    No,
}

/// The screen's parts and what they show.
#[derive(Component, Debug)]
pub struct PauseMenuParts {
    entries: KeyedChildren<PauseChoice>,
    aside: KeyedChildren<PauseChoice>,
    aside_list: Entity,
    order: Vec<PauseChoice>,
    /// Whether each entry is shown enabled.
    shown: HashMap<PauseChoice, bool>,
    seen: Option<PauseMenuModel>,
    /// Main menu's or Quit's: yes, no.
    question: Question,
}

impl PauseMenuParts {
    /// The entity of an entry.
    pub fn entry(&self, choice: PauseChoice) -> Option<Entity> {
        self.entries.get(&choice).or_else(|| self.aside.get(&choice))
    }

    /// The entries in display order.
    pub fn order(&self) -> &[PauseChoice] {
        &self.order
    }

    pub fn overlay(&self) -> Entity {
        self.question.overlay
    }

    /// Yes, no.
    pub fn confirm_buttons(&self) -> [Entity; 2] {
        self.question.buttons
    }

    fn target(&self, focus: PauseMenuFocus) -> Option<Entity> {
        match focus {
            PauseMenuFocus::Start => None,
            PauseMenuFocus::Entry(choice) => self.entry(choice),
            PauseMenuFocus::Confirm(i) => self.question.buttons.get(i).copied(),
        }
    }
}

pub(crate) fn spawn_pause_menu(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    roots: Query<Entity, Added<PauseMenuScreen>>,
) {
    for root in &roots {
        commands.entity(root).insert((
            part("sf-pause"),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                padding: UiRect { left: Val::Vw(EDGE[0]), right: Val::Vw(EDGE[0]), top: Val::Vh(EDGE[1]), bottom: text_px(KEYS_ROOM) },
                ..Node::default()
            },
            BackgroundColor(colors.scrim),
        ));
        let column = commands
            .spawn((
                part("sf-pause-column"),
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(GROUP_GAP),
                    width: text_px(COLUMN_WIDTH),
                    max_width: Val::Percent(100.0),
                    max_height: Val::Percent(100.0),
                    overflow: Overflow::scroll_y(),
                    ..Node::default()
                },
                ScrollPosition::default(),
                ScrollArea,
                ChildOf(root),
            ))
            .id();
        commands.spawn((
            small_text("sf-pause-title", labels.pause_title.clone(), &colors),
            ChildOf(column),
        ));
        let mut list = |name, display| {
            let node = Node {
                display,
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                row_gap: Val::Px(4.0),
                ..Node::default()
            };
            commands.spawn((part(name), node, ChildOf(column))).id()
        };
        let entries = list("sf-pause-entries", Display::Flex);
        let aside = list("sf-pause-aside", Display::None);
        let question = Question::spawn(
            &mut commands,
            root,
            [
                "sf-pause-confirm",
                "sf-pause-confirm-text",
                "sf-pause-confirm-choices",
            ],
            [
                ("sf-pause-yes", labels.yes.clone(), PauseMenuPart::Yes),
                ("sf-pause-no", labels.no.clone(), PauseMenuPart::No),
            ],
            &colors,
        );
        commands.entity(root).insert(PauseMenuParts {
            entries: KeyedChildren::new(entries),
            aside: KeyedChildren::new(aside),
            aside_list: aside,
            order: Vec::new(),
            shown: HashMap::new(),
            seen: None,
            question,
        });
    }
}

/// Model → entries (keyed; the enabled state written when it flips), the question and focus.
/// Writes only what changed.
pub(crate) fn sync_pause_menu(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    mut screens: Query<(&UiScreenRoot, &mut PauseMenuScreen, &mut PauseMenuParts)>,
    mut nodes: Query<&mut Node>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let colors = &*colors;
        if parts.seen.as_ref() != Some(&screen.model) {
            let model = screen.model.clone();
            parts.order = model.choices();
            let spawn = |commands: &mut Commands, choice: &PauseChoice| {
                commands
                    .spawn((
                        button("sf-pause-entry", choice.label(&labels).to_owned(), colors),
                        PauseMenuPart::Entry(*choice),
                    ))
                    .id()
            };
            let (main, aside): (Vec<_>, Vec<_>) = parts.order.iter().partition(|c| model.entries.iter().any(|e| e.choice == **c));
            if let Ok(mut node) = nodes.get_mut(parts.aside_list) {
                show(&mut node, !aside.is_empty());
            }
            // An entry that changed its group is another button, drawn again.
            let moved = |c: &PauseChoice| parts.entries.get(c).is_some() != main.contains(c);
            parts.shown.retain(|c, _| parts.order.contains(c) && !moved(c));
            parts.entries.sync(&mut commands, main, spawn);
            parts.aside.sync(&mut commands, aside, spawn);
            for &choice in &parts.order {
                let enabled = model.is_enabled(choice);
                if parts.shown.get(&choice) == Some(&enabled) {
                    continue;
                }
                parts.shown.insert(choice, enabled);
                let Some(entry) = parts.entry(choice) else {
                    continue;
                };
                set_disabled(&mut commands, entry, !enabled);
                commands.entity(entry).insert(classes(
                    "sf-pause-entry",
                    &[(choice.class(), true), ("aside", parts.aside.get(&choice).is_some()), ("disabled", !enabled)],
                ));
                relabel(
                    &mut commands,
                    entry,
                    choice.label(&labels).to_owned(),
                    if enabled { colors.text } else { colors.muted },
                );
            }
            if screen.asking.is_some_and(|c| !model.is_enabled(c)) {
                screen.asking = None;
            }
            parts.seen = Some(model);
        }

        // Focus: the question takes it; otherwise an enabled entry.
        let next = match (screen.asking.is_some(), screen.focus) {
            (true, PauseMenuFocus::Confirm(_)) => screen.focus,
            (true, _) => PauseMenuFocus::Confirm(1),
            (false, PauseMenuFocus::Entry(c)) if screen.model.is_enabled(c) => screen.focus,
            (false, _) => screen.home(),
        };
        if next != screen.focus {
            screen.focus = next;
        }

        let question = screen
            .asking
            .map(|c| c.question(&labels).to_owned())
            .unwrap_or_default();
        parts
            .question
            .set(&mut commands, &mut nodes, question, colors);

        if !is_target(&stack, root) {
            continue;
        }
        if let Some(target) = parts.target(screen.focus)
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

/// Directions move the focus; Back answers no to the question, else resumes (and closes).
pub(crate) fn pause_menu_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut stack: ResMut<ScreenStackRes>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut PauseMenuScreen)>,
    mut out: MessageWriter<PauseMenuEvent>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    for (entity, root, mut screen) in &mut screens {
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            let next = screen.step(nav.direction);
            if next != screen.focus {
                screen.focus = next;
            }
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            if action.action != UiAction::Back {
                continue;
            }
            if screen.asking.is_some() {
                screen.answer();
            } else {
                out.write(PauseMenuEvent {
                    screen: entity,
                    choice: PauseChoice::Resume,
                });
                stack.0.close(root.0.as_str());
            }
        }
    }
}

/// A part activated (confirm, click): choose an entry or answer the question.
pub(crate) fn on_pause_menu_part(
    activate: On<Activate>,
    kinds: Query<&PauseMenuPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<(&UiScreenRoot, &mut PauseMenuScreen)>,
    mut stack: ResMut<ScreenStackRes>,
    mut out: MessageWriter<PauseMenuEvent>,
) {
    let Ok(kind) = kinds.get(activate.entity) else {
        return;
    };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok((root, mut screen)) = screens.get_mut(entity) else {
        return;
    };
    let choice = match *kind {
        PauseMenuPart::Yes if screen.asking.is_some() => screen.answer(),
        PauseMenuPart::No if screen.asking.is_some() => {
            screen.answer();
            None
        }
        // The question is modal.
        _ if screen.asking.is_some() => None,
        PauseMenuPart::Entry(choice) => {
            if screen.model.is_enabled(choice) {
                screen.focus = PauseMenuFocus::Entry(choice);
            }
            screen.choose(choice)
        }
        PauseMenuPart::Yes | PauseMenuPart::No => None,
    };
    if let Some(choice) = choice {
        if choice == PauseChoice::Resume {
            stack.0.close(root.0.as_str());
        }
        out.write(PauseMenuEvent {
            screen: entity,
            choice,
        });
    }
}
