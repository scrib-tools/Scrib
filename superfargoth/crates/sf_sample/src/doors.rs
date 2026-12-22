//! Doors: a usable object whose kind has a hinge (`records/objects.ron`) turns about it. The swing, the body that
//! follows it and the hold while someone stands in the way are the engine's (`sf_interaction_bevy`); the sample hands
//! it each door's body, and the character's capsule to stop for.

use bevy::prelude::*;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, PhysicsHeld};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::{DoorBodies, DoorBody, DoorSystems, Doors, InteractionSystems};
use sf_physics::CharacterShape;
use sf_physics_bevy::{CharacterCapsule, Physics, PhysicsSystems};
use sf_world_bevy::ActiveWorldspace;

use crate::usable::Usables;

pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, hang.after(InteractionSystems::Apply).before(DoorSystems::Plan))
        .add_systems(FixedUpdate, capsule.after(ActionSystems::Move).before(PhysicsSystems::Capsules));
}

/// A level object the engine has just taken for a door: its fixed body may move from now on.
fn hang(doors: Res<Doors>, usables: Res<Usables>, active: Res<ActiveWorldspace>, mut bodies: ResMut<DoorBodies>, mut physics: ResMut<Physics>) {
    let Some(ws) = &active.0 else { return };
    for (id, door) in doors.iter().filter(|(id, _)| !bodies.contains(*id)).collect::<Vec<_>>() {
        let Some(body) = usables.0.iter().find(|u| u.placement == id).and_then(|u| u.body) else { continue };
        let closed = WorldTransform { pos: WorldPos::from_f64(door.object.translation.as_dvec3()), rotation: door.object.rotation, scale: Vec3::ONE };
        if physics.world_mut(ws).is_some_and(|world| world.set_fixed_kinematic(body, true)) {
            bodies.insert(id, DoorBody::owned(ws.clone(), closed, body));
        }
    }
}

/// Each character as other bodies meet it: where it stands, this tick's motion and what it pushes with.
fn capsule(mut commands: Commands, bodies: Query<(Entity, &ActionBody, &ActionCharacter), Without<PhysicsHeld>>) {
    for (entity, body, character) in &bodies {
        let (before, now) = body.poses();
        commands.entity(entity).insert(CharacterCapsule {
            feet: body.loco.position,
            lead: before.position.delta_f32(now.position),
            shape: CharacterShape { radius: body.params.radius, height: body.params.height },
            intent: character.output.intent.desired_velocity,
        });
    }
}
