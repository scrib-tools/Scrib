// Tree impostors, main pass: the pictures' colour and normal lit through Bevy's PbrInput, so shadows, clustered lights, fog
// and atmosphere are those of the meshes they follow.
//
// DEPTH_EQUAL_MAIN (`sf_lod_bevy::depth_equal_main_pass`, set with the pipeline state): the prepass decided which pixels are
// the tree's; this pass tests depth-equal and never discards. Without it, it decides itself.

import super::tree_impostor_common::{Card, Vertex, card_hole, card_sample, card_vertex, params};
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
    pbr.material.perceptual_roughness = params.look.z;
    pbr.material.metallic = 0.0;
    pbr.material.flags = STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = s.normal;
    pbr.N = s.normal;
    pbr.is_orthographic = view.clip_from_view[3].w == 1.0;
    pbr.V = calculate_view(in.world_position, pbr.is_orthographic);
    pbr.flags = mesh[in.layer_instance.y].flags;
    return main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
}
