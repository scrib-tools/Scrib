//! The game under a screen: while a screen that waits is open the game stands still and hears no keys, and a menu gets the
//! mouse; an open developer panel has both, the game goes on. The engine's switches (`sf_player_bevy`); here is only when.

use bevy::prelude::*;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::State;
use sf_death_bevy::Dead;
use sf_player_bevy::{CursorHold, Hearing, MenuCursor, Standstill};
use sf_ui::{Device, Layer};
use sf_ui_bevy::{InputMode, ScreenStackRes};
use sf_ui_screens::ScreenSystems;

use crate::Player;
use crate::dev::OpenTools;

pub(crate) fn add(app: &mut App) {
    app.add_systems(Update, (wait, (hold_cursor, menu_cursor).chain()).after(ScreenSystems::Sync));
}

/// The screens' records say whether the game waits for them (`pause`); without a game, all of it does.
/// With others in the game (feature `net`) it goes on under every screen; the keys are the screen's all the same.
fn wait(stack: Res<ScreenStackRes>, phase: Res<State<AppPhase>>, tools: OpenTools, mut game: Standstill, mut player: Hearing<(With<Player>, Without<Dead>)>, #[cfg(feature = "net")] session: Option<Res<sf_net_bevy::Session>>) {
    let waits = stack.0.pauses_game() || *phase.get() != AppPhase::InGame;
    #[cfg(feature = "net")]
    let shared = session.is_some_and(|s| s.shared());
    #[cfg(not(feature = "net"))]
    let shared = false;
    game.set(waits && !shared);
    player.set(!waits && !tools.hold_keys());
}

/// The mouse turns the camera until a screen or a developer panel has something to click.
fn hold_cursor(stack: Res<ScreenStackRes>, tools: OpenTools, mut cursor: CursorHold) {
    cursor.set(stack.0.top(Layer::Menu).is_none() && !tools.free_cursor());
}

fn menu_cursor(stack: Res<ScreenStackRes>, device: Res<InputMode>, tools: OpenTools, mut cursor: MenuCursor) {
    let menu = stack.0.top(Layer::Menu).is_some();
    cursor.set(!menu && !tools.free_cursor(), menu, device.0 == Device::Gamepad);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::window::{CursorOptions, PrimaryWindow};
    use sf_console_bevy::ConsoleOpen;

    /// With the console open the mouse is free, and the camera has it again afterwards.
    #[test]
    fn the_console_frees_the_mouse() {
        let mut app = App::new();
        app.init_resource::<ScreenStackRes>().init_resource::<InputMode>().insert_resource(ConsoleOpen(false));
        app.add_systems(Update, (hold_cursor, menu_cursor).chain());
        let window = app.world_mut().spawn((Window { focused: true, ..default() }, CursorOptions::default(), PrimaryWindow)).id();
        let mut visible = |open: bool| {
            app.world_mut().resource_mut::<ConsoleOpen>().0 = open;
            app.update();
            app.world().get::<CursorOptions>(window).expect("a window has a cursor").visible
        };
        assert_eq!([visible(false), visible(true), visible(false)], [false, true, false]);
    }
}
