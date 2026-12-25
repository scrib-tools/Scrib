//! Doors: a usable object whose kind has a hinge (`records/objects.ron`) turns about it. The swing, its body and the hold
//! while someone stands in the way are the engine's (`sf_level_bevy::place`, `sf_interaction_bevy`); the sample hands it the
//! character's capsule to stop for, which pushes a level's props too.

use bevy::prelude::*;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, PhysicsHeld};
use sf_physics::CharacterShape;
use sf_physics_bevy::{CharacterCapsule, PhysicsSystems};

pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, capsule.after(ActionSystems::Move).before(PhysicsSystems::Capsules));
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
