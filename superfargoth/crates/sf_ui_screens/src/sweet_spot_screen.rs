//! The view of the sweet spot challenge (crime-locks.md "The first two kinds"; Skyrim, Kingdom Come: Deliverance 2): a
//! lock's face over the running world, the pick around its rim, the cylinder that turns.
//!
//! The screen knows no lock rules: the app writes [`SweetSpotModel`] every frame and gets [`SweetSpotEvent`]s back: how
//! far the player moved the pick this frame and whether the cylinder is held, the auto attempt, leaving. Mouse or stick
//! (or the navigation keys) move the pick, the left button or confirm turns, the first context action tries by chance,
//! Back leaves.
//!
//! Cues are drawn, never only heard: how far the cylinder gives, the pick's colour as it strains, the notches set.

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
use crate::widgets::{ScreenColors, label, label_in, part};

/// What the app shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SweetSpotModel {
    /// The lock ("Adept lock").
    pub title: String,
    /// The pick, degrees from upright (right positive).
    pub aim_deg: f32,
    /// The cylinder, 0..=1 to the next notch.
    pub turn01: f32,
    /// How near the pick is to giving way, 0..=1.
    pub strain01: f32,
    /// Notches set, of all.
    pub done: u8,
    pub of: u8,
    /// The tool and its uses left.
    pub tool: String,
    /// One line of keys.
    pub keys: String,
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
    /// Try by chance.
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
    tool: Entity,
    keys: Entity,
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

// Fallback layout, px; a theme sheet may restyle the parts.
const FACE: f32 = 220.0; // tunables: const (UI layout)
const CYLINDER: f32 = 116.0; // tunables: const (UI layout)
const PICK: [f32; 2] = [5.0, 92.0]; // tunables: const (UI layout)
const SLOT: [f32; 2] = [10.0, 58.0]; // tunables: const (UI layout)
const DOT: f32 = 12.0; // tunables: const (UI layout)
/// The cylinder of a fully turned notch stands a quarter turn over.
const QUARTER_DEG: f32 = 90.0; // tunables: const (a lock's quarter turn)

fn centred(size: [f32; 2], within: f32, top: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px((within - size[0]) / 2.0),
        top: Val::Px(top),
        width: Val::Px(size[0]),
        height: Val::Px(size[1]),
        border_radius: BorderRadius::MAX,
        ..Node::default()
    }
}

pub(crate) fn spawn_sweet_spot(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<SweetSpotScreen>>) {
    for root in &roots {
        commands.entity(root).insert((
            part("sf-lock"),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                row_gap: Val::Px(10.0),
                padding: UiRect::bottom(Val::Percent(8.0)),
                ..Node::default()
            },
        ));
        let title = commands.spawn((label("sf-lock-title", "", &colors), ChildOf(root))).id();
        let face = commands
            .spawn((
                part("sf-lock-face"),
                Node { width: Val::Px(FACE), height: Val::Px(FACE), border_radius: BorderRadius::MAX, ..Node::default() },
                BackgroundColor(colors.panel),
                ChildOf(root),
            ))
            .id();
        let cylinder = commands
            .spawn((
                part("sf-lock-cylinder"),
                centred([CYLINDER, CYLINDER], FACE, (FACE - CYLINDER) / 2.0),
                BackgroundColor(colors.cell),
                UiTransform::IDENTITY,
                ChildOf(face),
            ))
            .id();
        commands.spawn((
            part("sf-lock-slot"),
            centred(SLOT, CYLINDER, (CYLINDER - SLOT[1]) / 2.0),
            BackgroundColor(colors.ink),
            ChildOf(cylinder),
        ));
        // A square as large as the face turns about the middle and carries the pick at its top.
        let pick = commands
            .spawn((part("sf-lock-aim"), centred([FACE, FACE], FACE, 0.0), UiTransform::IDENTITY, ChildOf(face)))
            .id();
        let pick_bar = commands
            .spawn((part("sf-lock-pick"), centred(PICK, FACE, FACE / 2.0 - PICK[1]), BackgroundColor(colors.accent), ChildOf(pick)))
            .id();
        let notches = commands
            .spawn((part("sf-lock-notches"), Node { column_gap: Val::Px(8.0), height: Val::Px(DOT), ..Node::default() }, ChildOf(root)))
            .id();
        let tool = commands.spawn((label("sf-lock-tool", "", &colors), ChildOf(root))).id();
        let keys = commands.spawn((label_in("sf-lock-keys", "", colors.muted, &colors), ChildOf(root), UnderToasts)).id();
        commands.entity(root).insert(SweetSpotParts { title, pick, pick_bar, cylinder, notches, dots: Vec::new(), tool, keys, seen: None });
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
) {
    for (screen, mut parts) in &mut screens {
        let now = &screen.model;
        if parts.seen.as_ref() == Some(now) {
            continue;
        }
        let first = parts.seen.is_none();
        let seen = parts.seen.take().unwrap_or_default();
        for (entity, was, text) in
            [(parts.title, &seen.title, &now.title), (parts.tool, &seen.tool, &now.tool), (parts.keys, &seen.keys, &now.keys)]
        {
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
        let fill = |set: bool| -> Color { if set { colors.accent } else { colors.bar_track } };
        if first || seen.of != now.of {
            for dot in std::mem::take(&mut parts.dots) {
                commands.entity(dot).despawn();
            }
            for i in 0..now.of {
                let node = Node { width: Val::Px(DOT), height: Val::Px(DOT), border_radius: BorderRadius::MAX, ..Node::default() };
                let dot = commands
                    .spawn((part("sf-lock-notch"), node, BackgroundColor(fill(i < now.done)), ChildOf(parts.notches)))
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
    /// What the buttons do (`legend.rs`; checked against [`sweet_spot_input`]): the same all the time.
    #[allow(clippy::unused_self, reason = "asked like every other screen")]
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels) -> Words {
        words([(true, UiAction::Confirm, &own.turn), (true, UiAction::Context1, &own.auto), (true, UiAction::Back, &labels.back)])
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
                UiAction::Context1 => {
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
