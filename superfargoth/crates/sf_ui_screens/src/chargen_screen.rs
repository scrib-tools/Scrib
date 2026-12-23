//! The character creation screen (`superfargoth/docs/specs/character-creation.md`): one tab per step in any order, the
//! step's options with the focused one's text, a live preview beside them, and Confirm. The screen knows no rules and no
//! words: the app fills [`ChargenScreenModel`] and answers each [`ChargenScreenEvent`] with a new one.
//!
//! - **Tabs**: previous and next tab (`UiAction::TabPrev`, `TabNext`), left and right, or a click.
//! - **Options**: up and down move over the options and Confirm (clamped), activating one asks for it as the step's pick.
//! - **Text**: Bevy's own `TextInput`, focused while its tab shows; each change goes out. The framework's router leaves
//!   the typing keys to it (`sf_ui_bevy` "Typing"). Activating it (Enter, pad confirm) moves to the next tab, on
//!   the last one to Confirm. The app may offer a suggestion button, so a pad alone gets through.
//! - **Figure**: a column the app draws the character into ([`ChargenScreenParts::figure`], e.g. `sf_stage_bevy`'s `StageView`);
//!   there only while [`ChargenScreenModel::figure`].
//! - **Confirm** is live while [`ChargenScreenModel::ready`]. While a tab that must be seen ([`ChargenTab::must_see`]) was
//!   never open, it leads there first. Back closes the screen like any stack screen.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_text::{EditableText, TextColor, TextLayout};
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, ScrollArea, TextInput};
use sf_ui_bevy::{ScreenStackRes, UiAction, UiActionEvent, UiFocusable, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::keyed::KeyedChildren;
use crate::widgets::{ScreenColors, button, centred_window, classes, framed_button, label, part, part_as, relabel, role, set_disabled, set_label, text_px};
use crate::{is_target, on_target, screen_of};

/// The window and its columns (px); layout constants, a theme may restyle them.
const WINDOW: Vec2 = Vec2::new(1200.0, 640.0); // tunables: const (UI layout size, px)
const OPTIONS_WIDTH: f32 = 260.0; // tunables: const (UI layout width, px)
const FIGURE_WIDTH: f32 = 260.0; // tunables: const (UI layout width, px)
const PREVIEW_WIDTH: f32 = 300.0; // tunables: const (UI layout width, px)
/// What the description keeps when large text or a large interface fills the window: the columns beside it give way.
const DETAIL_MIN_WIDTH: f32 = 160.0; // tunables: const (UI layout width, px)
/// The longest text a step takes (characters).
const TEXT_MAX: usize = 32; // tunables: const (field capacity)

use bevy_math::Vec2;

/// One option of a step, worded by the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenOptionView {
    pub name: String,
    /// What it is and gives, shown while it has the focus.
    pub text: String,
}

/// What a step's tab shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChargenBody {
    /// Free text. `suggest`: the label of a button that asks the app for a text (`None`: no button).
    Text { value: String, hint: String, suggest: Option<String> },
    /// One of a list.
    Options { options: Vec<ChargenOptionView>, picked: Option<usize> },
    /// What was picked, as text.
    Review(String),
}

/// One step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChargenTab {
    pub title: String,
    /// A required pick is missing (class `missing`).
    pub missing: bool,
    /// Confirm leads here first while the player never opened it: a text one should be asked for, not only given a default.
    pub must_see: bool,
    pub body: ChargenBody,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChargenScreenModel {
    pub heading: String,
    pub tabs: Vec<ChargenTab>,
    /// The character so far.
    pub preview: String,
    /// The app shows a picture of the character in the figure's column.
    pub figure: bool,
    /// Beside Confirm: what is missing, or that all is set.
    pub note: String,
    pub confirm_label: String,
    /// Nothing required is missing.
    pub ready: bool,
}

/// What the player asked for; the app answers with a new model (or closes the screen).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChargenIntent {
    Pick { tab: usize, option: usize },
    Text { tab: usize, value: String },
    /// A text from the app for this tab.
    Suggest { tab: usize },
    Confirm,
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ChargenScreenEvent {
    pub screen: Entity,
    pub intent: ChargenIntent,
}

/// An activatable entry.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChargenPart {
    Tab(usize),
    /// An option of the open tab.
    Option(usize),
    Text,
    Suggest,
    Confirm,
}

/// On a screen root: the creation screen. The app writes `model` when it changes.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus)]
pub struct ChargenScreen {
    pub model: ChargenScreenModel,
    tab: usize,
    focus: Option<ChargenPart>,
    /// The tabs that were open.
    opened: BTreeSet<usize>,
}

impl ChargenScreen {
    /// The first tab, focus on its pick.
    #[must_use]
    pub fn new(model: ChargenScreenModel) -> Self {
        let mut screen = Self { model, ..Self::default() };
        screen.open_tab(0);
        screen
    }

    #[must_use]
    pub fn tab(&self) -> usize {
        self.tab
    }

    #[must_use]
    pub fn focus(&self) -> Option<ChargenPart> {
        self.focus
    }

    fn body(&self) -> Option<&ChargenBody> {
        self.model.tabs.get(self.tab).map(|t| &t.body)
    }

    /// The open tab's entries, then Confirm.
    fn order(&self) -> Vec<ChargenPart> {
        let mut order = match self.body() {
            Some(ChargenBody::Text { suggest, .. }) => {
                let mut o = vec![ChargenPart::Text];
                o.extend(suggest.as_ref().map(|_| ChargenPart::Suggest));
                o
            }
            Some(ChargenBody::Options { options, .. }) => (0..options.len()).map(ChargenPart::Option).collect(),
            Some(ChargenBody::Review(_)) | None => Vec::new(),
        };
        order.push(ChargenPart::Confirm);
        order
    }

    /// Opens tab `tab` (clamped), focus on its pick or its first entry.
    pub fn open_tab(&mut self, tab: usize) {
        self.tab = tab.min(self.model.tabs.len().saturating_sub(1));
        self.opened.insert(self.tab);
        self.focus = match self.body() {
            Some(ChargenBody::Options { picked: Some(i), options }) if *i < options.len() => Some(ChargenPart::Option(*i)),
            _ => self.order().first().copied(),
        };
    }

    /// One navigation step: up and down over the entries, left and right over the tabs (both clamped).
    pub fn navigate(&mut self, direction: CompassOctant) {
        let order = self.order();
        let at = self.focus.and_then(|c| order.iter().position(|o| *o == c));
        match direction {
            CompassOctant::South => self.focus = at.map_or(order.first(), |i| order.get(i + 1).or(order.get(i))).copied(),
            CompassOctant::North => self.focus = at.map_or(order.first(), |i| order.get(i.saturating_sub(1))).copied(),
            CompassOctant::East => self.step_tab(true),
            CompassOctant::West => self.step_tab(false),
            _ => {}
        }
    }

    /// The next or previous tab; at either end nothing moves.
    pub fn step_tab(&mut self, next: bool) {
        let to = if next { self.tab + 1 } else { self.tab.wrapping_sub(1) };
        if to < self.model.tabs.len() {
            self.open_tab(to);
        }
    }

    /// Activating an entry (module docs).
    pub fn activate(&mut self, part: ChargenPart) -> Option<ChargenIntent> {
        let tab = self.tab;
        match part {
            ChargenPart::Tab(i) => {
                self.open_tab(i);
                None
            }
            ChargenPart::Text => {
                if self.tab + 1 < self.model.tabs.len() {
                    self.step_tab(true);
                } else {
                    self.focus = Some(ChargenPart::Confirm);
                }
                None
            }
            ChargenPart::Option(option) => {
                self.focus = Some(part);
                Some(ChargenIntent::Pick { tab, option })
            }
            ChargenPart::Suggest => {
                self.focus = Some(part);
                Some(ChargenIntent::Suggest { tab })
            }
            ChargenPart::Confirm => {
                self.focus = Some(part);
                if !self.model.ready {
                    return None;
                }
                if let Some(unseen) = (0..self.model.tabs.len()).find(|i| self.model.tabs[*i].must_see && !self.opened.contains(i)) {
                    self.open_tab(unseen);
                    return None;
                }
                Some(ChargenIntent::Confirm)
            }
        }
    }

    /// The text beside the list: the focused option's (else the pick's), the text step's hint, the review.
    #[must_use]
    pub fn detail(&self) -> &str {
        match self.body() {
            Some(ChargenBody::Options { options, picked }) => {
                let focused = match self.focus {
                    Some(ChargenPart::Option(i)) => Some(i),
                    _ => *picked,
                };
                focused.and_then(|i| options.get(i)).map_or("", |o| o.text.as_str())
            }
            Some(ChargenBody::Text { hint, .. }) => hint,
            Some(ChargenBody::Review(text)) => text,
            None => "",
        }
    }
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct ChargenScreenParts {
    heading: Entity,
    tabs: KeyedChildren<ChargenPart>,
    /// The open tab's entries; the key carries the tab, so another tab's are new entities.
    entries: KeyedChildren<(usize, ChargenPart)>,
    detail: Entity,
    figure: Entity,
    preview: Entity,
    note: Entity,
    confirm: Entity,
    seen: Option<(ChargenScreenModel, usize)>,
    seen_detail: Option<String>,
}

impl ChargenScreenParts {
    /// The figure's column: an empty node for the app's picture of the character.
    #[must_use]
    pub fn figure(&self) -> Entity {
        self.figure
    }

    /// The entity of an entry of the open tab `tab`, a tab or Confirm.
    #[must_use]
    pub fn entry(&self, tab: usize, part: ChargenPart) -> Option<Entity> {
        match part {
            ChargenPart::Confirm => Some(self.confirm),
            ChargenPart::Tab(_) => self.tabs.get(&part),
            _ => self.entries.get(&(tab, part)),
        }
    }
}

fn column(width: Val) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), width, min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), padding: UiRect::all(Val::Px(8.0)), ..Node::default() }
}

/// The figure's column, no room taken while there is none.
fn figure_column(shown: bool) -> Node {
    Node { width: Val::Px(FIGURE_WIDTH), min_width: Val::Px(0.0), display: if shown { Display::Flex } else { Display::None }, ..Node::default() }
}

pub(crate) fn spawn_chargen_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<ChargenScreen>>) {
    for root in &roots {
        commands.entity(root).insert((
            part("sf-chargen"),
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() },
        ));
        let window = commands
            .spawn((
                part_as("sf-chargen-window", role::WINDOW),
                centred_window(Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(16.0)),
                    row_gap: Val::Px(10.0),
                    width: text_px(WINDOW.x),
                    height: text_px(WINDOW.y),
                    max_width: Val::Percent(96.0),
                    max_height: Val::Percent(96.0),
                    ..Node::default()
                }),
                BackgroundColor(colors.panel),
                ChildOf(root),
            ))
            .id();
        let heading = commands.spawn((label("sf-chargen-heading", "", &colors), ChildOf(window))).id();
        let row = |grow: f32| Node { column_gap: Val::Px(12.0), flex_grow: grow, min_height: Val::Px(0.0), align_items: if grow > 0.0 { AlignItems::Stretch } else { AlignItems::Center }, flex_shrink: grow, ..Node::default() };
        let tabs = commands.spawn((part("sf-chargen-tabs"), row(0.0), ChildOf(window))).id();
        // `flex_basis` 0: the body takes what is left of the window, never its content's height.
        let body = commands.spawn((part("sf-chargen-body"), Node { flex_basis: Val::Px(0.0), ..row(1.0) }, ChildOf(window))).id();
        let entries = commands
            .spawn((part_as("sf-chargen-entries", role::BOX), Node { min_width: Val::Px(0.0), ..column(text_px(OPTIONS_WIDTH)) }, ScrollArea, ChildOf(body)))
            .id();
        let text_box = |commands: &mut Commands, name, node| {
            let holder = commands.spawn((part_as(name, role::BOX), node, ScrollArea, ChildOf(body))).id();
            commands.spawn((label("sf-chargen-text", "", &colors), ChildOf(holder))).id()
        };
        let detail = text_box(&mut commands, "sf-chargen-detail", Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: text_px(DETAIL_MIN_WIDTH), ..column(Val::Auto) });
        let figure = commands.spawn((part("sf-chargen-figure"), figure_column(false), ChildOf(body))).id();
        let preview = text_box(&mut commands, "sf-chargen-preview", Node { min_width: Val::Px(0.0), ..column(text_px(PREVIEW_WIDTH)) });
        let footer = commands.spawn((part("sf-chargen-footer"), Node { justify_content: JustifyContent::SpaceBetween, ..row(0.0) }, ChildOf(window))).id();
        let note = commands.spawn((label("sf-chargen-note", "", &colors), ChildOf(footer))).id();
        let confirm = commands.spawn((framed_button("sf-chargen-confirm", "", &colors), ChargenPart::Confirm, ChildOf(footer))).id();
        commands.entity(root).insert(ChargenScreenParts {
            heading,
            tabs: KeyedChildren::new(tabs),
            entries: KeyedChildren::new(entries),
            detail,
            figure,
            preview,
            note,
            confirm,
            seen: None,
            seen_detail: None,
        });
    }
}

/// The text field: Bevy's, one line, holding `value`.
fn text_field(commands: &mut Commands, value: &str, colors: &ScreenColors) -> Entity {
    let mut text = EditableText::new(value);
    text.max_characters = Some(TEXT_MAX);
    commands
        .spawn((
            part_as("sf-chargen-input", role::BOX),
            Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), ..Node::default() },
            BorderColor::all(colors.muted),
            TextInput,
            text,
            TextLayout::no_wrap(),
            colors.font(1.0),
            TextColor(colors.text),
            UiFocusable,
            ChargenPart::Text,
        ))
        .id()
}

/// Model, tab and focus → texts, entries, classes and focus. Writes only what changed.
#[allow(clippy::too_many_lines, reason = "one pass over the parts")]
pub(crate) fn sync_chargen_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    mut screens: Query<(&UiScreenRoot, &mut ChargenScreen, &mut ChargenScreenParts)>,
    mut fields: Query<&mut EditableText>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let open = screen.tab.min(screen.model.tabs.len().saturating_sub(1));
        let order = screen.order();
        if !screen.focus.is_some_and(|c| order.contains(&c)) {
            screen.open_tab(open);
        }
        if parts.seen.as_ref().is_none_or(|(m, t)| *m != screen.model || *t != open) {
            let model = screen.model.clone();
            if parts.seen.as_ref().is_none_or(|(m, _)| m.figure != model.figure) {
                commands.entity(parts.figure).insert(figure_column(model.figure));
            }
            for (entity, text, color) in
                [(parts.heading, &model.heading, colors.text), (parts.preview, &model.preview, colors.text), (parts.note, &model.note, colors.muted)]
            {
                set_label(&mut commands, entity, text.clone(), color);
            }
            let tabs: Vec<_> = (0..model.tabs.len()).map(ChargenPart::Tab).collect();
            parts.tabs.sync(&mut commands, tabs, |commands, part| commands.spawn((button("sf-chargen-tab", "", &colors), *part)).id());
            for (i, tab) in model.tabs.iter().enumerate() {
                let Some(entity) = parts.tabs.get(&ChargenPart::Tab(i)) else { continue };
                let color = match (i == open, tab.missing) {
                    (true, _) => colors.accent,
                    (false, true) => colors.worse,
                    (false, false) => colors.text,
                };
                relabel(&mut commands, entity, tab.title.clone(), color);
                commands.entity(entity).insert(classes("sf-chargen-tab", &[("selected", i == open), ("missing", tab.missing)]));
            }
            let body = model.tabs.get(open).map(|t| &t.body);
            let keys: Vec<_> = order.iter().filter(|p| **p != ChargenPart::Confirm).map(|p| (open, *p)).collect();
            parts.entries.sync(&mut commands, keys, |commands, (_, part)| match (part, body) {
                (ChargenPart::Text, Some(ChargenBody::Text { value, .. })) => text_field(commands, value, &colors),
                (ChargenPart::Suggest, _) => commands.spawn((framed_button("sf-chargen-suggest", "", &colors), *part)).id(),
                _ => commands.spawn((button("sf-chargen-option", "", &colors), *part)).id(),
            });
            match body {
                Some(ChargenBody::Text { value, suggest, .. }) => {
                    if let Some(label) = suggest
                        && let Some(entity) = parts.entries.get(&(open, ChargenPart::Suggest))
                    {
                        relabel(&mut commands, entity, label.clone(), colors.text);
                    }
                    // The app's text (a suggestion) → the field; the field's own typing came back equal.
                    if let Some(mut field) = parts.entries.get(&(open, ChargenPart::Text)).and_then(|e| fields.get_mut(e).ok())
                        && field.value().to_string() != *value
                    {
                        field.editor_mut().set_text(value);
                    }
                }
                Some(ChargenBody::Options { options, picked }) => {
                    for (i, option) in options.iter().enumerate() {
                        let Some(entity) = parts.entries.get(&(open, ChargenPart::Option(i))) else { continue };
                        let on = *picked == Some(i);
                        relabel(&mut commands, entity, option.name.clone(), if on { colors.better } else { colors.text });
                        commands.entity(entity).insert(classes("sf-chargen-option", &[("picked", on)]));
                    }
                }
                Some(ChargenBody::Review(_)) | None => {}
            }
            relabel(&mut commands, parts.confirm, model.confirm_label.clone(), if model.ready { colors.text } else { colors.muted });
            set_disabled(&mut commands, parts.confirm, !model.ready);
            parts.seen = Some((model, open));
        }
        let detail = screen.detail();
        if parts.seen_detail.as_deref() != Some(detail) {
            commands.entity(parts.detail).insert(Text::new(detail));
            parts.seen_detail = Some(detail.to_owned());
        }
        if !is_target(&stack, root) {
            continue;
        }
        if let Some(target) = screen.focus.and_then(|c| parts.entry(open, c))
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

/// Navigation, the tab actions and the field's typing on the target screen.
pub(crate) fn chargen_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut ChargenScreen, &ChargenScreenParts)>,
    fields: Query<&EditableText, Changed<EditableText>>,
    mut out: MessageWriter<ChargenScreenEvent>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    for (entity, root, mut screen, parts) in &mut screens {
        let tab = screen.tab;
        if let Some(ChargenBody::Text { value, .. }) = screen.body()
            && let Some(field) = parts.entry(tab, ChargenPart::Text).and_then(|e| fields.get(e).ok())
        {
            let typed = field.value().to_string();
            if typed != *value {
                out.write(ChargenScreenEvent { screen: entity, intent: ChargenIntent::Text { tab, value: typed } });
            }
        }
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            screen.navigate(nav.direction);
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            match action.action {
                UiAction::TabNext => screen.step_tab(true),
                UiAction::TabPrev => screen.step_tab(false),
                _ => {}
            }
        }
    }
}

/// An entry activated (confirm, click) → [`ChargenScreen::activate`].
pub(crate) fn on_chargen_screen_part(
    activate: On<Activate>,
    kinds: Query<&ChargenPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut ChargenScreen>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<ChargenScreenEvent>,
) {
    let Ok(part) = kinds.get(activate.entity).copied() else { return };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else { return };
    let Ok(mut screen) = screens.get_mut(entity) else { return };
    if let Some(intent) = screen.activate(part) {
        out.write(ChargenScreenEvent { screen: entity, intent });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(n: usize, picked: Option<usize>) -> ChargenBody {
        let options = (0..n).map(|i| ChargenOptionView { name: format!("o{i}"), text: format!("text {i}") }).collect();
        ChargenBody::Options { options, picked }
    }

    fn screen(ready: bool) -> ChargenScreen {
        let tab = |body| ChargenTab { title: String::new(), missing: false, must_see: false, body };
        let text = ChargenBody::Text { value: "Ash".into(), hint: "hint".into(), suggest: Some("another".into()) };
        let tabs = vec![tab(text), tab(options(3, Some(1))), tab(options(2, None)), tab(ChargenBody::Review("all".into()))];
        ChargenScreen::new(ChargenScreenModel { tabs, ready, ..ChargenScreenModel::default() })
    }

    #[test]
    fn chargen_screen_tabs_open_on_the_pick_and_clamp() {
        let mut s = screen(true);
        assert_eq!(s.focus(), Some(ChargenPart::Text));
        assert_eq!(s.detail(), "hint");
        s.navigate(CompassOctant::West);
        assert_eq!(s.tab(), 0, "clamped");
        assert_eq!(s.activate(ChargenPart::Text), None, "Enter in the field: the next tab");
        assert_eq!((s.tab(), s.focus()), (1, Some(ChargenPart::Option(1))));
        s.navigate(CompassOctant::North);
        assert_eq!(s.detail(), "text 0", "the focused option's text");
        s.navigate(CompassOctant::East);
        assert_eq!((s.tab(), s.focus()), (2, Some(ChargenPart::Option(0))), "no pick: the first");
        s.navigate(CompassOctant::East);
        s.navigate(CompassOctant::East);
        assert_eq!((s.tab(), s.focus(), s.detail()), (3, Some(ChargenPart::Confirm), "all"));
        s.activate(ChargenPart::Tab(1));
        assert_eq!(s.tab(), 1);
    }

    #[test]
    fn enter_in_a_field_on_the_last_tab_goes_to_confirm() {
        let mut s = screen(true);
        s.model.tabs.rotate_left(1);
        s.open_tab(3);
        assert_eq!(s.focus(), Some(ChargenPart::Text));
        assert_eq!(s.activate(ChargenPart::Text), None);
        assert_eq!((s.tab(), s.focus()), (3, Some(ChargenPart::Confirm)));
    }

    #[test]
    fn confirm_leads_to_a_tab_that_must_be_seen_until_it_was_open() {
        let mut s = screen(true);
        s.model.tabs.rotate_left(1);
        s.model.tabs[3].must_see = true;
        let mut walked = s.clone();
        assert_eq!(s.activate(ChargenPart::Confirm), None, "not asked yet");
        assert_eq!((s.tab(), s.focus()), (3, Some(ChargenPart::Text)));
        s.step_tab(false);
        assert_eq!(s.activate(ChargenPart::Confirm), Some(ChargenIntent::Confirm), "from any tab, once seen");
        walked.open_tab(3);
        assert_eq!(walked.activate(ChargenPart::Confirm), Some(ChargenIntent::Confirm), "opened by the player");
        walked.model.tabs[0].must_see = true;
        assert_eq!(walked.activate(ChargenPart::Confirm), Some(ChargenIntent::Confirm), "the first tab is open from the start");
    }

    #[test]
    fn chargen_screen_picks_and_confirms_only_when_ready() {
        let mut s = screen(false);
        assert_eq!(s.activate(ChargenPart::Suggest), Some(ChargenIntent::Suggest { tab: 0 }));
        s.open_tab(1);
        assert_eq!(s.activate(ChargenPart::Option(2)), Some(ChargenIntent::Pick { tab: 1, option: 2 }));
        s.navigate(CompassOctant::South);
        s.navigate(CompassOctant::South);
        assert_eq!(s.focus(), Some(ChargenPart::Confirm));
        assert_eq!(s.detail(), "text 1", "off the list: the pick's text");
        assert_eq!(s.activate(ChargenPart::Confirm), None, "something is missing");
        s.model.ready = true;
        assert_eq!(s.activate(ChargenPart::Confirm), Some(ChargenIntent::Confirm));
    }
}
