//! Hangs real cloth in the streamed world, in place of the parts of models a rule names (`docs/specs/cloth.md` slice 7b). A pole stays
//! the model's; its banner becomes a [`Cloth`](sf_cloth_bevy::Cloth) of the kind the rule says.
//!
//! - **Which parts** the host says: it fills [`ClothRules`] from its records, beside the kinds in [`ClothLibrary`].
//! - **When**: a placement whose model a rule names keeps its own part until the model's cloth is made (read and divided off the main
//!   thread) and hangs; then the own part is hidden in the same frame. A static the scene draws in one piece is asked to become an entity
//!   only once its cloth is made.
//! - **Fails safe**: what is no sheet, too small, of no known kind, stretched or mirrored stays as the model draws it.
//! - **Shared**: a model is made into cloth once, however many placements it has, and let go with the last of them.
//! - **Cost**: work when cells load, parts appear, or rules, kinds or settings change. With `cloth.enabled` off nothing runs.
//!
//! Not covered: members of a precombined cell mesh, and models drawn uncooked (animated ones).

mod model;
mod world;

#[cfg(test)]
mod tests;

use bevy_app::{App, Plugin, PostUpdate, Update};
use bevy_asset::AssetApp;
use bevy_camera::visibility::VisibilitySystems;
use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::*;
use sf_cloth_bevy::sf_cloth::{PARTS_SMALLEST_M, PartsLibrary};
use sf_cloth_bevy::{ClothLibrary, ClothSettings, ClothSystems, Hung};
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::{CellLoaded, CellUnloaded, LodPart, PromoteToEntity, StreamingSystems, WorldspaceParking};

pub use world::Draped;
use world::{OwnPart, WorldCloth};

/// Which parts of which models are cloth. The host refills it ([`PartsLibrary::refill`]) when its records change.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct ClothRules(pub PartsLibrary);

/// `cloth.parts.*`, bound by the plugin.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ClothPartsSettings {
    pub smallest_m: f32,
}

/// Hangs cloth in the streamed world (see the crate). After [`sf_cloth_bevy::ClothPlugin`]; the streaming in any order, and without it
/// nothing happens.
pub struct ClothWorldPlugin;

impl Plugin for ClothWorldPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClothPartsSettings { smallest_m: PARTS_SMALLEST_M.default_value() });
        let _bound = app.add_tunable(&PARTS_SMALLEST_M).bind_resource(|s: &mut ClothPartsSettings, v| s.smallest_m = v);
        app.init_resource::<ClothRules>()
            .init_resource::<WorldCloth>()
            .init_asset::<model::ClothModel>()
            .init_asset_loader::<model::ClothModelLoader>()
            .add_message::<CellLoaded>()
            .add_message::<CellUnloaded>()
            .add_message::<PromoteToEntity>()
            .add_observer(world::lost)
            .add_systems(
                Update,
                (
                    world::take_all_down.run_if(resource_changed::<ClothSettings>.and_then(not(on))),
                    world::follow.run_if(on.and_then(busy)),
                    world::rerange.run_if(any_match_filter::<(Changed<LodPart>, With<OwnPart>, Allow<Disabled>)>),
                )
                    .chain()
                    .after(StreamingSystems::Drive),
            )
            .add_systems(
                PostUpdate,
                world::settle
                    .run_if(any_match_filter::<(Changed<Hung>, With<Draped>)>)
                    .after(ClothSystems::Hang)
                    .before(VisibilitySystems::VisibilityPropagate),
            );
    }
}

fn on(settings: Res<ClothSettings>) -> bool {
    settings.enabled
}

/// Something may have changed since [`world::follow`] ran.
#[allow(clippy::too_many_arguments)] // system parameters
fn busy(
    settings: Res<ClothSettings>,
    parts: Res<ClothPartsSettings>,
    rules: Res<ClothRules>,
    library: Res<ClothLibrary>,
    parking: Option<Res<WorldspaceParking>>,
    state: Res<WorldCloth>,
    mut loaded: MessageReader<CellLoaded>,
    mut unloaded: MessageReader<CellUnloaded>,
) -> bool {
    let cells = loaded.read().count() + unloaded.read().count() > 0;
    cells || settings.is_changed() || parts.is_changed() || rules.is_changed() || library.is_changed() || state.busy(parking.as_deref())
}
