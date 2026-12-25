//! Models of the game among a scatter class's generated ones.

use std::collections::HashSet;
use std::sync::Arc;

use bevy_asset::{AssetServer, UntypedHandle};
use bevy_ecs::prelude::*;
use sf_vfs::VfsPath;
use sf_world::{IndexedPlacement, PlacementClass};
use sf_world_bevy::{ActivateCx, LoadedModel, PlacementSpawner, PlacementSpawners, SpawnCx};

use crate::{ScatterLayer, ScatterView};

/// Draws a class's placements by its own spawner when their model is one of `generated`, else as the statics of the
/// game: their LOD chain and materials, ending at the layer's draw distance. What activation does stays the class's.
struct ModelsSpawner {
    generated: Arc<HashSet<VfsPath>>,
    own: Arc<dyn PlacementSpawner>,
    statics: Arc<dyn PlacementSpawner>,
    layer: ScatterLayer,
}

impl ModelsSpawner {
    fn is_generated(&self, p: &IndexedPlacement) -> bool {
        p.placement.model.as_ref().is_none_or(|m| self.generated.contains(m))
    }
}

fn as_static(p: &IndexedPlacement) -> IndexedPlacement {
    let mut p = p.clone();
    p.placement.class = PlacementClass::Static;
    p
}

impl PlacementSpawner for ModelsSpawner {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, placement: &IndexedPlacement) -> u32 {
        if self.is_generated(placement) {
            return self.own.spawn(world, cx, placement);
        }
        let mut cx = SpawnCx { ..*cx };
        if let Some([end, band]) = world.get_resource::<ScatterView>().and_then(|v| v.draw_m(self.layer)) {
            // The chain ends by `end`, resolved again on a live screen change; `max_distance` is what it came to now.
            let nearer = |was: f32| was <= 0.0 || end < was;
            if nearer(cx.end.end) {
                (cx.end.end, cx.end.band) = (end, band);
            }
            if nearer(cx.max_distance) {
                (cx.max_distance, cx.end_band) = (end, band);
            }
        }
        self.statics.spawn(world, &cx, &as_static(placement))
    }
    fn needs_model(&self, placement: &IndexedPlacement) -> bool {
        if self.is_generated(placement) { self.own.needs_model(placement) } else { self.statics.needs_model(&as_static(placement)) }
    }
    fn prepare(&self, assets: &AssetServer, placement: &IndexedPlacement, model: Option<&LoadedModel>) -> Option<UntypedHandle> {
        if self.is_generated(placement) {
            self.own.prepare(assets, placement, model)
        } else {
            self.statics.prepare(assets, &as_static(placement), model)
        }
    }
    fn activate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.own.activate(world, cx, placement);
    }
    fn deactivate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.own.deactivate(world, cx, placement);
    }
}

/// Lets `class` hold the game's models beside the `generated` ones its spawner draws. Call it once that spawner is set
/// and before any hook of the class (physics, [`crate::gate`]).
#[allow(clippy::implicit_hasher)] // one caller, the default set
pub fn beside_models(spawners: &mut PlacementSpawners, class: PlacementClass, layer: ScatterLayer, generated: &Arc<HashSet<VfsPath>>) {
    let Some(statics) = spawners.for_class(PlacementClass::Static).cloned() else { return };
    let generated = generated.clone();
    spawners.wrap(class, |own| Arc::new(ModelsSpawner { generated, own, statics, layer }));
}
