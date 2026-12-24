//! The level-up screen (`superfargoth/docs/specs/stats.md` "Level-up offer"): a small window with a heading, a note
//! (what is left to pick, app-worded from [`LevelUpScreen::picked`]), one row per stat the rule set lists, and
//! Confirm. The screen knows no rules and no words: the app fills [`LevelUpScreenModel`] (each row's text, whether
//! it can be picked, how many picks) and carries out the [`LevelUpScreenEvent`].
//!
//! - **Pick**: confirm or a click on a pickable row toggles it; with every pick taken a new one replaces the last
//!   (`OpenMW` `levelupdialog.cpp:271-281`). Picked rows get the class `picked` (fallback colour `better`), rows that
//!   cannot be picked `disabled` (fallback `muted`).
//! - **Confirm** sends the picked rows once exactly [`LevelUpScreenModel::picks`] are taken (the rule set refuses
//!   any other count); before that it is disabled.
//! - **Focus** starts on the first pickable row; up and down move it over the rows and Confirm (clamped).
//! - Back closes the screen like any stack screen: nothing is applied, the level stays ready.

use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_text::TextColor;
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ScrollArea};
use sf_ui_bevy::{ScreenStackRes, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::widgets::{ScreenColors, button, centred_window, classes, label, part, part_as, relabel, role, set_disabled, text_px};
use crate::{is_target, on_target, screen_of};

/// The level-up window's width (px); a layout constant.
const LEVEL_UP_WIDTH: f32 = 380.0; // tunables: const (UI layout width, px)

/// One stat row, worded by the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelUpRow {
    /// The row's text (name, value, gain).
    pub text: String,
    /// The rule set lets the player pick it.
    pub pickable: bool,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelUpScreenModel {
    pub heading: String,
    /// What is left to pick, reworded by the app as picks change.
    pub note: String,
    pub rows: Vec<LevelUpRow>,
    /// How many rows the player picks.
    pub picks: u8,
    pub confirm_label: String,
}

/// A focusable entry: a row (by index) or Confirm.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LevelUpPart {
    Row(usize),
    Confirm,
}

/// The confirmed picks (row indices, in pick order). The screen stays open until the app closes it.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LevelUpScreenEvent {
    pub screen: Entity,
    pub picks: Vec<usize>,
}

/// On a screen root: the level-up screen. The app writes `model` when it changes.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus)]
pub struct LevelUpScreen {
    pub model: LevelUpScreenModel,
    picked: Vec<usize>,
    focus: Option<LevelUpPart>,
}

impl LevelUpScreen {
    /// A screen with nothing picked, focus on the first pickable row.
    #[must_use]
    pub fn new(model: LevelUpScreenModel) -> Self {
        let focus = model.rows.iter().position(|r| r.pickable).map_or(Some(LevelUpPart::Confirm), |i| Some(LevelUpPart::Row(i)));
        Self { model, picked: Vec::new(), focus }
    }

    /// The picked rows, in pick order.
    #[must_use]
    pub fn picked(&self) -> &[usize] {
        &self.picked
    }

    /// The focused entry.
    #[must_use]
    pub fn focus(&self) -> Option<LevelUpPart> {
        self.focus
    }

    /// Every pick is taken: Confirm is live.
    #[must_use]
    pub fn complete(&self) -> bool {
        self.picked.len() == usize::from(self.model.picks)
    }

    /// Toggles a pickable row; past the last pick a new one replaces the last (module docs).
    pub fn toggle(&mut self, row: usize) {
        if !self.model.rows.get(row).is_some_and(|r| r.pickable) {
            return;
        }
        if let Some(at) = self.picked.iter().position(|&p| p == row) {
            self.picked.remove(at);
        } else if self.model.picks > 0 {
            if self.complete() {
                self.picked.pop();
            }
            self.picked.push(row);
        }
    }

    fn order(&self) -> Vec<LevelUpPart> {
        (0..self.model.rows.len()).map(LevelUpPart::Row).chain([LevelUpPart::Confirm]).collect()
    }

    /// One navigation step: north and south move the focus (clamped).
    pub fn navigate(&mut self, direction: CompassOctant) {
        let order = self.order();
        let at = self.focus.and_then(|c| order.iter().position(|o| *o == c));
        match direction {
            CompassOctant::South => self.focus = at.map_or(order.first(), |i| order.get(i + 1).or(order.get(i))).copied(),
            CompassOctant::North => self.focus = at.map_or(order.first(), |i| order.get(i.saturating_sub(1))).copied(),
            _ => {}
        }
    }

    /// Activating an entry: a row toggles; Confirm returns the picks when complete.
    pub fn activate(&mut self, part: LevelUpPart) -> Option<Vec<usize>> {
        self.focus = Some(part);
        match part {
            LevelUpPart::Row(i) => {
                self.toggle(i);
                None
            }
            LevelUpPart::Confirm => self.complete().then(|| self.picked.clone()),
        }
    }
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct LevelUpScreenParts {
    heading: Entity,
    note: Entity,
    entries: KeyedChildren<LevelUpPart>,
    seen: Option<(LevelUpScreenModel, Vec<usize>)>,
}

impl LevelUpScreenParts {
    /// The entity of an entry.
    #[must_use]
    pub fn entry(&self, part: LevelUpPart) -> Option<Entity> {
        self.entries.get(&part)
    }
}

pub(crate) fn spawn_level_up_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<(Entity, &LevelUpScreen), Added<LevelUpScreen>>) {
    for (root, screen) in &roots {
        commands.entity(root).insert((
            part("sf-level-up"),
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() },
        ));
        let window = commands
            .spawn((
                part_as("sf-level-up-window", role::WINDOW),
                centred_window(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Stretch,
                    padding: UiRect::all(Val::Px(16.0)),
                    row_gap: Val::Px(8.0),
                    width: text_px(LEVEL_UP_WIDTH),
                    max_width: Val::Percent(100.0),
                    max_height: Val::Percent(100.0),
                    ..Node::default()
                }),
                BackgroundColor(colors.panel),
                ChildOf(root),
            ))
            .id();
        let heading = commands.spawn((label("sf-level-up-heading", screen.model.heading.clone(), &colors), ChildOf(window))).id();
        let note = commands.spawn((label("sf-level-up-note", screen.model.note.clone(), &colors), ChildOf(window))).id();
        let list = commands
            .spawn((part("sf-level-up-entries"), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), overflow: Overflow::scroll_y(), ..Node::default() }, ScrollArea, ChildOf(window)))
            .id();
        commands.entity(root).insert(LevelUpScreenParts { heading, note, entries: KeyedChildren::new(list), seen: None });
    }
}

/// Model and picks → texts, entries, classes and focus. Writes only what changed.
pub(crate) fn sync_level_up_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    mut screens: Query<(&UiScreenRoot, &mut LevelUpScreen, &mut LevelUpScreenParts)>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let now = (screen.model.clone(), screen.picked.clone());
        let first = parts.seen.is_none();
        let (seen_model, seen_picked) = parts.seen.clone().unwrap_or_default();
        let model = &now.0;
        for (entity, text, then, muted) in [(parts.heading, &model.heading, &seen_model.heading, false), (parts.note, &model.note, &seen_model.note, true)] {
            if first || text != then {
                commands.entity(entity).insert((Text::new(text.clone()), TextColor(if muted { colors.muted } else { colors.text })));
            }
        }
        let order = screen.order();
        if first || seen_model.rows.len() != model.rows.len() {
            parts.entries.sync(&mut commands, order.clone(), |commands, part| {
                let (name, text) = match part {
                    LevelUpPart::Row(i) => ("sf-level-up-row", model.rows[*i].text.clone()),
                    LevelUpPart::Confirm => ("sf-level-up-confirm", model.confirm_label.clone()),
                };
                commands.spawn((button(name, text, &colors), *part)).id()
            });
        }
        if first || seen_model != *model || seen_picked != now.1 {
            for part in &order {
                let Some(entity) = parts.entries.get(part) else { continue };
                let (name, text, picked, live) = match *part {
                    LevelUpPart::Row(i) => ("sf-level-up-row", model.rows[i].text.clone(), now.1.contains(&i), model.rows[i].pickable),
                    LevelUpPart::Confirm => ("sf-level-up-confirm", model.confirm_label.clone(), false, screen.complete()),
                };
                let color = if picked {
                    colors.better
                } else if live {
                    colors.text
                } else {
                    colors.muted
                };
                relabel(&mut commands, entity, text, color);
                set_disabled(&mut commands, entity, !live);
                commands.entity(entity).insert(classes(name, &[("picked", picked), ("disabled", !live)]));
            }
        }
        parts.seen = Some(now);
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

/// Navigation on the target level-up screen ([`LevelUpScreen::navigate`]).
pub(crate) fn level_up_screen_input(mut navs: MessageReader<UiNavEvent>, mut screens: Query<(&UiScreenRoot, &mut LevelUpScreen)>) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    for (root, mut screen) in &mut screens {
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            screen.navigate(nav.direction);
        }
    }
}

/// An entry activated (confirm, click) → toggle a row, or the picks on a complete Confirm.
pub(crate) fn on_level_up_screen_part(
    activate: On<Activate>,
    kinds: Query<&LevelUpPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut LevelUpScreen>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<LevelUpScreenEvent>,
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
    if let Some(picks) = screen.activate(part) {
        out.write(LevelUpScreenEvent { screen: entity, picks });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(rows: &[bool], picks: u8) -> LevelUpScreenModel {
        let rows = rows.iter().map(|&pickable| LevelUpRow { text: String::new(), pickable }).collect();
        LevelUpScreenModel { rows, picks, ..LevelUpScreenModel::default() }
    }

    #[test]
    fn level_up_screen_picks_toggle_replace_the_last_and_confirm_only_complete() {
        let mut s = LevelUpScreen::new(model(&[false, true, true, true, true], 3));
        assert_eq!(s.focus(), Some(LevelUpPart::Row(1)), "first pickable row");
        assert_eq!(s.activate(LevelUpPart::Row(0)), None);
        assert!(s.picked().is_empty(), "a row that can't be picked");
        for r in [1, 2, 3] {
            s.activate(LevelUpPart::Row(r));
        }
        assert_eq!(s.activate(LevelUpPart::Row(4)), None);
        assert_eq!(s.picked(), [1, 2, 4], "a fourth pick replaces the last");
        s.activate(LevelUpPart::Row(2));
        assert_eq!(s.picked(), [1, 4]);
        assert_eq!(s.activate(LevelUpPart::Confirm), None, "two of three");
        s.activate(LevelUpPart::Row(3));
        assert_eq!(s.activate(LevelUpPart::Confirm), Some(vec![1, 4, 3]));
    }

    #[test]
    fn level_up_screen_focus_moves_over_rows_and_confirm() {
        let mut s = LevelUpScreen::new(model(&[true, true], 1));
        s.navigate(CompassOctant::South);
        s.navigate(CompassOctant::South);
        s.navigate(CompassOctant::South);
        assert_eq!(s.focus(), Some(LevelUpPart::Confirm));
        s.navigate(CompassOctant::North);
        assert_eq!(s.focus(), Some(LevelUpPart::Row(1)));
        let none = LevelUpScreen::new(model(&[false], 0));
        assert_eq!(none.focus(), Some(LevelUpPart::Confirm), "nothing to pick: Confirm");
        assert!(none.complete());
    }
}
