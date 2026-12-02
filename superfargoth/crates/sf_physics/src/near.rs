//! Static triangles near a point: the world's fixed collision as plain triangles, for a solver that keeps its own copy
//! of the ground around a body (an active ragdoll's contact world, Euphoria-style environment sensing). Engine types
//! stay inside: the caller gets triangles relative to the query centre, in the world's axes (Y up), wound as the shapes
//! are (counter-clockwise seen from outside).

use glam::Vec3;
use parry3d::bounding_volume::{Aabb, BoundingVolume};
use parry3d::shape::Shape;
use rapier3d::math::Pose;
use rapier3d::pipeline::{QueryFilter, QueryFilterFlags};
use sf_coords::WorldPos;

use crate::layer::Layer;
use crate::world::PhysicsWorld;

/// What [`PhysicsWorld::static_triangles`] found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NearCount {
    /// Colliders whose bounds met the box.
    pub colliders: usize,
    /// Triangles written.
    pub triangles: usize,
    /// Colliders of a shape with no triangle form here (spheres, capsules, cylinders: no static uses them yet).
    pub skipped: usize,
}

impl PhysicsWorld {
    /// The triangles of the fixed bodies in `layers` that meet the box `centre ± half` (world axes), appended to `out`
    /// relative to `centre`. Triangle meshes and heightfields give only their triangles inside the box (their own
    /// BVH / grid); boxes, convex hulls and compounds give every face of a part whose bounds meet it. Moving bodies
    /// (dynamic, kinematic) are never included: they are contacts, not ground. Reads the broad phase: call
    /// [`PhysicsWorld::refresh_queries`] after inserts made since the last step.
    pub fn static_triangles(&self, centre: WorldPos, half: Vec3, layers: Layer, out: &mut Vec<[Vec3; 3]>) -> NearCount {
        let c = self.to_local(centre);
        let bounds = Aabb::new(c - half, c + half);
        let filter = QueryFilter { flags: QueryFilterFlags::ONLY_FIXED, groups: Some(layers.query_groups()), ..QueryFilter::default() };
        let mut count = NearCount::default();
        let before = out.len();
        for (_, collider) in self.engine.intersect_aabb_conservative(bounds, filter) {
            if !collider.is_enabled() {
                continue;
            }
            count.colliders += 1;
            if !shape_triangles(collider.shape(), collider.position(), &bounds, c, out) {
                count.skipped += 1;
            }
        }
        count.triangles = out.len() - before;
        count
    }
}

/// `shape` at `pose` (engine frame): its triangles meeting `bounds`, relative to `c`. `false`: no triangle form.
fn shape_triangles(shape: &dyn Shape, pose: &Pose, bounds: &Aabb, c: Vec3, out: &mut Vec<[Vec3; 3]>) -> bool {
    let put = |out: &mut Vec<[Vec3; 3]>, t: [Vec3; 3]| out.push(t.map(|v| pose.transform_point(v) - c));
    // The box in the shape's own frame (a rotated box's bounds: conservative).
    let local = bounds.transform_by(&pose.inverse());
    if let Some(mesh) = shape.as_trimesh() {
        for i in mesh.bvh().intersect_aabb(&local) {
            let t = mesh.triangle(i);
            put(out, [t.a, t.b, t.c]);
        }
    } else if let Some(field) = shape.as_heightfield() {
        field.map_elements_in_local_aabb(&local, &mut |_, t| put(out, [t.a, t.b, t.c]));
    } else if let Some(compound) = shape.as_compound() {
        for (part_pose, part) in compound.shapes() {
            let at = *pose * *part_pose;
            if part.compute_aabb(&at).intersects(bounds) {
                shape_triangles(part.as_ref(), &at, bounds, c, out);
            }
        }
    } else {
        let (vertices, faces) = if let Some(b) = shape.as_cuboid() {
            b.to_trimesh()
        } else if let Some(hull) = shape.as_convex_polyhedron() {
            hull.to_trimesh()
        } else {
            return false;
        };
        for f in faces {
            put(out, f.map(|i| vertices[i as usize]));
        }
    }
    true
}
