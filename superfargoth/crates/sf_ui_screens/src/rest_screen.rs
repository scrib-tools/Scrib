//! The rest and wait screen (`superfargoth/docs/specs/rest.md` "Screen"), full screen and quiet
//! (`superfargoth/docs/specs/ui-style.md`): a title, the time beside it, and one column: a note (what resting does here, or
//! why it is refused), the hours in words over a slider with a button for less and one for more, and the entries Rest (only
//! when sleeping is offered) and Wait. The screen knows no rules and no words of its own: the app fills every text in
//! [`RestScreenModel`] (it rewords the hours line from [`RestScreen::hours`]) and carries out the [`RestScreenEvent`]s.
//!
//! - **Hours**: 1 to `max_hours`, starting at the app's value; the slider and its buttons change them, and left and right
//!   from any entry, clamped (`OpenMW` `WaitDialog`: a slider of 1-24, arrows step it).
//! - **Focus** starts on the first entry; up and down move it (clamped); confirm or a click chooses.
//! - **Refused** (`model.refused`): the note says why, and [`RestChoice::Cancel`] (worded by the app, "OK") is the only entry.
//! - Back closes the screen like any stack screen; the app sees it gone.

use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, SliderRange, SliderStep, SliderValue, ValueChange};
use sf_ui_bevy::{ScreenStackRes, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::kit::{self, GAP};
use crate::widgets::{ScreenColors, StatBar, breaks_words, label, part, relabel, set_disabled, set_label, show, spawn_framed_button, spawn_slider, text_px, thumb_left};
use crate::{is_target, on_target, screen_of};

/// An entry of the rest screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RestChoice {
    Rest,
    Wait,
    /// The way out of a refusal.
    Cancel,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RestScreenModel {
    pub title: String,
    /// The time now, beside the title.
    pub heading: String,
    /// What resting does here, or why it is refused.
    pub note: String,
    /// The hours line, worded from [`RestScreen::hours`].
    pub hours_line: String,
    pub rest_label: String,
    pub wait_label: String,
    /// The only entry of a refusal.
    pub ok_label: String,
    /// Rest is offered beside Wait.
    pub can_sleep: bool,
    /// Refused: only the note and OK.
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
        rest.into_iter().chain([RestChoice::Wait]).collect()
    }

    fn label(&self, choice: RestChoice) -> &str {
        match choice {
            RestChoice::Rest => &self.rest_label,
            RestChoice::Wait => &self.wait_label,
            RestChoice::Cancel => &self.ok_label,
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

    /// The slider's state: its bar, and the widget's own.
    #[allow(clippy::cast_precision_loss, reason = "hours, a few hundred at most")]
    fn slider(&self) -> (StatBar, (SliderRange, SliderStep, SliderValue)) {
        let most = self.model.max_hours.max(1);
        let bar = StatBar { current: (self.hours - 1) as f32, max: (most - 1) as f32, kind: "setting".into() };
        (bar, (SliderRange::new(1.0, most as f32), SliderStep(1.0), SliderValue(self.hours as f32)))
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

/// What one can press on the rest screen.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestScreenPart {
    Entry(RestChoice),
    /// An hour less, an hour more.
    Less,
    More,
}

/// The slider of the hours.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct RestSlider;

/// The screen's parts.
#[derive(Component, Debug)]
pub struct RestScreenParts {
    title: Entity,
    heading: Entity,
    note: Entity,
    /// The hours line and what changes it; hidden on a refusal.
    amount: Entity,
    hours: Entity,
    less: Entity,
    more: Entity,
    slider: Entity,
    thumb: Entity,
    entries: KeyedChildren<RestChoice>,
    seen: Option<(RestScreenModel, u32)>,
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

    /// The buttons for an hour less and an hour more.
    #[must_use]
    pub fn steps(&self) -> [Entity; 2] {
        [self.less, self.more]
    }

    /// The hours' [`Slider`](bevy_ui_widgets::Slider).
    #[must_use]
    pub fn slider(&self) -> Entity {
        self.slider
    }
}

pub(crate) fn spawn_rest_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<(Entity, &RestScreen), Added<RestScreen>>) {
    for (root, screen) in &roots {
        let c = &mut commands;
        let frame = kit::full_screen(c, root, "sf-rest", "", &colors);
        let heading = c.spawn((kit::small_text("sf-rest-heading", "", &colors), ChildOf(frame.head))).id();
        let list = kit::list(c, frame.body, "sf-rest-list", 1.0);
        c.entity(list).entry::<Node>().and_modify(|mut node| node.max_width = kit::reading_width().max_width);
        let fixed = Node { flex_shrink: 0.0, ..Node::default() };
        let apart = UiRect::bottom(text_px(GAP[2]));
        let note = c.spawn((label("sf-rest-note", "", &colors), breaks_words(), Node { margin: apart, ..fixed.clone() }, ChildOf(list))).id();
        let amount = Node { flex_direction: FlexDirection::Column, row_gap: text_px(GAP[1]), margin: apart, ..fixed.clone() };
        let amount = c.spawn((part("sf-rest-amount"), amount, ChildOf(list))).id();
        let hours = c.spawn((label("sf-rest-hours", "", &colors), breaks_words(), fixed.clone(), ChildOf(amount))).id();
        let line = Node { align_items: AlignItems::Center, column_gap: text_px(GAP[1] * 2.0), ..fixed.clone() };
        let line = c.spawn((part("sf-rest-line"), line, ChildOf(amount))).id();
        let step = |c: &mut Commands, sign: &str, part: RestScreenPart| {
            let (button, _) = spawn_framed_button(c, Some(line), "sf-rest-step", sign, &colors);
            c.entity(button).insert(part);
            button
        };
        let less = step(c, "-", RestScreenPart::Less);
        let (bar, state) = screen.slider();
        let (slider, thumb) = spawn_slider(c, line, ["sf-rest-slider", "sf-rest-thumb"], bar, state, &colors);
        c.entity(slider).insert(RestSlider).entry::<Node>().and_modify(|mut node| {
            node.flex_grow = 1.0;
            node.flex_basis = Val::Px(0.0);
        });
        let more = step(c, "+", RestScreenPart::More);
        let entries = c.spawn((part("sf-rest-entries"), Node { width: Val::Percent(100.0), flex_direction: FlexDirection::Column, ..fixed }, ChildOf(list))).id();
        let entries = KeyedChildren::new(entries);
        c.entity(root).insert(RestScreenParts { title: frame.title, heading, note, amount, hours, less, more, slider, thumb, entries, seen: None });
    }
}

/// Model and hours → texts, slider, entries and focus. Writes only what changed.
pub(crate) fn sync_rest_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    mut screens: Query<(&UiScreenRoot, &mut RestScreen, &mut RestScreenParts)>,
    (mut nodes, mut bars): (Query<&mut Node>, Query<&mut StatBar>),
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let order = screen.model.choices();
        if parts.seen.as_ref().is_none_or(|(model, hours)| *model != screen.model || *hours != screen.hours) {
            let (model, c) = (screen.model.clone(), &mut commands);
            for (entity, text, color) in [
                (parts.title, &model.title, colors.text),
                (parts.heading, &model.heading, colors.muted),
                (parts.note, &model.note, colors.text),
                (parts.hours, &model.hours_line, colors.text),
            ] {
                set_label(c, entity, text.clone(), color);
            }
            let list = parts.entries.parent();
            parts.entries.sync(c, order.clone(), |c, choice| {
                let row = kit::row(c, list, "sf-rest-entry", "", "", &colors);
                c.entity(row.button).insert(RestScreenPart::Entry(*choice));
                // The words take the row: in a column within the list the layout gives them the width of a letter.
                c.entity(row.label).insert(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..Node::default() });
                row.button
            });
            for (choice, entity) in parts.entries.iter() {
                relabel(c, entity, model.label(*choice).to_owned(), colors.text);
            }
            let (bar, state) = screen.slider();
            let left = thumb_left(state.0, state.2);
            set_disabled(c, parts.less, screen.hours <= 1);
            set_disabled(c, parts.more, screen.hours >= model.max_hours.max(1));
            c.entity(parts.slider).insert(state);
            if let Ok(mut old) = bars.get_mut(parts.slider) {
                old.set_if_neq(bar);
            }
            if let Ok(mut node) = nodes.get_mut(parts.thumb) {
                node.left = left;
            }
            if let Ok(mut node) = nodes.get_mut(parts.amount) {
                show(&mut node, !model.refused);
            }
            parts.seen = Some((model, screen.hours));
        }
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

/// An entry activated (confirm, click) → its choice with the hours shown; a click on less or more → an hour.
pub(crate) fn on_rest_screen_part(
    activate: On<Activate>,
    kinds: Query<&RestScreenPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut RestScreen>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<RestScreenEvent>,
) {
    let Ok(part) = kinds.get(activate.entity).copied() else {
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
    match part {
        RestScreenPart::Less => screen.navigate(CompassOctant::West),
        RestScreenPart::More => screen.navigate(CompassOctant::East),
        RestScreenPart::Entry(choice) if screen.model.choices().contains(&choice) => {
            screen.focus = Some(choice);
            out.write(RestScreenEvent { screen: entity, choice, hours: screen.hours });
        }
        RestScreenPart::Entry(_) => {}
    }
}

/// The slider dragged or its track clicked → the hours.
pub(crate) fn on_rest_slider(
    change: On<ValueChange<f32>>,
    mut commands: Commands,
    sliders: Query<(), With<RestSlider>>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut RestScreen>,
    stack: Res<ScreenStackRes>,
) {
    if !sliders.contains(change.source) || !on_target(change.source, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(change.source, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(entity) else {
        return;
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a number of hours; `as` clamps what is out of range")]
    screen.set_hours(change.value.round() as u32);
    // At once, not at the next sync: a drag starts from the widget's value.
    commands.entity(change.source).insert(screen.slider().1.2);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(can_sleep: bool, refused: bool) -> RestScreenModel {
        RestScreenModel { can_sleep, refused, max_hours: 24, ..RestScreenModel::default() }
    }

    #[test]
    fn rest_screen_offers_rest_only_where_sleep_is_allowed() {
        assert_eq!(model(true, false).choices(), [RestChoice::Rest, RestChoice::Wait]);
        assert_eq!(model(false, false).choices(), [RestChoice::Wait]);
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
        assert_eq!(s.focus(), Some(RestChoice::Wait), "the last entry holds it");
        s.navigate(CompassOctant::North);
        assert_eq!(s.focus(), Some(RestChoice::Rest));
        let mut refused = RestScreen::new(model(true, true), 8);
        refused.navigate(CompassOctant::East);
        assert_eq!((refused.hours(), refused.focus()), (8, Some(RestChoice::Cancel)));
    }
}
