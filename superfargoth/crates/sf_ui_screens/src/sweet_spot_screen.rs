//! The view of the sweet spot challenge (crime-locks.md "The first two kinds"; Skyrim, Kingdom Come: Deliverance 2): a
//! lock's face in the middle of the running world, the pick around its rim, the cylinder that turns; along the bottom, over the line
//! of keys, a band with the words: the lock and the tool at the left, the notches and the strain at the right.
//!
//! The screen knows no lock rules: the app writes [`SweetSpotModel`] every frame and gets [`SweetSpotEvent`]s back: how
//! far the player moved the pick this frame and whether the cylinder is held, the auto attempt, leaving. Mouse or stick
//! (or the navigation keys) move the pick, the left button or confirm turns, the first context action tries by chance
//! while the app offers it ([`SweetSpotModel::auto`]), Back leaves.
//!
//! Cues are drawn, never only heard: how far the cylinder gives, the strain as a bar with its word (and the pick's colour), the
//! notches set (filled) and to come (hollow).

use bevy_color::{Color, Mix};
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::ActionValue;
use bevy_input::ButtonInput;
use bevy_input::mouse::{AccumulatedMouseMotion, MouseButton};
use bevy_math::Rot2;
use bevy_time::{Real, Time};
use bevy_ui::prelude::*;
use sf_ui_bevy::{ScreenStackRes, UiAction, UiActionEvent, UiActionTag, UiHandlesBack, UiOwnsFocus, UiScreenRoot, UnderToasts};

use crate::is_target;
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::kit::{self, EDGE, GAP, KEYS_ROOM};
use crate::widgets::{ScreenColors, StatBar, breaks_words, label, part, spawn_bar, text_px};

/// What the app shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SweetSpotModel {
    /// The lock ("Adept lock").
    pub title: String,
    /// The pick, degrees from upright (right positive).
    pub aim_deg: f32,
    /// The cylinder, 0..=1 to the next notch.
    pub turn01: f32,
    /// How near the pick is to giving way, 0..=1, and the word beside its bar.
    pub strain01: f32,
    pub strain: String,
    /// Notches set, of all.
    pub done: u8,
    pub of: u8,
    /// The tool, and a side note about it (its uses left).
    pub tool: String,
    pub uses: String,
    /// How the hands work, for the device in use. The keys themselves stand in the line of keys.
    pub hint: String,
    /// Trying by chance is offered.
    pub auto: bool,
}

/// How far a movement turns the pick; the app sets it from its settings.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SweetSpotFeel {
    pub mouse_deg_per_px: f32,
    pub stick_deg_per_s: f32,
}

/// What the player did, for the app to carry out.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub enum SweetSpotEvent {
    /// Every frame the screen has the input: the pick's movement and the cylinder's hold.
    Input { screen: Entity, aim_deg: f32, turn: bool },
    /// Try by chance; only while the model offers it.
    Auto { screen: Entity },
    Leave { screen: Entity },
}

/// On a screen root: the sweet spot view.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct SweetSpotScreen {
    pub model: SweetSpotModel,
    pub feel: SweetSpotFeel,
}

/// The screen's parts.
#[derive(Component, Debug)]
pub struct SweetSpotParts {
    title: Entity,
    pick: Entity,
    pick_bar: Entity,
    cylinder: Entity,
    notches: Entity,
    dots: Vec<Entity>,
    strain: Entity,
    strain_bar: Entity,
    tool: Entity,
    uses: Entity,
    hint: Entity,
    seen: Option<SweetSpotModel>,
}

impl SweetSpotParts {
    /// The turning square that carries the pick.
    #[must_use]
    pub const fn pick(&self) -> Entity {
        self.pick
    }

    #[must_use]
    pub const fn cylinder(&self) -> Entity {
        self.cylinder
    }

    /// One dot per notch, left to right.
    #[must_use]
    pub fn dots(&self) -> &[Entity] {
        &self.dots
    }
}

// Layout; a theme sheet may restyle the parts.
/// The side of the lock's face, and the most of the window's height it takes.
const FACE: f32 = 320.0; // tunables: const (UI layout)
const FACE_MOST: Val = Val::Vh(45.0); // tunables: const (UI layout)
// Shares of the face, across and down.
const CYLINDER: f32 = 0.53; // tunables: const (UI layout)
const PICK: [f32; 2] = [0.024, 0.42]; // tunables: const (UI layout)
/// Shares of the cylinder.
const SLOT: [f32; 2] = [0.09, 0.5]; // tunables: const (UI layout)
const DOT: f32 = 16.0; // tunables: const (UI layout)
const LINE: f32 = 2.0; // tunables: const (UI layout)
/// The strain's bar.
const BAR: [f32; 2] = [240.0, 4.0]; // tunables: const (UI layout)
/// The cylinder of a fully turned notch stands a quarter turn over.
const QUARTER_DEG: f32 = 90.0; // tunables: const (a lock's quarter turn)

/// A round part of this size in the middle of its parent, `top` from its upper edge; all as shares of the parent.
fn centred(size: [f32; 2], top: f32) -> Node {
    let share = |v: f32| Val::Percent(v * 100.0);
    Node {
        position_type: PositionType::Absolute,
        left: share((1.0 - size[0]) / 2.0),
        top: share(top),
        width: share(size[0]),
        height: share(size[1]),
        border_radius: BorderRadius::MAX,
        ..Node::default()
    }
}

/// The lock: the face with the cylinder and the pick on it.
fn spawn_face(commands: &mut Commands, root: Entity, colors: &ScreenColors) -> [Entity; 3] {
    let around = Node { flex_grow: 1.0, min_height: Val::Px(0.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..Node::default() };
    let around = commands.spawn((part("sf-lock-room"), around, ChildOf(root))).id();
    let side = text_px(FACE);
    let face = Node { width: side, height: side, max_width: FACE_MOST, max_height: FACE_MOST, flex_shrink: 0.0, border_radius: BorderRadius::MAX, ..Node::default() };
    let face = commands.spawn((part("sf-lock-face"), face, BackgroundColor(colors.panel), ChildOf(around))).id();
    let cylinder = centred([CYLINDER, CYLINDER], (1.0 - CYLINDER) / 2.0);
    let cylinder = commands.spawn((part("sf-lock-cylinder"), cylinder, BackgroundColor(colors.cell), UiTransform::IDENTITY, ChildOf(face))).id();
    let slot = centred(SLOT, (1.0 - SLOT[1]) / 2.0);
    commands.spawn((part("sf-lock-slot"), slot, BackgroundColor(colors.ink), ChildOf(cylinder)));
    // A square as large as the face turns about the middle and carries the pick at its top.
    let pick = commands.spawn((part("sf-lock-aim"), centred([1.0, 1.0], 0.0), UiTransform::IDENTITY, ChildOf(face))).id();
    let bar = commands.spawn((part("sf-lock-pick"), centred(PICK, 0.5 - PICK[1]), BackgroundColor(colors.accent), ChildOf(pick))).id();
    [cylinder, pick, bar]
}

pub(crate) fn spawn_sweet_spot(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<SweetSpotScreen>>) {
    for root in &roots {
        let c = &mut commands;
        c.entity(root).insert((
            part("sf-lock"),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                ..Node::default()
            },
        ));
        let [cylinder, pick, pick_bar] = spawn_face(c, root, &colors);
        let band = Node {
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            row_gap: text_px(GAP[1]),
            padding: UiRect { left: Val::Vw(EDGE[0]), right: Val::Vw(EDGE[0]), top: text_px(GAP[2]), bottom: text_px(KEYS_ROOM) },
            ..Node::default()
        };
        let band = c.spawn((part("sf-lock-band"), band, BackgroundColor(colors.scrim), UnderToasts, ChildOf(root))).id();
        let column = |grow: f32| Node { flex_direction: FlexDirection::Column, flex_grow: grow, min_width: Val::Px(0.0), row_gap: text_px(GAP[1]), ..Node::default() };
        let top = Node { justify_content: JustifyContent::SpaceBetween, column_gap: text_px(GAP[3]), ..Node::default() };
        let top = c.spawn((part("sf-lock-top"), top, ChildOf(band))).id();
        let words = c.spawn((part("sf-lock-words"), Node { flex_basis: Val::Px(0.0), ..column(1.0) }, ChildOf(top))).id();
        let title = c.spawn((kit::title_text("sf-lock-title", "", &colors), ChildOf(words))).id();
        let tool = c.spawn((label("sf-lock-tool", "", &colors), breaks_words(), ChildOf(words))).id();
        let uses = c.spawn((kit::small_text("sf-lock-uses", "", &colors), ChildOf(words))).id();
        let hint = c.spawn((kit::small_text("sf-lock-hint", "", &colors), ChildOf(band))).insert(kit::reading_width()).id();
        let state = c.spawn((part("sf-lock-state"), Node { flex_shrink: 0.0, width: text_px(BAR[0]), ..column(0.0) }, ChildOf(top))).id();
        let dots = Node { column_gap: text_px(GAP[1]), min_height: text_px(DOT), margin: UiRect::vertical(text_px(GAP[1])), flex_wrap: FlexWrap::Wrap, ..Node::default() };
        let notches = c.spawn((part("sf-lock-notches"), dots, ChildOf(state))).id();
        let strain = c.spawn((kit::small_text("sf-lock-strain", "", &colors), ChildOf(state))).id();
        let strain_bar = spawn_bar(c, state, "sf-lock-strain-bar", StatBar { current: 0.0, max: 1.0, kind: String::new() }, &colors);
        c.entity(strain_bar).insert(Node { width: Val::Percent(100.0), height: text_px(BAR[1]), flex_shrink: 0.0, ..Node::default() });
        c.entity(root).insert(SweetSpotParts { title, pick, pick_bar, cylinder, notches, dots: Vec::new(), strain, strain_bar, tool, uses, hint, seen: None });
    }
}

/// Model → parts. Writes only what changed.
#[allow(clippy::float_cmp)] // changed or not
pub(crate) fn sync_sweet_spot(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    mut screens: Query<(&SweetSpotScreen, &mut SweetSpotParts)>,
    mut turns: Query<&mut UiTransform>,
    mut fills: Query<&mut BackgroundColor>,
    mut bars: Query<&mut StatBar>,
) {
    for (screen, mut parts) in &mut screens {
        let now = &screen.model;
        if parts.seen.as_ref() == Some(now) {
            continue;
        }
        let first = parts.seen.is_none();
        let seen = parts.seen.take().unwrap_or_default();
        for (entity, was, text) in [
            (parts.title, &seen.title, &now.title),
            (parts.strain, &seen.strain, &now.strain),
            (parts.tool, &seen.tool, &now.tool),
            (parts.uses, &seen.uses, &now.uses),
            (parts.hint, &seen.hint, &now.hint),
        ] {
            if was != text {
                commands.entity(entity).insert(Text::new(text.clone()));
            }
        }
        for (entity, degrees) in [(parts.pick, now.aim_deg), (parts.cylinder, now.turn01 * QUARTER_DEG)] {
            if let Ok(mut t) = turns.get_mut(entity) {
                t.set_if_neq(UiTransform::from_rotation(Rot2::degrees(degrees)));
            }
        }
        if (first || seen.strain01 != now.strain01)
            && let Ok(mut bar) = fills.get_mut(parts.pick_bar)
        {
            bar.0 = colors.accent.mix(&colors.worse, now.strain01.clamp(0.0, 1.0));
        }
        if let Ok(mut bar) = bars.get_mut(parts.strain_bar)
            && bar.current != now.strain01
        {
            bar.current = now.strain01;
        }
        let fill = |set: bool| -> Color { if set { colors.text } else { Color::NONE } };
        if first || seen.of != now.of {
            for dot in std::mem::take(&mut parts.dots) {
                commands.entity(dot).despawn();
            }
            for i in 0..now.of {
                let node = Node { width: text_px(DOT), height: text_px(DOT), border: UiRect::all(Val::Px(LINE)), border_radius: BorderRadius::MAX, ..Node::default() };
                let dot = commands
                    .spawn((part("sf-lock-notch"), node, BackgroundColor(fill(i < now.done)), BorderColor::all(colors.text), ChildOf(parts.notches)))
                    .id();
                parts.dots.push(dot);
            }
        } else if seen.done != now.done {
            for (i, dot) in (0..now.of).zip(&parts.dots) {
                if let Ok(mut c) = fills.get_mut(*dot) {
                    c.0 = fill(i < now.done);
                }
            }
        }
        parts.seen = Some(now.clone());
    }
}

impl SweetSpotScreen {
    /// What the buttons do (`legend.rs`; checked against [`sweet_spot_input`]).
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels) -> Words {
        words([(true, UiAction::Confirm, &own.turn), (self.model.auto, UiAction::Context1, &own.auto), (true, UiAction::Back, &labels.back)])
    }
}

/// Run condition: a key, a stick or the mouse aims or turns, or did in the frame before (the hands must hear that they let go).
pub(crate) fn hands_move(
    motion: Option<Res<AccumulatedMouseMotion>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    pressed: Query<(&UiActionTag, &ActionValue)>,
    mut before: Local<bool>,
) -> bool {
    let aims = [UiAction::NavLeft, UiAction::NavRight, UiAction::NavStick, UiAction::Confirm];
    let now = motion.is_some_and(|m| m.delta.x != 0.0)
        || mouse.is_some_and(|m| m.pressed(MouseButton::Left))
        || pressed.iter().any(|(tag, value)| aims.contains(&tag.0) && value.as_bool());
    std::mem::replace(&mut *before, now) || now
}

/// Mouse, stick and keys → [`SweetSpotEvent`]s, while the screen has the input.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn sweet_spot_input(
    stack: Res<ScreenStackRes>,
    time: Res<Time<Real>>,
    motion: Option<Res<AccumulatedMouseMotion>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    pressed: Query<(&UiActionTag, &ActionValue)>,
    mut actions: MessageReader<UiActionEvent>,
    screens: Query<(Entity, &UiScreenRoot, &SweetSpotScreen)>,
    mut out: MessageWriter<SweetSpotEvent>,
) {
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    for (screen, root, view) in &screens {
        if !is_target(&stack, root) {
            continue;
        }
        let is_held = |a: UiAction| pressed.iter().any(|(tag, v)| tag.0 == a && v.as_bool());
        let arrows = f32::from(i8::from(is_held(UiAction::NavRight)) - i8::from(is_held(UiAction::NavLeft)));
        let analog: f32 = pressed.iter().filter(|(tag, _)| tag.0 == UiAction::NavStick).map(|(_, v)| v.as_axis2d().x).sum();
        let mouse_px = motion.as_ref().map_or(0.0, |m| m.delta.x);
        let aim_deg = mouse_px * view.feel.mouse_deg_per_px
            + (arrows + analog).clamp(-1.0, 1.0) * view.feel.stick_deg_per_s * time.delta_secs();
        let turn = is_held(UiAction::Confirm) || mouse.as_ref().is_some_and(|m| m.pressed(MouseButton::Left));
        out.write(SweetSpotEvent::Input { screen, aim_deg, turn });
        for a in actions.iter().filter(|a| a.screen == root.0) {
            match a.action {
                UiAction::Context1 if view.model.auto => {
                    out.write(SweetSpotEvent::Auto { screen });
                }
                UiAction::Back => {
                    out.write(SweetSpotEvent::Leave { screen });
                }
                _ => {}
            }
        }
    }
}
