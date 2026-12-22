//! What the window shows: the level's meshes, a grey character, the engine's sky and sun.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use sf_camera_bevy::PlayerCamera;
use sf_sky_bevy::{GameClock, SkyCamera, SkyPlugin, sf_sky::{RenderPath, SkySettings}};

use crate::{ActiveLevel, Feel, Player};

/// The hour of a level that names none.
const DEFAULT_HOUR: f64 = 12.0; // tunables: const (a level's own `hour` replaces it)
const SUMMER_DAY: f64 = 172.0; // tunables: const (the sky's date; a level format field if one is ever needed)

/// Draws the sample. Needs `DefaultPlugins` and [`crate::SamplePlugin`], added before it.
pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        let settings = SkySettings::default();
        let hour = app.world().resource::<ActiveLevel>().0.hour.unwrap_or(DEFAULT_HOUR);
        let mut clock = GameClock::at(SUMMER_DAY, hour, settings.calendar.day_ms());
        clock.paused = true;
        app.add_plugins(SkyPlugin { settings, clock, render_path: RenderPath::Raster })
            .add_systems(PostStartup, (draw_level, sky_camera))
            .add_systems(Update, (draw_player.run_if(resource_changed::<Feel>), hold_cursor));
    }
}

fn grey(materials: &mut Assets<StandardMaterial>, [r, g, b]: [f32; 3]) -> MeshMaterial3d<StandardMaterial> {
    MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::srgb(r, g, b), perceptual_roughness: 0.9, ..default() }))
}

fn draw_level(mut commands: Commands, level: Res<ActiveLevel>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (i, object) in level.0.objects.iter().enumerate() {
        let data = object.mesh();
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs)
            .with_inserted_indices(Indices::U32(data.indices));
        commands.spawn((
            Name::new(object.name.clone().unwrap_or_else(|| format!("object {i}"))),
            Mesh3d(meshes.add(mesh)),
            grey(&mut materials, object.material.srgb()),
            Transform::from_translation(object.at).with_rotation(object.rotation()),
        ));
    }
}

fn sky_camera(mut commands: Commands, cameras: Query<Entity, With<PlayerCamera>>) {
    for camera in &cameras {
        commands.entity(camera).insert((Camera3d::default(), SkyCamera::default()));
    }
}

/// A capsule of the mover's own size, with a small box for a face; rebuilt when a tunable changes.
fn draw_player(mut commands: Commands, feel: Res<Feel>, players: Query<Entity, With<Player>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let (h, r) = (feel.height, feel.radius);
    for player in &players {
        commands.entity(player).despawn_children().with_children(|body| {
            let look = grey(&mut materials, sf_level::Material::White.srgb());
            body.spawn((Mesh3d(meshes.add(Capsule3d::new(r, (h - 2.0 * r).max(0.0)))), look.clone(), Transform::from_xyz(0.0, 0.5 * h, 0.0)));
            // The face points along the mover's forward, +z.
            body.spawn((Mesh3d(meshes.add(Cuboid::from_length(r))), look, Transform::from_xyz(0.0, h - r, r)));
        });
    }
}

/// The mouse turns the camera: the window holds the cursor while it has the focus.
#[allow(clippy::type_complexity)] // system parameters
fn hold_cursor(mut windows: Query<(&Window, &mut CursorOptions), (With<PrimaryWindow>, Changed<Window>)>) {
    for (window, mut cursor) in &mut windows {
        cursor.grab_mode = if window.focused { CursorGrabMode::Locked } else { CursorGrabMode::None };
        cursor.visible = !window.focused;
    }
}
