//! Usable objects nobody gave a carrier get one from their def (`sf.effects.thing`): by its material, and by being a lamp.
//!
//! - **Listed** ([`list`]): what the interaction index holds and could be such a thing, always; it costs nothing until a cell comes.
//! - **Stands** ([`stand`]): while the reactions are on, each of them has a carrier of its own. It hangs on what moves the object if
//!   the host names that ([`Body::on`]), else it stands where the index has the object. Indexed again (moved, another def), it
//!   keeps its states as long as it is made of the same.
//! - An object that already is a [`Thing`] (a level's, with tags of its own) is left alone.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_transform::components::Transform;
use glam::{DVec3, Vec3};
use sf_coords::WorldPos;
use sf_effects::Tag;
use sf_interaction::{Frame, InteractableDef, SlotKind, TagId};
use sf_interaction_bevy::IndexChange;
use sf_reactions_bevy::{ReactionSettings, Reacts, WorldRulesRes};
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::{WorldPosOf, WorldspaceRegistry, to_grid};

use crate::{Thing, Things};

/// How big an object is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// What moves it and carries its visuals; `None`: it stands still where the index has it.
    pub on: Option<Entity>,
    /// The middle of its box, in the space of `on`, else of the object.
    pub middle: Vec3,
    pub half: Vec3,
}

/// The host's: the body of each of these objects, in their order; `None`: it has none and does not react.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Bodies(pub fn(&mut World, &[PlacementId]) -> Vec<Option<Body>>);

/// A carrier made here.
#[derive(Component, Clone, Debug)]
pub(crate) struct Stood {
    own: Vec<Tag>,
    on: Option<Entity>,
}

#[derive(Clone, Debug)]
struct Entry {
    def: Arc<InteractableDef>,
    object: Frame,
    worldspace: WorldspaceId,
}

/// The objects that could react, by what the index says of them.
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct Listed {
    all: BTreeMap<PlacementId, Entry>,
    /// To be looked at again.
    news: BTreeSet<PlacementId>,
}

fn is_lamp(def: &InteractableDef) -> bool {
    def.slots.iter().any(|s| matches!(s.kind, SlotKind::Light(_)))
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn list(mut changes: MessageReader<IndexChange>, at: WorldPosOf, mut listed: ResMut<Listed>) {
    let listed = &mut *listed;
    for change in changes.read() {
        let id = change.placement();
        let known = match change {
            IndexChange::Insert { def, object, owner, .. } => {
                let worldspace = at.worldspace(*owner).filter(|_| def.material.is_some() || is_lamp(def));
                if let Some(worldspace) = worldspace {
                    listed.all.insert(id, Entry { def: Arc::clone(def), object: *object, worldspace });
                    true
                } else {
                    listed.all.remove(&id).is_some()
                }
            }
            IndexChange::Move { object, .. } => listed.all.get_mut(&id).map(|e| e.object = *object).is_some(),
            IndexChange::Remove { .. } => listed.all.remove(&id).is_some(),
        };
        if known {
            listed.news.insert(id);
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn news(listed: Res<Listed>, settings: Res<ReactionSettings>, rules: Res<WorldRulesRes>, bodies: Option<Res<Bodies>>) -> bool {
    bodies.is_some() && (!listed.news.is_empty() || settings.is_changed() || rules.is_changed())
}

/// The carriers follow what is listed.
pub(crate) fn stand(world: &mut World, mut was_on: Local<bool>, mut ours: Local<QueryState<(Entity, &'static Thing), With<Stood>>>) {
    let on = world.resource::<ReactionSettings>().enabled;
    let anew = on != *was_on || world.resource_ref::<WorldRulesRes>().is_changed();
    *was_on = on;
    let mut news = std::mem::take(&mut world.resource_mut::<Listed>().news);
    if !on {
        if anew {
            let all: Vec<Entity> = ours.iter(world).map(|(e, _)| e).collect();
            for e in all {
                world.despawn(e);
            }
        }
        return;
    }
    if anew {
        news.extend(world.resource::<Listed>().all.keys());
    }
    // What each is made of; the rest goes.
    let mut made: Vec<(PlacementId, Entry, Vec<Tag>)> = Vec::new();
    for id in news {
        let has = world.resource::<Things>().0.get(&id).copied().filter(|e| world.get_entity(*e).is_ok());
        let entry = world.resource::<Listed>().all.get(&id).cloned();
        let stood = has.and_then(|e| world.get::<Stood>(e)).cloned();
        if has.is_some() && stood.is_none() {
            continue;
        }
        let own = entry.as_ref().map_or_else(Vec::new, |e| {
            let of = |name: &str| e.def.material == Some(TagId::of(name));
            world.resource::<WorldRulesRes>().0.made_of(of, is_lamp(&e.def))
        });
        if let Some((e, stood)) = has.zip(stood) {
            // The same on what moves it is where it should be.
            if stood.own == own && stood.on.is_some_and(|on| world.get_entity(on).is_ok()) {
                continue;
            }
            if stood.own != own {
                world.despawn(e);
            }
        }
        if let Some(entry) = entry.filter(|_| !own.is_empty()) {
            made.push((id, entry, own));
        }
    }
    if made.is_empty() {
        return;
    }
    let Some(bodies) = world.get_resource::<Bodies>().copied() else { return };
    let ids: Vec<PlacementId> = made.iter().map(|(id, ..)| *id).collect();
    let found = (bodies.0)(world, &ids);
    for ((id, entry, own), body) in made.into_iter().zip(found) {
        if let Some(body) = body {
            place(world, id, &entry, own, &body);
        }
    }
}

fn place(world: &mut World, id: PlacementId, entry: &Entry, own: Vec<Tag>, body: &Body) {
    let half = body.half.abs();
    let reacts = Reacts { own: own.clone(), radius: half.x.max(half.z), height: half.y * 2.0, foot: Vec3::NEG_Y * half.y, owner: None };
    let mut old = world.resource::<Things>().0.get(&id).copied().filter(|e| world.get_entity(*e).is_ok());
    if let Some(e) = old.filter(|e| world.get::<Stood>(*e).is_none_or(|s| s.on != body.on)) {
        world.despawn(e);
        old = None;
    }
    let entity = old.unwrap_or_else(|| world.spawn(Visibility::Inherited).id());
    let stood = Stood { own, on: body.on };
    if let Some(on) = body.on {
        world.entity_mut(entity).insert((Transform::from_translation(body.middle), ChildOf(on), stood));
    } else {
        let middle: DVec3 = (entry.object.translation + entry.object.rotation * body.middle).as_dvec3();
        let (cell, transform) = to_grid(WorldPos::from_f64(middle));
        let root = world.resource_scope(|world, mut registry: Mut<WorldspaceRegistry>| registry.ensure(&mut world.commands(), &entry.worldspace).root);
        world.flush();
        world.entity_mut(entity).insert((cell, transform, ChildOf(root), stood));
    }
    // Its states stay when it only moved.
    if world.get::<Reacts>(entity).is_none() {
        world.entity_mut(entity).insert((reacts, Thing(id)));
    }
}

/// The world is left for good: what stood in it is gone with it.
pub fn forget_world(world: &mut World) {
    let ours: Vec<Entity> = world.query_filtered::<Entity, With<Stood>>().iter(world).collect();
    for e in ours {
        world.despawn(e);
    }
    if let Some(mut listed) = world.get_resource_mut::<Listed>() {
        *listed = Listed::default();
    }
}
