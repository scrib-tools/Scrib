// sf_cloth_bevy: the cloth main pass vertex stage (cloth.md "Drawing"; `ClothMaterial`, `MaterialExtension::vertex_shader`). The
// fragment stage stays `StandardMaterial`'s: both sides, light through it.
//
// Bevy's `bevy_pbr` `render/mesh.wesl` `vertex` (Bevy 0.20.0 as vendored in `superfargoth/vendor/bevy_pbr/src/render/mesh.wesl`) without
// skinning, morph targets and tangents (a cloth has no normal map); the position and the normal are the bent cloth's. RE-SYNC on every Bevy
// update.

import bevy_pbr::render::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::globals,
    view_transformations::position_world_to_clip,
};
import super::cloth_common::{cloth_air_now, cloth_near_now, cloth_place, cloth_side, cloth_vertex};

@vertex
fn vertex(vertex_in: Vertex, @location(10) cloth: vec3<f32>) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_in, vertex_in.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    let place = cloth_place(world_from_local);
    let tag = mesh_functions::get_tag(vertex_in.instance_index);
    let air = cloth_air_now(place, tag, globals.time);
    let at = cloth_vertex(cloth, place, air, cloth_near_now(tag));
    out.world_position = vec4<f32>(at.position, 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);

@if(VERTEX_NORMALS)
    out.world_normal = cloth_side(vertex.normal, at.normal);

@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;

@if(VERTEX_COLORS)
    out.color = vertex.color;

@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;

@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_in.instance_index, world_from_local[3]);

    return out;
}
