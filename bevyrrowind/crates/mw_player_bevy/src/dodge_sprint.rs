//! The shared Dodge / Sprint button's tunables (`move.input.*`: how long a tap may last, and whether a
//! body already moving sprints from the press), live on every local player's sampler, in both views.

use bevy_app::prelude::*;
use sf_action::INPUT_TUNABLES;
use sf_console_bevy::sf_tunables_bevy::TunablesAppExt;

pub(crate) fn add(app: &mut App) {
    crate::camera_tune::add(app, crate::camera_tune::Part::TapHold);
    app.register_tunables(INPUT_TUNABLES);
}

#[cfg(test)]
use crate::camera_tune::tune_bodies as tune;

#[cfg(test)]
mod tests {
    use bevy_math::Vec2;
    use sf_action::{ActionClass, PlayerId, Tick};
    use sf_action_bevy::PlayerInput;
    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

    use super::*;

    /// The tick (from 1) on which a button held with the stick out starts the sprint.
    fn sprints_on(app: &mut App) -> u32 {
        let mut input = PlayerInput::new(PlayerId::new(1).expect("a player"));
        input.sampler.set_stick(Vec2::Y);
        let button = input.dodge_sprint;
        input.sampler.press_shared(button);
        let e = app.world_mut().spawn(input).id();
        app.update();
        app.update();
        let mut input = app.world_mut().get_mut::<PlayerInput>(e).expect("spawned");
        (1..100).find(|&t| input.sampler.sample(Tick(t), None).held(ActionClass::Sprint)).expect("it sprints")
    }

    #[test]
    fn the_buttons_tunables_reach_the_player_live() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).register_tunables(INPUT_TUNABLES).add_systems(Update, tune);
        assert_eq!(sprints_on(&mut app), 1, "on by default");
        app.world_mut().write_message(SetTunable::new("move.input.sprint_on_press", "off", SetBy::Console));
        assert_eq!(sprints_on(&mut app), 18, "off: after the default 0.30 s");
        app.world_mut().write_message(SetTunable::new("move.input.tap_hold_s", "0.2", SetBy::Console));
        assert_eq!(sprints_on(&mut app), 12);
    }
}
