//! Scattered rocks and plants as streamed placements (`docs/specs/worldgen-scatter.md` "As built", world part).
//!
//! - [`StandinSpawner`]: draws a plant without a model of its own as its species' stand-in.
//! - [`PlantBatch`]: many of them drawn by one entity (`scatter.batched`).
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

mod batch;
mod gate;
mod models;
mod standin;
pub mod tunables;

pub use batch::{PlantBatch, batched_plants};
pub use gate::{GateSpawner, ScatterLayer, ScatterView, gate};
pub use models::beside_models;
pub use standin::{StandinSpawner, standin_mesh};

use bevy_app::{App, Plugin, PostUpdate, PreStartup, Update};
use bevy_pbr::gpu_instance_batch::GpuInstanceBatchPlugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_transform::TransformSystems;
use sf_bigworld_bevy::upload::{self, SlotUploads};
use sf_tunables_bevy::TunablesAppExt;

/// Registers the `scatter.show.*`, `scatter.density` and `scatter.draw.*` tunables and applies their live changes.
pub struct ScatterPlugin;

impl Plugin for ScatterPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunables(tunables::TUNABLES)
            .init_resource::<ScatterView>()
            .init_resource::<SlotUploads>()
            .add_systems(PreStartup, gate::start)
            .add_systems(Update, gate::follow)
            .add_systems(PostUpdate, batch::send.after(TransformSystems::Propagate));
    }

    fn finish(&self, app: &mut App) {
        // Without it (no renderer, or a game that never asked) every plant stays an entity ([`gate::ScatterView`]).
        if app.is_plugin_added::<GpuInstanceBatchPlugin>() {
            app.world_mut().resource_mut::<ScatterView>().can_batch = true;
            upload::finish(app);
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_gpu;
