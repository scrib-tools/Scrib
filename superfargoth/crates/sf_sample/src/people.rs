//! People: a `placed` line of the level names a person (`records/people.ron`), who stands there. What they say is `talk.rs`.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::{IndexChange, InteractionData};
use sf_ids::ActorKey;
use sf_level::{Material, Shape};
use sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_physics_bevy::Physics;
use sf_records::{RecordDb, RecordId};
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;

use crate::usable::{Usable, Usables};
use crate::{ActiveLevel, items, word};

/// The record kind of a person.
pub const PERSON_KIND: &str = "sample.person";

/// A person (`sample.person`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    /// Their name: a key of `l10n/`, or the words themselves.
    pub name: String,
    /// The `sf.interact.def` whose verbs they offer.
    pub interact: String,
    /// Meters.
    pub height: f32,
    pub radius: f32,
    #[serde(default)]
    pub material: Material,
}

/// Everyone the records define.
#[derive(Resource, Clone, Default)]
pub struct People(pub BTreeMap<RecordId, Person>);

pub(crate) fn people(records: &RecordDb) -> People {
    People(records.iter::<Person>().map(|(id, p)| (id.clone(), p.clone())).collect())
}

/// A person who stands in the level.
#[derive(Component)]
pub struct Standing {
    pub id: RecordId,
    pub placement: PlacementId,
    pub person: Person,
}

/// Level yaw 0 faces -z; a figure's face is at +z.
fn facing(level: Quat) -> Quat {
    level * Quat::from_rotation_y(std::f32::consts::PI)
}

/// Everyone faces the way the level has them, whoever they turned to.
pub(crate) fn turn_back(level: Res<ActiveLevel>, mut people: Query<(&Standing, &mut Transform)>) {
    for (_, placement, at) in items::placed(&level.0) {
        for (_, mut body) in people.iter_mut().filter(|(p, _)| p.placement == placement) {
            body.rotation = facing(at.rotation);
        }
    }
}

#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn stand(
    mut commands: Commands,
    level: Res<ActiveLevel>,
    people: Res<People>,
    active: Res<ActiveWorldspace>,
    mut data: ResMut<InteractionData>,
    mut physics: ResMut<Physics>,
    mut usables: ResMut<Usables>,
    mut index: MessageWriter<IndexChange>,
) {
    let Some(ws) = &active.0 else { return };
    for (id, placement, at) in items::placed(&level.0) {
        let Some(person) = people.0.get(&id).cloned() else { continue };
        let (radius, height) = (person.radius, person.height);
        let frame = Frame { translation: WorldPos::ORIGIN.delta_f32(at.pos), rotation: facing(at.rotation) };
        let place = Transform::from_translation(frame.translation).with_rotation(frame.rotation);
        let middle = WorldTransform { pos: at.pos.offset(Vec3::Y * (0.5 * height)), ..at };
        let shape = ShapeRef::Capsule { r: radius, half: (0.5 * height - radius).max(0.0) };
        let mut usable = Usable::new(None, placement, frame, &Shape::Cylinder { radius, height });
        usable.body = Some(physics.insert(ws, &BodyDesc::fixed(middle, shape, Layer::STATIC)));
        usable.name = Some(person.name.clone());
        usables.0.push(usable);
        let interact = person.interact.clone();
        let wits = word::wits(ActorKey(placement.0), (radius, height), at.pos, frame.rotation);
        let owner = commands.spawn((Name::new(id.to_string()), wits, Standing { id, placement, person }, place, Visibility::default())).id();
        items::offer(&mut data, &mut index, (PERSON_KIND, &interact), placement, frame, owner);
    }
}
