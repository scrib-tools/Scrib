//! What the window shows: the level's meshes, a grey character, the engine's sky and sun.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use sf_camera_bevy::PlayerCamera;
use sf_interaction_bevy::Lights;
use sf_sky_bevy::{GameClock, SkyCamera, SkyPlugin, sf_sky::{RenderPath, SkySettings}};

use sf_ui_bevy::SfUiPlugin;
use sf_world::PlacementId;

use crate::usable::Usables;
use crate::{ActiveLevel, Feel, Player, Prompt};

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
        app.add_plugins((SfUiPlugin, SkyPlugin { settings, clock, render_path: RenderPath::Raster }))
            .add_systems(PostStartup, (draw_level, sky_camera, prompt_line))
            .add_systems(Update, (draw_lights.run_if(resource_changed::<Lights>.or_else(resource_changed::<Feel>)), show_prompt.run_if(resource_changed::<Prompt>)))
            .add_systems(Update, (draw_player.run_if(resource_changed::<Feel>), hold_cursor));
    }
}

fn grey(materials: &mut Assets<StandardMaterial>, [r, g, b]: [f32; 3]) -> MeshMaterial3d<StandardMaterial> {
    MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::srgb(r, g, b), perceptual_roughness: 0.9, ..default() }))
}

/// A drawn object the player can use.
#[derive(Component)]
struct Drawn(PlacementId);

fn draw_level(mut commands: Commands, level: Res<ActiveLevel>, usables: Res<Usables>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (i, object) in level.0.objects.iter().enumerate() {
        let data = object.mesh();
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs)
            .with_inserted_indices(Indices::U32(data.indices));
        let mut drawn = commands.spawn((
            Name::new(object.name.clone().unwrap_or_else(|| format!("object {i}"))),
            Mesh3d(meshes.add(mesh)),
            grey(&mut materials, object.material.srgb()),
            Transform::from_translation(object.at).with_rotation(object.rotation()),
        ));
        if let Some(u) = usables.0.iter().find(|u| u.object == i) {
            drawn.insert(Drawn(u.placement));
        }
    }
}

/// A light that is on glows in its object's colour and lights what is round it.
fn draw_lights(
    mut commands: Commands,
    lights: Res<Lights>,
    feel: Res<Feel>,
    drawn: Query<(Entity, &Drawn, &MeshMaterial3d<StandardMaterial>, &Transform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, Drawn(placement), material, at) in &drawn {
        let Some(light) = lights.get(*placement) else { continue };
        let Some(mut look) = materials.get_mut(&material.0) else { continue };
        // Unlit: full colour whatever the hour's exposure.
        look.unlit = light.state.lit;
        let color = look.base_color;
        commands.entity(entity).despawn_children();
        if light.state.lit {
            let intensity = feel.lamp_lumens * light.light.intensity;
            let place = Transform::from_translation(at.rotation.inverse() * (light.at - at.translation));
            commands.entity(entity).with_child((PointLight { color, intensity, range: light.light.radius_m, ..default() }, place));
        }
    }
}

#[derive(Component)]
struct PromptLine;

/// Where the prompt stands: low in the middle, in the engine's default font.
fn prompt_line(mut commands: Commands) {
    let row = Node { position_type: PositionType::Absolute, width: percent(100), bottom: percent(20), justify_content: JustifyContent::Center, ..default() };
    commands.spawn((row, children![(PromptLine, Text::default(), TextShadow::default())]));
}

fn show_prompt(prompt: Res<Prompt>, mut lines: Query<&mut Text, With<PromptLine>>) {
    for mut line in &mut lines {
        line.0 = prompt.0.clone().unwrap_or_default();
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
