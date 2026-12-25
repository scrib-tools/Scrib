//! A generated world instead of a level (`scrib-worldgen world`): its folder is opened by the engine (`sf_world_host_bevy`), its
//! ground streams round the character, and the origin floats with the camera. Bare ground so far: no rocks, no plants, no water.
//!
//! The terrain is the drawn one, so a world needs Bevy's render plugins, though no graphics card.

use std::path::Path;
use std::sync::Arc;

use bevy::app::RunFixedMainLoopSystems;
use bevy::prelude::*;
use bevy::render::view::OriginRebase;
use sf_action_bevy::{ActionBody, ActionSystems, AwaitingGround};
use sf_camera_bevy::PlayerCamera;
use sf_controller::{GroundProbe, ProbeQuery};
use sf_coords::WorldPos;
use sf_level::Level;
use sf_physics_bevy::Physics;
use sf_terrain_bevy::{TerrainCamera, TerrainPlugin, TerrainSettings, TerrainWorld};
use sf_world::{MemoryIndex, WorldspaceId};
use sf_world_bevy::big_space::prelude::{BigSpaceSystems, CellCoord, FloatingOrigin};
use sf_world_bevy::{ActiveWorldspace, StreamingAnchor, StreamingConfig, WorldIndexSource, WorldStreamingPlugin, WorldspaceRegistry, to_grid};
use sf_world_host_bevy::{FILE, WorldFolder, add_origin, start_view};

use crate::{Look, Player};

/// How far above the feet the ground is looked for, and how far below, m: the ground's collider is a little off its drawn height.
const ABOVE_M: f32 = 2.0; // tunables: const (the reach of a check, not of a move)
const BELOW_M: f32 = 4.0; // tunables: const (as above)

/// Whether `path` is a world's folder.
pub(crate) fn is(path: &Path) -> bool {
    path.join(FILE).is_file()
}

/// Opens the world in `dir`, as a level that is empty but for the place one starts at, looking to the summit.
pub(crate) fn open(dir: &Path) -> Result<(Level, WorldFolder), String> {
    let whole = dir.canonicalize().map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = whole.file_name().map_or_else(|| "world".to_owned(), |n| n.to_string_lossy().into_owned());
    let folder = WorldFolder::open(dir, WorldspaceId::new(&name))?;
    let (eye, summit) = start_view(&folder.tiles, [folder.start.x, -folder.start.z]);
    let ([x, y, z], way) = (folder.start.to_array(), summit - eye);
    // The level's yaw: degrees, 0 faces -z, and it turns to the left.
    let yaw = (-way.x).atan2(-way.z).to_degrees();
    let level = format!(
        "(name: {name:?}, cameras: [(name: \"start\", eye: ({}, {}, {}), target: ({}, {}, {}))], spawns: [(name: \"start\", at: ({x}, {y}, {z}), yaw: {yaw})])",
        eye.x, eye.y, eye.z, summit.x, summit.y, summit.z
    );
    // Not `Level::parse`: it refuses a file without objects, and here the ground is the world's.
    Ok((ron::from_str(&level).map_err(|e| format!("{}: {e}", dir.display()))?, folder))
}

/// The world's ground, streamed, and the floating origin.
pub(crate) fn add(app: &mut App, folder: &WorldFolder) {
    info!("world: {}", folder.label);
    let mut index = MemoryIndex::new();
    index.insert(&folder.ground());
    app.insert_resource(WorldIndexSource(Arc::new(index)))
        .add_plugins((WorldStreamingPlugin { config: StreamingConfig::default() }, TerrainPlugin { settings: TerrainSettings::default() }))
        .insert_resource(TerrainWorld::new(folder.tiles.clone()))
        .add_systems(RunFixedMainLoop, sf_player_bevy::regrid::<Player>.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop).after(ActionSystems::Interpolate))
        .add_systems(Startup, adopt.after(crate::player::enter))
        // Whoever comes later, too: a fresh body after a death or a load, something put down.
        .add_systems(PostUpdate, adopt.before(BigSpaceSystems::RecenterLargeTransforms))
        .add_systems(Update, let_go);
    add_origin(app);
    folder.add_filter(app);
}

/// What stands free, its place counted from the world's zero.
type Free<T> = (With<T>, Without<ChildOf>);

#[allow(clippy::type_complexity)] // system parameters
/// What stands free goes under the world's root, where the origin floats; the character waits there for its ground.
fn adopt(
    mut commands: Commands,
    mut registry: ResMut<WorldspaceRegistry>,
    active: Res<ActiveWorldspace>,
    mut players: Query<(Entity, &mut ActionBody, &mut Transform), Free<Player>>,
    cameras: Query<(Entity, &Transform), (Free<PlayerCamera>, Without<Player>)>,
    things: Query<(Entity, &Transform), (Free<Look>, Without<Player>, Without<PlayerCamera>)>,
) {
    if players.is_empty() && cameras.is_empty() && things.is_empty() {
        return;
    }
    let Some(ws) = &active.0 else { return };
    let root = registry.ensure(&mut commands, ws).root;
    let moved = |t: &Transform, from: WorldPos| {
        let (cell, at) = to_grid(from.offset(t.translation));
        (cell, Transform { translation: at.translation, ..*t })
    };
    for (entity, mut body, mut transform) in &mut players {
        let at = body.frame_origin.offset(transform.translation);
        let (cell, place) = moved(&transform, body.frame_origin);
        *transform = place;
        body.frame_origin = WorldPos::new(at.cell, Vec3::ZERO);
        commands.entity(entity).insert((cell, StreamingAnchor::gameplay(), AwaitingGround, ChildOf(root)));
    }
    for (entity, transform) in &cameras {
        let place: (CellCoord, Transform) = moved(transform, WorldPos::ORIGIN);
        commands.entity(entity).insert((place, FloatingOrigin, TerrainCamera, StreamingAnchor::visual(), OriginRebase::default(), ChildOf(root)));
    }
    for (entity, transform) in &things {
        commands.entity(entity).insert((moved(transform, WorldPos::ORIGIN), ChildOf(root)));
    }
}

#[allow(clippy::type_complexity)] // system parameters
/// The character moves once there is ground under it.
fn let_go(mut commands: Commands, physics: Res<Physics>, waiting: Query<(Entity, &ActionBody), (With<Player>, With<AwaitingGround>)>) {
    for (entity, body) in &waiting {
        let from = body.loco.position.offset(Vec3::Y * ABOVE_M);
        if physics.probe_one(ProbeQuery::down(from, ABOVE_M + BELOW_M)).is_some() {
            commands.entity(entity).remove::<AwaitingGround>();
        }
    }
}
