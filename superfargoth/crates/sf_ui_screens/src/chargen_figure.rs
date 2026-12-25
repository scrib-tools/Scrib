//! The first column of a creation window with a picture ([`crate::chargen_windows`]): the picture, the slider that turns it,
//! and the line of a stepper. The app draws into the picture ([`ChargenWindowsParts::picture`]) and reads how far it is turned
//! ([`ChargenWindowsScreen::turned`]).
//!
//! The slider: drag it or press its track, left and right while it has the focus, the wheel over it or over the picture (down is
//! on, as in the original: [`sf_ui::turn`]), the scroll stick sideways wherever the focus is.
//!
//! The full screen ([`crate::chargen_screen`]) has no slider: its figure turns by the wheel, a drag and the scroll stick, and goes round.
//!
//! Parts: `sf-chargen-figure-column`, `-picture`, `-turn`, `-slider`, `-thumb`, `-stepper`, `-less`, `-more`, `-stepper-value`
//! (each `sf-chargen-..`).

use bevy_ecs::prelude::*;
use bevy_input::mouse::MouseScrollUnit;
use bevy_ecs::system::SystemParam;
use bevy_picking::events::{PointerDrag, PointerScroll};
use bevy_picking::pointer::PointerButton;
use bevy_text::Justify;
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Button, ScrollArea, SliderRange, SliderStep, SliderValue, ValueChange};
use sf_ui::turn::{LAST, PAGE, STICK};
use sf_ui_bevy::{ScreenStackRes, UiFocusable, UiScreenRoot, UiScrollEvent, WHEEL_LINE};

use crate::chargen_screen::ChargenScreen;
use crate::chargen_windows::{ChargenFigure, ChargenWindowsPart, ChargenWindowsParts, ChargenWindowsScreen};
use crate::kit::{self, GAP};
use crate::labels::ScreenLabels;
use crate::widgets::{ScreenColors, StatBar, breaks_words, label, line, part, spawn_button, spawn_slider, text_px, thumb_left};
use crate::{on_target, screen_of};

/// The column's share of the window: the other columns have 1.
const SHARE: f32 = 1.4; // tunables: const (layout proportion)
/// The least height of the picture; the column scrolls before it is smaller.
const PICTURE_HEIGHT: f32 = 120.0; // tunables: const (UI layout height, px)

/// How far keys, wheel and stick turn the picture (`ui.turn.*`; the game binds it).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ChargenTurnPace {
    pub page: f32,
    pub stick: f32,
}

impl Default for ChargenTurnPace {
    fn default() -> Self {
        Self { page: PAGE.default_value(), stick: STICK.default_value() }
    }
}

/// The wheel over it turns the picture.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Turns;

/// The slider of the picture.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct ChargenSlider;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ChargenFigureParts {
    pub picture: Entity,
    /// What takes the focus; the slider is in it.
    pub row: Entity,
    slider: Entity,
    thumb: Entity,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct StepperParts {
    pub row: Entity,
    pub less: Entity,
    pub value: Entity,
    pub more: Entity,
}

/// The column and what is over the steppers.
pub(crate) fn spawn_figure(commands: &mut Commands, body: Entity, figure: &ChargenFigure, turned: f32, colors: &ScreenColors) -> (Entity, Option<ChargenFigureParts>) {
    let node = Node { flex_grow: SHARE, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), row_gap: text_px(GAP[1]), flex_direction: FlexDirection::Column, overflow: Overflow::scroll_y(), ..Node::default() };
    let holder = commands.spawn((part("sf-chargen-figure-column"), node, ScrollArea, ChildOf(body))).id();
    if !figure.title.is_empty() {
        let title = commands.spawn((kit::small_text("sf-chargen-title", figure.title.clone(), colors), ChildOf(holder))).id();
        commands.entity(title).insert(Node { flex_shrink: 0.0, ..Node::default() });
    }
    if !figure.shown {
        return (holder, None);
    }
    let node = Node { flex_grow: 1.0, flex_shrink: 0.0, flex_basis: text_px(PICTURE_HEIGHT), ..Node::default() };
    let picture = commands.spawn((part("sf-chargen-picture"), Turns, node, ChildOf(holder))).id();
    let node = Node { padding: UiRect::all(text_px(GAP[1])), flex_shrink: 0.0, ..Node::default() };
    let row = commands.spawn((part("sf-chargen-turn"), node, Button, UiFocusable, Turns, ChargenWindowsPart::Turn, ChildOf(holder))).id();
    let bar = StatBar { current: turned, max: LAST, kind: String::new() };
    let widget = (SliderRange::new(0.0, LAST), SliderStep(PAGE.default_value()), SliderValue(turned));
    let (slider, thumb) = spawn_slider(commands, row, ["sf-chargen-slider", "sf-chargen-thumb"], bar, widget, colors);
    commands.entity(slider).insert(ChargenSlider).entry::<Node>().and_modify(|mut node| node.width = Val::Percent(100.0));
    (holder, Some(ChargenFigureParts { picture, row, slider, thumb }))
}

/// An arrow, the title with the pick, and an arrow; the row takes the focus.
pub(crate) fn spawn_stepper(commands: &mut Commands, holder: Entity, labels: &ScreenLabels, colors: &ScreenColors) -> StepperParts {
    let node = Node { padding: UiRect::axes(text_px(GAP[1]), text_px(GAP[0])), column_gap: text_px(GAP[1]), min_width: Val::Px(0.0), ..line() };
    let row = commands.spawn((part("sf-chargen-stepper"), node, Button, UiFocusable, ChildOf(holder))).id();
    let (less, _) = spawn_button(commands, Some(row), "sf-chargen-less", &labels.prev, colors);
    // One text, or the row would break between the title and the pick wherever it likes.
    let value = commands.spawn((label("sf-chargen-stepper-value", "", colors), ChildOf(row))).id();
    let node = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..Node::default() };
    commands.entity(value).insert((node, breaks_words().with_justify(Justify::Center)));
    let (more, _) = spawn_button(commands, Some(row), "sf-chargen-more", &labels.next, colors);
    StepperParts { row, less, value, more }
}

/// Where the slider stands → its thumb. Writes only what changed.
pub(crate) fn sync_turn(
    screens: Query<(&ChargenWindowsScreen, &ChargenWindowsParts)>,
    mut sliders: Query<(&mut StatBar, &SliderValue)>,
    mut thumbs: Query<&mut Node>,
    mut commands: Commands,
) {
    for (screen, parts) in &screens {
        let (Some(turned), Some(figure)) = (screen.turned(), &parts.figure) else { continue };
        let Ok((mut bar, value)) = sliders.get_mut(figure.slider) else { continue };
        bar.set_if_neq(StatBar { current: turned, max: LAST, kind: String::new() });
        let now = SliderValue(turned);
        if *value != now {
            commands.entity(figure.slider).insert(now);
        }
        let left = thumb_left(SliderRange::new(0.0, LAST), now);
        if let Ok(mut node) = thumbs.get_mut(figure.thumb)
            && node.left != left
        {
            node.left = left;
        }
    }
}

/// The slider dragged, or its track pressed.
pub(crate) fn on_chargen_slider(
    change: On<ValueChange<f32>>,
    sliders: Query<(), With<ChargenSlider>>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    stack: Res<ScreenStackRes>,
    mut screens: Query<&mut ChargenWindowsScreen>,
    mut commands: Commands,
) {
    if !sliders.contains(change.source) || !on_target(change.source, &parents, &roots, &stack) {
        return;
    }
    let Some(mut screen) = screen_of(change.source, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok()) else { return };
    screen.turn_with_focus(change.value.round());
    // At once, not at the next sync: a drag starts from the widget's value.
    if let Some(turned) = screen.turned() {
        commands.entity(change.source).insert(SliderValue(turned));
    }
}

/// Both creation screens, as far as their picture turns.
#[derive(SystemParam)]
pub(crate) struct Turned<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    roots: Query<'w, 's, &'static UiScreenRoot>,
    stack: Res<'w, ScreenStackRes>,
    windows: Query<'w, 's, (Entity, &'static mut ChargenWindowsScreen)>,
    screens: Query<'w, 's, (Entity, &'static mut ChargenScreen)>,
}

impl Turned<'_, '_> {
    /// The screen `part` is on, if it is the one that is played.
    fn screen(&self, part: Entity) -> Option<Entity> {
        if !on_target(part, &self.parents, &self.roots, &self.stack) {
            return None;
        }
        screen_of(part, &self.parents, |e| self.windows.contains(e) || self.screens.contains(e))
    }

    /// Turns the picture of `screen` by so many places; none without a picture.
    fn by(&mut self, screen: Entity, places: f32) {
        if let Ok((_, mut screen)) = self.windows.get_mut(screen) {
            if let Some(turned) = screen.turned() {
                screen.turn(turned + places);
            }
        } else if let Ok((_, mut screen)) = self.screens.get_mut(screen)
            && let Some(turned) = screen.turned()
        {
            screen.turn(turned + places);
        }
    }
}

/// The wheel over the picture or the slider.
pub(crate) fn on_chargen_wheel(mut scroll: On<PointerScroll>, areas: Query<(), With<Turns>>, pace: Res<ChargenTurnPace>, mut turned: Turned) {
    if !areas.contains(scroll.entity) {
        return;
    }
    let Some(screen) = turned.screen(scroll.entity) else { return };
    scroll.propagate(false);
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.y,
        MouseScrollUnit::Pixel => scroll.y / WHEEL_LINE,
    };
    turned.by(screen, -lines * pace.page);
}

/// A drag over the picture of the full screen: its whole width is once round, as the whole track of the slider is.
pub(crate) fn on_chargen_drag(drag: On<PointerDrag>, nodes: Query<&ComputedNode>, ui_scale: Option<Res<UiScale>>, mut turned: Turned) {
    let Ok(node) = nodes.get(drag.entity) else { return };
    // The pointer moves in the window's own measure, the node has the interface's.
    let width = node.size().x * node.inverse_scale_factor() * ui_scale.map_or(1.0, |s| s.0);
    if drag.button != PointerButton::Primary || width <= 0.0 {
        return;
    }
    if let Some(screen) = turned.screen(drag.entity) {
        turned.by(screen, drag.delta.x / width * LAST);
    }
}

/// The scroll stick to a side.
pub(crate) fn turn_by_stick(mut events: MessageReader<UiScrollEvent>, pace: Res<ChargenTurnPace>, mut turned: Turned) {
    for event in events.read().filter(|e| e.pages.x != 0.0) {
        let there = turned.windows.iter().map(|(e, _)| e).chain(turned.screens.iter().map(|(e, _)| e));
        let on: Vec<Entity> = there.filter(|e| turned.roots.get(*e).is_ok_and(|r| r.0 == event.screen)).collect();
        for screen in on {
            turned.by(screen, event.pages.x * pace.stick * LAST);
        }
    }
}
