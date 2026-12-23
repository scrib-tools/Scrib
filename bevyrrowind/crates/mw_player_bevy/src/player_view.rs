//! The player's own view settings (`camera.look.*`, `camera.fov_deg`; superfargoth `docs/specs/camera.md` "Player view
//! settings"), from the tunables to the look bindings and every player camera, live. The options rows are records
//! (`base/ui/options.ron`); a row's id is its tunable's name.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use mw_combat::sf_tunables::Def;
use sf_camera::LookSpeed;
use sf_camera::player::{FOV_DEG, INVERT_Y, TUNABLES};
use sf_camera_bevy::{CameraSystems, LookInput, PlayerCamera};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesAppExt};

pub fn add(app: &mut App) {
    app.register_tunables(TUNABLES).add_systems(Update, tune.before(CameraSystems::Fov));
}

/// The field of view the player set, degrees (vertical); the default without a store.
#[must_use]
pub fn fov_deg(tunables: Option<&Tunables>) -> f32 {
    read(tunables, &FOV_DEG)
}

fn read(tunables: Option<&Tunables>, def: &Def<f32>) -> f32 {
    tunables.and_then(|t| t.id_of(def).ok().map(|id| t.read(id))).unwrap_or(def.default_value())
}

/// The store's values onto the look input and every player camera (one spawned later too).
fn tune(tunables: Option<Res<Tunables>>, mut look: ResMut<LookInput>, mut cameras: Query<&mut PlayerCamera>) {
    let tunables = tunables.as_deref();
    let invert = tunables.and_then(|t| t.id_of(&INVERT_Y).ok().map(|id| t.read(id))).unwrap_or(INVERT_Y.default_value());
    look.set_if_neq(LookInput(LookSpeed::from_values(|d| read(tunables, d), invert)));
    let fov = fov_deg(tunables);
    for mut cam in &mut cameras {
        if cam.settings.fov_world.to_bits() != fov.to_bits() {
            cam.settings.fov_world = fov;
        }
    }
}
