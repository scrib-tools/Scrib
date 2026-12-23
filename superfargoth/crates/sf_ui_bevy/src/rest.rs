//! When the systems of this crate have something to do. At rest (nothing pressed, nothing on the stack moved, no text or toast
//! new) none of them starts: each is behind one of these run conditions, or one of Bevy's.
//!
//! A condition that keeps a message reader from running is also true when a message comes; else the reader would answer to an
//! old one once it runs again. What stays without a condition, and why: `device::track_input_mode` (it is the reader of the
//! raw input), `font_fallback` (Bevy empties the font collection and says so nowhere).

use bevy_asset::AssetEvent;
use bevy_ecs::entity::Entities;
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::{ActionEvents, ActionValue};
use bevy_input::mouse::MouseWheel;
use bevy_input_focus::InputFocus;
use bevy_text::Font;

use crate::keybinds::UiRebinder;
use crate::nav::{NavState, UiFocusable, UiOwnsFocus};
use crate::router::{ActivatedThisFrame, NewNavigable, UiActionEvent};
use crate::{RichReader, RichTextTheme, ScreenStackRes, UiActionTag, UiScreenRoot};

/// A screen opened, closed or moved.
pub(crate) fn stack_moved(stack: Res<ScreenStackRes>, mut seen: Local<Option<u64>>) -> bool {
    let version = Some(stack.0.version());
    std::mem::replace(&mut *seen, version) != version
}

/// The same, or a screen's root came.
pub(crate) fn roots_moved(stack: Res<ScreenStackRes>, seen: Local<Option<u64>>, added: Query<(), Added<UiScreenRoot>>) -> bool {
    stack_moved(stack, seen) || !added.is_empty()
}

/// What can take the focus changed, the focus itself did, or the node it is on is gone.
pub(crate) fn navigable_moved(
    stack: Res<ScreenStackRes>,
    seen: Local<Option<u64>>,
    added: Query<(), NewNavigable>,
    mut gone: RemovedComponents<UiFocusable>,
    mut freed: RemovedComponents<UiOwnsFocus>,
    focus: Res<InputFocus>,
    entities: &Entities,
) -> bool {
    // All of them are read: no `||`.
    stack_moved(stack, seen)
        | (gone.read().count() > 0)
        | (freed.read().count() > 0)
        | !added.is_empty()
        | focus.is_changed()
        | focus.get().is_some_and(|f| !entities.contains(f))
}

/// A UI action is pressed, held or let go, and no capture takes the input.
pub(crate) fn action_live(rebinder: Res<UiRebinder>, nav: Res<NavState>, actions: Query<(&ActionEvents, &ActionValue), With<UiActionTag>>) -> bool {
    !rebinder.0.blocks_ui() && (nav.repeat.is_held() || actions.iter().any(|(events, value)| !events.is_empty() || value.as_bool()))
}

/// A capture runs or drains, or did in the frame before.
pub(crate) fn capture_live(rebinder: Res<UiRebinder>, mut before: Local<bool>) -> bool {
    let now = rebinder.0.capturing().is_some() || rebinder.0.blocks_ui();
    std::mem::replace(&mut *before, now) || now
}

pub(crate) fn activated(seen: Res<ActivatedThisFrame>) -> bool {
    !seen.0.is_empty()
}

/// A book is open, or its input has something to skip.
pub(crate) fn reader_input_live(readers: Query<(), With<RichReader>>, mut actions: MessageReader<UiActionEvent>, mut wheel: MessageReader<MouseWheel>) -> bool {
    let came = (actions.read().count() > 0) | (wheel.read().count() > 0);
    came || !readers.is_empty()
}

/// Texts measure differently now.
pub(crate) fn theme_or_fonts_changed(theme: Res<RichTextTheme>, mut fonts: MessageReader<AssetEvent<Font>>) -> bool {
    (fonts.read().count() > 0) | theme.is_changed()
}
