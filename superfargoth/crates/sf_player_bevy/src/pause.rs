//! The game under a screen: time stands still, the body hears no keys, the window lets the cursor go. Three switches, since
//! they are three decisions: an open screen may take the keys and let time run. Each is a system parameter; the host
//! writes the system that says when, from its own screens and phases, and orders it.

use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryFilter;
use bevy_ecs::system::SystemParam;
use bevy_enhanced_input::prelude::*;
use bevy_time::{Time, Virtual};
use bevy_window::{CursorGrabMode, CursorOptions, PrimaryWindow, Window};
use sf_action_bevy::PlayerControls;

/// The virtual clock, stopped and started. One of these per game: a second one knows nothing of the first one's reasons.
#[derive(SystemParam)]
pub struct Standstill<'w, 's> {
    time: ResMut<'w, Time<Virtual>>,
    was: Local<'s, bool>,
}

impl Standstill<'_, '_> {
    /// Only a change of `wait` touches the clock, so a pause set elsewhere stays.
    pub fn set(&mut self, wait: bool) {
        if std::mem::replace(&mut *self.was, wait) == wait {
            return;
        }
        if wait {
            self.time.pause();
        } else {
            self.time.unpause();
        }
    }
}

/// The input context of the bodies that `F` lets through: the player's, without those whose context something else owns
/// (the dead, say).
#[derive(SystemParam)]
pub struct Hearing<'w, 's, F: QueryFilter + 'static> {
    commands: Commands<'w, 's>,
    bodies: Query<'w, 's, (Entity, &'static ContextActivity<PlayerControls>), F>,
}

impl<F: QueryFilter + 'static> Hearing<'_, '_, F> {
    /// Call it every frame: others write the activity too, and a new body begins with its own. Inserted only when it differs,
    /// since every insert is a command, a sync point and an input observer's run.
    pub fn set(&mut self, hears: bool) {
        for (body, activity) in &self.bodies {
            if **activity != hears {
                self.commands.entity(body).insert(ContextActivity::<PlayerControls>::new(hears));
            }
        }
    }
}

/// The primary window's cursor while the mouse steers: held and hidden.
#[derive(SystemParam)]
pub struct CursorHold<'w, 's> {
    windows: Query<'w, 's, (&'static Window, &'static mut CursorOptions), With<PrimaryWindow>>,
    held: Local<'s, bool>,
}

impl CursorHold<'_, '_> {
    /// Call it every frame; `steers`: the mouse is the game's. A window without the focus never holds it. The hold is
    /// renewed whenever another writer dropped it (Bevy's free camera frees the cursor when its button is let go). It is
    /// freed once, so whoever hides or holds the cursor afterwards keeps it.
    pub fn set(&mut self, steers: bool) {
        let Ok((window, mut cursor)) = self.windows.single_mut() else { return };
        let hold = steers && window.focused;
        if hold {
            if cursor.grab_mode != GAMEPLAY_GRAB || cursor.visible {
                cursor.grab_mode = GAMEPLAY_GRAB;
                cursor.visible = false;
            }
        } else if *self.held {
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
        }
        *self.held = hold;
    }
}

/// How gameplay grabs the cursor. On Windows, winit's `Locked` clips the cursor to one pixel at
/// wherever it is when the grab lands, which is outside the window when focus came from elsewhere
/// (taskbar, terminal): the cursor stays there, visible, and clicks go to the window behind.
/// `Confined` with the cursor hidden clips it to the window's centre instead (winit
/// `refresh_os_cursor`). Elsewhere `Locked` is right (macOS has no `Confined`; X11 falls back to it).
/// Mouse look reads raw motion, so neither mode affects it.
pub const GAMEPLAY_GRAB: CursorGrabMode = if cfg!(target_os = "windows") { CursorGrabMode::Confined } else { CursorGrabMode::Locked };

/// The cursor in menus: hidden while a gamepad drives them. For a system of its own after the one with [`CursorHold`]:
/// both write the window's cursor.
#[derive(SystemParam)]
pub struct MenuCursor<'w, 's> {
    windows: Query<'w, 's, (&'static Window, &'static mut CursorOptions), With<PrimaryWindow>>,
    hidden: Local<'s, bool>,
}

impl MenuCursor<'_, '_> {
    /// Call it every frame with what [`CursorHold::set`] got; `menu`: a menu takes the input, `pad`: from a gamepad. When the
    /// menu closes to something that doesn't steer either (a panel), a cursor hidden here is shown again.
    pub fn set(&mut self, steers: bool, menu: bool, pad: bool) {
        let Ok((window, mut cursor)) = self.windows.single_mut() else { return };
        if steers && window.focused {
            *self.hidden = false;
            return;
        }
        let hide = menu && pad;
        if (menu || *self.hidden) && cursor.visible == hide {
            cursor.visible = !hide;
        }
        *self.hidden = hide;
    }
}
