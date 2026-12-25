// Tree impostors, camera prepass: the same cards as the main pass, and the one place where the picture's cut-out and the
// change from mesh to card are decided. The depth written is the rasterised one, never a `frag_depth`: the main pass tests
// it for equality. No shadow view comes here (`TreeImpostorMaterial::enable_shadows`).

import super::tree_impostor_common::{Card, Vertex, card_hole, card_sample, card_vertex};
@if(MOTION_VECTOR_PREPASS)
import bevy_pbr::prepass::bindings::previous_view_uniforms;
@if(MOTION_VECTOR_PREPASS)
import bevy_pbr::render::mesh_view_bindings::view;
@if(TREE_WIND)
import bevy_render::globals::Globals;

// As `near_tree_prepass.wesl`.
@if(TREE_WIND)
@group(0) @binding(1) var<uniform> globals: Globals;

@vertex
fn vertex(v: Vertex) -> Card {
@if(TREE_WIND)
    return card_vertex(v, vec2<f32>(globals.time, globals.time - globals.delta_time));
@else
    return card_vertex(v, vec2<f32>(0.0));
}

// The tree's normal, if this pixel is the tree's.
fn cut(in: Card) -> vec3<f32> {
    let s = card_sample(in);
    if card_hole(in.position, in.level, s.alpha) {
        discard;
    }
    return s.normal;
}

@if(PREPASS_FRAGMENT)
struct PrepassFragmentOutput {
    @if(NORMAL_PREPASS)
    @location(0) normal: vec4<f32>,
    @if(MOTION_VECTOR_PREPASS)
    @location(1) motion_vector: vec2<f32>,
}

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(in: Card) -> PrepassFragmentOutput {
    let n = cut(in);
    var out: PrepassFragmentOutput;
@if(NORMAL_PREPASS)
    out.normal = vec4<f32>(n * 0.5 + vec3<f32>(0.5), 1.0);
@if(MOTION_VECTOR_PREPASS) {
    let clip = view.unjittered_clip_from_world * in.world_position;
    var last = in.world_position.xyz;
@if(TREE_WIND)
    last += in.moved;
    // But for the wind static: last frame's position is this one, moved into last frame's render space on a floating-origin shift frame
    // (`origin_rebase`, vendored bevy_render), as `sf_lod_bevy`'s impostor_prepass.wesl.
    let previous = previous_view_uniforms.unjittered_clip_from_world * vec4<f32>(last + view.origin_rebase, 1.0);
    out.motion_vector = (clip.xy / clip.w - previous.xy / previous.w) * vec2<f32>(0.5, -0.5);
}
    return out;
}

@if(!PREPASS_FRAGMENT)
@fragment
fn fragment(in: Card) {
    let n = cut(in);
}
