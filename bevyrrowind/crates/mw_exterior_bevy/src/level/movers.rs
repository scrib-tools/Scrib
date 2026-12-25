//! A level's `movers` (superfargoth test-levels.md "Movers"): things its file sends on a straight way when the panel asks, several at once.
//! Each is a plain shape that pushes cloth on its way ([`ClothPusher`]); it stops for nothing and is gone at the end.
//!
//! **Kit**: a choice row with `options_from: "movers"` and `action: "mover-send"` has a button for each line of the file; pressed again, it
//! sends again.

use bevy::prelude::*;
use sf_cloth_bevy::{ClothPusher, NearCloths};
use sf_coords::WorldPos;
use sf_level::{Level, LevelMover};
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_sky_bevy::lamp_cache::LampShadowMobility;
use sf_world::WorldspaceId;
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{WorldspaceRegistry, to_grid};

/// The option list of a row: the names of the level's movers.
const NAMES: &str = "movers";
/// The row's action: sends the one picked.
const SEND: &str = "mover-send";

#[derive(Resource, Clone, Debug)]
struct Movers(Vec<LevelMover>, WorldspaceId);

/// One that is on its way: which line of the file, and for how long. It has no time yet in the frame it is put at the start.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Sent {
    line: usize,
    age_s: Option<f32>,
}

/// Offers the movers of `level`; nothing for a level without any.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    if level.movers.is_empty() {
        return;
    }
    let names: Vec<String> = level.movers.iter().map(|m| m.name.clone()).collect();
    let has_cloth = !level.cloths.is_empty();
    app.insert_resource(Movers(level.movers.clone(), worldspace.clone()))
        .add_systems(Update, go)
        .kit_options(NAMES, move |_| names.clone())
        .kit_action(SEND, move |world, value| {
            let Some(KitValue::Index(line)) = value else { return "pick one to send".to_owned() };
            let Some(said) = send(world, line) else { return "nothing to send, or the level is not there yet".to_owned() };
            let near = world.get_resource::<NearCloths>().is_some_and(|n| n.count() > 0);
            if has_cloth && !near { format!("{said}; no cloth swings near the camera, so it pushes none") } else { said }
        });
}

/// Puts one at the start of its way. Gives back what was sent.
fn send(world: &mut World, line: usize) -> Option<String> {
    let movers = world.get_resource::<Movers>()?;
    let (mover, entry) = (movers.0.get(line)?.clone(), world.get_resource::<WorldspaceRegistry>()?.get(&movers.1)?);
    let (half, radius) = (mover.ends()[1], mover.radius());
    // The shape's own length is along +y.
    let mesh = if half == Vec3::ZERO { Sphere::new(radius).into() } else { Mesh::from(Capsule3d::new(radius, 2.0 * half.length())) };
    let mesh = world.get_resource_mut::<Assets<Mesh>>()?.add(mesh);
    let [r, g, b] = mover.material.srgb();
    let material = world.get_resource_mut::<Assets<StandardMaterial>>()?.add(Color::srgb(r, g, b));
    let turn = half.try_normalize().map_or(Quat::IDENTITY, |up| Quat::from_rotation_arc(Vec3::Y, up));
    let (cell, at) = to_grid(WorldPos::from_f64(mover.from.as_dvec3()));
    let half = Vec3::Y * half.length();
    world.spawn((
        Name::new(format!("mover {}", mover.name)),
        Sent { line, age_s: None },
        ClothPusher { firmness: mover.firmness, ..ClothPusher::capsule(-half, half, radius) },
        Mesh3d(mesh),
        MeshMaterial3d(material),
        LampShadowMobility::Movable,
        (cell, at.with_rotation(turn)),
        bevy::camera::visibility::RenderLayers::layer(entry.layer),
        ChildOf(entry.root),
    ));
    Some(format!("{}: sent, {} m/s", mover.name, mover.speed))
}

/// Moves what is on its way. It is a frame at the start and one at the end, so that all of the way between them pushes.
fn go(mut commands: Commands, time: Res<Time>, movers: Res<Movers>, mut sent: Query<(Entity, &mut Sent, &mut CellCoord, &mut Transform)>) {
    for (entity, mut sent, mut cell, mut transform) in &mut sent {
        let Some(mover) = movers.0.get(sent.line).filter(|m| sent.age_s.is_none_or(|age| age < m.seconds())) else {
            commands.entity(entity).despawn();
            continue;
        };
        let age = sent.age_s.map_or(0.0, |age| age + time.delta_secs());
        sent.age_s = Some(age);
        let (c, t) = to_grid(WorldPos::from_f64(mover.at(age).as_dvec3()));
        cell.set_if_neq(c);
        transform.translation = t.translation;
    }
}
