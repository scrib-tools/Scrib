//! The plain stand-in of an animal: a body, a head and four legs that swing with the way it goes, sized and coloured by its kind.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy_asset::{Assets, Handle};
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_shape::Cuboid;
use bevy_math::{DVec2, DVec3, Quat, Vec3};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use sf_coords::WorldPos;
use sf_wildlife::kinds::Kind;
use sf_wildlife::mind::Act;
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{WorldspaceEntry, to_grid};

use crate::{Herds, Stood, WildlifeSettings};

/// How wide the drawn body is, a share of its height.
// tunables: const (the drawing of a block animal)
const BODY_WIDE: f32 = 0.34;

/// A wild animal's stand-in.
#[derive(Component, Clone, Debug)]
pub struct WildAnimal {
    pub kind: String,
    height_m: f32,
    legs: [Entity; 4],
    /// Metres walked.
    walked: f32,
    /// How far its legs swing now, 0 (it stands) to 1.
    going: f32,
    at: DVec2,
    /// How far it has fallen over: 0 (alive) to 1 (it lies).
    fallen: f32,
    /// Seconds it has been warning somebody.
    warning: f32,
}

/// The drawing's assets, each made once. Without them (a run without a renderer) the animals live undrawn.
#[derive(SystemParam)]
pub(crate) struct Shapes<'w, 's> {
    meshes: Option<ResMut<'w, Assets<Mesh>>>,
    materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
    cube: Local<'s, Option<Handle<Mesh>>>,
    coats: Local<'s, HashMap<[u32; 3], Handle<StandardMaterial>>>,
}

impl Shapes<'_, '_> {
    fn look(&mut self, color: [f32; 3]) -> Option<(Mesh3d, MeshMaterial3d<StandardMaterial>)> {
        let (meshes, materials) = (self.meshes.as_mut()?, self.materials.as_mut()?);
        let cube = self.cube.get_or_insert_with(|| meshes.add(Cuboid::from_length(1.0))).clone();
        let coat = || materials.add(StandardMaterial { base_color: Color::srgb_from_array(color), perceptual_roughness: 0.9, ..StandardMaterial::default() });
        Some((Mesh3d(cube), MeshMaterial3d(self.coats.entry(color.map(f32::to_bits)).or_insert_with(coat).clone())))
    }

    #[allow(clippy::cast_possible_truncation)] // an animal's size
    pub(crate) fn spawn(&mut self, commands: &mut Commands, entry: WorldspaceEntry, kind: &Kind, now: Stood) -> Entity {
        let (h, l) = (kind.look.height_m as f32, kind.look.length_m as f32);
        let look = self.look(kind.look.color);
        let (cell, transform) = place(now);
        let root = commands.spawn((Name::new(format!("wild {}", kind.name)), cell, transform, Visibility::Inherited, ChildOf(entry.root))).id();
        let mut part = |name: &'static str, at: Transform, parent: Entity| {
            let mut part = commands.spawn((Name::new(name), at, Visibility::Inherited, RenderLayers::layer(entry.layer), ChildOf(parent)));
            if let Some(look) = &look {
                part.insert(look.clone());
            }
        };
        // It looks along -z. The shares of its height and length are the drawing of a four-legged animal, not settings.
        part("body", Transform::from_xyz(0.0, 0.62 * h, 0.05 * l).with_scale(Vec3::new(BODY_WIDE * h, 0.36 * h, 0.72 * l)), root);
        part("neck", Transform::from_xyz(0.0, 0.8 * h, -0.34 * l).with_rotation(Quat::from_rotation_x(-0.5)).with_scale(Vec3::new(0.16 * h, 0.36 * h, 0.16 * h)), root);
        part("head", Transform::from_xyz(0.0, 0.92 * h, -0.42 * l).with_scale(Vec3::new(0.18 * h, 0.18 * h, 0.2 * l)), root);
        // A leg hangs from its hip: a joint without a size of its own that swings, and the drawn leg under it.
        let legs = [(-1.0, -0.24), (1.0, -0.24), (-1.0, 0.34), (1.0, 0.34)].map(|(side, along)| {
            let hip = commands.spawn((Name::new("hip"), Transform::from_xyz(side * 0.12 * h, 0.5 * h, along * l), Visibility::Inherited, ChildOf(root))).id();
            let leg = Transform::from_xyz(0.0, -0.25 * h, 0.0).with_scale(Vec3::new(0.08 * h, 0.5 * h, 0.08 * h));
            let mut leg = commands.spawn((Name::new("leg"), leg, Visibility::Inherited, RenderLayers::layer(entry.layer), ChildOf(hip)));
            if let Some(look) = &look {
                leg.insert(look.clone());
            }
            hip
        });
        commands.entity(root).insert(WildAnimal { kind: kind.name.clone(), height_m: h, legs, walked: 0.0, going: 0.0, at: now.at, fallen: 0.0, warning: 0.0 });
        root
    }
}

fn place(s: Stood) -> (CellCoord, Transform) {
    let (cell, at) = to_grid(WorldPos::from_f64(DVec3::new(s.at.x, s.height, s.at.y)));
    #[allow(clippy::cast_possible_truncation)] // an angle
    (cell, at.with_rotation(Quat::from_rotation_y(s.yaw as f32)))
}

/// `share` of the way from one tick to the next.
fn between(a: Stood, b: Stood, share: f64) -> Stood {
    let turn = (b.yaw - a.yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    Stood { at: a.at.lerp(b.at, share), height: a.height + (b.height - a.height) * share, yaw: a.yaw + turn * share }
}

/// Puts each stand-in where its animal is between the last two ticks; one that stands still costs a few comparisons.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn draw(
    (fixed, time): (Res<Time<Fixed>>, Res<Time>),
    settings: Res<WildlifeSettings>,
    herds: Res<Herds>,
    mut animals: Query<(&mut WildAnimal, &mut CellCoord, &mut Transform)>,
    mut joints: Query<&mut Transform, Without<WildAnimal>>,
) {
    let share = fixed.overstep_fraction_f64();
    let dt = time.delta_secs();
    let all = herds.living.values().flat_map(|l| l.members.iter().zip(&l.herd.members).map(|(m, a)| (m, a.dead.is_some(), l.herd.act == Act::Warn)));
    for ((before, now, entity), dead, warns) in all {
        let Ok((mut animal, mut cell, mut transform)) = animals.get_mut(*entity) else { continue };
        let s = between(*before, *now, share);
        let (to_cell, mut to) = place(s);
        let settle = dt / settings.settle_s.max(f32::EPSILON);
        animal.fallen = if dead { (animal.fallen + settle).min(1.0) } else { 0.0 };
        animal.warning = if warns && !dead { animal.warning + dt } else { 0.0 };
        if animal.fallen > 0.0 {
            // On its side, half its width over the ground.
            to.rotation *= Quat::from_rotation_z(animal.fallen * FRAC_PI_2);
            to.translation.y += animal.fallen * BODY_WIDE * animal.height_m / 2.0;
        } else if animal.warning > 0.0 {
            // Up on its hind legs and down again, over and over.
            let up = (animal.warning / settings.rear_s.max(f32::EPSILON) * PI).sin().abs();
            to.rotation *= Quat::from_rotation_x(up * settings.rear_deg.to_radians());
        }
        #[allow(clippy::cast_possible_truncation)] // one frame's way
        let way = animal.at.distance(s.at) as f32;
        if animal.going <= 0.0 && way <= 0.0 && *cell == to_cell && *transform == to {
            continue;
        }
        (*cell, *transform) = (to_cell, to);
        animal.at = s.at;
        animal.going = if way > 0.0 { animal.going + settle } else { animal.going - settle }.clamp(0.0, 1.0);
        animal.walked = (animal.walked + way) % (settings.stride * animal.height_m).max(f32::EPSILON);
        let swing = (animal.walked / (settings.stride * animal.height_m).max(f32::EPSILON) * TAU).sin() * settings.swing_deg.to_radians() * animal.going;
        // Across from each other the legs go together, as in a trot.
        for (leg, side) in animal.legs.iter().zip([1.0, -1.0, -1.0, 1.0]) {
            if let Ok(mut hip) = joints.get_mut(*leg) {
                hip.rotation = Quat::from_rotation_x(swing * side);
            }
        }
    }
}
