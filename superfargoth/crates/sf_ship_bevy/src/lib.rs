//! Ships on the host's water (`docs/specs/ships.md`): [`launch`] gives a hull its body and what carries it
//! (`sf_buoyancy_bevy`); after each physics step its dry rooms are put where the hull is now. Without a ship nothing runs.
//!
//! The hull is on [`Layer::VESSEL`]: one stands on it as on the ground, and puts no force on it.
//! The host adds `BuoyancyPlugin<Water>` and orders its water step before the physics.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use sf_buoyancy_bevy::{FloatBody, Floater};
use sf_coords::WorldTransform;
use sf_physics::cook::{FitSettings, fit_authored};
use sf_physics::{BodyDesc, BodyId, BodyKind, Layer, Pontoon, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsBody, PhysicsSystems};
use sf_ship::ShipDef;
use sf_water::{DryVolumes, Placement, RecordId, Volume, VolumeShape};
use sf_water_host_bevy::Water;
use sf_world::WorldspaceId;

#[cfg(test)]
mod tests;

/// A ship afloat; its body and pose are its [`PhysicsBody`]'s.
#[derive(Component, Clone, Debug)]
pub struct Ship {
    pub def: Arc<ShipDef>,
}

pub struct ShipPlugin;

impl Plugin for ShipPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, rooms.after(PhysicsSystems::Step).run_if(any_with_component::<Ship>.or_else(any_match_removed)));
    }
}

fn any_match_removed(mut gone: RemovedComponents<Ship>) -> bool {
    gone.read().count() > 0
}

/// Puts a ship's body into `ws` at `pose` (its keel's middle) and returns what its entity needs; the host spawns and draws it.
///
/// # Errors
/// The def is not sound, or its parts make no body.
pub fn launch(physics: &mut Physics, ws: &WorldspaceId, def: &ShipDef, pose: WorldTransform) -> Result<(Ship, Floater, PhysicsBody), String> {
    if let Some(problem) = def.problem() {
        return Err(problem.to_owned());
    }
    let hulls: Vec<_> = def.parts.iter().map(sf_ship::Part::corners).collect();
    let shape = fit_authored(&hulls, &FitSettings::default()).map_err(|e| e.to_string())?;
    let desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, pose, ShapeRef::Body(Arc::new(shape)), Layer::VESSEL);
    let id: BodyId = physics.insert(ws, &BodyDesc { mass: Some(def.mass_kg), ..desc });
    let pontoons = def.cells().iter().map(|c| Pontoon { center: c.center, radius: c.radius, volume: c.volume }).collect();
    let mut body = FloatBody::new(id, pontoons, Some(def.density()));
    body.hull = true;
    let floater = Floater { worldspace: ws.clone(), bodies: vec![body] };
    Ok((Ship { def: Arc::new(def.clone()) }, floater, PhysicsBody { worldspace: ws.clone(), id }))
}

/// The dry rooms of every ship of the active worldspace, where the step has just moved them.
fn rooms(ships: Query<(Entity, &Ship, &PhysicsBody)>, physics: Res<Physics>, water: Option<ResMut<Water>>) {
    let (Some(mut water), Some(ws)) = (water, physics.worlds.active()) else { return };
    let Some(world) = physics.worlds.active_world() else { return };
    let mut dry = DryVolumes::default();
    for (entity, ship, body) in ships.iter().filter(|(_, _, b)| b.worldspace == *ws) {
        let Some(pose) = world.pose(body.id) else { continue };
        for (i, room) in ship.def.dry.iter().enumerate() {
            let place = Placement { rotation: pose.rotation, ..Placement::at(pose.pos.offset(pose.rotation * room.center()).to_f64()) };
            dry.put(RecordId::new(&format!("ship/{entity}/{i}")), Volume::new(Arc::new(VolumeShape::cuboid(0.5 * room.size)), place));
        }
    }
    if let Some(water) = water.world.get_mut(ws) {
        water.set_moving_dry(Some(Arc::new(dry)));
    }
}
