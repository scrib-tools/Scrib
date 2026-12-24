//! The mouse cursor in menus: hidden while a gamepad drives them, back as soon as the mouse or a key is used
//! (`ui-adapter.md` "Gamepad in play"). In play `grab_cursor` hides it.

use bevy_ecs::prelude::*;
use sf_console_bevy::ConsoleOpen;
use sf_player_bevy::MenuCursor;
use sf_ui::{Device, Layer};
use sf_ui_bevy::{InputMode, ScreenStackRes};

use crate::{PlayerMode, wants_grab};

/// After `grab_cursor`, which frees the cursor when a menu opens. The console is no menu.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn hide_menu_cursor(
    mode: Res<PlayerMode>,
    console: Option<Res<ConsoleOpen>>,
    stack: Option<Res<ScreenStackRes>>,
    device: Option<Res<InputMode>>,
    mut cursor: MenuCursor,
) {
    let console = console.is_some_and(|c| c.0);
    let menu = !console && stack.is_some_and(|s| s.0.input_target().is_some_and(|t| t.layer != Layer::Hud));
    cursor.set(wants_grab(&mode, true, console), menu, device.is_some_and(|d| d.0 == Device::Gamepad));
}
