//! What the window shows beside the level, which the engine draws (`sf_level_bevy`): characters, the engine's sky and sun.

use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sf_camera_bevy::PlayerCamera;
use sf_diag_bevy::DiagScenario;
use sf_level::{MeshData, Shape};
use sf_sky_bevy::{GameClock, SkyCamera, SkyPlugin, sf_sky::{RenderPath, SkySettings}};

use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, RevealGatePlugin, WorldspaceRegistry};

use crate::people::Standing;
use crate::{ActiveLevel, Blade, BodiesPlugin, Dressed, Creature, Feel, Figure, HudPlugin, LampPlugin, Look, Player, Shines};

/// The hour of a level that names none.
const DEFAULT_HOUR: f64 = 12.0; // tunables: const (a level's own `hour` replaces it)
const SUMMER_DAY: f64 = 172.0; // tunables: const (the sky's date; a level format field if one is ever needed)

/// Draws the sample. Needs [`crate::Content::styles`], `DefaultPlugins` without its `TransformPlugin` and [`crate::SamplePlugin`], added before it.
pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        let settings = SkySettings::default();
        let hour = app.world().resource::<ActiveLevel>().0.hour.unwrap_or(DEFAULT_HOUR);
        let mut clock = GameClock::at(SUMMER_DAY, hour, settings.calendar.day_ms());
        clock.paused = true;
        // The streaming of a generated world brings it along.
        if !app.is_plugin_added::<RevealGatePlugin>() {
            app.add_plugins(RevealGatePlugin);
        }
        app.add_plugins((BodiesPlugin, HudPlugin, LampPlugin, SkyPlugin { settings, clock, render_path: RenderPath::Raster }))
            .add_systems(PostStartup, sky_camera)
            .add_systems(Update, sky_lights)
            .add_systems(Update, (draw_player.run_if(resource_changed::<Feel>.or_else(any_match_filter::<Added<Figure>>)), draw_items, light_held.run_if(resource_changed::<Feel>.or_else(any_match_filter::<Changed<Shines>>)), draw_people, draw_creatures, draw_blades).in_set(Drawn));
        #[cfg(feature = "net")]
        app.add_systems(Update, draw_others);
        if app.world().contains_resource::<sf_water_host_bevy::Water>() {
            sf_water_host_bevy::add_drawn::<PlayerCamera>(app);
            // The surf is worked out on the graphics card, so it is here and not beside the sea.
            let level = Arc::new(app.world().resource::<ActiveLevel>().0.clone());
            sf_shore_host_bevy::add(app, &level, &WorldspaceId::new(&level.name));
        }
        if app.world().contains_resource::<DiagScenario>() {
            crate::bench::add_view(app);
        }
    }
}

fn grey(materials: &mut Assets<StandardMaterial>, color: [f32; 3]) -> MeshMaterial3d<StandardMaterial> {
    MeshMaterial3d(materials.add(paint(color)))
}

pub(crate) fn paint([r, g, b]: [f32; 3]) -> StandardMaterial {
    StandardMaterial { base_color: Color::srgb(r, g, b), perceptual_roughness: 0.9, ..default() }
}

pub(crate) fn mesh(shape: &Shape) -> Mesh {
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

/// The light of what is in the hand, as strong as its meters leave it.
fn light_held(mut commands: Commands, feel: Res<Feel>, held: Query<(Entity, &Shines, &Look)>) {
    for (entity, shines, look) in &held {
        let [r, g, b] = look.material.srgb();
        commands.entity(entity).insert(PointLight { color: Color::srgb(r, g, b), intensity: feel.lamp_lumens * shines.0, ..default() });
    }
}

/// What is new has its shape once these have run.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Drawn;

/// A part of the drawn character while it wears no model.
#[derive(Component)]
pub(crate) struct Skin;

/// The level is on its worldspace's own layer, the characters and the items on the shared one: the camera sees both.
fn sky_camera(mut commands: Commands, registry: Res<WorldspaceRegistry>, active: Res<ActiveWorldspace>, cameras: Query<Entity, With<PlayerCamera>>) {
    let layers = active.0.as_ref().map(|ws| registry.camera_layers(ws)).unwrap_or_default();
    for camera in &cameras {
        commands.entity(camera).insert((Camera3d::default(), SkyCamera::default(), layers.clone()));
    }
}

/// The sun and the moon light both layers too.
fn sky_lights(mut commands: Commands, registry: Res<WorldspaceRegistry>, active: Res<ActiveWorldspace>, lights: Query<Entity, Added<DirectionalLight>>) {
    let Some(entry) = active.0.as_ref().and_then(|ws| registry.get(ws)) else { return };
    for light in &lights {
        commands.entity(light).insert(entry.layers().sky_light());
    }
}

/// Drawn bodies that wear no model.
type Capsules<'w, 's> = Query<'w, 's, (Entity, &'static ChildOf), (With<Figure>, Without<Dressed>)>;

/// A capsule of the mover's own size, with a small box for a face, until a model is there (`bodies.rs`); rebuilt when a tunable changes.
fn draw_player(mut commands: Commands, feel: Res<Feel>, old: Query<(Entity, &ChildOf), With<Skin>>, figures: Capsules, players: Query<(), With<Player>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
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

/// The others in the game, each in a colour of their own.
#[cfg(feature = "net")]
fn draw_others(mut commands: Commands, feel: Res<Feel>, others: Query<(Entity, &sf_net_bevy::Person), Added<sf_net_bevy::Person>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (entity, person) in &others {
        let look = grey(&mut materials, crate::net::color(person.player));
        figure(&mut commands, entity, (feel.height, feel.radius), look, &mut meshes);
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
