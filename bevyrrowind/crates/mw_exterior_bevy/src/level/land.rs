//! A level's land (`land:` in the level file, `sf_level::Land`): the drawn ground and its rocks, their colliders
//! (`sf_level_bevy::place`), and the water that runs over them until it rests (`mw_environment_bevy::water_network`, RF-6). Any level with a `land` gets it.

use std::sync::Arc;

use bevy::prelude::*;
use mw_environment_bevy::water_network::{self, NetworkLine, Waters};
use sf_app_bevy::WorldAlive;
use sf_bake::Store;
use sf_level::Level;
use sf_level_bevy::place::LevelHost;
use sf_water::network::{Area, Inflow, Outlet};
use sf_world::WorldspaceId;

#[derive(Resource)]
struct Ground(Arc<Level>, WorldspaceId);

/// The line at the bottom: the water still running, or what the colours mean.
#[derive(Component)]
pub struct WaterLine;

/// Adds the level's land and starts its water, kept in `store`'s folder once it rests; nothing without a `land`.
pub fn add(app: &mut App, level: &Arc<Level>, worldspace: &WorldspaceId, store: &Store) {
    // What lies on the ground, and who has walked through it (a level of plain objects has them too).
    super::cover::add(app, level);
    super::prints::add(app, level);
    if level.land.is_none() {
        return;
    }
    app.insert_resource(Ground(level.clone(), worldspace.clone())).add_systems(OnEnter(WorldAlive), spawn.after(crate::exterior::WorldSetup));
    if let Some(waters) = waters(level, worldspace, store) {
        water_network::add(app, waters);
        app.add_systems(Startup, spawn_line).add_systems(Update, line);
    }
}

/// The level's waters for the solve; `None`: dry.
pub fn waters(level: &Arc<Level>, worldspace: &WorldspaceId, store: &Store) -> Option<Waters> {
    let water = level.land.as_ref()?.water.as_ref()?;
    let ground = level.clone();
    Some(Waters {
        id: sf_records::RecordId::new(&level.name),
        pools: Vec::new(),
        worldspace: worldspace.clone(),
        ground: Arc::new(move |p| ground.land.as_ref()?.ground(p)),
        // The level's rocks are in its ground.
        solids: None,
        inflows: water.springs.iter().map(|s| Inflow { area: Area::Disc { centre: s.at, radius: s.radius }, discharge: s.discharge }).collect(),
        outlets: water.drains.iter().map(|d| Outlet { area: Area::Disc { centre: d.at, radius: d.radius }, level: d.level }).collect(),
        cell_m: water.cell,
        folder: Some(water_network::folder(&store.root().join("water"), &level.name)),
    })
}

/// The greybox ground and rocks (`sf_level_bevy::place`), marked as what they are to this game's lamps and rain.
fn spawn(mut host: LevelHost, ground: Res<Ground>) {
    let Ground(level, ws) = &*ground;
    let Some(land) = &level.land else { return };
    // Terrain levels draw no greybox ground or rock meshes and add no trimesh colliders: the terrain plugin streams
    // the land's tiles (camera `TerrainCamera`) and the physics terrain chunks cover them (`sf_physics_bevy`).
    if level.land_draw == sf_level::LandDraw::Terrain {
        info!(
            "level {}: land {} x {} m on terrain (layers {:?}/{:?})",
            level.name, land.size.x, land.size.y, land.ground_layer, land.rock_layer
        );
        return;
    }
    for piece in host.place_land(level, ws) {
        host.commands.entity(piece).insert((sf_sky_bevy::lamp_cache::LampShadowMobility::Static, sf_surface_bevy::NoSurfaceShelter));
    }
    info!("level {}: land {} x {} m, {} shapes, {} rocks", level.name, land.size.x, land.size.y, land.shapes.len(), land.rocks.len());
}

/// Runs the land's `OnEnter(WorldAlive)` spawn once on `world`, for tests that do not run the state machine.
#[cfg(test)]
pub(crate) fn run_spawn_once(world: &mut World) {
    use bevy::ecs::system::RunSystemOnce;
    world.run_system_once(spawn).expect("land spawn runs");
}

fn spawn_line(mut commands: Commands) {
    commands.spawn((
        WaterLine,
        Text::default(),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb(0.95, 0.95, 0.85)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node { position_type: PositionType::Absolute, bottom: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..Node::default() },
    ));
}

fn line(told: Res<NetworkLine>, mut text: Query<(&mut Text, &mut Visibility), With<WaterLine>>) {
    if !told.is_changed() {
        return;
    }
    for (mut t, mut shown) in &mut text {
        t.0.clone_from(&told.0);
        shown.set_if_neq(if told.0.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
    }
}
