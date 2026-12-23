//! Which entity runs which [`ActorKey`]: one index for the lookups by key of the tier-0 and free-time systems, instead of one built
//! and sorted by each of them every tick.
//!
//! Two observers keep it, so it is right whenever the entity is: an actor spawned, despawned or given another key by a command
//! is in or out of it when that command has run, as in a query. [`AiActor`] is only ever inserted, never written in place.
//! It holds every actor, also one a reader's query does not match (a fighter has no `Mover`, the people of a parked place are
//! `Disabled`): the reader asks its query.

use bevy_app::App;
use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::*;
use sf_ai_bevy::AiActor;
use sf_ids::ActorKey;

/// Every [`AiActor`], sorted by key, then entity.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ActorIndex(Vec<(ActorKey, Entity)>);

impl ActorIndex {
    pub(crate) fn of(actors: impl Iterator<Item = (ActorKey, Entity)>) -> Self {
        let mut index: Vec<_> = actors.collect();
        index.sort_unstable();
        Self(index)
    }

    /// The first entity of `key` that `matches` (the reader's query): two bodies may have one key for a moment.
    pub(crate) fn find(&self, key: ActorKey, matches: impl Fn(Entity) -> bool) -> Option<Entity> {
        let from = self.0.partition_point(|p| p.0 < key);
        self.0[from..].iter().take_while(|p| p.0 == key).map(|p| p.1).find(|e| matches(*e))
    }
}

/// The index over the actors there are, kept from here on.
pub(crate) fn add(app: &mut App) {
    let world = app.world_mut();
    let index = ActorIndex::of(world.query_filtered::<(Entity, &AiActor), Allow<Disabled>>().iter(world).map(|(e, a)| (a.0, e)));
    world.insert_resource(index);
    app.add_observer(on_insert).add_observer(on_discard);
}

fn on_insert(insert: On<Insert<AiActor>>, actors: Query<&AiActor, Allow<Disabled>>, mut index: ResMut<ActorIndex>) {
    let Ok(actor) = actors.get(insert.entity) else { return };
    let entry = (actor.0, insert.entity);
    if let Err(i) = index.0.binary_search(&entry) {
        index.0.insert(i, entry);
    }
}

/// The value goes: removed, replaced by another one or despawned.
fn on_discard(discard: On<Discard<AiActor>>, actors: Query<&AiActor, Allow<Disabled>>, mut index: ResMut<ActorIndex>) {
    let Ok(actor) = actors.get(discard.entity) else { return };
    if let Ok(i) = index.0.binary_search(&(actor.0, discard.entity)) {
        index.0.remove(i);
    }
}

#[cfg(test)]
#[path = "actor_index_tests.rs"]
mod tests;
