//! Live hide and show: who or what a script takes out of the world (`Disable`) leaves the loaded place at once, and who or
//! what it brings back (`Enable`) is there again (DQ-7; `docs/wiki/engine/rpg-and-scripting.md`).
//!
//! The world overlay says who is hidden (`PlacementOverlay::set_disabled`), set by whoever runs the scripts, who also
//! puts the id in [`Toggled`]. [`settle_toggled`] then makes the bodies agree at the end of the fixed tick, and keeps an
//! id until they do. It reads the overlay each time: the last word of a tick wins, and a hide and a show in one tick
//! change nothing. `OpenMW` does both inside the call (`apps/openmw/mwworld/worldimp.cpp` @ 4e718b50, 732-805).
//!
//! - **Out**: every fight of the person ends, once ([`ScriptFight::Stop`]). They stay while [`HideWaits`] says so (who
//!   the player is talking to), while their cell has work in flight, and while it is only `Near`, where nothing lists
//!   them yet. Then `Streaming::despawn_from` takes the body, its deactivation writes the pose to the overlay, and
//!   [`forget_hidden`] takes them from tier 0, so nobody walks on unseen. Their orders and their script go on.
//! - **In**: from the overlay's pose, else from where the list had them ([`HiddenPlacements`]), by
//!   `Streaming::spawn_when_ready`. A cell that is not loaded brings them at its next load.
//! - **Put elsewhere** (`Position`, `PositionCell`: [`Moved`]): out as above, but no fight ends; then the overlay has them
//!   at the new place, and they come in there as above, or with its next load.
//! - **A load** replaces the overlay and reloads every cell: nothing is left to settle ([`forget_on_load`]).
//!
//! **One more class**: an entry in [`HiddenClasses`], how to find an entity of a placement (things: `mw_rpg_bevy`
//! `hidden.rs`). No entry: it goes and comes with the next load of its cell. No tunables: no distance, budget or cadence.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use bevy_app::{App, FixedLast, Update};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::*;
use bevy_log::debug;
use bevy_math::IVec3;
use sf_tunables_bevy::rest::when;
use sf_ai_bevy::{AiActor, AiLogical};
use sf_character_bevy::CharacterPlacement;
use sf_ids::ActorKey;
use sf_world::{IndexedPlacement, Level, Placement, PlacementClass, PlacementId, WorldspaceId};
use sf_world_bevy::{HiddenPlacements, PlacementSpawners, StreamCell, Streaming, StreamingSystems, TravelArrived, WorldOverlay};

use crate::poses::{ResidentActors, held_placement};
use crate::script_fights::ScriptFight;

/// Placements a script hid or showed whose entities may not agree with the overlay yet.
#[derive(Resource, Debug, Default)]
pub struct Toggled(BTreeMap<PlacementId, FightsEnded>);

/// The hidden one's fights were told to end.
#[derive(Clone, Copy, Debug, Default)]
struct FightsEnded(bool);

impl Toggled {
    /// `id` was hidden or shown: the overlay says which.
    pub fn push(&mut self, id: PlacementId) {
        self.0.entry(id).or_default();
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Placements a script put elsewhere: where to, and whether they left where they were. The last word on one wins.
#[derive(Resource, Debug, Default)]
pub struct Moved(BTreeMap<PlacementId, (WorldspaceId, Placement, bool)>);

impl Moved {
    /// `placement` stands at its transform in `worldspace` from now on.
    pub fn push(&mut self, worldspace: WorldspaceId, placement: Placement) {
        self.0.insert(placement.id, (worldspace, placement, false));
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// An entity of a placement, if it has one: its root, or one below it.
pub type FindEntity = fn(&mut World, PlacementId) -> Option<Entity>;

/// The classes that go and come live, with how to find an entity of one (module docs).
#[derive(Resource, Clone)]
pub struct HiddenClasses(pub Vec<(PlacementClass, FindEntity)>);

impl Default for HiddenClasses {
    fn default() -> Self {
        Self(vec![(PlacementClass::Actor, person)])
    }
}

type Waits = Arc<dyn Fn(&World, ActorKey) -> bool + Send + Sync>;

/// Whether an actor may not go yet (the player is talking to them), installed by whoever runs the talks. Without it
/// nobody waits.
#[derive(Resource, Clone)]
pub struct HideWaits(pub Waits);

/// Adds the live hide and show.
pub fn add(app: &mut App) {
    app.init_resource::<Toggled>()
        .init_resource::<Moved>()
        .init_resource::<HiddenClasses>()
        .add_message::<ScriptFight>()
        .add_message::<TravelArrived>()
        // The end of the tick: no other system's commands wait for an entity that goes here.
        .add_systems(
            FixedLast,
            (
                settle_moved.run_if(when(|moved: Res<Moved>| !moved.is_empty())),
                settle_toggled.run_if(when(|toggled: Res<Toggled>| !toggled.is_empty())),
            )
                .chain(),
        )
        .add_systems(Update, forget_on_load.after(StreamingSystems::Transition));
}

/// Does the world overlay hide `id`?
pub(crate) fn is_hidden(world: &World, id: PlacementId) -> bool {
    world.get_resource::<WorldOverlay>().is_some_and(|o| o.0.read().unwrap_or_else(PoisonError::into_inner).is_disabled(id))
}

/// A hidden actor is nobody's at tier 0: no stored state walks it, no kept placement follows. Its directives stay.
pub fn forget_hidden(world: &mut World, id: PlacementId) {
    if let Some(mut resident) = world.get_resource_mut::<ResidentActors>() {
        resident.away_mut().remove(&id);
        resident.forget(id);
    }
    if let Some(mut store) = world.get_resource_mut::<AiLogical>() {
        store.remove(ActorKey(id.0));
    }
}

/// `FixedLast`, exclusive: makes the entities of [`Toggled`] agree with the overlay (module docs).
pub fn settle_toggled(world: &mut World) {
    if world.get_resource::<Toggled>().is_none_or(Toggled::is_empty) || !world.contains_resource::<Streaming>() {
        return;
    }
    let Some(spawners) = world.get_resource::<PlacementSpawners>().cloned() else { return };
    let mut toggled = std::mem::take(&mut world.resource_mut::<Toggled>().0);
    world.resource_scope(|world, mut streaming: Mut<Streaming>| {
        toggled.retain(|id, ended| {
            let done = if is_hidden(world, *id) {
                hide(world, &mut streaming, &spawners, *id, ended)
            } else {
                *ended = FightsEnded(false);
                show(world, &mut streaming, &spawners, *id)
            };
            !done
        });
    });
    world.resource_mut::<Toggled>().0.append(&mut toggled);
}

/// `FixedLast`, exclusive: takes who is in [`Moved`] out of where they are and brings them in where they go.
pub fn settle_moved(world: &mut World) {
    if !world.contains_resource::<Streaming>() {
        return;
    }
    let (Some(spawners), Some(overlay)) = (world.get_resource::<PlacementSpawners>().cloned(), world.get_resource::<WorldOverlay>().cloned())
    else {
        return;
    };
    let mut moved = std::mem::take(&mut world.resource_mut::<Moved>().0);
    world.resource_scope(|world, mut streaming: Mut<Streaming>| {
        moved.retain(|id, (ws, placement, out)| {
            if !*out {
                if !hide(world, &mut streaming, &spawners, *id, &mut FightsEnded(true)) {
                    return true;
                }
                *out = true;
                // After the body went: its going writes where it stood.
                overlay.0.write().unwrap_or_else(PoisonError::into_inner).place(ws.clone(), placement.clone());
            }
            !(is_hidden(world, *id) || show(world, &mut streaming, &spawners, *id))
        });
    });
    world.resource_mut::<Moved>().0.append(&mut moved);
}

/// `Update`, once the fade reloaded the world: what was toggled before is the old one's.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn forget_on_load(mut arrived: MessageReader<TravelArrived>, mut toggled: ResMut<Toggled>, mut moved: ResMut<Moved>) {
    if arrived.read().filter(|t| t.reload).count() > 0 {
        toggled.0.clear();
        moved.0.clear();
    }
}

/// Takes `id` out of its loaded cell; true once nothing of it is left.
fn hide(world: &mut World, streaming: &mut Streaming, spawners: &PlacementSpawners, id: PlacementId, ended: &mut FightsEnded) -> bool {
    let Some(entity) = find(world, id) else {
        forget_hidden(world, id);
        // A load under way may have listed it before it was hidden.
        return streaming.is_idle();
    };
    let actor = world.get::<AiActor>(entity).map(|a| a.0);
    if let Some(actor) = actor.filter(|_| !ended.0) {
        world.write_message(ScriptFight::Stop { actor });
        ended.0 = true;
    }
    if let Some(waits) = world.get_resource::<HideWaits>().cloned()
        && (waits.0)(world, ActorKey(id.0))
    {
        return false;
    }
    let at = place_of(world, entity);
    let mut listed = None;
    if let Some((ws, cell, root)) = &at {
        if streaming.in_flight(ws, *cell) || streaming.scheduler().level(ws, *cell) == Level::Near {
            return false;
        }
        listed = streaming.despawn_from(world, spawners, ws, *cell, id, *root);
    }
    if listed.is_none() {
        // No list holds it: it goes by hand, and comes back from where the overlay has it.
        listed = world
            .get_resource::<ResidentActors>()
            .zip(world.get_resource::<WorldOverlay>())
            .and_then(|(r, o)| held_placement(r, o, id))
            .map(|placement| IndexedPlacement { placement, radius: 0.0 });
        world.entity_mut(at.as_ref().map_or(entity, |(.., root)| *root)).despawn();
    }
    // What a thing carried into another cell left behind: a marker nothing hangs under would pass for its body.
    while let Some(left) = find(world, id) {
        let top = place_of(world, left).map_or(left, |(.., root)| root);
        world.entity_mut(top).despawn();
    }
    if let (Some(placement), Some((ws, ..)), Some(kept)) = (listed, at, world.get_resource::<HiddenPlacements>()) {
        kept.0.write().unwrap_or_else(PoisonError::into_inner).insert(id, (ws, placement));
    }
    forget_hidden(world, id);
    debug!("hidden: {:032x} left", id.0);
    true
}

/// Brings `id` back into its loaded cell; true once it is there, on its way, or its cell's next load brings it.
fn show(world: &mut World, streaming: &mut Streaming, spawners: &PlacementSpawners, id: PlacementId) -> bool {
    if find(world, id).is_some() {
        return true;
    }
    let Some(overlay) = world.get_resource::<WorldOverlay>().cloned() else { return true };
    let (removed, placed) = {
        let overlay = overlay.0.read().unwrap_or_else(PoisonError::into_inner);
        (overlay.is_removed(id), overlay.placed(id).map(|(ws, p)| (ws.clone(), IndexedPlacement { placement: p.clone(), radius: 0.0 })))
    };
    if removed {
        return true;
    }
    let known = placed.or_else(|| world.get_resource::<HiddenPlacements>().and_then(|h| h.get(id)));
    let Some((ws, placement)) = known else {
        // The load that left it out may still be under way.
        return streaming.is_idle();
    };
    let class = placement.placement.class;
    if !world.get_resource::<HiddenClasses>().is_some_and(|c| c.0.iter().any(|(live, _)| *live == class)) {
        return true;
    }
    let cell = streaming.partition(&ws).cell_of(placement.placement.transform.pos);
    if streaming.in_flight(&ws, cell) {
        return false;
    }
    if matches!(streaming.scheduler().level(&ws, cell), Level::Near | Level::Active) {
        let spawned = streaming.spawn_when_ready(world, spawners, &ws, cell, placement);
        debug!("hidden: {:032x} comes back: {spawned:?}", id.0);
    }
    true
}

/// An entity of `id`, by its class.
fn find(world: &mut World, id: PlacementId) -> Option<Entity> {
    let classes = world.get_resource::<HiddenClasses>()?.clone();
    classes.0.iter().find_map(|(_, find)| find(world, id))
}

/// The body of a person.
fn person(world: &mut World, id: PlacementId) -> Option<Entity> {
    let mut bodies = world.query::<(Entity, &CharacterPlacement)>();
    bodies.iter(world).find(|(_, p)| p.0 == id).map(|(e, _)| e)
}

/// The streaming cell `entity` is in, and the root of its placement there. The path down is cell, near group, batch,
/// root; a re-homed body, or a thing carried into another cell, hangs directly under the near group and is its own root
/// (its marker is on the entity that moved, never below it). Never the batch: its other placements would go with it.
fn place_of(world: &World, entity: Entity) -> Option<(WorldspaceId, IVec3, Entity)> {
    let mut path = vec![entity];
    loop {
        let last = *path.last().expect("starts with one");
        if let Some(cell) = world.get::<StreamCell>(last) {
            let root = path.len().checked_sub(4).map_or(entity, |i| path[i]);
            return Some((cell.worldspace.clone(), cell.cell, root));
        }
        path.push(world.get::<ChildOf>(last)?.parent());
    }
}

#[cfg(test)]
#[path = "hidden_tests.rs"]
mod tests;
