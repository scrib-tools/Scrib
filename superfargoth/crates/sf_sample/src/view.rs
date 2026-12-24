//! What the window shows: the level's meshes, a grey character, the engine's sky and sun.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use sf_camera_bevy::PlayerCamera;
use sf_coords::WorldPos;
use sf_diag_bevy::DiagScenario;
use sf_level::{MeshData, Shape};
use sf_interaction_bevy::{DoorPivot, Doors, Lights};
use sf_sky_bevy::{GameClock, SkyCamera, SkyPlugin, sf_sky::{RenderPath, SkySettings}};

use sf_ui::Layer;
use sf_ui_bevy::ScreenStackRes;
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;

use crate::dev::OpenTools;
use crate::usable::Usables;
use crate::people::Standing;
use crate::{ActiveLevel, Blade, Creature, Feel, Figure, HudPlugin, Look, Player};

/// The hour of a level that names none.
const DEFAULT_HOUR: f64 = 12.0; // tunables: const (a level's own `hour` replaces it)
const SUMMER_DAY: f64 = 172.0; // tunables: const (the sky's date; a level format field if one is ever needed)

/// Draws the sample. Needs [`crate::Content::styles`], `DefaultPlugins` and [`crate::SamplePlugin`], added before it.
pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        let settings = SkySettings::default();
        let hour = app.world().resource::<ActiveLevel>().0.hour.unwrap_or(DEFAULT_HOUR);
        let mut clock = GameClock::at(SUMMER_DAY, hour, settings.calendar.day_ms());
        clock.paused = true;
        app.add_plugins((HudPlugin, SkyPlugin { settings, clock, render_path: RenderPath::Raster }))
            .add_systems(PostStartup, (draw_level, sky_camera))
            .add_systems(Update, draw_lights.run_if(resource_changed::<Lights>.or_else(resource_changed::<Feel>)))
            .add_systems(Update, (draw_player.run_if(resource_changed::<Feel>.or_else(any_match_filter::<Added<Figure>>)), hang_doors, draw_items, draw_people, draw_creatures, draw_blades, hold_cursor));
        if app.world().contains_resource::<DiagScenario>() {
            crate::bench::add_view(app);
        }
    }
}

fn grey(materials: &mut Assets<StandardMaterial>, [r, g, b]: [f32; 3]) -> MeshMaterial3d<StandardMaterial> {
    MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::srgb(r, g, b), perceptual_roughness: 0.9, ..default() }))
}

fn mesh(shape: &Shape) -> Mesh {
    let data: MeshData = shape.mesh();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs)
        .with_inserted_indices(Indices::U32(data.indices))
}

/// An item as it lies or is held.
fn draw_items(mut commands: Commands, items: Query<(Entity, &Look), Added<Look>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (entity, look) in &items {
        commands.entity(entity).insert((Mesh3d(meshes.add(mesh(&look.shape))), grey(&mut materials, look.material.srgb())));
    }
}

/// A part of the drawn character.
#[derive(Component)]
struct Skin;

/// A drawn object the player can use.
#[derive(Component)]
struct Drawn(PlacementId);

fn draw_level(mut commands: Commands, level: Res<ActiveLevel>, usables: Res<Usables>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (i, object) in level.0.objects.iter().enumerate() {
        let mut drawn = commands.spawn((
            Name::new(object.name.clone().unwrap_or_else(|| format!("object {i}"))),
            Mesh3d(meshes.add(mesh(&object.shape))),
            grey(&mut materials, object.material.srgb()),
            Transform::from_translation(object.at).with_rotation(object.rotation()),
        ));
        if let Some(u) = usables.0.iter().find(|u| u.object == Some(i)) {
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

/// A drawn object that is a door turns with it.
fn hang_doors(mut commands: Commands, doors: Res<Doors>, active: Res<ActiveWorldspace>, drawn: Query<(Entity, &Drawn), Without<DoorPivot>>) {
    let Some(worldspace) = &active.0 else { return };
    for (entity, &Drawn(id)) in &drawn {
        let Some(door) = doors.get(id) else { continue };
        commands.entity(entity).insert(DoorPivot { worldspace: worldspace.clone(), id, origin: WorldPos::ORIGIN, doorway: door.doorway });
    }
}

fn sky_camera(mut commands: Commands, cameras: Query<Entity, With<PlayerCamera>>) {
    for camera in &cameras {
        commands.entity(camera).insert((Camera3d::default(), SkyCamera::default()));
    }
}

/// A capsule of the mover's own size, with a small box for a face; rebuilt when a tunable changes.
fn draw_player(mut commands: Commands, feel: Res<Feel>, old: Query<(Entity, &ChildOf), With<Skin>>, figures: Query<(Entity, &ChildOf), With<Figure>>, players: Query<(), With<Player>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (body, _) in figures.iter().filter(|(_, of)| players.contains(of.parent())) {
        for (part, _) in old.iter().filter(|(_, of)| of.parent() == body) {
            commands.entity(part).despawn();
        }
        let look = grey(&mut materials, sf_level::Material::White.srgb());
        figure(&mut commands, body, (feel.height, feel.radius), look, &mut meshes);
    }
}

fn draw_people(mut commands: Commands, people: Query<(Entity, &Standing), Added<Standing>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (entity, Standing { person, .. }) in &people {
        let look = grey(&mut materials, person.material.srgb());
        figure(&mut commands, entity, (person.height, person.radius), look, &mut meshes);
    }
}

fn draw_creatures(mut commands: Commands, figures: Query<(Entity, &ChildOf), Added<Figure>>, creatures: Query<&Creature>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (entity, body) in &figures {
        let Ok(creature) = creatures.get(body.parent()) else { continue };
        let look = grey(&mut materials, creature.material.srgb());
        figure(&mut commands, entity, (creature.height, creature.radius), look, &mut meshes);
    }
}

/// The weapon as the hits see it: the sheet's segment, as thick as it is swept.
fn draw_blades(mut commands: Commands, blades: Query<(Entity, &Blade), Added<Blade>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (entity, &Blade(weapon)) in &blades {
        let (along, thick) = (weapon.b - weapon.a, 2.0 * weapon.radius);
        let shape = Cuboid::new(thick, thick, along.length() + thick).mesh().build().rotated_by(Quat::from_rotation_arc(Vec3::Z, along.normalize_or(Vec3::Z)));
        commands.entity(entity).insert((Mesh3d(meshes.add(shape)), grey(&mut materials, sf_level::Material::White.srgb())));
    }
}

/// A capsule with a box for a face, on `body`.
fn figure(commands: &mut Commands, body: Entity, (h, r): (f32, f32), look: MeshMaterial3d<StandardMaterial>, meshes: &mut Assets<Mesh>) {
    commands.entity(body).with_children(|body| {
        body.spawn((Skin, Mesh3d(meshes.add(Capsule3d::new(r, (h - 2.0 * r).max(0.0)))), look.clone(), Transform::from_xyz(0.0, 0.5 * h, 0.0)));
        // The face points along the mover's forward, +z.
        body.spawn((Skin, Mesh3d(meshes.add(Cuboid::from_length(r))), look, Transform::from_xyz(0.0, h - r, r)));
    });
}

/// The mouse turns the camera: the window holds the cursor while it has the focus and no screen or developer panel has something to click.
fn hold_cursor(stack: Res<ScreenStackRes>, tools: OpenTools, mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>) {
    for (window, mut cursor) in &mut windows {
        let hold = window.focused && stack.0.top(Layer::Menu).is_none() && !tools.free_cursor();
        if cursor.visible == hold {
            cursor.grab_mode = if hold { CursorGrabMode::Locked } else { CursorGrabMode::None };
            cursor.visible = !hold;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_console_bevy::ConsoleOpen;

    /// With the console open the mouse is free, and the camera has it again afterwards.
    #[test]
    fn the_console_frees_the_mouse() {
        let mut app = App::new();
        app.init_resource::<ScreenStackRes>().insert_resource(ConsoleOpen(false)).add_systems(Update, hold_cursor);
        let window = app.world_mut().spawn((Window { focused: true, ..default() }, CursorOptions::default(), PrimaryWindow)).id();
        let mut visible = |open: bool| {
            app.world_mut().resource_mut::<ConsoleOpen>().0 = open;
            app.update();
            app.world().get::<CursorOptions>(window).expect("a window has a cursor").visible
        };
        assert_eq!([visible(false), visible(true), visible(false)], [false, true, false]);
    }
}
