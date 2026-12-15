// Object-terrain blending (terrain.md "Object-terrain blending", vendored bevy_pbr patch "TB"):
// where a flagged mesh meets the ground, its lighting inputs become the ground's own (the same
// layers, normal, roughness and AO `terrain.wesl` shades with), before lighting, so nothing is
// darkened and no light is applied twice. Height band and lerp before lighting after
// bad3p/TerrainBlending (MIT); the normal's wider band is a fillet. The layers are projected along the
// axes of the mesh's own geometric normal (`terrain_surface`'s `n_proj`): no streaks down a wall.
//
// Linked by `bevy_pbr` `render/pbr.wesl` under the def `TERRAIN_BLEND`, which also moves the
// bindings of `common.wesl` to the view's group 0. `P_BLEND` (params.rs): x band (m), y normal
// band (m), z edge noise amplitude (m), w maximum distance (m). `P_BLEND_EDGE`: x edge noise cells
// over the 1024 m origin torus (a power of two), y share of the maximum distance where the fade starts.

import super::common::{
    HEIGHT_LEVELS, P_BLEND, P_BLEND_EDGE, base_reflectance, height_bilinear, height_level, origin_y, pf, shade_levels, shade_normal, world_xz,
};
import super::surface::{terrain_surface, value_noise};
import bevy_pbr::render::{
    mesh_types::MESH_FLAGS_TERRAIN_BLEND_BIT,
    mesh_view_bindings::view,
    pbr_lighting::perceptualRoughnessToRoughness,
    pbr_types::{
        PbrInput, STANDARD_MATERIAL_FLAGS_UNLIT_BIT, STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS,
        STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE, STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK,
        STANDARD_MATERIAL_FLAGS_ALPHA_MODE_ALPHA_TO_COVERAGE,
    },
};
@if(SCREEN_SPACE_AMBIENT_OCCLUSION)
import bevy_pbr::render::mesh_view_bindings::screen_space_ambient_occlusion_texture;
@if(SCREEN_SPACE_AMBIENT_OCCLUSION)
import bevy_pbr::ssao::utils::ssao_multibounce;

/// `a` turned toward `b` by `t`. Opposite normals cancel half way (a flat underside just over flat ground): `a` stays, never NaN.
fn mix_normal(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
    let m = mix(a, b, t);
    let l2 = dot(m, m);
    return select(a, m * inverseSqrt(max(l2, 1e-8)), l2 > 1e-8);
}

/// 1 at the ground and below, 0 from `band` meters up (a zero band is a hard edge).
fn blend_weight(d: f32, band: f32) -> f32 {
    return 1.0 - smoothstep(0.0, max(band, 1e-4), d);
}

/// `StandardMaterial`'s fragment, after decals, before surface weather and lighting. Called in
/// uniform control flow: the derivatives come first, before any branch.
fn apply_terrain_blend_standard(pbr: ptr<function, PbrInput>) {
    let p = (*pbr).world_position.xyz;
    // The terrain's own texture coordinates: continuous across origin moves.
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    if ((*pbr).flags & MESH_FLAGS_TERRAIN_BLEND_BIT) == 0u {
        return;
    }
    let flags = (*pbr).material.flags;
    let alpha = flags & STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
    if (flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u
        || (alpha != STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE
            && alpha != STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK
            && alpha != STANDARD_MATERIAL_FLAGS_ALPHA_MODE_ALPHA_TO_COVERAGE) {
        return;
    }
    let blend = pf(P_BLEND);
    let dist = distance(view.world_position, p);
    if dist >= blend.w {
        return;
    }
    let xz = p.xz;
    let level = height_level(xz, 0u, 0, 1);
    if level >= HEIGHT_LEVELS {
        return;
    }
    let wxz = world_xz(xz);
    let wpos = vec3<f32>(wxz.x, p.y + origin_y(), wxz.y);
    let above = wpos.y - height_bilinear(xz, level);
    if above >= max(blend.x, blend.y) + blend.z {
        return;
    }
    let shape = pf(P_BLEND_EDGE);
    let edge = value_noise(wxz * (shape.x / 1024.0), i32(shape.x)) * 2.0 - 1.0;
    let d = above + edge * blend.z;
    let fade = 1.0 - smoothstep(shape.y * blend.w, blend.w, dist);
    let w = blend_weight(d, blend.x) * fade;
    let wn = max(blend_weight(d, blend.y) * fade, w);
    if wn <= 0.0 {
        return;
    }

    let lod = f32(level);
    let shade = shade_levels(xz, lod);
    let n_ground = shade_normal(xz, shade);
    var n = mix_normal((*pbr).N, n_ground, wn);
    if w > 0.0 {
        let s = terrain_surface(xz, wpos, dpx, dpy, n_ground, normalize((*pbr).world_normal), dist, lod, shade, false);
        n = mix_normal(n, s.n, w);
        let alpha_value = (*pbr).material.base_color.a;
        (*pbr).material.base_color = vec4<f32>(mix((*pbr).material.base_color.rgb, s.albedo, w), alpha_value);
        let roughness = clamp(mix((*pbr).material.perceptual_roughness, s.roughness, w), 0.045, 1.0);
        (*pbr).material.perceptual_roughness = roughness;
        (*pbr).material.metallic = mix((*pbr).material.metallic, 0.0, w);
        (*pbr).material.reflectance = mix((*pbr).material.reflectance, vec3<f32>(base_reflectance()), w);
        // The ground's occlusion as `terrain.wesl` applies it, never multiplied onto the mesh's.
        var visibility = s.ao;
        var diffuse_occlusion = vec3<f32>(s.ao);
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) {
        let ssao = textureLoad(screen_space_ambient_occlusion_texture, vec2<i32>((*pbr).frag_coord.xy - view.main_pass_viewport.xy), 0i).r;
        diffuse_occlusion = min(diffuse_occlusion, ssao_multibounce(ssao, s.albedo));
        visibility = min(visibility, ssao);
}
        let n_dot_v = max(dot(n, (*pbr).V), 1e-4);
        let a = perceptualRoughnessToRoughness(roughness);
        let specular = saturate(pow(n_dot_v + visibility, exp2(-16.0 * a - 1.0)) - 1.0 + visibility);
        (*pbr).diffuse_occlusion = mix((*pbr).diffuse_occlusion, diffuse_occlusion, w);
        (*pbr).specular_occlusion = mix((*pbr).specular_occlusion, specular, w);
    }
    (*pbr).N = n;
}
