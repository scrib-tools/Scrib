//! The rest and wait screen (`superfargoth/docs/specs/rest.md` "Screen"): a small window with a heading (the app's
//! date and time line), a note (what resting does here, or why it is refused), the hours line, and the entries Rest
//! (only when sleeping is offered), Wait and Cancel. The screen knows no rules and no words of its own: the app fills
//! every text in [`RestScreenModel`] (it rewords the hours line from [`RestScreen::hours`]) and carries out the
//! [`RestScreenEvent`]s.
//!
//! - **Hours**: 1 to `max_hours`, starting at the app's value; left and right change them from any entry, clamped
//!   (`OpenMW` `WaitDialog`: a slider of 1-24, arrows step it).
//! - **Focus** starts on the first entry; up and down move it (clamped); confirm or a click chooses.
//! - **Refused** (`model.refused`): the note says why, and Cancel (worded by the app, "OK") is the only entry.
//! - Back closes the screen like any stack screen; the app sees it gone.

use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_text::TextColor;
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ScrollArea};
use sf_ui_bevy::{ScreenStackRes, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::widgets::{ScreenColors, button, centred_window, label, part, part_as, role, text_px, WINDOW_MAX_HEIGHT, WINDOW_MAX_WIDTH};
use crate::{is_target, on_target, screen_of};

/// The rest window's width (px); a layout constant.
const REST_WIDTH: f32 = 340.0; // tunables: const (UI layout width, px)

/// An entry of the rest screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RestChoice {
    Rest,
    Wait,
    Cancel,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RestScreenModel {
    /// The date and time line.
    pub heading: String,
    /// What resting does here, or why it is refused.
    pub note: String,
    /// The hours line, worded from [`RestScreen::hours`].
    pub hours_line: String,
    pub rest_label: String,
    pub wait_label: String,
    pub cancel_label: String,
    /// Rest is offered beside Wait.
    pub can_sleep: bool,
    /// Refused: only the note and Cancel.
    pub refused: bool,
    /// The most hours one rest passes (at least 1).
    pub max_hours: u32,
}

impl RestScreenModel {
    /// The entries in order.
    #[must_use]
    pub fn choices(&self) -> Vec<RestChoice> {
        if self.refused {
            return vec![RestChoice::Cancel];
        }
        let rest = self.can_sleep.then_some(RestChoice::Rest);
        rest.into_iter().chain([RestChoice::Wait, RestChoice::Cancel]).collect()
    }

    fn label(&self, choice: RestChoice) -> &str {
        match choice {
            RestChoice::Rest => &self.rest_label,
            RestChoice::Wait => &self.wait_label,
            RestChoice::Cancel => &self.cancel_label,
        }
    }
}

/// A choice with the hours shown, for the app to carry out. The screen stays open until the app closes it.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestScreenEvent {
    pub screen: Entity,
    pub choice: RestChoice,
    pub hours: u32,
}

/// On a screen root: the rest screen. The app writes `model` when it changes.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus)]
pub struct RestScreen {
    pub model: RestScreenModel,
    hours: u32,
    focus: Option<RestChoice>,
}

impl RestScreen {
    /// A screen showing `hours` (clamped), focus on the first entry.
    #[must_use]
    pub fn new(model: RestScreenModel, hours: u32) -> Self {
        let focus = model.choices().first().copied();
        let mut screen = Self { model, hours: 1, focus };
        screen.set_hours(hours);
        screen
    }

    /// The hours shown.
    #[must_use]
    pub fn hours(&self) -> u32 {
        self.hours
    }

    /// The focused entry.
    #[must_use]
    pub fn focus(&self) -> Option<RestChoice> {
        self.focus
    }

    fn set_hours(&mut self, hours: u32) {
        self.hours = hours.clamp(1, self.model.max_hours.max(1));
    }

    /// One navigation step (module docs): east and west change the hours, north and south move the focus.
    pub fn navigate(&mut self, direction: CompassOctant) {
        let order = self.model.choices();
        let at = self.focus.and_then(|c| order.iter().position(|o| *o == c));
        match direction {
            CompassOctant::East if !self.model.refused => self.set_hours(self.hours.saturating_add(1)),
            CompassOctant::West if !self.model.refused => self.set_hours(self.hours.saturating_sub(1)),
            CompassOctant::South => self.focus = at.map_or(order.first(), |i| order.get(i + 1).or(order.get(i))).copied(),
            CompassOctant::North => self.focus = at.map_or(order.first(), |i| order.get(i.saturating_sub(1))).copied(),
            _ => {}
        }
    }
}

/// A focusable part of the rest screen.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestScreenPart {
    Entry(RestChoice),
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct RestScreenParts {
    heading: Entity,
    note: Entity,
    hours: Entity,
    entries: KeyedChildren<RestChoice>,
    seen: Option<RestScreenModel>,
}

impl RestScreenParts {
    /// The entity of an entry.
    #[must_use]
    pub fn entry(&self, choice: RestChoice) -> Option<Entity> {
        self.entries.get(&choice)
    }

    /// The hours line.
    #[must_use]
    pub fn hours_line(&self) -> Entity {
        self.hours
    }
}

pub(crate) fn spawn_rest_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<(Entity, &RestScreen), Added<RestScreen>>) {
    for (root, screen) in &roots {
        commands.entity(root).insert((
            part("sf-rest"),
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() },
        ));
        let window = commands
            .spawn((
                part_as("sf-rest-window", role::WINDOW),
                centred_window(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Stretch,
                    padding: UiRect::all(Val::Px(16.0)),
                    row_gap: Val::Px(8.0),
                    width: text_px(REST_WIDTH),
                    max_width: WINDOW_MAX_WIDTH,
                    max_height: WINDOW_MAX_HEIGHT,
                    // Long words on a small screen: the whole window scrolls.
                    overflow: Overflow::scroll_y(),
                    ..Node::default()
                }),
                BackgroundColor(colors.panel),
                ScrollArea,
                ChildOf(root),
            ))
            .id();
        let heading = commands.spawn((label("sf-rest-heading", screen.model.heading.clone(), &colors), Node { flex_shrink: 0.0, ..Node::default() }, ChildOf(window))).id();
        let note = commands.spawn((label("sf-rest-note", screen.model.note.clone(), &colors), Node { flex_shrink: 0.0, ..Node::default() }, ChildOf(window))).id();
        let hours = commands.spawn((label("sf-rest-hours", screen.model.hours_line.clone(), &colors), Node { flex_shrink: 0.0, ..Node::default() }, ChildOf(window))).id();
        let list = commands
            .spawn((part("sf-rest-entries"), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), flex_shrink: 0.0, ..Node::default() }, ChildOf(window)))
            .id();
        commands.entity(root).insert(RestScreenParts { heading, note, hours, entries: KeyedChildren::new(list), seen: None });
    }
}

/// Model → texts, entries and focus. Writes only what changed.
pub(crate) fn sync_rest_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    mut screens: Query<(&UiScreenRoot, &mut RestScreen, &mut RestScreenParts)>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let model = screen.model.clone();
        let seen = parts.seen.clone();
        let first = seen.is_none();
        let seen = seen.unwrap_or_default();
        for (entity, now, then, muted) in [
            (parts.heading, &model.heading, &seen.heading, false),
            (parts.note, &model.note, &seen.note, true),
            (parts.hours, &model.hours_line, &seen.hours_line, false),
        ] {
            if first || now != then {
                let color = if muted { colors.muted } else { colors.text };
                commands.entity(entity).insert((Text::new(now.clone()), TextColor(color)));
            }
        }
        if first || seen.choices() != model.choices() {
            parts.entries.sync(&mut commands, model.choices(), |commands, choice| {
                commands.spawn((button("sf-rest-entry", model.label(*choice).to_owned(), &colors), RestScreenPart::Entry(*choice))).id()
            });
        }
        parts.seen = Some(model.clone());
        let order = model.choices();
        if !screen.focus.is_some_and(|c| order.contains(&c)) && screen.focus != order.first().copied() {
            screen.focus = order.first().copied();
        }
        if !is_target(&stack, root) {
            continue;
        }
        if let Some(target) = screen.focus.and_then(|c| parts.entries.get(&c))
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

/// Navigation on the target rest screen ([`RestScreen::navigate`]).
pub(crate) fn rest_screen_input(mut navs: MessageReader<UiNavEvent>, mut screens: Query<(&UiScreenRoot, &mut RestScreen)>) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    for (root, mut screen) in &mut screens {
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            screen.navigate(nav.direction);
        }
    }
}

/// An entry activated (confirm, click) → its choice with the hours shown.
pub(crate) fn on_rest_screen_part(
    activate: On<Activate>,
    kinds: Query<&RestScreenPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut RestScreen>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<RestScreenEvent>,
) {
    let Ok(RestScreenPart::Entry(choice)) = kinds.get(activate.entity).copied() else {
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
    if !screen.model.choices().contains(&choice) {
        return;
    }
    screen.focus = Some(choice);
    out.write(RestScreenEvent { screen: entity, choice, hours: screen.hours });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(can_sleep: bool, refused: bool) -> RestScreenModel {
        RestScreenModel { can_sleep, refused, max_hours: 24, ..RestScreenModel::default() }
    }

    #[test]
    fn rest_screen_offers_rest_only_where_sleep_is_allowed() {
        assert_eq!(model(true, false).choices(), [RestChoice::Rest, RestChoice::Wait, RestChoice::Cancel]);
        assert_eq!(model(false, false).choices(), [RestChoice::Wait, RestChoice::Cancel]);
        assert_eq!(model(true, true).choices(), [RestChoice::Cancel]);
    }

    #[test]
    fn rest_screen_hours_step_and_clamp_and_focus_moves() {
        let mut s = RestScreen::new(model(true, false), 30);
        assert_eq!((s.hours(), s.focus()), (24, Some(RestChoice::Rest)));
        s.navigate(CompassOctant::East);
        assert_eq!(s.hours(), 24);
        for _ in 0..30 {
            s.navigate(CompassOctant::West);
        }
        assert_eq!(s.hours(), 1);
        s.navigate(CompassOctant::South);
        s.navigate(CompassOctant::South);
        s.navigate(CompassOctant::South);
        assert_eq!(s.focus(), Some(RestChoice::Cancel));
        s.navigate(CompassOctant::North);
        assert_eq!(s.focus(), Some(RestChoice::Wait));
        let mut refused = RestScreen::new(model(true, true), 8);
        refused.navigate(CompassOctant::East);
        assert_eq!((refused.hours(), refused.focus()), (8, Some(RestChoice::Cancel)));
    }
}
