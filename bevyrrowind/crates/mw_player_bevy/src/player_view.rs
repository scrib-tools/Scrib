//! The player's own view settings (`camera.look.*`, `camera.fov_deg`, the zoom button's `camera.zoom.*`, the talk camera's `camera.talk.*`; superfargoth `docs/specs/camera.md` "Player view
//! settings"), from the tunables to the look bindings and every player camera, live. The options rows are records
//! (`base/ui/options.ron`); a row's id is its tunable's name.

use bevy_app::prelude::*;
use mw_combat::sf_tunables::Def;
use sf_camera::player::{FOV_DEG, TUNABLES};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesAppExt};

pub fn add(app: &mut App) {
    crate::camera_tune::add(app, crate::camera_tune::Part::View);
    app.register_tunables(TUNABLES).register_tunables(sf_camera::talk::TUNABLES);
}

/// The field of view the player set, degrees (vertical); the default without a store.
#[must_use]
pub fn fov_deg(tunables: Option<&Tunables>) -> f32 {
    read(tunables, &FOV_DEG)
}

fn read(tunables: Option<&Tunables>, def: &Def<f32>) -> f32 {
    tunables.and_then(|t| t.id_of(def).ok().map(|id| t.read(id))).unwrap_or(def.default_value())
}
