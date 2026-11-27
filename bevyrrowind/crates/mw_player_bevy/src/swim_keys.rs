//! SW-5b (`superfargoth/docs/specs/swimming.md` "Phase and keys"): in water the sneak key is the
//! dive key, held. A player who set sneak to toggle (`sf_ui::PressMode::Toggle`, which is
//! `bevy_enhanced_input`'s [`Toggle`] condition on the action) would otherwise dive forever on a
//! toggled sneak, so while the body swims ([`MoverMode::Swim`]) the condition is taken off the
//! sneak action (the toggle clears, the key then fires only while held) and parked
//! ([`ParkedToggle`]). Back out of the water it returns once the key is up (without the condition
//! `Fired` is "held"), so climbing out with the key down never lands with sneak toggled on; the
//! toggle starts fresh on land. A hold-mode sneak has no condition and is never touched.

use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::*;
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, PlayerAction, PlayerControls};
use sf_controller::MoverMode;

/// The sneak action's toggle, taken off while its body swims.
#[derive(Component, Debug, Default)]
pub struct ParkedToggle;

/// Parks the sneak toggle while the player's body swims and returns it on land with the key up.
/// A keymap change respawns the actions (`rebind`), with a fresh toggle and no marker.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn swim_sneak_hold(
    mut commands: Commands,
    bodies: Query<&ActionBody>,
    actions: Query<(Entity, &PlayerAction, &ActionOf<PlayerControls>, &TriggerState, Has<Toggle>, Has<ParkedToggle>)>,
) {
    for (action, tag, of, state, toggle, parked) in &actions {
        if *tag != PlayerAction::Button(ActionClass::Sneak) {
            continue;
        }
        let Ok(body) = bodies.get(**of) else { continue };
        let swimming = matches!(body.loco.mode, MoverMode::Swim { .. });
        if swimming && toggle {
            commands.entity(action).remove::<Toggle>().insert(ParkedToggle);
        } else if !swimming && parked && *state != TriggerState::Fired {
            commands.entity(action).remove::<ParkedToggle>().insert(Toggle::default());
        }
    }
}
