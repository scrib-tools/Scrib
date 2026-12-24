//! The death screen (`superfargoth/docs/specs/player-death.md`): over a full-screen backdrop
//! that the app fades in ([`DeathScreenModel::fade`], 0..1, from `sf_death_bevy::PlayerDeath`),
//! one column at the left, as the pause menu's: a title and the entries Load most recent save (only with a save; a small line
//! directly under it names that save, the app's text), then those the app offers
//! ([`DeathScreenModel::offers`]; Choose a save and Main menu, or Come back in a game where the dead
//! return). The screen knows nothing about saves or the world: it sends [`DeathScreenEvent`]s and the
//! app loads, opens the save/load screen, leaves the world or puts the player back.
//!
//! The column appears when the backdrop is full; before that nothing takes
//! input. Focus starts on the first entry; up and down move it (clamped); confirm or a click
//! chooses. Back does nothing (there is no game to go back to), and nothing closes the screen on
//! a timer (Xbox Accessibility Guideline 116); the app closes it when the player is back.

use bevy_color::Alpha;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_text::TextColor;
use bevy_ui::prelude::*;
use bevy_ui_widgets::Activate;
use sf_ui_bevy::{ScreenStackRes, UiHandlesBack, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::kit::{self, GAP};
use crate::widgets::{ScreenColors, button, part, show, text_px};
use crate::{is_target, on_target, screen_of};

/// The column's width (px at the text size 100 %), its place from the left edge and what stays free above and below: the pause menu's.
const COLUMN_WIDTH: f32 = 440.0; // tunables: const (UI layout width, px)
const SIDE: Val = Val::Vw(8.0); // tunables: const (UI layout)
const EDGE: Val = Val::Vh(6.0); // tunables: const (UI layout)

/// An entry of the death screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeathChoice {
    LoadRecent,
    /// Back to life in the world as it is, for a game with such a return.
    Respawn,
    ChooseSave,
    MainMenu,
}

impl DeathChoice {
    fn label(self, labels: &ScreenLabels) -> &str {
        match self {
            Self::LoadRecent => &labels.death_load_recent,
            Self::Respawn => &labels.death_respawn,
            Self::ChooseSave => &labels.death_choose_save,
            Self::MainMenu => &labels.main_menu,
        }
    }
}

/// What the app shows.
#[derive(Clone, Debug, PartialEq)]
pub struct DeathScreenModel {
    /// The newest save, as the app words it (name, place, time); `None`: no save, no Load most
    /// recent save entry.
    pub recent: Option<String>,
    /// The backdrop's cover, 0..1; the column shows at 1.
    pub fade: f32,
    /// The entries that need no save, in order.
    pub offers: Vec<DeathChoice>,
}

impl Default for DeathScreenModel {
    fn default() -> Self {
        Self {
            recent: None,
            fade: 0.0, // tunables: const (nothing covered yet)
            offers: vec![DeathChoice::ChooseSave, DeathChoice::MainMenu],
        }
    }
}

impl DeathScreenModel {
    /// The entries in order.
    pub fn choices(&self) -> Vec<DeathChoice> {
        let load = self.recent.is_some().then_some(DeathChoice::LoadRecent);
        load.into_iter().chain(self.offers.iter().copied()).collect()
    }

    fn shown(&self) -> bool {
        self.fade >= 1.0
    }
}

/// A choice, for the app to carry out. The screen stays open.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeathScreenEvent {
    pub screen: Entity,
    pub choice: DeathChoice,
}

/// On a screen root: the death screen. The app writes `model` every frame it changes.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct DeathScreen {
    pub model: DeathScreenModel,
    focus: Option<DeathChoice>,
}

impl DeathScreen {
    pub fn new(model: DeathScreenModel) -> Self {
        Self { model, focus: None }
    }

    /// The focused entry (none until the column shows).
    pub fn focus(&self) -> Option<DeathChoice> {
        self.focus
    }
}

/// A focusable part of the death screen.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeathScreenPart {
    Entry(DeathChoice),
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct DeathScreenParts {
    window: Entity,
    /// Load most recent save, alone: the line about that save stands between it and the others.
    load: KeyedChildren<DeathChoice>,
    entries: KeyedChildren<DeathChoice>,
    order: Vec<DeathChoice>,
    recent: Entity,
    seen: Option<DeathScreenModel>,
}

impl DeathScreenParts {
    /// The entity of an entry.
    pub fn entry(&self, choice: DeathChoice) -> Option<Entity> {
        self.load.get(&choice).or_else(|| self.entries.get(&choice))
    }

    /// The entries in display order.
    pub fn order(&self) -> &[DeathChoice] {
        &self.order
    }

    /// The column (title, entries), hidden until the backdrop is full.
    pub fn window(&self) -> Entity {
        self.window
    }

    /// The muted line naming the most recent save.
    pub fn recent(&self) -> Entity {
        self.recent
    }
}

pub(crate) fn spawn_death_screen(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    roots: Query<Entity, Added<DeathScreen>>,
) {
    for root in &roots {
        commands.entity(root).insert((
            part("sf-death"),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                padding: UiRect::axes(SIDE, EDGE),
                ..Node::default()
            },
            BackgroundColor(colors.scrim.with_alpha(0.0)),
        ));
        let column = |display| Node { display, flex_direction: FlexDirection::Column, flex_shrink: 0.0, row_gap: text_px(GAP[0]), ..Node::default() };
        let c = &mut commands;
        let window = Node { width: text_px(COLUMN_WIDTH), max_width: Val::Percent(100.0), ..column(Display::None) };
        let window = c.spawn((part("sf-death-column"), window, ChildOf(root))).id();
        let below = Node { margin: UiRect::bottom(text_px(GAP[2])), ..Node::default() };
        c.spawn((kit::title_text("sf-death-title", labels.death_title.clone(), &colors), below, ChildOf(window)));
        let load = c.spawn((part("sf-death-load"), column(Display::Flex), ChildOf(window))).id();
        let under = Node { display: Display::None, margin: UiRect { left: text_px(GAP[1] * 2.0), bottom: text_px(GAP[2]), ..UiRect::ZERO }, ..Node::default() };
        let recent = c.spawn((kit::small_text("sf-death-recent", "", &colors), under, ChildOf(window))).id();
        let list = c.spawn((part("sf-death-entries"), column(Display::Flex), ChildOf(window))).id();
        commands.entity(root).insert(DeathScreenParts {
            window,
            load: KeyedChildren::new(load),
            entries: KeyedChildren::new(list),
            order: Vec::new(),
            recent,
            seen: None,
        });
    }
}

/// Model → backdrop, window, entries and focus. Writes only what changed.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn sync_death_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut DeathScreen, &mut DeathScreenParts)>,
    mut backdrops: Query<&mut BackgroundColor>,
    mut nodes: Query<&mut Node>,
    mut focus: ResMut<InputFocus>,
) {
    for (entity, root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let colors = &*colors;
        let seen = parts.seen.clone().unwrap_or_default();
        let first = parts.seen.is_none();
        if (first || (seen.fade - screen.model.fade).abs() > f32::EPSILON)
            && let Ok(mut bg) = backdrops.get_mut(entity)
        {
            let alpha = colors.scrim.alpha() * screen.model.fade.clamp(0.0, 1.0);
            bg.0 = colors.scrim.with_alpha(alpha);
        }
        if (first || seen.shown() != screen.model.shown())
            && let Ok(mut node) = nodes.get_mut(parts.window)
        {
            show(&mut node, screen.model.shown());
        }
        if first || seen.recent != screen.model.recent || seen.offers != screen.model.offers {
            parts.order = screen.model.choices();
            let spawn = |commands: &mut Commands, choice: &DeathChoice| {
                commands
                    .spawn((
                        button("sf-death-entry", choice.label(&labels).to_owned(), colors),
                        DeathScreenPart::Entry(*choice),
                    ))
                    .id()
            };
            let (load, others): (Vec<_>, Vec<_>) = parts.order.iter().partition(|c| **c == DeathChoice::LoadRecent);
            parts.load.sync(&mut commands, load, spawn);
            parts.entries.sync(&mut commands, others, spawn);
            if let Ok(mut node) = nodes.get_mut(parts.recent) {
                show(&mut node, screen.model.recent.as_ref().is_some_and(|r| !r.is_empty()));
            }
            let text = screen.model.recent.clone().unwrap_or_default();
            commands.entity(parts.recent).insert((Text::new(text), TextColor(colors.muted)));
        }
        parts.seen = Some(screen.model.clone());

        let next = if screen.model.shown() {
            match screen.focus {
                Some(c) if parts.order.contains(&c) => Some(c),
                _ => parts.order.first().copied(),
            }
        } else {
            None
        };
        if next != screen.focus {
            screen.focus = next;
        }
        if !is_target(&stack, root) {
            continue;
        }
        if let Some(target) = screen.focus.and_then(|c| parts.entry(c))
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

/// Up and down move the focus once the column shows; Back is ignored.
pub(crate) fn death_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut screens: Query<(&UiScreenRoot, &mut DeathScreen)>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    for (root, mut screen) in &mut screens {
        if !screen.model.shown() {
            continue;
        }
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            let order = screen.model.choices();
            let Some(at) = screen.focus.and_then(|c| order.iter().position(|o| *o == c)) else {
                continue;
            };
            let next = match nav.direction {
                CompassOctant::South => order.get(at + 1),
                CompassOctant::North => at.checked_sub(1).and_then(|i| order.get(i)),
                _ => None,
            };
            if let Some(&next) = next {
                screen.focus = Some(next);
            }
        }
    }
}

/// An entry activated (confirm, click) on a shown screen → its choice.
pub(crate) fn on_death_screen_part(
    activate: On<Activate>,
    kinds: Query<&DeathScreenPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut DeathScreen>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<DeathScreenEvent>,
) {
    let Ok(DeathScreenPart::Entry(choice)) = kinds.get(activate.entity).copied() else {
        return;
    };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(entity) else {
        return;
    };
    if !screen.model.shown() || !screen.model.choices().contains(&choice) {
        return;
    }
    screen.focus = Some(choice);
    out.write(DeathScreenEvent {
        screen: entity,
        choice,
    });
}
