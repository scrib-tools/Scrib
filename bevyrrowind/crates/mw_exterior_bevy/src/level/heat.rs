//! A level's `heat` (superfargoth test-levels.md "Part 2"; heat-haze.md): a [`HeatSource`] at each place it names, under the
//! level's worldspace. What a source looks like is its record's (`records/heat.ron`), so a saved record shows at once; the level
//! file itself is read when the level opens. Drawn while `heat.enabled` is on.

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use sf_app_bevy::WorldAlive;
use sf_coords::WorldPos;
use sf_heat_bevy::HeatSource;
use sf_level::{HeatPlace, Level};
use sf_records::RecordId;
use sf_world::WorldspaceId;
use sf_world_bevy::{WorldspaceRegistry, to_grid};

/// The level's hot places, and where they are.
#[derive(Resource)]
struct HotPlaces(Vec<HeatPlace>, WorldspaceId);

/// Adds the hot places to a run of `level`; nothing for a level without `heat`.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    if !level.heat.is_empty() {
        app.insert_resource(HotPlaces(level.heat.clone(), worldspace.clone())).add_systems(OnEnter(WorldAlive), spawn.after(crate::exterior::WorldSetup));
    }
}

fn spawn(mut commands: Commands, mut registry: ResMut<WorldspaceRegistry>, places: Res<HotPlaces>) {
    let HotPlaces(places, worldspace) = &*places;
    let entry = registry.ensure(&mut commands, worldspace);
    for place in places {
        let (cell, at) = to_grid(WorldPos::from_f64(place.at.as_dvec3()));
        commands.spawn((
            Name::new(format!("heat {}", place.source)),
            HeatSource { size: place.size, area: place.area, ..HeatSource::new(RecordId::new(&place.source)) },
            cell,
            at.with_rotation(Quat::from_rotation_y(place.yaw.to_radians())),
            RenderLayers::layer(entry.layer),
            ChildOf(entry.root),
        ));
    }
    info!("level: {} hot places", places.len());
}

#[cfg(test)]
#[path = "heat_tests.rs"]
mod tests;
