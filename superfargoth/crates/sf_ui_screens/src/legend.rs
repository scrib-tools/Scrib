//! The line of keys: one line at the bottom that names the keys, or the pad's buttons, of the open screen and what they do now. Never for the
//! HUD layer (play). A click on a hint does what its key does ([`UiActionPress`]), so a screen needs no Back button of its own; what a click
//! on the thing itself does ("Select") is named on a pad only. Every screen says its own list ([`legend_of`]; from its live
//! state, checked against its input function); the buttons come from the live keymap, so a rebind or another pad family shows
//! at once. The HUD's edit mode names its verbs in its own line and gives no list here,
//! nor does the main menu in its classic look, whose buttons stand where the bar would.

use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_input_focus::InputFocus;
use bevy_picking::Pickable;
use bevy_picking::events::PointerClick;
use bevy_picking::pointer::PointerButton;
use bevy_ui::prelude::*;
use bevy_ui::{InteractionDisabled, ScrollPosition};
use sf_ui::Layer;
use sf_ui_css::UiClass;
use sf_ui_bevy::{
    Device, GamepadFamily, InputMode, MessageBoxView, MessageBoxes, ReaderLabels, ReaderLayout, ReaderState, RichReader, ScreenStackRes, UiAction, UiActionPress,
    UiKeymap, UiLocalizer, UiRebinder, UiScreenRoot, UiStyleRoot, screen_z,
};

use crate::kit::{EDGE, GAP, KEYS_ROOM};
use crate::keybinds::{KeybindCell, KeybindsParts};
use crate::labels::ScreenLabels;
use crate::widgets::{ScreenColors, classes, part, role, show, text_px};
use crate::{
    ChargenPart, ChargenRowKind, ChargenScreen, ChargenWindowsScreen, ComposeScreen, ContainerScreen, CraftScreen, DeathScreen, DialogueScreen, InventoryScreen, JournalUi,
    KeybindsScreen, LevelUpPart, LevelUpScreen, ListScreen, MainMenuScreen, MapScreen, OptionsScreen, PauseMenuScreen, RestScreen,
    SaveLoadScreen, ServiceLabels, ServiceListScreen, SheetScreen, StartPage, StartView, SweetSpotScreen, TradeScreen, TypeScreen, screen_of,
};

/// The legend is shown (`ui.legend.enabled`; the game binds it).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegendShown(pub bool);

/// The legend's own words; the others are the screens' labels.
#[derive(Resource, Clone, Debug)]
pub struct LegendLabels {
    pub select: String,
    pub previous: String,
    pub next: String,
    pub zoom_in: String,
    pub zoom_out: String,
    /// A number down, up.
    pub less: String,
    pub more: String,
    /// Takes an input off its action.
    pub clear: String,
    /// To the trade's deal.
    pub deal: String,
    /// Picks a stack up, to put it elsewhere.
    pub move_item: String,
    /// The map: back to the player.
    pub find_me: String,
    /// Held: turns the lock.
    pub turn: String,
    /// Tries the lock by chance.
    pub auto: String,
    /// The keyboard on the screen, its keys too.
    pub capitals: String,
    pub symbols: String,
    pub space: String,
    pub delete: String,
    pub done: String,
    pub type_letter: String,
}

impl Default for LegendLabels {
    fn default() -> Self {
        let s = |t: &str| t.to_owned();
        Self {
            select: s("Select"),
            previous: s("Previous"),
            next: s("Next"),
            zoom_in: s("Zoom in"),
            zoom_out: s("Zoom out"),
            less: s("Less"),
            more: s("More"),
            clear: s("Clear"),
            deal: s("The deal"),
            move_item: s("Move"),
            find_me: s("Find me"),
            turn: s("Turn (hold)"),
            auto: s("Try your luck"),
            capitals: s("Capitals"),
            symbols: s("Symbols"),
            space: s("Space"),
            delete: s("Delete"),
            done: s("Done"),
            type_letter: s("Type"),
        }
    }
}

/// What a screen's buttons do now.
pub(crate) type Words = Vec<(UiAction, String)>;

/// The entries that are live now.
pub(crate) fn words<const N: usize>(list: [(bool, UiAction, &str); N]) -> Words {
    list.into_iter().filter(|(live, ..)| *live).map(|(_, action, word)| (action, word.to_owned())).collect()
}

/// The screens that give a list, by component on the root.
#[derive(SystemParam)]
pub(crate) struct Screens<'w, 's> {
    pause: Query<'w, 's, &'static PauseMenuScreen>,
    main: Query<'w, 's, &'static MainMenuScreen>,
    death: Query<'w, 's, &'static DeathScreen>,
    rest: Query<'w, 's, &'static RestScreen>,
    level_up: Query<'w, 's, &'static LevelUpScreen>,
    sheet: Query<'w, 's, &'static SheetScreen>,
    list: Query<'w, 's, &'static ListScreen>,
    map: Query<'w, 's, &'static MapScreen>,
    chargen: Query<'w, 's, &'static ChargenScreen>,
    chargen_windows: Query<'w, 's, &'static ChargenWindowsScreen>,
    saves: Query<'w, 's, &'static SaveLoadScreen>,
    start: Query<'w, 's, &'static StartPage>,
    options: Query<'w, 's, &'static OptionsScreen>,
    keybinds: Query<'w, 's, (&'static KeybindsScreen, &'static KeybindsParts)>,
    keybind_cells: Query<'w, 's, &'static KeybindCell>,
    journal: Query<'w, 's, &'static JournalUi>,
    dialogue: Query<'w, 's, &'static DialogueScreen>,
    inventory: Query<'w, 's, &'static InventoryScreen>,
    container: Query<'w, 's, &'static ContainerScreen>,
    trade: Query<'w, 's, &'static TradeScreen>,
    services: Query<'w, 's, &'static ServiceListScreen>,
    craft: Query<'w, 's, &'static CraftScreen>,
    compose: Query<'w, 's, &'static ComposeScreen>,
    sweet_spot: Query<'w, 's, &'static SweetSpotScreen>,
    typing: Query<'w, 's, &'static TypeScreen>,
    readers: Query<'w, 's, (Entity, &'static RichReader, &'static ReaderState)>,
    boxes: Query<'w, 's, (), With<MessageBoxView>>,
    asked: Option<Res<'w, MessageBoxes>>,
    reader_labels: Option<Res<'w, ReaderLabels>>,
    service_labels: Res<'w, ServiceLabels>,
    localizer: Option<Res<'w, UiLocalizer>>,
    keymap: Option<Res<'w, UiKeymap>>,
    rebinder: Option<Res<'w, UiRebinder>>,
    // What the router's Confirm would press, on the screens that leave the focus to it.
    focus: Option<Res<'w, InputFocus>>,
    disabled: Query<'w, 's, (), With<InteractionDisabled>>,
    parents: Query<'w, 's, &'static ChildOf>,
    scrolls: Query<'w, 's, (&'static ScrollPosition, &'static ComputedNode)>,
}

impl Screens<'_, '_> {
    /// The focus is on something live in `root`.
    fn focused_in(&self, root: Entity) -> bool {
        let focus = self.focus.as_ref().and_then(|f| f.get());
        focus.is_some_and(|f| !self.disabled.contains(f) && screen_of(f, &self.parents, |e| e == root).is_some())
    }

    /// A book or scroll: `sf_ui_bevy`'s `reader_input`; the router closes it on Back.
    fn reader(&self, root: Entity, own: &LegendLabels) -> Option<Words> {
        let (_, reader, state) = self.readers.iter().find(|(e, ..)| screen_of(*e, &self.parents, |e| e == root).is_some())?;
        let labels = self.reader_labels.as_ref()?;
        let (back, on) = match reader.layout {
            ReaderLayout::Book => (state.view() > 0, state.view() + 1 < state.view_count()),
            ReaderLayout::Scroll => {
                let at = state.viewport().and_then(|v| self.scrolls.get(v).ok());
                at.map_or((false, false), |(pos, node)| {
                    let hidden = (node.content_size().y - node.size().y) * node.inverse_scale_factor();
                    (pos.y > 0.0, pos.y + 1.0 < hidden)
                })
            }
        };
        Some(words([
            (self.focused_in(root), UiAction::Confirm, &own.select),
            (back, UiAction::TabPrev, &own.previous),
            (on, UiAction::TabNext, &own.next),
            (reader.takeable, UiAction::Context1, &labels.take),
            (true, UiAction::Back, &labels.close),
        ]))
    }

    /// A message box: Back picks its cancel button, if it has one.
    fn message(&self, root: Entity, own: &LegendLabels) -> Option<Words> {
        let asked = self.asked.as_ref()?.0.current().filter(|_| self.boxes.contains(root))?;
        let cancel = asked.cancel.and_then(|i| asked.buttons.get(i));
        Some(words([
            (self.focused_in(root), UiAction::Confirm, &own.select),
            (cancel.is_some(), UiAction::Back, cancel.map_or("", |c| c)),
        ]))
    }
}

/// The list of the screen on `root`; empty for one that gives none.
fn legend_of(root: Entity, on_pad: bool, screens: &Screens, labels: &ScreenLabels, l: &LegendLabels) -> Words {
    let mut out = Words::new();
    let mut say = |live: bool, action, word: &str| {
        if live {
            out.push((action, word.to_owned()));
        }
    };
    if let Ok(s) = screens.pause.get(root) {
        say(true, UiAction::Confirm, &l.select);
        say(true, UiAction::Back, if s.asking().is_some() { &labels.no } else { &labels.resume });
    } else if let Ok(s) = screens.main.get(root) {
        // The classic menu's buttons stand at the bottom, where the bar would cover the last one.
        if !s.modern() {
            return out;
        }
        say(true, UiAction::Confirm, &l.select);
        if s.asking_quit() {
            say(true, UiAction::Back, &labels.no);
        } else if let Some(entry) = s.model.back.as_deref().and_then(|b| s.model.entry(b)).filter(|e| e.enabled) {
            say(true, UiAction::Back, &entry.label);
        }
    } else if let Ok(s) = screens.death.get(root) {
        // It never closes itself: no Back.
        say(s.focus().is_some(), UiAction::Confirm, &l.select);
    } else if let Ok(s) = screens.rest.get(root) {
        say(s.focus().is_some(), UiAction::Confirm, &l.select);
        say(true, UiAction::Back, &labels.back);
    } else if let Ok(s) = screens.level_up.get(root) {
        let live = match s.focus() {
            Some(LevelUpPart::Row(i)) => s.model.rows.get(i).is_some_and(|r| r.pickable),
            Some(LevelUpPart::Confirm) => s.complete(),
            None => false,
        };
        say(live, UiAction::Confirm, &l.select);
        say(true, UiAction::Back, &labels.back);
    } else if let Ok(s) = screens.sheet.get(root) {
        match s.model.field.as_ref().filter(|_| s.typing()) {
            Some(field) => say(true, UiAction::Confirm, &field.button),
            None => say(s.focused().is_some_and(|r| !r.key.is_empty()), UiAction::Confirm, &l.select),
        }
        say(true, UiAction::Back, &labels.back);
    } else if let Ok(s) = screens.list.get(root) {
        let does = s.focused().map(|r| &r.act).into_iter().chain([&s.model.act]).find(|t| !t.is_empty()).unwrap_or(&l.select);
        say(s.focused().is_some_and(|r| !r.key.is_empty()), UiAction::Confirm, does);
        say(true, UiAction::Back, &labels.back);
    } else if let Ok(s) = screens.map.get(root) {
        return s.legend(labels, l, on_pad);
    } else if let Ok(s) = screens.chargen.get(root) {
        let (live, does) = match s.focus() {
            Some(ChargenPart::Confirm) => (s.model.ready, &l.select),
            // On the pick, in the field and on its button Confirm goes on; from the last field it only leaves the field.
            Some(ChargenPart::Option(_) | ChargenPart::Text | ChargenPart::Next) => (s.has_next(), &s.model.next_label),
            // A slider has nothing to confirm.
            Some(ChargenPart::Row(i)) => (s.row(i).is_some_and(|r| !matches!(r.kind, ChargenRowKind::Slider { .. })), &l.select),
            other => (other.is_some(), &l.select),
        };
        say(live, UiAction::Confirm, does);
        say(s.tab() > 0, UiAction::TabPrev, &l.previous);
        say(s.tab() + 1 < s.model.tabs.len(), UiAction::TabNext, &l.next);
        say(true, UiAction::Back, &labels.back);
    } else if let Ok(s) = screens.chargen_windows.get(root) {
        say(s.confirms(), UiAction::Confirm, &l.select);
        say(s.model.back.is_some(), UiAction::Back, s.model.back.as_deref().unwrap_or_default());
    } else if let Ok(s) = screens.saves.get(root) {
        say(true, UiAction::Confirm, &l.select);
        if s.pending().is_some() {
            say(true, UiAction::Back, &labels.cancel);
        } else {
            let saved = matches!(s.selected(), Some(crate::SaveLoadRow::Entry(_)));
            say(s.model.can_delete && saved, UiAction::Context1, &labels.delete);
            say(true, UiAction::Back, &labels.back);
        }
    } else if let Ok(s) = screens.start.get(root) {
        say(s.focus().is_some_and(|act| !s.model.off(act)), UiAction::Confirm, &l.select);
        say(s.view() != StartView::Home, UiAction::Back, &labels.back);
    } else if let Ok(s) = screens.options.get(root) {
        return s.legend(labels, l);
    } else if let (Ok((s, parts)), Some(keymap)) = (screens.keybinds.get(root), &screens.keymap) {
        let asking = screens.rebinder.as_ref().is_some_and(|r| r.0.pending().is_some());
        return s.legend(labels, l, parts, &screens.keybind_cells, &keymap.0, asking);
    } else if let Ok(s) = screens.journal.get(root) {
        return s.legend(labels, l, screens.focused_in(root));
    } else if let Ok(s) = screens.dialogue.get(root) {
        return s.legend(labels, l);
    } else if let Ok(s) = screens.inventory.get(root) {
        return s.legend(labels, l, screens.localizer.as_deref());
    } else if let Ok(s) = screens.container.get(root) {
        return s.legend(labels);
    } else if let Ok(s) = screens.trade.get(root) {
        return s.legend(labels, l, &screens.service_labels);
    } else if let Ok(s) = screens.services.get(root) {
        return s.legend(labels, l, &screens.service_labels);
    } else if let Ok(s) = screens.craft.get(root) {
        return s.legend(labels, l);
    } else if let Ok(s) = screens.compose.get(root) {
        return s.legend(labels, l);
    } else if let Ok(s) = screens.sweet_spot.get(root) {
        return s.legend(labels, l);
    } else if let Ok(s) = screens.typing.get(root) {
        return s.legend(labels, l);
    } else if let Some(list) = screens.message(root, l).or_else(|| screens.reader(root, l)) {
        return list;
    }
    out
}

/// On a hint of the line: the action a click does.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegendKey(pub UiAction);

/// On the root of a screen whose pages fill the window without being [`role::SCREEN`] itself: where its line of keys begins, percent of the
/// width (the worn view's stays clear of the body).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct LineStart(pub f32);

/// A click on a hint is a press of its key.
pub(crate) fn press_hint(click: On<PointerClick>, hints: Query<&LegendKey>, mut presses: MessageWriter<UiActionPress>) {
    if click.button == PointerButton::Primary
        && let Ok(LegendKey(action)) = hints.get(click.entity)
    {
        presses.write(UiActionPress(*action));
    }
}

/// The bar.
#[derive(Component, Debug, Default)]
pub struct Legend {
    hints: Vec<crate::carry::Hint>,
    seen: Vec<(String, String)>,
    /// `None`: a hint that is only read.
    acts: Vec<Option<UiAction>>,
    /// On a screen that fills the window; else the line needs a ground of its own.
    bare: Option<bool>,
}

/// The device in use and what its buttons are called.
#[derive(SystemParam)]
pub(crate) struct Pad<'w> {
    keymap: Option<Res<'w, UiKeymap>>,
    mode: Option<Res<'w, InputMode>>,
    family: Option<Res<'w, GamepadFamily>>,
    rebinder: Option<Res<'w, UiRebinder>>,
}

/// An open screen: which, how high it is drawn, its classes.
type ScreenRoot = (Entity, &'static UiScreenRoot, Option<&'static GlobalZIndex>, Option<&'static UiClass>, Option<&'static LineStart>);

/// The line of the screen that has the input, over it.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn sync_legend(
    mut commands: Commands,
    shown: Res<LegendShown>,
    colors: Res<ScreenColors>,
    (labels, own): (Res<ScreenLabels>, Res<LegendLabels>),
    stack: Res<ScreenStackRes>,
    pad: Pad,
    screens: Screens,
    roots: Query<ScreenRoot, Without<Legend>>,
    mut bars: Query<(Entity, &mut Legend, &mut GlobalZIndex)>,
    mut nodes: Query<&mut Node>,
) {
    let Ok((bar, mut legend, mut z)) = bars.single_mut() else {
        if shown.0 {
            commands.spawn((
                part("sf-legend"),
                UiStyleRoot,
                Legend::default(),
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    display: Display::None,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    align_content: AlignContent::Center,
                    min_height: text_px(KEYS_ROOM),
                    column_gap: text_px(GAP[2]),
                    padding: UiRect::axes(Val::Vw(EDGE[0]), text_px(GAP[1])),
                    ..Node::default()
                },
                BackgroundColor(Color::NONE),
                GlobalZIndex(0),
                Pickable::IGNORE,
            ));
        }
        return;
    };
    let on_pad = pad.mode.as_ref().is_some_and(|m| m.0 == Device::Gamepad);
    // While a key is captured no button does what it says.
    let open = pad.rebinder.as_ref().is_none_or(|r| !r.0.blocks_ui());
    let target = stack.0.input_target().filter(|t| shown.0 && open && t.layer != Layer::Hud);
    let glyph = crate::carry::glyphs(pad.keymap.as_deref(), pad.mode.as_deref(), pad.family.as_deref());
    let mut words: Vec<(String, String)> = Vec::new();
    let mut acts: Vec<Option<UiAction>> = Vec::new();
    if let Some(target) = target {
        let mut top = screen_z(target.layer, stack.0.layer(target.layer).len());
        let mut list = Words::new();
        // What the right button does where the mouse is: no action, so a click on the hint does nothing.
        let mut right_press = None;
        let (mut fills, mut start) = (false, EDGE[0]);
        for (root, _, z, class, line) in roots.iter().filter(|(_, r, ..)| r.0 == target.id) {
            fills |= class.is_some_and(|c| c.0.split(' ').any(|c| c == role::SCREEN));
            if let Some(line) = line {
                (fills, start) = (true, line.0);
            }
            // A message box draws above its layer.
            top = z.map_or(top, |z| top.max(z.0 + 1));
            if let Ok(map) = screens.map.get(root)
                && !map.pins_middle(on_pad)
            {
                right_press = Some(map.pin_word(false, &labels).to_owned());
            }
            list.extend(legend_of(root, on_pad, &screens, &labels, &own));
        }
        // By mouse and keys one presses the thing itself; the word says nothing there.
        list.retain(|(action, word)| on_pad || *action != UiAction::Confirm || *word != own.select);
        for (action, word) in list {
            let glyph = glyph(action);
            if !glyph.is_empty() {
                words.push((glyph, word));
                acts.push(Some(action));
            }
        }
        if let Some(word) = right_press
            && let Some(button) = pad.keymap.as_ref().and_then(|k| k.0.input_glyph("mouse:Right", pad.family.as_ref().map(|f| f.0).unwrap_or_default()))
        {
            words.push((button.label, word));
            acts.push(None);
        }
        if legend.bare != Some(fills) {
            legend.bare = Some(fills);
            commands.entity(bar).insert((
                classes("sf-legend", &[("bare", fills)]),
                BackgroundColor(if fills { Color::NONE } else { colors.scrim }),
            ));
        }
        if let Ok(node) = nodes.get(bar)
            && node.padding.left != Val::Vw(start)
            && let Ok(mut node) = nodes.get_mut(bar)
        {
            node.padding.left = Val::Vw(start);
        }
        z.set_if_neq(GlobalZIndex(top));
    }
    if let Ok(mut node) = nodes.get_mut(bar) {
        show(&mut node, !words.is_empty());
    }
    while legend.hints.len() < words.len() {
        legend.hints.push(crate::carry::spawn_hint(&mut commands, bar, &colors));
    }
    if legend.acts != acts {
        for (hint, action) in legend.hints.iter().zip(&acts) {
            match action {
                Some(action) => commands.entity(hint.root).insert(LegendKey(*action)),
                None => commands.entity(hint.root).remove::<LegendKey>(),
            };
        }
        legend.acts = acts;
    }
    let legend = &mut *legend;
    crate::carry::write_hints(&mut commands, &mut nodes, &legend.hints, &mut legend.seen, words);
}
