//! What every screen plays, so that none has sounds or a way in of its own (ui-style.md "Motion and sound"): the `ui.feel` rows
//! `screen.open`, `screen.move`, `screen.choose`, `screen.back` and `screen.refuse`, each also for one screen alone
//! (`screen.open.<its id>`). A press says what it did; the focus or a closing screen that follows from it is not told again.
//! The bag has rows of its own (`inventory.*`) and is left out.

use bevy_ecs::prelude::*;
use bevy_input_focus::InputFocus;
use bevy_math::Vec2;
use bevy_picking::events::PointerClick;
use bevy_ui::InteractionDisabled;
use bevy_ui_widgets::{Activate, Button};
use sf_ui::ScreenId;
use sf_ui_bevy::motion::{FeelFrom, UiFeel, UiFeelEvent};
use sf_ui_bevy::{ScreenStackRes, UiScreenRoot};

use crate::{InventoryScreen, is_target, screen_of};

// content: code (an action every screen reports; what it plays is its `ui.feel` row)
const OPEN: &str = "screen.open";
// content: code (an action every screen reports; what it plays is its `ui.feel` row)
const MOVE: &str = "screen.move";
// content: code (an action every screen reports; what it plays is its `ui.feel` row)
const CHOOSE: &str = "screen.choose";
// content: code (an action every screen reports; what it plays is its `ui.feel` row)
const BACK: &str = "screen.back";
// content: code (an action every screen reports; what it plays is its `ui.feel` row)
const REFUSE: &str = "screen.refuse";

/// On a screen's root: the part that comes in when the screen opens (its ground and title stand still).
#[derive(Component, Clone, Copy, Debug)]
pub struct ScreenBody(pub Entity);

/// Frames after a press in which what follows from it is not told: a list made anew takes the focus a frame or two later.
const AFTER_PRESS: u8 = 3; // tunables: const (the frames a screen needs to follow its model)

/// What was last told.
#[derive(Resource, Debug, Default)]
pub(crate) struct Told {
    /// Frames left of [`AFTER_PRESS`].
    pressed: u8,
    /// The input target and whether it is the bag.
    target: Option<(ScreenId, bool)>,
    focus: Option<Entity>,
}

fn event(action: &'static str, screen: &ScreenId) -> UiFeelEvent {
    UiFeelEvent { variant: Some(screen.as_str().to_owned()), ..UiFeelEvent::new(action, None) }
}

type Roots<'w, 's> = Query<'w, 's, (&'static UiScreenRoot, Has<InventoryScreen>)>;

/// The screen that takes the input and holds `part`, unless it is the bag.
fn screen_with(part: Entity, parents: &Query<&ChildOf>, roots: &Roots, stack: &ScreenStackRes) -> Option<ScreenId> {
    let (root, bag) = screen_of(part, parents, |e| roots.contains(e)).and_then(|e| roots.get(e).ok())?;
    (is_target(stack, root) && !bag).then(|| root.0.clone())
}

/// A press by a key, the pad or the mouse; the keys can press a part that is off.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn on_press(
    press: On<Activate>,
    off: Query<(), With<InteractionDisabled>>,
    parents: Query<&ChildOf>,
    roots: Roots,
    stack: Res<ScreenStackRes>,
    mut told: ResMut<Told>,
    mut out: MessageWriter<UiFeelEvent>,
) {
    if let Some(screen) = screen_with(press.entity, &parents, &roots, &stack) {
        told.pressed = AFTER_PRESS;
        out.write(event(if off.contains(press.entity) { REFUSE } else { CHOOSE }, &screen));
    }
}

/// A click on a button that is off: the button itself says nothing.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn on_click_off(
    click: On<PointerClick>,
    off: Query<(), (With<Button>, With<InteractionDisabled>)>,
    parents: Query<&ChildOf>,
    roots: Roots,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<UiFeelEvent>,
) {
    if off.contains(click.entity)
        && let Some(screen) = screen_with(click.entity, &parents, &roots, &stack)
    {
        out.write(event(REFUSE, &screen));
    }
}

/// Run condition: the focus or the stack moved, or a press is still followed.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn moved(focus: Res<InputFocus>, stack: Res<ScreenStackRes>, told: Res<Told>, mut version: Local<u64>) -> bool {
    std::mem::replace(&mut *version, stack.0.version()) != stack.0.version() || focus.is_changed() || told.pressed > 0
}

/// The focus went to another part of the same screen; the screen closed.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn tell_moves(focus: Res<InputFocus>, stack: Res<ScreenStackRes>, roots: Roots, mut told: ResMut<Told>, mut out: MessageWriter<UiFeelEvent>) {
    let quiet = told.pressed > 0;
    told.pressed = told.pressed.saturating_sub(1);
    let target = stack.0.input_target().map(|t| t.id.clone());
    let target = target.map(|id| {
        let bag = roots.iter().any(|(root, bag)| bag && root.0 == id);
        (id, bag)
    });
    let now = focus.get();
    if target == told.target {
        if let (Some((screen, false)), Some(was), Some(now)) = (&target, told.focus, now)
            && was != now
            && !quiet
        {
            out.write(event(MOVE, screen));
        }
    } else {
        if let Some((screen, false)) = &told.target
            && !stack.0.is_open(screen.as_str())
            && !quiet
        {
            out.write(event(BACK, screen));
        }
        told.target = target;
    }
    told.focus = now;
}

/// A screen that came: its body moves in.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn tell_opened(new: Query<(&ScreenBody, &UiScreenRoot), Added<ScreenBody>>, feel: Res<UiFeel>, mut out: MessageWriter<UiFeelEvent>) {
    for (body, root) in &new {
        let from = FeelFrom::Offset(Vec2::new(0.0, feel.style.open_px));
        out.write(UiFeelEvent { on: Some(body.0), from, ..event(OPEN, &root.0) });
    }
}
