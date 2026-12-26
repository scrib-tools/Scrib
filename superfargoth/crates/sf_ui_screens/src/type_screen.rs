//! The keyboard on the screen, for typing with a pad (`docs/specs/pad-typing.md`): opened over any screen when the player confirms on a text
//! field ([`UiTypeText`]). It has its own copy of the text ([`sf_ui::typing::Typist`]); Done writes it into the field, which the screen
//! below reads like typing, Back leaves the field alone. The letters are `ui.type_keys` records ([`TypeKeys`]).
//!
//! Parts: `sf-type` (the root), `-window`, `-text`, `-row`, `-key` (`.letter`; a verb's is `.selected` while its page is on).

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_input::ButtonState;
use bevy_input::keyboard::{Key, KeyboardInput};
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_log::warn;
use bevy_math::CompassOctant;
use bevy_text::EditableText;
use bevy_ui::prelude::*;
use bevy_ui_widgets::Activate;
use sf_records::RecordDb;
use sf_tunables_bevy::Tunables;
use sf_ui::typing::{ENABLED, KEYS, TYPE_KEYS_OPTIONS, TypeKeysDef, TypePage, TypeSpot, TypeVerb, Typist, type_keys};
use sf_ui::{SettingOption, SettingValue};
use sf_ui_bevy::{
    ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiLocalizer, UiNavEvent, UiOwnsFocus, UiPadTyping, UiRegistryRes, UiScreenRoot, UiSettingsStore, UiTypeText,
};

use crate::chargen_screen::set_classes;
use crate::kit::{GAP, KEYS_ROOM};
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::theme::{missing, name};
use crate::widgets::{ScreenColors, classes, label, part, part_as, relabel, role, set_label, spawn_framed_button, text_px};
use crate::{is_target, on_target};

/// The `ui.screen` record the keyboard opens as; without it a pad's confirm activates the field.
// content: code (the engine's own screen, which each game's records place, as its message box)
pub const TYPE_SCREEN: &str = "sf.typing";

/// The letters of the loaded records and the ones in use. The game hands in its records ([`Self::set_records`]).
#[derive(Resource, Default)]
pub struct TypeKeys {
    keys: BTreeMap<String, TypeKeysDef>,
    chosen: String,
}

impl TypeKeys {
    /// The letters of `db`; a record that cannot be used is left out and named in the log.
    pub fn set_records(&mut self, db: &RecordDb) {
        let (keys, issues) = type_keys(db);
        for issue in issues {
            warn!("type keys {issue}");
        }
        self.keys = keys;
    }

    /// The ones chosen, else the first; `None` without a record.
    #[must_use]
    pub fn current(&self) -> Option<&TypeKeysDef> {
        self.keys.get(&self.chosen).or_else(|| self.keys.values().min_by_key(|k| k.order))
    }
}

/// `ui.typing.*` → the letters in use, and whether the router asks for them.
pub(crate) fn follow_choice(tunables: Res<Tunables>, mut keys: ResMut<TypeKeys>, mut on: ResMut<UiPadTyping>) {
    if let Some(id) = tunables.id(KEYS.name())
        && keys.chosen != tunables.text(id)
    {
        tunables.text(id).clone_into(&mut keys.chosen);
    }
    if let Some(id) = tunables.id(ENABLED.name()) {
        on.set_if_neq(UiPadTyping(tunables.flag(id)));
    }
}

/// The letters as choices of the options screen, by `order`; a stored one that is gone stays, last.
pub(crate) fn offer(keys: Res<TypeKeys>, localizer: Option<Res<UiLocalizer>>, store: Option<ResMut<UiSettingsStore>>) {
    let Some(mut store) = store else { return };
    if keys.keys.is_empty() {
        return;
    }
    let words = localizer.as_ref().map(|l| &l.0);
    let mut sorted: Vec<_> = keys.keys.iter().collect();
    sorted.sort_by_key(|(_, def)| def.order);
    let mut offered: Vec<_> =
        sorted.into_iter().map(|(id, def)| SettingOption { id: id.clone(), label: name(if def.label.is_empty() { id } else { &def.label }, words) }).collect();
    if let Some(SettingValue::Text(stored)) = store.0.get(KEYS.name())
        && !keys.keys.contains_key(stored)
    {
        offered.push(SettingOption { id: stored.clone(), label: missing(stored, "hud-layout-not-installed", words) });
    }
    if store.0.offered(TYPE_KEYS_OPTIONS).unwrap_or_default() != offered {
        for issue in store.0.offer_options(TYPE_KEYS_OPTIONS, offered) {
            warn!("type keys: {issue}");
        }
    }
}

/// On the root: the text being typed, and the field it is for.
#[derive(Component, Clone, Debug)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct TypeScreen {
    field: Entity,
    typist: Typist,
}

impl TypeScreen {
    /// `keys`: usable; `most` characters, `None`: no end.
    pub(crate) fn new(field: Entity, keys: TypeKeysDef, text: String, most: Option<usize>) -> Self {
        Self { field, typist: Typist::new(keys, text, most) }
    }

    #[must_use]
    pub const fn typist(&self) -> &Typist {
        &self.typist
    }

    /// What the buttons do (`legend.rs`; checked against [`type_screen_input`]).
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels) -> Words {
        let some = !self.typist.text().is_empty();
        words([
            (true, UiAction::Confirm, if self.typist.verb(self.typist.spot()).is_some() { &own.select } else { &own.type_letter }),
            (some, UiAction::Context1, &own.delete),
            (true, UiAction::Context2, &own.space),
            (true, UiAction::TabPrev, &own.capitals),
            (true, UiAction::TabNext, &own.symbols),
            (true, UiAction::OpenMenu, &own.done),
            (true, UiAction::Back, &labels.cancel),
        ])
    }
}

/// On a key.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct TypeKeyAt(TypeSpot);

/// The screen's parts.
#[derive(Component, Debug)]
pub struct TypeScreenParts {
    text: Entity,
    keys: Vec<(TypeSpot, Entity)>,
    seen: Option<Typist>,
}

/// The least width of a key.
const KEY_WIDTH: f32 = 44.0; // tunables: const (UI layout)

/// A field asks for letters → the screen over it. No record or no letters: the field is activated, as without a keyboard.
pub(crate) fn open_type_screen(
    mut commands: Commands,
    mut asks: MessageReader<UiTypeText>,
    fields: Query<&EditableText>,
    keys: Res<TypeKeys>,
    registry: Option<Res<UiRegistryRes>>,
    mut stack: ResMut<ScreenStackRes>,
) {
    for UiTypeText { field } in asks.read().copied() {
        let Ok(text) = fields.get(field) else { continue };
        if stack.0.is_open(TYPE_SCREEN) {
            continue;
        }
        let Some((keys, _)) = keys.current().zip(registry.as_ref().and_then(|r| stack.0.push(&r.0, TYPE_SCREEN).ok())) else {
            commands.trigger(Activate { entity: field });
            continue;
        };
        let screen = TypeScreen::new(field, keys.clone(), text.value().to_string(), text.max_characters);
        commands.spawn((UiScreenRoot(TYPE_SCREEN.into()), screen));
    }
}

pub(crate) fn spawn_type_screen(mut commands: Commands, colors: Res<ScreenColors>, own: Res<LegendLabels>, roots: Query<(Entity, &TypeScreen), Added<TypeScreen>>) {
    for (root, screen) in &roots {
        let c = &mut commands;
        c.entity(root).insert((
            part("sf-type"),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                flex_direction: FlexDirection::Column,
                padding: UiRect::bottom(text_px(KEYS_ROOM)),
                ..Node::default()
            },
        ));
        let window = Node { flex_direction: FlexDirection::Column, row_gap: text_px(GAP[1]), padding: UiRect::all(text_px(GAP[2])), max_width: Val::Percent(100.0), ..Node::default() };
        let window = c.spawn((part_as("sf-type-window", role::WINDOW), window, BackgroundColor(colors.panel), ChildOf(root))).id();
        let text = c.spawn((label("sf-type-text", "", &colors), ChildOf(window))).id();
        let mut keys = Vec::new();
        for (row, len) in screen.typist.shape().into_iter().enumerate() {
            // Only the words may need a second line.
            let verbs = screen.typist.verb(TypeSpot { row, at: 0 }).is_some();
            let flex_wrap = if verbs { FlexWrap::Wrap } else { FlexWrap::NoWrap };
            let line = Node { column_gap: text_px(GAP[0]), justify_content: JustifyContent::Center, flex_wrap, ..Node::default() };
            let line = c.spawn((part("sf-type-row"), line, ChildOf(window))).id();
            for at in 0..len {
                let spot = TypeSpot { row, at };
                let words = match screen.typist.verb(spot) {
                    Some(TypeVerb::Capitals) => own.capitals.clone(),
                    Some(TypeVerb::Symbols) => own.symbols.clone(),
                    Some(TypeVerb::Space) => own.space.clone(),
                    Some(TypeVerb::Delete) => own.delete.clone(),
                    Some(TypeVerb::Done) => own.done.clone(),
                    None => String::new(),
                };
                let (key, _) = spawn_framed_button(c, Some(line), "sf-type-key", words, &colors);
                c.entity(key).insert(TypeKeyAt(spot)).entry::<Node>().and_modify(|mut node| {
                    node.min_width = text_px(KEY_WIDTH);
                    node.justify_content = JustifyContent::Center;
                });
                if !verbs {
                    // A theme's least width of a button is for words.
                    c.entity(key).insert(classes("sf-type-key", &[(role::FRAMED, true), ("letter", true)]));
                }
                keys.push((spot, key));
            }
        }
        c.entity(root).insert(TypeScreenParts { text, keys, seen: None });
    }
}

/// The text → the field, if it is another, and the screen closes.
fn finish(screen: &TypeScreen, fields: &mut Query<&mut EditableText>, stack: &mut ScreenStackRes) {
    if let Ok(mut field) = fields.get_mut(screen.field)
        && field.value() != screen.typist.text()
    {
        field.editor_mut().set_text(screen.typist.text());
    }
    stack.0.close(TYPE_SCREEN);
}

/// Directions, the buttons with a verb, and a real keyboard, whose first letter goes in and gives the field back.
pub(crate) fn type_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut typed: MessageReader<KeyboardInput>,
    mut screens: Query<(&UiScreenRoot, &mut TypeScreen)>,
    mut fields: Query<&mut EditableText>,
    mut stack: ResMut<ScreenStackRes>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    let typed: Vec<KeyboardInput> = typed.read().filter(|k| k.state == ButtonState::Pressed).cloned().collect();
    for (root, mut screen) in &mut screens {
        if !is_target(&stack, root) {
            continue;
        }
        let letters: String = typed.iter().filter_map(|k| if let Key::Character(c) = &k.logical_key { Some(c.as_str()) } else { None }).collect();
        if !letters.is_empty() {
            letters.chars().for_each(|c| screen.typist.add(c));
            finish(&screen, &mut fields, &mut stack);
            continue;
        }
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            let (right, down) = match nav.direction {
                CompassOctant::West => (-1, 0),
                CompassOctant::East => (1, 0),
                CompassOctant::North => (0, -1),
                _ => (0, 1),
            };
            screen.typist.step(right, down);
        }
        let mine: Vec<UiAction> = actions.iter().filter(|a| a.screen == root.0).map(|a| a.action).collect();
        // Escape is both Back and the menu key: Back wins.
        if mine.contains(&UiAction::Back) {
            stack.0.close(TYPE_SCREEN);
            continue;
        }
        let done = mine.iter().any(|action| {
            let verb = match action {
                UiAction::Context1 => TypeVerb::Delete,
                UiAction::Context2 => TypeVerb::Space,
                UiAction::TabPrev => TypeVerb::Capitals,
                UiAction::TabNext => TypeVerb::Symbols,
                UiAction::OpenMenu => TypeVerb::Done,
                _ => return false,
            };
            screen.typist.act(verb)
        });
        if done {
            finish(&screen, &mut fields, &mut stack);
        }
    }
}

/// Confirm or a click on a key.
pub(crate) fn on_type_key(
    press: On<Activate>,
    keys: Query<&TypeKeyAt>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut TypeScreen>,
    mut fields: Query<&mut EditableText>,
    mut stack: ResMut<ScreenStackRes>,
) {
    let Ok(TypeKeyAt(spot)) = keys.get(press.entity) else { return };
    if !on_target(press.entity, &parents, &roots, &stack) {
        return;
    }
    for mut screen in &mut screens {
        screen.typist.go_to(*spot);
        if screen.typist.press() {
            finish(&screen, &mut fields, &mut stack);
        }
    }
}

/// The text, what stands on the keys, and the focus. Writes only what changed.
pub(crate) fn sync_type_screen(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    mut screens: Query<(&UiScreenRoot, &TypeScreen, &mut TypeScreenParts)>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, screen, mut parts) in &mut screens {
        let now = &screen.typist;
        let page = parts.seen.as_ref().map(Typist::page);
        if parts.seen.as_ref().map(Typist::text) != Some(now.text()) {
            set_label(&mut commands, parts.text, format!("{}|", now.text()), colors.text);
        }
        if page != Some(now.page()) {
            for (spot, key) in &parts.keys {
                if let Some(letter) = now.letter(*spot) {
                    relabel(&mut commands, *key, letter.to_string(), colors.text);
                }
                let on = match now.verb(*spot) {
                    Some(TypeVerb::Capitals) => now.page() == TypePage::Capitals,
                    Some(TypeVerb::Symbols) => now.page() == TypePage::Symbols,
                    _ => continue,
                };
                set_classes(&mut commands, *key, classes("sf-type-key", &[(role::FRAMED, true), ("selected", on)]));
            }
        }
        if parts.seen.as_ref() != Some(now) {
            parts.seen = Some(now.clone());
        }
        if is_target(&stack, root)
            && let Some((_, key)) = parts.keys.iter().find(|(spot, _)| *spot == now.spot())
            && focus.get() != Some(*key)
        {
            focus.set(*key, FocusCause::Navigated);
        }
    }
}
