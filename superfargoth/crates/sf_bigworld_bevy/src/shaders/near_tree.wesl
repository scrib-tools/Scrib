// The near trees in the wind, main pass: Bevy's `render/mesh.wesl` `vertex` (Bevy 0.20.0 as vendored in
// `superfargoth/vendor/bevy_pbr/src/render/mesh.wesl` l.33-98) without skinning and morph targets, moved by the wind. The
// normals stay. The fragment is the standard material's. RE-SYNC on every Bevy update.

import bevy_pbr::render::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::globals,
    view_transformations::position_world_to_clip,
};
import super::near_tree_common::near_move;

@vertex
fn vertex(vertex_in: Vertex, @if(TREE_WIND_PAINT) @location(10) wind_paint: vec4<f32>) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_in, vertex_in.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
@if(TREE_WIND_PAINT)
    let paint = wind_paint;
@else
    let paint = vec4<f32>(0.0);
    let at = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    out.world_position = vec4<f32>(at.xyz + near_move(world_from_local, vertex.position.y, paint, globals.time, false), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);

@if(VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex_in.instance_index);

@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;

@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, vertex_in.instance_index);

@if(VERTEX_COLORS)
    out.color = vertex.color;

@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;

@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_in.instance_index, world_from_local[3]);

    return out;
}
