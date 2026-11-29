//! RG-P5b (`superfargoth/docs/specs/rockgen.md` "(f) Placement in the game" 8): generated library rocks are solid.
//! Their placements (class `mw_world::source::ROCK_LIBRARY`, in `MOVER_SOLID`) name the variant id
//! `rockgen/<class>/<index>` (`sf_rockgen::placed::model_id`), which no `collision.cook` product carries: the shape
//! loader answers those ids with the variant's convex hull as a collision mesh, every other id as before.

use std::sync::Arc;

use bevy_app::App;
use sf_controller::{CollisionMesh, StaticShape, SurfaceId};
use sf_physics_bevy::{PhysicsShapeSource, ShapeLoader};
use sf_rockgen::Libraries;
use sf_rockgen::placed::parse_model_id;

/// A shape loader that answers library-rock ids from `libs` and passes every other id to `inner`.
pub fn rock_shapes(inner: ShapeLoader, libs: Arc<Libraries>) -> ShapeLoader {
    Arc::new(move |model: &str| match parse_model_id(model) {
        Some((class, index)) => rock_shape(&libs, class, index),
        None => inner(model),
    })
}

/// Variant `index` of `class` as a static shape: its hull's points in the frame the rock spawner draws the mesh in
/// (`sf_rockgen_bevy::rock_mesh`: `sf_rockgen`'s +Z-up (x, y, z) -> (x, z, -y), a rotation, so the hull's outward
/// winding holds), every triangle `SurfaceId::DEFAULT` until the adapter names a stone surface. `None` for an
/// unknown class or variant, or a variant without a hull (built without `sf_rockgen`'s `collision`, or degenerate).
pub fn rock_shape(libs: &Libraries, class: &str, index: u32) -> Option<Arc<StaticShape>> {
    let hull = libs.variant(class, index)?.hull.as_ref()?;
    let mesh = CollisionMesh {
        positions: hull.points.iter().map(|&[x, y, z]| [x, z, -y]).collect(),
        triangles: hull.triangles.clone(),
        surfaces: vec![SurfaceId::DEFAULT; hull.triangles.len()],
    };
    StaticShape::new(&mesh).map(Arc::new)
}

/// Routes library-rock ids of the app's [`PhysicsShapeSource`] through [`rock_shapes`]. Call after
/// [`super::add`]; without physics (no source) nothing.
pub fn add_rock_shapes(app: &mut App, libs: Arc<Libraries>) {
    let Some(inner) = app.world().get_resource::<PhysicsShapeSource>().map(|s| s.0.clone()) else { return };
    app.insert_resource(PhysicsShapeSource(rock_shapes(inner, libs)));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use sf_controller::StaticShape;
    use sf_physics_bevy::ShapeLoader;
    use sf_rockgen::Hull;
    use sf_rockgen::{Aabb, Libraries, Library, RockLods, Variant};

    use super::{rock_shape, rock_shapes};

    /// A tetrahedron hull in `sf_rockgen`'s frame (+Z up), outward counter-clockwise.
    fn hull() -> Hull {
        let points = vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.5, 0.0], [0.0, 0.0, 0.8]];
        let triangles = vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
        Hull { points, triangles, error_m: 0.0 }
    }

    fn fixture() -> Libraries {
        let variant = |seed, hull| Variant {
            seed,
            lods: RockLods { lods: Vec::new(), bounds: Aabb { min: [0.0; 3], max: [2.0, 1.5, 0.8] }, hash: seed },
            hull,
        };
        let talus = Library { key: 1, size_m: 2.0, variants: vec![variant(1, Some(hull())), variant(2, None)] };
        Libraries::new([("talus".to_owned(), talus)])
    }

    /// A `rockgen/` id gives the hull's shape with the AABB of the axis-converted points; a variant without a hull,
    /// an unknown variant or class give `None`; any other path still goes to the `collision.cook` loader.
    #[test]
    fn rock_ids_take_the_hull_and_others_the_cook() {
        let libs = Arc::new(fixture());
        let cooked = Arc::new(AtomicUsize::new(0));
        let calls = cooked.clone();
        let inner: ShapeLoader = Arc::new(move |_: &str| {
            calls.fetch_add(1, Ordering::Relaxed);
            None::<Arc<StaticShape>>
        });
        let loader = rock_shapes(inner, libs.clone());

        let shape = loader("rockgen/talus/0").expect("hull shape");
        let aabb = shape.trimesh().local_aabb();
        // (x, y, z) -> (x, z, -y): x in [0, 2], y (old z) in [0, 0.8], z (old -y) in [-1.5, 0].
        let (lo, hi) = (aabb.mins.to_array(), aabb.maxs.to_array());
        for (got, want) in lo.iter().chain(&hi).zip([0.0, 0.0, -1.5, 2.0, 0.8, 0.0]) {
            assert!((got - want).abs() < 1e-6, "aabb {lo:?} .. {hi:?}");
        }
        assert_eq!(shape.trimesh().num_triangles(), 4);
        assert_eq!(cooked.load(Ordering::Relaxed), 0, "a rock id never reaches the cook lookup");

        assert!(loader("rockgen/talus/1").is_none(), "no hull");
        assert!(loader("rockgen/talus/2").is_none(), "unknown variant");
        assert!(loader("rockgen/slab/0").is_none(), "unknown class");
        assert!(rock_shape(&libs, "talus", 7).is_none());
        assert_eq!(cooked.load(Ordering::Relaxed), 0);

        assert!(loader("meshes/x/ex_rock_01.nif").is_none());
        assert!(loader("rockgen/talus/03").is_none(), "not a canonical id: the cook's");
        assert_eq!(cooked.load(Ordering::Relaxed), 2);
    }
}
