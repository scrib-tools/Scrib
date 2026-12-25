//! The free run's numbers (`move.freerun.*`, parkour.md) into the bodies players steer; nobody else free-runs.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_action::{FREERUN_TUNABLES, FreerunParams};
use sf_action_bevy::{ActionCharacter, ActionSystems, PlayerInput};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesAppExt};

pub(crate) fn add(app: &mut App) {
    app.register_tunables(FREERUN_TUNABLES).add_systems(FixedUpdate, tune.before(ActionSystems::Sample).run_if(resource_exists::<Tunables>));
}

/// Writes only to a player's body that differs, after a change of the store or for a body that just came.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tune(store: Res<Tunables>, mut last: Local<Option<(u64, FreerunParams)>>, mut players: Query<&mut ActionCharacter, With<PlayerInput>>) {
    let revision = store.revision();
    let params = match *last {
        Some((seen, p)) if seen == revision => p,
        _ => FreerunParams::tuned(|d| store.id_of(d).map_or(d.default_value(), |id| store.read(id)), |d| store.id_of(d).map_or(d.default_value(), |id| store.read(id))),
    };
    *last = Some((revision, params));
    for mut c in &mut players {
        if c.params.freerun != params {
            c.params.freerun = params;
        }
    }
}
