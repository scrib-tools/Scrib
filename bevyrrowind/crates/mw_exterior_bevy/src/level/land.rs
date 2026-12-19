//! A level's land (`land:` in the level file, `sf_level::Land`): the drawn ground and its rocks, their colliders, and the
//! water that runs over them until it rests (`mw_environment_bevy::water_network`, RF-6). Any level with a `land` gets it.

use std::sync::Arc;

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use mw_environment_bevy::water_network::{self, NetworkLine, Waters};
use sf_app_bevy::WorldAlive;
use sf_bake::Store;
use sf_controller::{CollisionMesh, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_level::{Level, MeshData};
use sf_physics::{BodyDesc, Layer, MeshShape, ShapeRef};
use sf_physics_bevy::Physics;
use sf_water::network::{Area, Inflow, Outlet};
use sf_world::WorldspaceId;
use sf_world_bevy::{WorldspaceRegistry, to_grid};

#[derive(Resource)]
struct Ground(Arc<Level>, WorldspaceId);

/// The line at the bottom: the water still running, or what the colours mean.
#[derive(Component)]
pub struct WaterLine;

/// Adds the level's land and starts its water, kept in `store`'s folder once it rests; nothing without a `land`.
pub fn add(app: &mut App, level: &Arc<Level>, worldspace: &WorldspaceId, store: &Store) {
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

/// The land's pieces: the ground, then each rock, in world metres.
pub fn pieces(land: &sf_level::Land) -> impl Iterator<Item = (String, sf_level::Material, MeshData)> + '_ {
    std::iter::once(("land".to_owned(), land.material, land.mesh())).chain(land.rocks.iter().enumerate().map(|(i, r)| (format!("rock {i}"), land.rock_material, land.rock_mesh(r))))
}

#[allow(clippy::too_many_arguments)] // system parameters
fn spawn(
    mut commands: Commands,
    ground: Res<Ground>,
    mut registry: ResMut<WorldspaceRegistry>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut physics: Option<ResMut<Physics>>,
) {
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
    let entry = registry.ensure(&mut commands, ws);
    let grid = images.add(super::grid_image());
    let mut paint = |m: sf_level::Material| {
        let [r, g, b] = m.srgb();
        materials.add(StandardMaterial { base_color: Color::srgb(r, g, b), base_color_texture: Some(grid.clone()), perceptual_roughness: 0.85, ..StandardMaterial::default() })
    };
    let (earth, stone) = (paint(land.material), paint(land.rock_material));
    let (cell, transform) = to_grid(WorldPos::from_f64(bevy::math::DVec3::ZERO));
    for (i, (name, _, data)) in pieces(land).enumerate() {
        if let Some(physics) = physics.as_deref_mut() {
            let mesh = CollisionMesh { positions: data.positions.clone(), triangles: data.triangles(), surfaces: vec![SurfaceId::DEFAULT; data.indices.len() / 3] };
            if let Some(shape) = MeshShape::new(&mesh) {
                physics.insert(ws, &BodyDesc::fixed(WorldTransform { pos: WorldPos::ORIGIN, rotation: Quat::IDENTITY, scale: Vec3::ONE }, ShapeRef::Mesh(shape), Layer::STATIC));
            }
        }
        commands.spawn((
            Name::new(name),
            super::LevelObject,
            Mesh3d(meshes.add(super::render_mesh(&data))),
            MeshMaterial3d(if i == 0 { earth.clone() } else { stone.clone() }),
            cell,
            transform,
            RenderLayers::layer(entry.layer),
            ChildOf(entry.root),
            sf_sky_bevy::lamp_cache::LampShadowMobility::Static,
            sf_surface_bevy::NoSurfaceShelter,
        ));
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
