//! Gives every dressed character the shape of its prints (superfargoth `foot-shapes.md`): the shapes (`sf.surface.print`) go to the
//! prints' pictures, the rules (`mw.foot.print`, [`mw_actors::foot_prints`]) put a [`FootShape`] on the animator that
//! [`crate::trails::foot_stamps`] reads. Again when it changes boots or body, and when a dev build's records are saved.

use std::sync::Arc;

use bevy::log::warn;
use bevy::prelude::*;
use mw_actors::equip::EquipRules;
use mw_actors::foot_prints::rule_of;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_character_bevy::{Character, CharacterBody};
use sf_records::{RecordDb, RecordId};
use sf_surface_bevy::sf_surface::print::PrintShape;
use sf_surface_bevy::{FootShape, PrintShapes};

#[derive(Resource)]
struct Rules {
    db: Arc<RecordDb>,
    equip: EquipRules,
}

/// Adds the shapes and rules of `db`, and their live reload.
pub(crate) fn add(app: &mut App, db: &Arc<RecordDb>) {
    load(app.world_mut(), db);
    app.add_systems(Update, (reload.run_if(resource_exists_and_changed::<LiveRecords>), wear).chain());
}

fn load(world: &mut World, db: &Arc<RecordDb>) {
    let empty = world.get_resource_or_init::<PrintShapes>().set(db.iter::<PrintShape>().map(|(id, shape)| (id.clone(), shape)));
    for id in empty {
        warn!("print shape {}: no size or no parts, its feet leave the plain oval", id.as_str());
    }
    world.insert_resource(Rules { db: db.clone(), equip: EquipRules::from_db(db) });
}

fn reload(world: &mut World) {
    let db = world.resource::<LiveRecords>().0.clone();
    load(world, &db);
}

#[allow(clippy::needless_pass_by_value)]
fn wear(mut commands: Commands, rules: Res<Rules>, characters: Query<(Ref<Character>, Ref<CharacterBody>)>, had: Query<&FootShape>) {
    for (character, body) in &characters {
        if !(rules.is_changed() || character.is_changed() || body.is_changed()) {
            continue;
        }
        let rule = match &*character {
            Character::Record { kind, id, state } => rule_of(&rules.db, &rules.equip, kind, id, state),
            Character::Recipe(_) => None,
        };
        let shape = rule.filter(|r| !r.shape.is_empty()).map(|r| FootShape { shape: RecordId::new(&r.shape), size: r.size });
        if had.get(body.body).ok() == shape.as_ref() {
            continue;
        }
        match shape {
            Some(shape) => commands.entity(body.body).try_insert(shape),
            None => commands.entity(body.body).try_remove::<FootShape>(),
        };
    }
}

#[cfg(test)]
#[path = "foot_shapes_tests.rs"]
mod tests;
