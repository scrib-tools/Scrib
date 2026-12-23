//! The sneak eye (crime.md "Prompt and HUD"): one eye over the crosshair while the player sneaks. Shut: hidden; half open:
//! somebody grows aware; open: seen. The shape alone says it, the colour only repeats it.
//!
//! The game writes [`StealthEyeView`] (`None`: no eye, also while [`ENABLED`] is off) for the most aware of everybody who counts. The eye opens at once and
//! closes only once it has been quieter for [`HOLD_S`], so that somebody who looks away for a moment does not make it
//! flicker; between two states, and with the level inside the middle one, the lid moves at [`EASE_S`].
//!
//! Its nodes come with the first sneaking and nothing here runs while there is no eye. A sheet sets its size on
//! `#sf-hud-stealth` and its colours on `.sf-hud-stealth-lid` and `.sf-hud-stealth-pupil` (`hidden`, `caution`, `detected`).
//! It belongs to the crosshair's part of the HUD, and stands above it: below are the use prompt and the bow's ring.

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_picking::Pickable;
use bevy_time::Time;
use bevy_ui::prelude::*;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui_bevy::HudPart;

use crate::ScreenSystems;
use crate::hud::HudScreen;
use crate::widgets::{ScreenColors, classes, part, show};

/// `ui.stealth.enabled`: whether the game shows the eye at all.
pub const ENABLED: Def<bool> = def!(bool "ui.stealth.enabled" = false)
    .help("While the player sneaks, an eye above the crosshair says whether somebody sees them")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.stealth.hold_s`: how long it must have been quieter before the eye closes a step.
pub const HOLD_S: Def<f32> = def!(float "ui.stealth.hold_s" = 0.5)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("The sneak eye closes only after it was quieter for this long; it opens at once")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.stealth.ease_s`: how long the lid takes from shut to open.
pub const EASE_S: Def<f32> = def!(float "ui.stealth.ease_s" = 0.15)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("How long the sneak eye's lid takes from shut to open (0: at once)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &HOLD_S, &EASE_S];

/// How far the eye is open, shut first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum EyeState {
    #[default]
    Shut,
    Half,
    Open,
}

impl EyeState {
    fn class(self) -> &'static str {
        match self {
            Self::Shut => "hidden",
            Self::Half => "caution",
            Self::Open => "detected",
        }
    }
}

/// What the eye says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StealthEye {
    pub state: EyeState,
    /// How aware the most aware is, 0 to 1: the lid's height while half open.
    pub level: f32,
}

/// The eye, written by the game; `None` while the player does not sneak.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct StealthEyeView(pub Option<StealthEye>);

/// The live [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct StealthEyeSettings {
    /// Read by the game, which writes no eye without it.
    pub enabled: bool,
    pub hold_s: f32,
    pub ease_s: f32,
}

impl Default for StealthEyeSettings {
    fn default() -> Self {
        Self { enabled: ENABLED.default_value(), hold_s: HOLD_S.default_value(), ease_s: EASE_S.default_value() }
    }
}

/// How far open the lid is at the least and at the most while the eye is half open.
// tunables: const (UI shape: told apart from shut and from open at any level)
const HALF: [f32; 2] = [0.35, 0.65];

/// The eye as it is drawn: the state shown, and the lid on its way there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EyeClock {
    pub shown: EyeState,
    /// 0 shut to 1 open.
    pub lid: f32,
    quieter_s: f32,
}

impl EyeClock {
    /// The eye as it appears: at once what it says.
    #[must_use]
    pub fn new(eye: StealthEye) -> Self {
        Self { shown: eye.state, lid: target(eye.state, eye.level), quieter_s: 0.0 }
    }

    pub fn step(&mut self, eye: StealthEye, dt_s: f32, settings: &StealthEyeSettings) {
        if eye.state >= self.shown {
            (self.shown, self.quieter_s) = (eye.state, 0.0);
        } else {
            self.quieter_s += dt_s;
            if self.quieter_s >= settings.hold_s {
                (self.shown, self.quieter_s) = (eye.state, 0.0);
            }
        }
        let to = target(self.shown, eye.level);
        let step = if settings.ease_s > 0.0 { dt_s / settings.ease_s } else { 1.0 };
        self.lid += (to - self.lid).clamp(-step, step);
    }
}

fn target(state: EyeState, level: f32) -> f32 {
    match state {
        EyeState::Shut => 0.0,
        EyeState::Half => HALF[0] + (HALF[1] - HALF[0]) * level.clamp(0.0, 1.0),
        EyeState::Open => 1.0,
    }
}

/// The eye's nodes, on the HUD's root.
#[derive(Component, Debug)]
pub struct StealthEyeParts {
    /// The box a sheet sizes; hidden while there is no eye.
    pub area: Entity,
    /// The outline, as high as the lid is open.
    pub lid: Entity,
    pub pupil: Entity,
    clock: EyeClock,
    drawn: Option<EyeClock>,
}

/// The sneak eye; the game adds it beside [`crate::SfScreensPlugin`].
pub struct StealthEyePlugin;

impl Plugin for StealthEyePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StealthEyeView>().init_resource::<StealthEyeSettings>();
        let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut StealthEyeSettings, v| s.enabled = v);
        let _ = app.add_tunable(&HOLD_S).bind_resource(|s: &mut StealthEyeSettings, v| s.hold_s = v);
        let _ = app.add_tunable(&EASE_S).bind_resource(|s: &mut StealthEyeSettings, v| s.ease_s = v);
        app.add_systems(Update, sync.run_if(wanted).in_set(ScreenSystems::Sync));
    }
}

/// There is an eye, or there was one until now.
fn wanted(view: Res<StealthEyeView>) -> bool {
    view.0.is_some() || view.is_changed()
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn sync(
    mut commands: Commands,
    (view, settings, time, colors): (Res<StealthEyeView>, Res<StealthEyeSettings>, Res<Time>, Res<ScreenColors>),
    mut huds: Query<(Entity, Option<&mut StealthEyeParts>), With<HudScreen>>,
    mut nodes: Query<&mut Node>,
) {
    for (root, parts) in &mut huds {
        let Some(mut parts) = parts else {
            if let Some(eye) = view.0 {
                let parts = spawn(&mut commands, root, EyeClock::new(eye), &colors);
                commands.entity(root).insert(parts);
            }
            continue;
        };
        let parts = parts.bypass_change_detection();
        if let Ok(mut node) = nodes.get_mut(parts.area) {
            show(&mut node, view.0.is_some());
        }
        let Some(eye) = view.0 else {
            parts.drawn = None;
            continue;
        };
        if parts.drawn.is_none() {
            parts.clock = EyeClock::new(eye);
        } else {
            parts.clock.step(eye, time.delta_secs(), &settings);
        }
        let now = parts.clock;
        if parts.drawn.is_none_or(|d| d.lid.to_bits() != now.lid.to_bits())
            && let Ok(mut node) = nodes.get_mut(parts.lid)
        {
            node.height = Val::Percent(100.0 * now.lid);
        }
        if parts.drawn.is_none_or(|d| d.shown != now.shown) {
            let color = match now.shown {
                EyeState::Shut => colors.muted,
                EyeState::Half => colors.text,
                EyeState::Open => colors.accent,
            };
            let class = [(now.shown.class(), true)];
            commands.entity(parts.lid).insert((classes("sf-hud-stealth-lid", &class), BorderColor::all(color)));
            commands.entity(parts.pupil).insert((classes("sf-hud-stealth-pupil", &class), BackgroundColor(color)));
            if let Ok(mut node) = nodes.get_mut(parts.pupil) {
                show(&mut node, now.shown != EyeState::Shut);
            }
        }
        parts.drawn = Some(now);
    }
}

/// The eye's nodes, hidden; the next frame draws them.
fn spawn(commands: &mut Commands, root: Entity, clock: EyeClock, colors: &ScreenColors) -> StealthEyeParts {
    let centred = Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..Node::default() };
    let line = Val::Px(colors.eye_line);
    // The upper half of the screen, the eye at its foot: whatever its size, it ends above the crosshair.
    let half = commands
        .spawn((
            part("sf-hud-stealth-half"),
            HudPart::new("hud.crosshair"),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(50.0),
                padding: UiRect::bottom(Val::Px(colors.eye_above)),
                align_items: AlignItems::FlexEnd,
                justify_content: JustifyContent::Center,
                ..Node::default()
            },
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    let area = commands
        .spawn((
            part("sf-hud-stealth"),
            Node { width: Val::Px(colors.eye[0]), height: Val::Px(colors.eye[1]), display: Display::None, ..centred.clone() },
            Pickable::IGNORE,
            ChildOf(half),
        ))
        .id();
    let lid = commands
        .spawn((
            part("sf-hud-stealth-lid"),
            Node {
                width: Val::Percent(100.0),
                min_height: line,
                border: UiRect::all(line),
                border_radius: BorderRadius::all(Val::Percent(50.0)),
                overflow: Overflow::clip(),
                ..centred
            },
            BorderColor::all(colors.muted),
            Pickable::IGNORE,
            ChildOf(area),
        ))
        .id();
    let size = Val::Px(colors.eye[1] * 0.5);
    let pupil = commands
        .spawn((
            part("sf-hud-stealth-pupil"),
            Node { width: size, height: size, flex_shrink: 0.0, border_radius: BorderRadius::MAX, display: Display::None, ..Node::default() },
            BackgroundColor(colors.text),
            Pickable::IGNORE,
            ChildOf(lid),
        ))
        .id();
    StealthEyeParts { area, lid, pupil, clock, drawn: None }
}

#[cfg(test)]
#[path = "tests_stealth_eye.rs"]
mod tests;
