//! The mouse cursor in menus: hidden while a gamepad drives them, back as soon as the mouse or a key is used
//! (`ui-adapter.md` "Gamepad in play"). In play `grab_cursor` hides it.

use bevy_ecs::prelude::*;
use bevy_window::{CursorOptions, PrimaryWindow, Window};
use sf_console_bevy::ConsoleOpen;
use sf_ui::{Device, Layer};
use sf_ui_bevy::{InputMode, ScreenStackRes};

use crate::{PlayerMode, wants_grab};

/// After `grab_cursor`, which frees the cursor when a menu opens. While a menu is open the cursor follows the device in
/// use; when it closes to something that is not play (a panel, the console), a cursor hidden here is shown again.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn hide_menu_cursor(
    mode: Res<PlayerMode>,
    console: Option<Res<ConsoleOpen>>,
    stack: Option<Res<ScreenStackRes>>,
    device: Option<Res<InputMode>>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut hidden: Local<bool>,
) {
    let Ok((window, mut cursor)) = windows.single_mut() else { return };
    let console = console.is_some_and(|c| c.0);
    if wants_grab(&mode, window.focused, console) {
        *hidden = false;
        return;
    }
    let menu = !console && stack.is_some_and(|s| s.0.input_target().is_some_and(|t| t.layer != Layer::Hud));
    let hide = menu && device.is_some_and(|d| d.0 == Device::Gamepad);
    if (menu || *hidden) && cursor.visible == hide {
        cursor.visible = !hide;
    }
    *hidden = hide;
}
