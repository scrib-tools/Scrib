//! What of a model the studio draws: its meshes with their materials, read straight out of the scene asset. The scene
//! is never spawned, so its lights, emitters, animation and collision never exist and cannot reach the world.

use std::any::TypeId;

use bevy_asset::{Assets, Handle};
use bevy_camera::primitives::MeshAabb;
use bevy_camera::visibility::{Visibility, VisibilityRange};
use bevy_ecs::prelude::*;
use bevy_ecs::reflect::ReflectComponent;
use bevy_math::{Affine3A, Vec3};
use bevy_mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_reflect::TypeRegistry;
use bevy_transform::components::Transform;

/// One mesh of a model.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    /// Its entity in the scene asset's world (where its material is).
    pub source: Entity,
    pub mesh: Handle<Mesh>,
    /// Mesh space to model space.
    pub place: Affine3A,
    pub skin: Option<Skin>,
}

/// A skinned part's joints, in the pose the scene has.
#[derive(Clone, Debug)]
pub(crate) struct Skin {
    pub inverse_bindposes: Handle<SkinnedMeshInverseBindposes>,
    pub joints: Vec<Affine3A>,
}

/// The meshes of `scene` that are shown to a viewer close by: not hidden, with a material, and of the nearest level of
/// detail.
pub(crate) fn parts(scene: &World, registry: &TypeRegistry) -> Vec<Part> {
    scene
        .iter_entities()
        .filter_map(|entity| {
            let mesh = entity.get::<Mesh3d>()?;
            let near = entity.get::<VisibilityRange>().is_none_or(|range| range.start_margin.start <= 0.0);
            if !near || !shown(scene, entity.id()) || material(scene, entity.id(), registry).is_none() {
                return None;
            }
            let skin = entity.get::<SkinnedMesh>().map(|skin| Skin {
                inverse_bindposes: skin.inverse_bindposes.clone(),
                joints: skin.joints.iter().map(|joint| place(scene, *joint)).collect(),
            });
            Some(Part { source: entity.id(), mesh: mesh.0.clone(), place: place(scene, entity.id()), skin })
        })
        .collect()
}

/// `entity` and its parents, up to the root.
fn line(scene: &World, entity: Entity) -> impl Iterator<Item = EntityRef<'_>> {
    std::iter::successors(scene.get_entity(entity).ok(), |e| scene.get_entity(e.get::<ChildOf>()?.parent()).ok())
}

/// Model space is the scene's own: the root's transform counts.
fn place(scene: &World, entity: Entity) -> Affine3A {
    line(scene, entity).fold(Affine3A::IDENTITY, |below, e| {
        e.get::<Transform>().map_or(below, |t| t.compute_affine() * below)
    })
}

fn shown(scene: &World, entity: Entity) -> bool {
    line(scene, entity)
        .find_map(|e| match e.get::<Visibility>()? {
            Visibility::Inherited => None,
            Visibility::Hidden => Some(false),
            Visibility::Visible => Some(true),
        })
        .unwrap_or(true)
}

/// The type of `entity`'s `MeshMaterial3d<M>`, whatever `M` is (every material plugin registers it).
fn material(scene: &World, entity: Entity, registry: &TypeRegistry) -> Option<TypeId> {
    scene.get_entity(entity).ok()?.archetype().components().iter().find_map(|id| {
        let type_id = scene.components().get_info(*id)?.type_id()?;
        let registration = registry.get(type_id)?;
        let named = registration.type_info().type_path_table().ident() == Some("MeshMaterial3d");
        (named && registration.data::<ReflectComponent>().is_some()).then_some(type_id)
    })
}

/// Copies the material of `from` in the scene onto `to`.
pub(crate) fn copy_material(scene: &World, from: Entity, world: &mut World, to: Entity, registry: &TypeRegistry) {
    if let Some(copier) = material(scene, from, registry).and_then(|m| registry.get_type_data::<ReflectComponent>(m)) {
        copier.copy(scene, world, from, to, registry);
    }
}

/// The corners of every part's own bounds, in model space: tighter than one box around them all. An error names what
/// the studio cannot draw.
pub(crate) fn corners(
    parts: &[Part],
    meshes: &Assets<Mesh>,
    binds: Option<&Assets<SkinnedMeshInverseBindposes>>,
) -> Result<Vec<Vec3>, &'static str> {
    let mut corners = Vec::with_capacity(parts.len() * 8);
    for part in parts {
        let mesh = meshes.get(&part.mesh).ok_or("one of its meshes is not loaded")?;
        if mesh.try_has_morph_targets().unwrap_or(false) {
            return Err("its mesh has morph targets, which the studio does not set");
        }
        // Drawn with the wrong one of the two pipelines, the GPU would refuse the whole frame.
        if mesh.try_contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX).is_ok_and(|joints| joints != part.skin.is_some()) {
            return Err("its mesh has joints without a skeleton, or a skeleton without joints");
        }
        // In the pose the mesh was bound in, every joint moves it alike: the first one tells where it is.
        let place = match &part.skin {
            Some(skin) => {
                let bind = binds.and_then(|b| b.get(&skin.inverse_bindposes)).ok_or("its skeleton is not loaded")?;
                let (joint, bind) = skin.joints.first().zip(bind.first()).ok_or("its skeleton is empty")?;
                *joint * Affine3A::from_mat4(*bind)
            }
            None => part.place,
        };
        if let Some(bounds) = mesh.get_aabb() {
            corners.extend((0..8).map(|i| {
                let sign = Vec3::new(f32::from(i & 1), f32::from((i >> 1) & 1), f32::from((i >> 2) & 1u8)) * 2.0 - 1.0;
                place.transform_point3(Vec3::from(bounds.center) + sign * Vec3::from(bounds.half_extents))
            }));
        }
    }
    Ok(corners)
}
