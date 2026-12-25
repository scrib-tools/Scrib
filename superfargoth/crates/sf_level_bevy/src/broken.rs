//! A level object that breaks for good ([`Destroyed`] with `removes`) is no longer seen and no longer in the way. Its interaction def
//! left the index with the break; its pieces are the debris shell's.

use bevy_app::{App, FixedUpdate};
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use sf_interaction_bevy::{DebrisSystems, Destroyed};

use crate::place::{LevelPart, remove_body};
use crate::points::LevelPoints;

pub fn add(app: &mut App) {
    app.add_message::<Destroyed>().add_systems(FixedUpdate, take_out.after(DebrisSystems::Spawn).run_if(on_message::<Destroyed>));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn take_out(mut commands: Commands, mut breaks: MessageReader<Destroyed>, points: Option<Res<LevelPoints>>, mut parts: Query<(Entity, &mut LevelPart)>) {
    let Some(points) = points else { return };
    for Destroyed(b) in breaks.read().filter(|b| b.0.removes) {
        let Some(point) = points.points.iter().find(|p| p.placement == b.placement) else { continue };
        let Some((entity, mut part)) = parts.iter_mut().find(|(_, part)| part.index == point.index) else { continue };
        commands.entity(entity).insert(Visibility::Hidden);
        if let Some(body) = part.body.take() {
            let ws = part.worldspace.clone();
            commands.queue(move |world: &mut World| remove_body(world, &ws, body));
        }
    }
}
