// Tree impostors, main pass: the pictures' colour and normal lit through Bevy's PbrInput, so shadows, clustered lights, fog
// and atmosphere are those of the meshes they follow.
//
// DEPTH_EQUAL_MAIN (`sf_lod_bevy::depth_equal_main_pass`, set with the pipeline state): the prepass decided which pixels are
// the tree's; this pass tests depth-equal and never discards. Without it, it decides itself.

import super::tree_impostor_common::{Card, Vertex, card_hole, card_sample, card_vertex, params, shade_atlas, shade_sampler, species};
import super::packed_instance::turned_back;
@if(TREE_WIND)
import bevy_pbr::render::mesh_view_bindings::globals;
// Surface weather (surface-weather.md), as `sf_lod_bevy`'s far pictures: class FAR, wetness only.
@if(SURFACE_WEATHER && TREE_WET)
import sf_surface_bevy::view::{apply_surface_weather, surface_input_of};
@if(SURFACE_WEATHER && TREE_WET)
import sf_surface_bevy::layer::CLASS_FAR;
import bevy_pbr::render::{
    pbr_types::{PbrInput, pbr_input_new, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing, calculate_view},
    mesh_bindings::mesh,
    mesh_types::MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{lights, view},
};

@vertex
fn vertex(v: Vertex) -> Card {
@if(TREE_WIND)
    return card_vertex(v, vec2<f32>(globals.time, globals.time - globals.delta_time));
@else
    return card_vertex(v, vec2<f32>(0.0));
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

// How much of a directional light's way to this pixel its own tree leaves open (`sf_lod::shade::opening`), weighted by the lights'
// strength: a material has one factor for all of them.
fn crown_opening(in: Card) -> f32 {
    let n = f32(params.atlas.x);
    let half_texel = 0.5 * n / f32(textureDimensions(shade_atlas).x);
    let uvs = array<vec2<f32>, 3>(in.uv01.xy, in.uv01.zw, in.uv2);
    var kept = vec4<f32>(0.0);
    for (var i = 0u; i < 3u; i += 1u) {
        let frame = in.frames[i];
        let cell = vec2<f32>(f32(frame % params.atlas.x), f32(frame / params.atlas.x));
        let uv = (cell + clamp(uvs[i], vec2<f32>(half_texel), vec2<f32>(1.0 - half_texel))) / n;
        kept += in.weights[i] * textureSample(shade_atlas, shade_sampler, uv, in.layer_instance.x);
    }
    // tunables: const (packing: `sf_lod::shade::STEEPEST`)
    let change = (kept.xyz * 2.0 - 1.0) * 2.0;
    var open = 0.0;
    var all = 0.0;
    for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
        let light = &lights.directional_lights[i];
        let sun = turned_back(in.turn, (*light).direction_to_light);
        let strength = (*light).color.r + (*light).color.g + (*light).color.b;
        open += strength * saturate(kept.w + dot(change, sun - vec3<f32>(0.0, 0.5, 0.0)));
        all += strength;
    }
    return select(1.0, open / all, all > 0.0);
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
@if(SURFACE_WEATHER && TREE_WET)
    apply_surface_weather(&pbr, surface_input_of(pbr, CLASS_FAR));
@if(CROWN_SHADE) {
    pbr.directional_shadow_factor = crown_opening(in);
    // Light through a leaf is shaded as the light on it.
    pbr.flags |= MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT;
}
    return main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
}
