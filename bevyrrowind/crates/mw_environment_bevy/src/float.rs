//! Floating items (buoyancy BY-6, `superfargoth/docs/specs/buoyancy.md` "Build rows"): the game's
//! CPU water is the floaters' water ([`FloatWater`] for [`Water`]), and every dynamic body that
//! wakes in a worldspace with CPU water (the exterior; interiors' pools are not in the query yet)
//! gets a [`Floater`]. Item placements float at the adapter's density (physics-adapter.md "Mass":
//! the record weight × `KG_PER_WEIGHT` over the body's volume, weightless items at
//! `WEIGHTLESS_DENSITY`), never at the clamped simulated mass; other bodies (the dev balls, greybox
//! props) at their simulated mass over their volume. Placed items that never woke get none: a sunken
//! chest stays where it was authored until something touches it.
//!
//! Item weights come from [`FloatItemsHook`], wrapped around the item classes' spawners: R0
//! activation notes the placement's record weight, deactivation drops it. The floaters system runs
//! after the water's step, so every pontoon of a tick sees the water of that tick.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, PostStartup};
use bevy_asset::{AssetServer, UntypedHandle};
use bevy_ecs::prelude::*;
use mw_physics::{ItemRecords, KG_PER_WEIGHT, WEIGHTLESS_DENSITY};
use sf_buoyancy_bevy::{BuoyancyPlugin, BuoyancySettings, BuoyancySystems, FloatBody, FloatWater, Floater};
/// The floaters' tunables (`buoyancy.*`), for the app's tunables catalog.
pub use sf_buoyancy_bevy::TUNABLES;
use sf_physics_bevy::sf_physics::{BodyId, BodyKind, PhysicsEvent, PhysicsWorld, PontoonParams};
use sf_physics_bevy::{ItemPivot, Physics, PhysicsBody, PhysicsEvents, PhysicsStreaming, PhysicsSystems};
use sf_water::WaterQuery;
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementId, WorldspaceId};
use sf_world_bevy::{ActivateCx, LoadedModel, PlacementSpawner, PlacementSpawners, SpawnCx};

use crate::water::Water;

#[cfg(test)]
#[path = "float_tests.rs"]
mod tests;

impl FloatWater for Water {
    fn query(&self) -> &dyn WaterQuery {
        &self.world
    }
}

/// A floating item's density, kg/m³, by the adapter's mass rule on its unclamped mass: `weight` ×
/// [`KG_PER_WEIGHT`] over `volume` (m³, the body's, placement scale included), or
/// [`WEIGHTLESS_DENSITY`] for weight 0. `None` without a volume.
#[must_use]
pub fn item_density(weight: f32, volume: f32) -> Option<f32> {
    if !volume.is_finite() || volume <= 0.0 || !weight.is_finite() {
        return None;
    }
    Some(if weight > 0.0 { weight * KG_PER_WEIGHT / volume } else { WEIGHTLESS_DENSITY })
}

/// The record weights of the item placements in R0, by placement (kept by [`FloatItemsHook`]).
#[derive(Resource, Default)]
pub struct FloatItems {
    records: ItemRecords,
    weights: HashMap<PlacementId, f32>,
}

impl FloatItems {
    #[must_use]
    pub fn new(records: ItemRecords) -> Self {
        Self { records, weights: HashMap::new() }
    }

    /// Notes an item placement's record weight (0 for an item with no record, as the mass rule).
    pub fn note(&mut self, p: &Placement) {
        if self.records.is_item(p) {
            self.weights.insert(p.id, self.records.weight(&p.base.id).unwrap_or(0.0));
        }
    }

    pub fn forget(&mut self, id: PlacementId) {
        self.weights.remove(&id);
    }

    /// The record weight of an item placement in R0.
    #[must_use]
    pub fn weight(&self, id: PlacementId) -> Option<f32> {
        self.weights.get(&id).copied()
    }
}

/// Wraps an item class's spawner: R0 activation notes the placement's record weight in
/// [`FloatItems`], deactivation drops it.
pub struct FloatItemsHook(pub Arc<dyn PlacementSpawner>);

impl PlacementSpawner for FloatItemsHook {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, placement: &IndexedPlacement) -> u32 {
        self.0.spawn(world, cx, placement)
    }
    fn needs_model(&self, placement: &IndexedPlacement) -> bool {
        self.0.needs_model(placement)
    }
    fn prepare(&self, assets: &AssetServer, placement: &IndexedPlacement, model: Option<&LoadedModel>) -> Option<UntypedHandle> {
        self.0.prepare(assets, placement, model)
    }
    fn activate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.0.activate(world, cx, placement);
        if let Some(mut items) = world.get_resource_mut::<FloatItems>() {
            items.note(&placement.placement);
        }
    }
    fn deactivate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.0.deactivate(world, cx, placement);
        if let Some(mut items) = world.get_resource_mut::<FloatItems>() {
            items.forget(placement.placement.id);
        }
    }
}

/// Adds the floaters over [`Water`] (needs `PhysicsPlugin`: nothing without physics, `--off
/// physics`), the item weights from `items`, and [`attach`] after the step.
pub(crate) fn add(app: &mut App, items: ItemRecords) {
    if !app.world().contains_resource::<Physics>() {
        return;
    }
    app.add_plugins(BuoyancyPlugin::<Water>::default())
        .insert_resource(FloatItems::new(items))
        .configure_sets(FixedUpdate, BuoyancySystems::Apply.after(crate::water::step))
        .add_systems(PostStartup, hook)
        .add_systems(FixedUpdate, attach.after(PhysicsSystems::Step));
}

/// Wraps the item classes' spawners (the classes `mw_physics::is_item` gives bodies) with
/// [`FloatItemsHook`].
fn hook(spawners: Option<ResMut<PlacementSpawners>>) {
    let Some(mut spawners) = spawners else { return };
    for class in [PlacementClass::Dynamic, PlacementClass::Light] {
        if let Some(inner) = spawners.for_class(class).cloned() {
            spawners.set(class, Arc::new(FloatItemsHook(inner)));
        }
    }
}

/// Whether `floater` already floats body `id`.
fn floats(floater: Option<&Floater>, id: BodyId) -> bool {
    floater.is_some_and(|f| f.bodies.iter().any(|b| b.id == id))
}

/// A floater for dynamic body `id`: at the item density of `weight` when it is an item, else at its
/// simulated mass over its volume. `None` for bodies without pontoons (meshes, not dynamic).
fn floater_for(world: &PhysicsWorld, ws: &WorldspaceId, id: BodyId, params: &PontoonParams, weight: Option<f32>) -> Option<Floater> {
    if !matches!(world.kind(id), Some(BodyKind::Dynamic { .. })) {
        return None;
    }
    let mut body = FloatBody::from_world(world, id, params, None)?;
    let volume: f32 = body.pontoons.iter().map(|p| p.volume).sum();
    body.density = weight.and_then(|w| item_density(w, volume));
    Some(Floater { worldspace: ws.clone(), bodies: vec![body] })
}

/// Bodies that woke in this frame's steps of the active world, if it has CPU water, get a
/// [`Floater`] (once per body: a body re-inserted under a new id gets a new one). Items' floaters go
/// on their [`ItemPivot`], other bodies' on their [`PhysicsBody`] entity.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn attach(
    physics: Res<Physics>,
    events: Res<PhysicsEvents>,
    water: Res<Water>,
    streaming: Res<PhysicsStreaming>,
    items: Res<FloatItems>,
    settings: Res<BuoyancySettings>,
    pivots: Query<(Entity, &ItemPivot, Option<&Floater>)>,
    bodies: Query<(Entity, &PhysicsBody, Option<&Floater>)>,
    mut woke: Local<HashSet<BodyId>>,
    mut commands: Commands,
) {
    woke.clear();
    woke.extend(events.0.iter().filter_map(|e| match e {
        PhysicsEvent::Woke(id) => Some(*id),
        _ => None,
    }));
    if woke.is_empty() || !settings.enabled {
        return;
    }
    let (Some(ws), Some(world)) = (physics.worlds.active(), physics.worlds.active_world()) else { return };
    if water.world.get(ws).is_none() {
        return;
    }
    let params = settings.pontoon_params();
    for (entity, pivot, floater) in &pivots {
        if pivot.worldspace != *ws {
            continue;
        }
        let Some(id) = streaming.body(ws, pivot.id) else { continue };
        if !woke.contains(&id) || floats(floater, id) {
            continue;
        }
        if let Some(f) = floater_for(world, ws, id, &params, items.weight(pivot.id)) {
            commands.entity(entity).insert(f);
        }
    }
    for (entity, body, floater) in &bodies {
        if body.worldspace != *ws || !woke.contains(&body.id) || floats(floater, body.id) {
            continue;
        }
        if let Some(f) = floater_for(world, ws, body.id, &params, None) {
            commands.entity(entity).insert(f);
        }
    }
}
