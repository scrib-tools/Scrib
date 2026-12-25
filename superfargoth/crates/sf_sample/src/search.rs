//! Searching: a container (`records/containers.ron`) placed by the level, and a creature that lies dead, are searched once. What
//! is in them is drawn at that moment from the loot list they name (`records/loot.ron`; `sf_rpg::loot`) and goes to who searches.
//! For a save: [`Searched`], what was searched and the number that tells this game's draws from another's.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_action_bevy::{ActionBody, PhysicsHeld};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::{Frame, InvalidReason, TagId};
use sf_interaction_bevy::{ActivationSystems, IndexChange, InteractionData, UseApproved};
use sf_level::{Material, Shape};
use sf_physics::BodyId;
use sf_physics_bevy::Physics;
use sf_records::{RecordDb, RecordId};
use sf_rpg::loot::{LootTables, seed};
use sf_rpg::rules::NoResolver;
use sf_ui_bevy::Toasts;
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;

use crate::fight::Placed;
use crate::items::{self, Look};
use crate::talk::{Host, Known, state_fact};
use crate::usable::{Usable, Usables};
use crate::{ActiveLevel, Creature};

/// The record kind of a container.
pub const CONTAINER_KIND: &str = "sample.container";
/// The verb that searches; its key and words are records.
const SEARCH: &str = "search"; // content: code (the verb this module runs)

/// What can be searched, on a container and on a creature.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    /// What the prompt calls it: a key of `l10n/`, or the words themselves.
    pub name: String,
    /// The `sf.interact.def` whose verbs it offers.
    pub interact: String,
    /// The `sf.rpg.loot` list that fills it.
    pub loot: String,
}

/// A kind of container (`sample.container`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Container {
    pub shape: Shape,
    #[serde(default)]
    pub material: Material,
    pub search: Search,
}

/// Every kind of container and every loot list.
#[derive(Resource)]
pub(crate) struct Loot {
    pub containers: BTreeMap<RecordId, Container>,
    tables: LootTables,
}

/// The numbers of the games this run begins. No save holds it, so a loaded game does not decide what the next one finds.
#[derive(Resource)]
pub(crate) struct Games(u64);

impl Games {
    /// The next game's number.
    pub fn next(&mut self) -> u64 {
        self.0 = seed(&[self.0]);
        self.0
    }
}

impl Loot {
    /// Also what is odd in the lists, but stops nothing.
    ///
    /// # Errors
    /// A list names what is not there or asks for what the sample does not know; the message names it.
    pub fn read(records: &RecordDb, known: &Known) -> Result<(Self, Vec<String>), String> {
        let (tables, issues) = LootTables::build(records, |id| known.items.0.contains_key(id), &NoResolver);
        let (told, wrong): (Vec<_>, Vec<_>) = issues.iter().partition(|i| i.harmless);
        if !wrong.is_empty() {
            return Err(wrong.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"));
        }
        let facts = tables.facts();
        if let Some((list, key)) = tables.asks().into_iter().find(|(_, k)| !facts.spec(*k).is_some_and(|spec| state_fact(spec, known))) {
            return Err(format!("loot list `{list}`: nothing answers `{}`", facts.text(key)));
        }
        let containers: BTreeMap<_, _> = records.iter::<Container>().map(|(id, c)| (id.clone(), c.clone())).collect();
        let bodies = known.creatures.iter().filter_map(|(id, c)| Some((id, c.search.as_ref()?)));
        for (id, search) in containers.iter().map(|(id, c)| (id, &c.search)).chain(bodies) {
            if !tables.contains(&RecordId::new(&search.loot)) {
                return Err(format!("{id}: `loot` names no list: `{}`", search.loot));
            }
        }
        Ok((Self { containers, tables }, told.iter().map(ToString::to_string).collect()))
    }
}

/// What was searched already, and this game's number.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Searched {
    pub seed: u64,
    pub done: BTreeSet<PlacementId>,
}

/// A container that stands in the level.
#[derive(Component)]
pub(crate) struct Chest {
    placement: PlacementId,
    search: Search,
    shape: Shape,
    body: Option<BodyId>,
}

pub(crate) fn add(app: &mut App, loot: Loot, seed: u64) {
    app.insert_resource(loot)
        .insert_resource(Searched { seed, ..default() })
        .insert_resource(Games(seed))
        .add_systems(Update, (search.after(ActivationSystems::Default), offer.run_if(resource_changed::<Searched>.or_else(any_match_filter::<Or<(Added<Chest>, Added<Placed>, Added<PhysicsHeld>)>>))).chain());
}

/// The level's containers at their places.
pub(crate) fn stand(mut commands: Commands, level: Res<ActiveLevel>, loot: Res<Loot>, active: Res<ActiveWorldspace>, mut physics: ResMut<Physics>) {
    let Some(ws) = &active.0 else { return };
    for (id, placement, at) in items::placed(&level.0) {
        let Some(Container { shape, material, search }) = loot.containers.get(&id).cloned() else { continue };
        let body = items::solid(&mut physics, ws, &shape, at);
        let place = Transform::from_translation(WorldPos::ORIGIN.delta_f32(at.pos)).with_rotation(at.rotation);
        commands.spawn((Name::new(id.to_string()), Look { shape: shape.clone(), material }, Chest { placement, search, shape, body }, place, Visibility::default()));
    }
}

/// Who can be searched, and the kind of usable object each names.
pub(crate) fn kinds<'a>(loot: &'a Loot, creatures: &'a BTreeMap<RecordId, Creature>) -> impl Iterator<Item = (String, &'a String)> {
    let containers = loot.containers.iter().map(|(id, c)| (id.to_string(), &c.search.interact));
    containers.chain(creatures.iter().filter_map(|(id, c)| Some((id.to_string(), &c.search.as_ref()?.interact))))
}

/// What can be searched now: every container, and every creature that lies dead and has something, but not twice.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn offer(
    searched: Res<Searched>,
    chests: Query<(Entity, &Chest, &Transform)>,
    bodies: Query<(Entity, &Placed, &Creature, &ActionBody), With<PhysicsHeld>>,
    mut shown: Local<BTreeMap<PlacementId, Entity>>,
    mut data: ResMut<InteractionData>,
    mut usables: ResMut<Usables>,
    mut index: MessageWriter<IndexChange>,
) {
    let chests = chests.iter().map(|(e, c, at)| (c.placement, e, CONTAINER_KIND, &c.search, Frame { translation: at.translation, rotation: at.rotation }, c.shape.clone(), c.body));
    let bodies = bodies.iter().filter_map(|(e, Placed(id, _), creature, body)| {
        // As high as one that lies down is thick.
        let shape = Shape::Cylinder { radius: creature.radius, height: 2.0 * creature.radius };
        let at = Frame { translation: WorldPos::ORIGIN.delta_f32(body.loco.position), rotation: Quat::IDENTITY };
        Some((*id, e, crate::CREATURE_KIND, creature.search.as_ref()?, at, shape, None))
    });
    let now: Vec<_> = chests.chain(bodies).filter(|(id, ..)| !searched.done.contains(id)).collect();
    // After a load the same line may have another body, elsewhere.
    shown.retain(|id, entity| {
        let stays = now.iter().any(|(there, e, ..)| there == id && e == entity);
        if !stays {
            index.write(IndexChange::Remove { placement: *id, reason: InvalidReason::OwnerDestroyed });
            usables.0.retain(|u| u.placement != *id);
        }
        stays
    });
    for (id, entity, kind, search, at, shape, body) in now {
        if shown.insert(id, entity).is_some() {
            continue;
        }
        items::offer(&mut data, &mut index, (kind, &search.interact), id, at, entity);
        let mut usable = Usable::new(None, id, at, &shape);
        (usable.body, usable.name) = (body, Some(search.name.clone()));
        usables.0.push(usable);
    }
}

/// What a used one holds goes to the player, and one line says what it was.
fn search(
    mut uses: MessageReader<UseApproved>,
    chests: Query<&Chest>,
    bodies: Query<(&Placed, &Creature), With<PhysicsHeld>>,
    loot: Res<Loot>,
    mut searched: ResMut<Searched>,
    mut host: Host,
    mut toasts: Option<ResMut<Toasts>>,
) {
    for used in uses.read().filter(|u| u.verb == Some(TagId::of(SEARCH))) {
        let id = PlacementId(used.activation.target.0);
        let chest = chests.iter().find(|c| c.placement == id).map(|c| &c.search);
        let Some(search) = chest.or_else(|| bodies.iter().find(|(p, _)| p.0 == id)?.1.search.as_ref()) else { continue };
        if searched.done.contains(&id) {
            continue;
        }
        let [high, low] = [id.0 >> 64, id.0 & u128::from(u64::MAX)].map(|half| u64::try_from(half).unwrap_or_default());
        let draw = seed(&[searched.seed, high, low]);
        let told = host.find(&loot.tables, &RecordId::new(&search.loot), draw);
        searched.done.insert(id);
        info!("{told}");
        if let Some(toasts) = &mut toasts {
            toasts.push(told);
        }
    }
}
