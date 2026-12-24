//! A piece of a model as cloth.

use bevy_math::Vec3;
use bevy_mesh::{Mesh, VertexAttributeValues};
use sf_cloth::ClothFit;

use crate::ATTRIBUTE_CLOTH;

/// Makes `mesh` drawable as cloth: gives its vertices their place on the flat sheet through them ([`sf_cloth::fit`], which says what
/// `top` and `front` are). Its tangents go: a cloth has no normal map. The mesh must be finely enough divided to bend.
pub fn fit_mesh(mesh: &mut Mesh, top: Vec3, front: Vec3) -> Result<ClothFit, String> {
    let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return Err("a mesh without positions".into());
    };
    let (fit, cloth) = sf_cloth::fit(positions, top, front)?;
    mesh.insert_attribute(ATTRIBUTE_CLOTH, cloth);
    mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
    Ok(fit)
}
