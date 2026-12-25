//! Stand-in trees are solid by their trunks (`superfargoth/docs/specs/worldgen-scatter.md` "As built", world part): the
//! shape loader answers a `standin/<species>` id with the trunk of its look, every other id as before. A copy per
//! scale is built off the frame and dropped with its body, as the library rocks' are; a trunk is some 18 triangles.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, PostStartup};
use bevy_ecs::prelude::*;
use sf_controller::{CollisionMesh, StaticShape, SurfaceId};
use sf_physics_bevy::{PhysicsShapeSource, ShapeLoader, hook_physics};
use sf_vfs::VfsPath;
use sf_world::PlacementClass;
use sf_world_bevy::PlacementSpawners;
use sf_worldgen::standin::{StandinLook, trunk};

/// A shape loader that answers the model ids of `looks` with their trunks (`None` for one without) and passes every
/// other id to `inner`.
pub fn plant_shapes(inner: ShapeLoader, looks: impl IntoIterator<Item = (VfsPath, StandinLook)>) -> ShapeLoader {
    let looks: HashMap<String, StandinLook> = looks.into_iter().map(|(id, l)| (id.as_str().to_owned(), l)).collect();
    Arc::new(move |model: &str| match looks.get(model) {
        Some(look) => {
            let m = trunk(look)?;
            let triangles = m.indices.as_chunks::<3>().0.to_vec();
            let surfaces = vec![SurfaceId::DEFAULT; triangles.len()];
            StaticShape::new(&CollisionMesh { positions: m.positions, triangles, surfaces }).map(Arc::new)
        }
        None => inner(model),
    })
}

/// Makes the placements of `classes` (trees, plain houses) solid by the trunks of `looks`. Call after [`super::add`]; without physics nothing.
pub fn add_plant_shapes(app: &mut App, classes: &'static [PlacementClass], looks: impl IntoIterator<Item = (VfsPath, StandinLook)>) {
    let Some(inner) = app.world().get_resource::<PhysicsShapeSource>().map(|s| s.0.clone()) else { return };
    let hook = move |spawners: Option<ResMut<PlacementSpawners>>| {
        if let Some(mut s) = spawners {
            hook_physics(&mut s, classes);
        }
    };
    app.insert_resource(PhysicsShapeSource(plant_shapes(inner, looks))).add_systems(PostStartup, hook.in_set(super::PhysicsHooked));
}

#[cfg(test)]
mod tests {
    use sf_worldgen::scatter_species::Layer;

    use super::*;

    #[test]
    fn a_tree_is_its_trunk_and_a_bush_is_nothing() {
        let id = |s: &str| VfsPath::new(s).unwrap();
        let look = StandinLook { trunk: 0.2, ..StandinLook::of_layer(Layer::Canopy) };
        let bush = StandinLook { trunk: 0.0, ..look };
        let looks = HashMap::from([(id("standin/tree"), look), (id("standin/bush"), bush)]);
        let cook: ShapeLoader = Arc::new(|m: &str| panic!("{m} reached the cook"));
        let load = plant_shapes(cook, looks);
        let aabb = load("standin/tree").expect("a trunk").trimesh().local_aabb();
        assert!((aabb.maxs.x - 0.2).abs() < 1e-6 && aabb.mins.y < 0.0 && aabb.maxs.y < 1.0, "{aabb:?}");
        assert!(load("standin/bush").is_none());
    }
}
