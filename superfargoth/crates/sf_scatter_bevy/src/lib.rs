//! Scattered rocks and plants as streamed placements (`docs/specs/worldgen-scatter.md` "As built", world part).
//!
//! - [`StandinSpawner`]: draws a plant without a model of its own as its species' stand-in.
//! - [`gate`]: wraps a class's spawner with its layer's switch and the density ([`tunables`]).
//! - [`ScatterPlugin`]: the tunables, and a live change of them.
//!
//! Which placement classes are which layer is the caller's (a content pack's classes are its own):
//!
//! ```ignore
//! spawners.set(class, Arc::new(StandinSpawner::new(looks, &mut meshes, &mut materials).on(ScatterLayer::Canopy)));
//! // Once everything that hangs on the class (physics) wrapped it: what the gate hides is not solid either.
//! gate(&mut spawners, class, ScatterLayer::Canopy);
//! ```

mod gate;
mod models;
mod standin;
pub mod tunables;

pub use gate::{GateSpawner, ScatterLayer, ScatterView, gate};
pub use models::beside_models;
pub use standin::{StandinSpawner, standin_mesh};

use bevy_app::{App, Plugin, PreStartup, Update};
use sf_tunables_bevy::TunablesAppExt;

/// Registers the `scatter.show.*`, `scatter.density` and `scatter.draw.*` tunables and applies their live changes.
pub struct ScatterPlugin;

impl Plugin for ScatterPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunables(tunables::TUNABLES)
            .init_resource::<ScatterView>()
            .add_systems(PreStartup, gate::start)
            .add_systems(Update, gate::follow);
    }
}

#[cfg(test)]
mod tests;
