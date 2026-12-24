//! The game under a screen: while a screen that waits is open the game stands still and hears no keys, and a menu gets the
//! mouse. The engine's switches (`sf_player_bevy`); here is only when.

use bevy::prelude::*;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::State;
use sf_death_bevy::Dead;
use sf_player_bevy::{CursorHold, Hearing, MenuCursor, Standstill};
use sf_ui::{Device, Layer};
use sf_ui_bevy::{InputMode, ScreenStackRes};
use sf_ui_screens::ScreenSystems;

use crate::Player;

pub(crate) fn add(app: &mut App) {
    app.add_systems(Update, (wait, (hold_cursor, menu_cursor).chain()).after(ScreenSystems::Sync));
}

/// The screens' records say whether the game waits for them (`pause`); without a game, all of it does.
fn wait(stack: Res<ScreenStackRes>, phase: Res<State<AppPhase>>, mut game: Standstill, mut player: Hearing<(With<Player>, Without<Dead>)>) {
    let waits = stack.0.pauses_game() || *phase.get() != AppPhase::InGame;
    game.set(waits);
    player.set(!waits);
}

/// The mouse turns the camera until a screen has a choice to click.
fn hold_cursor(stack: Res<ScreenStackRes>, mut cursor: CursorHold) {
    cursor.set(stack.0.top(Layer::Menu).is_none());
}

fn menu_cursor(stack: Res<ScreenStackRes>, device: Res<InputMode>, mut cursor: MenuCursor) {
    let menu = stack.0.top(Layer::Menu).is_some();
    cursor.set(!menu, menu, device.0 == Device::Gamepad);
}
