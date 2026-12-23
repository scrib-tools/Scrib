//! The sheet's two meshes, in the frame of [`crate::sf_interaction::held_page`]: the page (+Y, its top edge towards +Z), and the
//! paper round it.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy_asset::RenderAssetUsages;
use bevy_math::{Isometry3d, Quat, Vec2, Vec3};
use bevy_mesh::{Indices, Mesh, PrimitiveTopology};
use sf_ui_bevy::page::Page;

/// How far the page lies over the paper, metres: more than the depth of a pixel at reading distance.
const OVER_M: f32 = 0.0003; // tunables: const (two faces that must not share a plane)

/// Where the page lies on a sheet this thick.
pub fn pose(thickness: f32) -> Isometry3d {
    Isometry3d::new(Vec3::Y * (thickness + OVER_M), Quat::from_rotation_y(PI) * Quat::from_rotation_x(-FRAC_PI_2))
}

/// The page itself, its picture upright for the reader.
pub fn front(page: &Page) -> Mesh {
    let uvs = [Vec2::ZERO, Vec2::Y, Vec2::ONE, Vec2::X];
    let normal = page.pose.rotation * Vec3::Z;
    quads(&[(uvs.map(|uv| page.point(uv)), normal)], &uvs)
}

/// The back and the edges, and the paper under the page.
pub fn back(size: Vec2, thickness: f32) -> Mesh {
    let half = Vec3::new(0.5 * size.x, 0.5 * thickness, 0.5 * size.y);
    let face = |n: Vec3, u: Vec3| {
        let v = n.cross(u);
        let corner = |x: f32, y: f32| (n + u * x + v * y) * half + Vec3::Y * half.y;
        ([corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)], n)
    };
    let faces = [face(Vec3::NEG_Y, Vec3::X), face(Vec3::Y, Vec3::Z), face(Vec3::X, Vec3::Y), face(Vec3::NEG_X, Vec3::Z), face(Vec3::Z, Vec3::X), face(Vec3::NEG_Z, Vec3::Y)];
    quads(&faces, &[Vec2::Y, Vec2::ONE, Vec2::X, Vec2::ZERO])
}

/// Flat quads, their corners counter-clockwise seen from their normal's side.
fn quads(faces: &[([Vec3; 4], Vec3)], uvs: &[Vec2; 4]) -> Mesh {
    let mut indices: Vec<u32> = Vec::with_capacity(faces.len() * 6);
    for first in (0..).step_by(4).take(faces.len()) {
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    let corners = |of: fn(&([Vec3; 4], Vec3), usize) -> Vec3| faces.iter().flat_map(|f| [0, 1, 2, 3].map(|i| of(f, i).to_array())).collect::<Vec<_>>();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, corners(|f, i| f.0[i]))
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, corners(|f, _| f.1))
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, faces.iter().flat_map(|_| uvs.map(|uv| uv.to_array())).collect::<Vec<_>>())
        .with_inserted_indices(Indices::U32(indices))
}
