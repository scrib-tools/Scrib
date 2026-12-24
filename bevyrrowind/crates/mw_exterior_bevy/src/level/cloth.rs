//! A level's `cloths` (superfargoth test-levels.md "Cloth and wind"): each line of the file is a [`Cloth`] of a loaded kind, with its
//! name under it. It hangs while `cloth.enabled` is on. The player's body pushes it ([`bodies_push`]), and what the level sends
//! ([`super::movers`]). **Kit value** `cloth-load`: how many of them hang.

use bevy::prelude::*;
use sf_cloth_bevy::{Cloth, ClothLibrary, ClothLook, ClothPusher, Hung};
use sf_coords::WorldPos;
use sf_level::{Level, LevelCloth};
use sf_physics_bevy::CharacterCapsule;
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_world::WorldspaceId;
use sf_world_bevy::{WorldspaceRegistry, to_grid};

/// How high the letters of a name are, and how far under the flat sheet they stand.
const NAME_M: f32 = 0.16; // tunables: const (layout: label in a test level)
const NAME_UNDER_M: f32 = 0.3; // tunables: const (layout: label in a test level)

#[derive(Resource, Clone, Debug)]
struct Cloths(Vec<LevelCloth>, WorldspaceId);

/// Which line of the level's file this cloth is.
#[derive(Component, Clone, Copy, Debug)]
struct Line(usize);

/// Hangs the cloths of `level`; nothing for a level without any.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    if level.cloths.is_empty() {
        return;
    }
    app.insert_resource(Cloths(level.cloths.clone(), worldspace.clone()))
        .add_systems(Update, (hang, bodies_push))
        .add_systems(PostUpdate, draw_names.after(TransformSystems::Propagate).run_if(resource_exists::<GizmoConfigStore>))
        .kit_value("cloth-load", |w| {
            let all = w.get_resource::<Cloths>()?.0.len();
            let hang = w.try_query_filtered::<&Hung, With<Line>>().map_or(0, |mut q| q.iter(w).filter(|h| h.drawn()).count());
            Some(KitValue::Text(format!("{hang} of {all}")))
        });
}

/// Once the level's root is there, and again after it was gone.
fn hang(mut commands: Commands, registry: Res<WorldspaceRegistry>, cloths: Res<Cloths>, old: Query<(), With<Line>>) {
    let Some(entry) = registry.get(&cloths.1).filter(|_| old.is_empty()) else { return };
    for (i, c) in cloths.0.iter().enumerate() {
        let (cell, mut at) = to_grid(WorldPos::from_f64(c.at.as_dvec3()));
        at.rotation = Quat::from_rotation_y(c.yaw.to_radians());
        at.scale = Vec3::splat(c.scale);
        let color = Color::srgb(c.color.x, c.color.y, c.color.z);
        commands.spawn((
            Name::new(format!("cloth {}", c.name.as_deref().unwrap_or(&c.kind))),
            Line(i),
            Cloth { look: ClothLook { color, ..ClothLook::default() }, ..Cloth::new(RecordId::new(&c.kind)) },
            (cell, at),
            bevy::camera::visibility::RenderLayers::layer(entry.layer),
            ChildOf(entry.root),
        ));
    }
    info!("level: {} cloths", cloths.0.len());
}

/// A body the host moves (the player's, F11) pushes with the capsule it stands in the physics with, and not while it has none (no-clip).
/// Its transform is its feet. Only in a level with cloth, until the whole game puts pushers on bodies (superfargoth cloth.md slice 7).
fn bodies_push(
    mut commands: Commands,
    bodies: Query<(Entity, &CharacterCapsule, Option<&ClothPusher>)>,
    mut without: RemovedComponents<CharacterCapsule>,
) {
    for (body, capsule, now) in &bodies {
        let (radius, height) = (capsule.shape.radius, capsule.shape.height);
        let low = radius.min(0.5 * height);
        let pusher = ClothPusher::capsule(Vec3::Y * low, Vec3::Y * (height - low), radius);
        if now != Some(&pusher) {
            commands.entity(body).insert(pusher);
        }
    }
    for body in without.read().filter(|b| !bodies.contains(*b)) {
        if let Ok(mut body) = commands.get_entity(body) {
            body.try_remove::<ClothPusher>();
        }
    }
}

/// Each cloth's name under its flat sheet, facing the camera.
fn draw_names(
    mut gizmos: Gizmos,
    cameras: Query<(&Camera, &GlobalTransform), Without<sf_view_bevy::Offscreen>>,
    library: Option<Res<ClothLibrary>>,
    cloths: Res<Cloths>,
    hung: Query<(&Line, &GlobalTransform)>,
) {
    let Some((_, camera)) = cameras.iter().find(|(c, _)| c.is_active) else { return };
    for (line, at) in &hung {
        let Some(LevelCloth { name: Some(name), kind, .. }) = cloths.0.get(line.0) else { continue };
        let (width, drop) = library.as_ref().and_then(|l| l.0.get(&RecordId::new(kind))?.size_m).unwrap_or_default();
        let under = at.transform_point(Vec3::new(0.5 * width, -drop, 0.0)) - Vec3::Y * NAME_UNDER_M;
        gizmos.text(Isometry3d::new(under, camera.rotation()), name, NAME_M, Vec2::ZERO, Color::WHITE);
    }
}

#[cfg(test)]
#[path = "cloth_tests.rs"]
mod tests;
