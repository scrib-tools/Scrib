//! A level's ships (`sf_ship_bevy`): launched when the level is built, drawn as the boxes they are made of.

use bevy::prelude::*;
use sf_buoyancy_bevy::{BuoyancyPlugin, BuoyancySystems};
use sf_coords::{WorldPos, WorldTransform};
use sf_level::Level;
use sf_physics_bevy::Physics;
use sf_ship_bevy::{ShipPlugin, launch};
use sf_water_host_bevy::{Water, WaterHostSystems};
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry, to_grid};

use crate::ActiveLevel;

/// Wood, for want of a picture.
const PLANKS: Color = Color::srgb(0.42, 0.29, 0.17); // tunables: const (a grey-box colour)

/// Needs the level's water ([`crate::pool::add`]).
pub(crate) fn add(app: &mut App, level: &Level) {
    if level.ships.is_empty() || !app.world().contains_resource::<Water>() {
        return;
    }
    app.add_plugins((BuoyancyPlugin::<Water>::default(), ShipPlugin))
        .configure_sets(FixedUpdate, WaterHostSystems::Step.before(BuoyancySystems::Apply))
        .add_systems(Startup, put.after(crate::build).before(crate::player::enter));
}

fn put(
    mut commands: Commands,
    level: Res<ActiveLevel>,
    active: Res<ActiveWorldspace>,
    mut registry: ResMut<WorldspaceRegistry>,
    mut physics: ResMut<Physics>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    let Some(ws) = &active.0 else { return };
    let entry = registry.ensure(&mut commands, ws);
    let planks = materials.as_mut().map(|m| m.add(StandardMaterial { base_color: PLANKS, perceptual_roughness: 0.9, ..default() }));
    for ship in &level.0.ships {
        let pose = WorldTransform { pos: WorldPos::from_f64(ship.at.as_dvec3()), rotation: Quat::from_rotation_y(ship.yaw.to_radians()), scale: Vec3::ONE };
        let afloat = match launch(&mut physics, ws, &ship.ship, pose) {
            Ok(afloat) => afloat,
            Err(e) => {
                warn!("ship {:?} is left out: {e}", ship.name);
                continue;
            }
        };
        let (cell, at) = to_grid(pose.pos);
        let place = Transform { rotation: pose.rotation, ..at };
        let mut hull = commands.spawn((Name::new(ship.name.clone()), afloat, cell, place, Visibility::Visible, ChildOf(entry.root)));
        if let (Some(meshes), Some(planks)) = (meshes.as_mut(), &planks) {
            hull.with_children(|hull| {
                for part in &ship.ship.parts {
                    let mesh = Mesh3d(meshes.add(Cuboid::from_size(part.size)));
                    hull.spawn((mesh, MeshMaterial3d(planks.clone()), Transform::from_translation(part.center())));
                }
            });
        }
    }
}
