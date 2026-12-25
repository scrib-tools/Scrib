//! The plain stand-in of a mount: a body, a neck, a head, a saddle and four legs that swing with the way it goes. It looks along +z.

use std::f32::consts::TAU;

use bevy_asset::Assets;
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_shape::Cuboid;
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{WorldspaceEntry, to_grid};

use crate::{Mount, MountSettings};

/// Its hips, as a share of its height: as long as its legs are.
// tunables: const (drawing of the stand-in)
const HIP: f32 = 0.46;

/// The colours of a stand-in: its coat and its saddle, sRGB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coat(pub [f32; 3], pub [f32; 3]);

/// Its legs, and how far it walked, m.
#[derive(Component, Clone, Debug)]
pub(crate) struct Legs {
    hips: [Entity; 4],
    walked: f32,
}

/// Puts `mount` into the world with its stand-in; without assets (a run without a renderer) it lives undrawn.
pub fn spawn(world: &mut World, entry: WorldspaceEntry, mount: Mount, coat: Coat) -> Entity {
    let (h, l, saddle) = (mount.kind.height, mount.kind.length, Vec3::from(mount.kind.saddle));
    let look = world.get_resource_mut::<Assets<Mesh>>().map(|mut m| m.add(Cuboid::from_length(1.0))).and_then(|cube| {
        let mut materials = world.get_resource_mut::<Assets<StandardMaterial>>()?;
        let mut paint = |c| MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::srgb_from_array(c), perceptual_roughness: 0.9, ..StandardMaterial::default() }));
        Some((Mesh3d(cube), paint(coat.0), paint(coat.1)))
    });
    let (cell, at) = to_grid(mount.curr.position);
    let name = Name::new(format!("mount {}", mount.kind.name));
    let root = world.spawn((name, cell, at.with_rotation(mount.curr.rotation), Visibility::Inherited, ChildOf(entry.root))).id();
    let mut part = |name: &'static str, at: Transform, parent: Entity, tack: bool| {
        let mut part = world.spawn((Name::new(name), at, Visibility::Inherited, RenderLayers::layer(entry.layer), ChildOf(parent)));
        if let Some((mesh, coat, leather)) = &look {
            part.insert((mesh.clone(), if tack { leather.clone() } else { coat.clone() }));
        }
    };
    // The shares of its height and length are the drawing of a four-legged animal, not settings. Its back is under the saddle.
    let (back, belly) = (saddle.y - 0.06, 0.42 * h);
    part("body", Transform::from_xyz(0.0, f32::midpoint(back, belly), -0.05 * l).with_scale(Vec3::new(0.24 * h, back - belly, 0.72 * l)), root, false);
    part("neck", Transform::from_xyz(0.0, 0.8 * h, 0.36 * l).with_rotation(Quat::from_rotation_x(0.5)).with_scale(Vec3::new(0.12 * h, 0.34 * h, 0.14 * h)), root, false);
    part("head", Transform::from_xyz(0.0, 0.94 * h, 0.46 * l).with_scale(Vec3::new(0.12 * h, 0.12 * h, 0.22 * l)), root, false);
    part("saddle", Transform::from_xyz(saddle.x, saddle.y - 0.03, saddle.z).with_scale(Vec3::new(0.26 * h, 0.08, 0.24 * l)), root, true);
    let hips = [(-1.0, 0.24), (1.0, 0.24), (-1.0, -0.34), (1.0, -0.34)].map(|(side, along)| {
        let hip = world.spawn((Name::new("hip"), Transform::from_xyz(side * 0.09 * h, HIP * h, along * l), Visibility::Inherited, ChildOf(root))).id();
        let mut leg = world.spawn((
            Name::new("leg"),
            Transform::from_xyz(0.0, -0.5 * HIP * h, 0.0).with_scale(Vec3::new(0.06 * h, HIP * h, 0.06 * h)),
            Visibility::Inherited,
            RenderLayers::layer(entry.layer),
            ChildOf(hip),
        ));
        if let Some((mesh, coat, _)) = &look {
            leg.insert((mesh.clone(), coat.clone()));
        }
        hip
    });
    world.entity_mut(root).insert((mount, Legs { hips, walked: 0.0 }));
    root
}

/// Puts each mount where it is between the last two ticks; one that stands still costs a few comparisons.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn draw(
    (fixed, time, settings): (Res<Time<Fixed>>, Res<Time>, Res<MountSettings>),
    mut mounts: Query<(&Mount, &mut CellCoord, &mut Transform, Option<&mut Legs>, Option<&mut Visibility>)>,
    mut joints: Query<&mut Transform, Without<Mount>>,
) {
    let alpha = fixed.overstep_fraction().clamp(0.0, 1.0);
    for (m, mut cell, mut transform, legs, seen) in &mut mounts {
        if let Some(mut seen) = seen {
            seen.set_if_neq(if settings.enabled { Visibility::Inherited } else { Visibility::Hidden });
        }
        let pose = m.prev.lerp(m.curr, alpha);
        let knelt = m.knelt[0] + (m.knelt[1] - m.knelt[0]) * alpha;
        let (to_cell, to) = to_grid(pose.position.offset(Vec3::NEG_Y * knelt));
        let to = to.with_rotation(pose.rotation);
        if *cell == to_cell && *transform == to {
            continue;
        }
        (*cell, *transform) = (to_cell, to);
        let Some(mut legs) = legs else { continue };
        let round = (settings.stride * m.kind.height).max(f32::EPSILON);
        legs.walked = (legs.walked + m.speed() * time.delta_secs()) % round;
        let top = m.kind.gaits.last().map_or(1.0, |g| g.speed);
        let swing = (legs.walked / round * TAU).sin() * settings.swing_deg.to_radians() * (m.speed() / top).clamp(0.0, 1.0).sqrt();
        // Across from each other the legs go together, as in a trot.
        // Lowered, its feet stay on the ground: the front legs fold forward, the hind ones back.
        let fold = (1.0 - knelt / (HIP * m.kind.height)).clamp(0.0, 1.0).acos();
        for (hip, (side, folds)) in legs.hips.iter().zip([(1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]) {
            if let Ok(mut hip) = joints.get_mut(*hip) {
                hip.rotation = Quat::from_rotation_x(swing * side + fold * folds);
            }
        }
    }
}
