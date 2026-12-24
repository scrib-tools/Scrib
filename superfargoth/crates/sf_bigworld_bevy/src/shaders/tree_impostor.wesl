// Tree impostors, main pass: the pictures' colour and normal lit through Bevy's PbrInput, so shadows, clustered lights, fog
// and atmosphere are those of the meshes they follow.
//
// DEPTH_EQUAL_MAIN (`sf_lod_bevy::depth_equal_main_pass`, set with the pipeline state): the prepass decided which pixels are
// the tree's; this pass tests depth-equal and never discards. Without it, it decides itself.

import super::tree_impostor_common::{Card, Vertex, card_hole, card_sample, card_vertex, params, species};
import bevy_pbr::render::{
    pbr_types::{PbrInput, pbr_input_new, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing, calculate_view},
    mesh_bindings::mesh,
    mesh_view_bindings::view,
};

@vertex
fn vertex(v: Vertex) -> Card {
    return card_vertex(v);
}

// One of the normals whose mean the pictures hold: on the cone around it whose mean is just as long, turned by the texel of the
// picture, so it stays with the tree. The light of the mean is not the mean of the lights: leaves that look every way would answer
// as one that faces the camera.
fn one_normal(in: Card, mean: vec3<f32>, agree: f32) -> vec3<f32> {
    let texel = vec3<u32>(vec2<u32>(max(in.uv01.xy, vec2<f32>(0.0)) * f32(params.atlas.z)), in.frames.x);
    // A hash after pcg3d.
    // tunables: const (a hash and a full turn)
    var h = texel * 1664525u + 1013904223u;
    h.x += h.y * h.z;
    h.y += h.z * h.x;
    h.x += h.y * (h.z ^ (h.z >> 16u));
    let angle = 6.2831853 * f32(h.x >> 16u) / 65536.0;
    let side = normalize(cross(mean, select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(mean.y) > 0.9)));
    let aside = side * cos(angle) + cross(mean, side) * sin(angle);
    return normalize(agree * mean + sqrt(max(1.0 - agree * agree, 0.0)) * aside);
}

@fragment
fn fragment(in: Card) -> @location(0) vec4<f32> {
    let s = card_sample(in);
@if(!DEPTH_EQUAL_MAIN) {
    if card_hole(in.position, in.level, s.alpha) {
        discard;
    }
}
    if params.atlas.w != 0u {
        return vec4<f32>(s.albedo, 1.0);
    }

    var pbr: PbrInput = pbr_input_new();
    pbr.material.base_color = vec4<f32>(s.albedo, 1.0);
    let tree = species[in.layer_instance.x];
    // Light is linear in all but the roughness.
    let look = mix(tree.bark, tree.leaf, s.leaf);
    pbr.material.perceptual_roughness = look.x;
    pbr.material.reflectance = vec3<f32>(look.y);
    // Read under STANDARD_MATERIAL_DIFFUSE_TRANSMISSION only (`TreeImpostorKey`).
    pbr.material.diffuse_transmission = look.z;
    pbr.material.thickness = look.w;
    pbr.material.metallic = 0.0;
    pbr.material.flags = STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    let normal = select(s.normal, one_normal(in, s.normal, s.agree), params.look.z > 0.0);
    pbr.world_normal = normal;
    pbr.N = normal;
    pbr.is_orthographic = view.clip_from_view[3].w == 1.0;
    pbr.V = calculate_view(in.world_position, pbr.is_orthographic);
    pbr.flags = mesh[in.layer_instance.y].flags;
    return main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
}
