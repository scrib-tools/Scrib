//! A level's `body_parts` (superfargoth test-levels.md "Part 2"; skin-eyes-hair.md): a smooth made-up piece at each place it names, with a look of
//! `framework/human/looks.ron`, which shows while `character.looks.enabled` is on. Kit action `lamps-turn`: the level's lamps go round or stand.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sf_app_bevy::WorldAlive;
use sf_coords::WorldPos;
use sf_level::{BodyPartPlace, Level, MeshData};
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_skin_bevy::{BodyPart, BodyStyles};
use sf_world::WorldspaceId;
use sf_world_bevy::{WorldspaceRegistry, to_grid};

use super::LampTurn;

/// The level's pieces, and where they are.
#[derive(Resource)]
struct Pieces(Vec<BodyPartPlace>, WorldspaceId);

/// Adds the pieces to a run of `level`; nothing for a level without `body_parts`.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    if level.body_parts.is_empty() {
        return;
    }
    app.insert_resource(Pieces(level.body_parts.clone(), worldspace.clone())).add_systems(OnEnter(WorldAlive), spawn.after(crate::exterior::WorldSetup));
    app.kit_options("looks-styles", |w| w.get_resource::<BodyStyles>().map(|s| s.0.0.keys().cloned().collect()).unwrap_or_default());
    app.init_resource::<LampTurn>()
        .kit_action("lamps-turn", |world, value| {
            let mut turn = world.resource_mut::<LampTurn>();
            turn.stopped = if let Some(KitValue::Bool(on)) = value { !on } else { !turn.stopped };
            String::new()
        })
        .kit_value("lamps-turn", |world| Some(KitValue::Bool(!world.get_resource::<LampTurn>()?.stopped)));
}

fn spawn(
    mut commands: Commands,
    mut registry: ResMut<WorldspaceRegistry>,
    pieces: Res<Pieces>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Pieces(pieces, worldspace) = &*pieces;
    let entry = registry.ensure(&mut commands, worldspace);
    for piece in pieces {
        let (cell, at) = to_grid(WorldPos::from_f64(piece.at.as_dvec3()));
        let color = Color::srgb(piece.color.x, piece.color.y, piece.color.z);
        commands.spawn((
            Name::new(format!("body part {}", piece.look)),
            BodyPart(piece.look.clone()),
            Mesh3d(meshes.add(mesh(piece.form.mesh()))),
            MeshMaterial3d(materials.add(StandardMaterial { base_color: color, ..default() })),
            cell,
            at.with_rotation(Quat::from_rotation_y(piece.yaw.to_radians())),
            RenderLayers::layer(entry.layer),
            ChildOf(entry.root),
        ));
    }
    info!("level: {} body parts", pieces.len());
}

fn mesh(data: MeshData) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs)
        .with_inserted_indices(Indices::U32(data.indices))
}

#[cfg(test)]
#[path = "body_parts_tests.rs"]
mod tests;
