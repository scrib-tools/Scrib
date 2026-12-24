// The near trees in the wind, prepass and shadow maps: Bevy's `prepass/prepass.wesl` `vertex` (Bevy 0.20.0 as vendored in
// `superfargoth/vendor/bevy_pbr/src/prepass/prepass.wesl` l.68-173) without skinning and morph targets, moved exactly as in
// the main pass (`near_tree.wesl`), and a motion vector that holds the tree's own motion. The fragment is the standard
// material's. RE-SYNC on every Bevy update.

import bevy_pbr::{
    prepass::io::{Vertex, VertexOutput, decompress_vertex},
    render::{mesh_functions, view_transformations::position_world_to_clip},
};
import bevy_render::globals::Globals;
import super::near_tree_common::near_move;

// Every prepass view layout binds Bevy's globals here, no Bevy module declares it for the prepass
// (`sf_groundcover_bevy`'s `groundcover_prepass.wesl` found it).
@group(0) @binding(1) var<uniform> globals: Globals;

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
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0); // Clamp depth to avoid clipping
}

@if(VERTEX_UVS_A)
    out.uv = vertex.uv;

@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;

@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
@if(VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex_in.instance_index);

@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, vertex_in.instance_index);
}

@if(VERTEX_COLORS)
    out.color = vertex.color;

@if(MOTION_VECTOR_PREPASS) {
    let prev_model = mesh_functions::get_previous_world_from_local(vertex_in.instance_index);
    let prev_at = mesh_functions::mesh_position_local_to_world(prev_model, vec4<f32>(vertex.position, 1.0));
    // Both fields are around this frame's origin, so the move is taken at this frame's place.
    let prev_move = near_move(world_from_local, vertex.position.y, paint, globals.time - globals.delta_time, true);
    out.previous_world_position = vec4<f32>(prev_at.xyz + prev_move, 1.0);
}

@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;

@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_in.instance_index, world_from_local[3]);

    return out;
}
