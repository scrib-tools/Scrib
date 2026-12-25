//! Whom and what scripts hide and show, handed to the loaded world (`mw_walkers_bevy::hidden`, DQ-7): the overlay flag is
//! set by the call itself (`Rpg::set_enabled`), the body follows at the end of the next fixed tick. Whoever the player is
//! talking to stays until the talk is over, as in `OpenMW`, where the window outlives the body: here a talk whose speaker
//! is gone closes (`dialogue::walk_away`), and the last reply would never be read. A container's window reads its store,
//! not its body: it stays open, as `OpenMW`'s does. A thing in the player's hands leaves them (the carry ends `Lost`).
//!
//! **Things** ([`THINGS`]) are found by the root their visuals hang under: an item by the physics `ItemPivot`, a container
//! and a listed breakable by their `LiveRoot`. Doors, fixed lights and activators have none in every case (a load door has
//! no pivot, a light without a def no anchor), so [`RootHook`] gives their classes one: a [`PlacementRoot`] at identity,
//! which moves nothing under it (`DoorHook` places its pivot from the spawn's own transform).
//!
//! **Not live**: a listed breakable the static scene draws (no entity; `Streaming::hide_covered` has no way back). It goes
//! and comes with its cell's next load, as does every other static the scene draws.

use std::sync::Arc;

use bevy_app::{App, FixedLast, PostStartup};
use bevy_asset::{AssetServer, UntypedHandle};
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_transform::components::Transform;
use mw_scripts_bevy::LiveRoot;
use mw_walkers_bevy::hidden::{FindEntity, HiddenClasses, HideWaits, Moved, Toggled, settle_moved};
use sf_physics_bevy::ItemPivot;
use sf_world::{IndexedPlacement, PlacementClass, PlacementId};
use sf_world_bevy::{ActivateCx, LoadedModel, PlacementSpawner, PlacementSpawners, SpawnCx};

use crate::dialogue::{Rpg, talks_with};

/// The things that go and come live, with how to find an entity of one (module docs).
const THINGS: [(PlacementClass, FindEntity); 6] = [
    (PlacementClass::Dynamic, item),
    (mw_world::source::CONTAINER, live_root),
    (PlacementClass::Static, live_root),
    (PlacementClass::Door, root),
    // A carried one moves to another cell without its root: its pivot first.
    (PlacementClass::Light, |world, id| item(world, id).or_else(|| root(world, id))),
    (mw_world::source::ACTIVATOR, root),
];

/// The classes [`RootHook`] roots.
const ROOTED: [PlacementClass; 3] = [PlacementClass::Door, PlacementClass::Light, mw_world::source::ACTIVATOR];

/// The entity everything of a door, light or activator hangs under, at identity.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacementRoot(pub PlacementId);

pub(crate) fn add(app: &mut App) {
    app.init_resource::<Toggled>()
        .init_resource::<Moved>()
        .insert_resource(HideWaits(Arc::new(talks_with)))
        .add_systems(PostStartup, hook_roots)
        .add_systems(FixedLast, hand_over.before(settle_moved).run_if(resource_exists::<Rpg>));
    app.world_mut().get_resource_or_init::<HiddenClasses>().0.extend(THINGS);
}

fn hand_over(mut rpg: ResMut<Rpg>, mut toggled: ResMut<Toggled>, mut moved: ResMut<Moved>) {
    if !rpg.placed.is_empty() {
        for (worldspace, placement) in std::mem::take(&mut rpg.placed) {
            moved.push(worldspace, placement);
        }
    }
    // Checked before taking: `Rpg` counts as changed otherwise.
    if rpg.toggled.is_empty() {
        return;
    }
    for id in std::mem::take(&mut rpg.toggled) {
        toggled.push(id);
    }
}

pub(crate) fn item(world: &mut World, id: PlacementId) -> Option<Entity> {
    marked(world, |p: &ItemPivot| p.id == id)
}

fn live_root(world: &mut World, id: PlacementId) -> Option<Entity> {
    marked(world, |r: &LiveRoot| r.0 == id)
}

fn root(world: &mut World, id: PlacementId) -> Option<Entity> {
    marked(world, |r: &PlacementRoot| r.0 == id)
}

fn marked<C: Component>(world: &mut World, is: impl Fn(&C) -> bool) -> Option<Entity> {
    world.query::<(Entity, &C)>().iter(world).find(|(_, c)| is(c)).map(|(e, _)| e)
}

/// `PostStartup`, with the other hooks, in any order among them.
fn hook_roots(spawners: Option<ResMut<PlacementSpawners>>) {
    let Some(mut spawners) = spawners else { return };
    for class in ROOTED {
        spawners.wrap(class, |inner| Arc::new(RootHook(inner)));
    }
}

/// Spawns a placement under a [`PlacementRoot`], but never between an item's pivot and its visuals, which look for it in
/// their parent.
struct RootHook(Arc<dyn PlacementSpawner>);

impl PlacementSpawner for RootHook {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, placement: &IndexedPlacement) -> u32 {
        if world.get::<ItemPivot>(cx.parent).is_some() {
            return self.0.spawn(world, cx, placement);
        }
        let parent = world.spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(cx.parent), PlacementRoot(placement.placement.id))).id();
        1 + self.0.spawn(world, &SpawnCx { parent, ..*cx }, placement)
    }
    fn needs_model(&self, placement: &IndexedPlacement) -> bool {
        self.0.needs_model(placement)
    }
    fn prepare(&self, assets: &AssetServer, placement: &IndexedPlacement, model: Option<&LoadedModel>) -> Option<UntypedHandle> {
        self.0.prepare(assets, placement, model)
    }
    fn activate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.0.activate(world, cx, placement);
    }
    fn deactivate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.0.deactivate(world, cx, placement);
    }
}

#[cfg(test)]
#[path = "hidden_tests.rs"]
mod tests;
