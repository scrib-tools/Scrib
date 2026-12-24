// sf_cloth_bevy: the cloth prepass and shadow vertex stage (cloth.md "Drawing"; `ClothMaterial`,
// `MaterialExtension::{prepass_vertex_shader, deferred_vertex_shader}`).
//
// Bevy's `bevy_pbr` `prepass/prepass.wesl` `vertex` (Bevy 0.20.0 as vendored in `superfargoth/vendor/bevy_pbr/src/prepass/prepass.wesl`)
// with the main pass's shape, from the same functions. The motion vector has the cloth's own motion (last frame's wind and time) and that of
// what it hangs on (last frame's transform). RE-SYNC on every Bevy update.

import bevy_pbr::{
    prepass::io::{Vertex, VertexOutput, decompress_vertex},
    render::{
        mesh_functions,
        view_transformations::position_world_to_clip,
    },
};
import bevy_render::globals::Globals;
import super::cloth_common::{cloth_air_now, cloth_air_then, cloth_near_now, cloth_near_then, cloth_place, cloth_position, cloth_side, cloth_vertex};

// Every prepass view, shadow views included, has Bevy's globals here (`superfargoth/vendor/bevy_pbr/src/prepass/mod.rs`
// `PrepassPipeline` layouts); no WESL module of Bevy declares it for the prepass.
@group(0) @binding(1) var<uniform> globals: Globals;

@vertex
fn vertex(vertex_in: Vertex, @location(10) cloth: vec3<f32>) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_in, vertex_in.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    let tag = mesh_functions::get_tag(vertex_in.instance_index);
    let place = cloth_place(world_from_local);
    let air = cloth_air_now(place, tag, globals.time);

@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS) {
    let at = cloth_vertex(cloth, place, air, cloth_near_now(tag));
    out.world_position = vec4<f32>(at.position, 1.0);
    out.world_normal = cloth_side(vertex.normal, at.normal);
}
@if(!(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS)) {
    out.world_position = vec4<f32>(cloth_position(cloth, place, air, cloth_near_now(tag)), 1.0);
}
    out.position = position_world_to_clip(out.world_position.xyz);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0); // Clamp depth to avoid clipping
}

@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;

@if(VERTEX_COLORS)
    out.color = vertex.color;

@if(MOTION_VECTOR_PREPASS) {
    let place_then = cloth_place(mesh_functions::get_previous_world_from_local(vertex_in.instance_index));
    let air_then = cloth_air_then(place_then, tag, globals.time - globals.delta_time);
    out.previous_world_position = vec4<f32>(cloth_position(cloth, place_then, air_then, cloth_near_then(tag)), 1.0);
}

@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;

@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_in.instance_index, world_from_local[3]);

    return out;
}
