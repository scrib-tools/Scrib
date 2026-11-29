// sf_water_bevy: the key light's visibility at a point, for passes that are not a mesh draw (the
// underwater post, U5d; the shafts, U6): Bevy's cascaded shadow map and the light's texture (the
// cloud shadow cookie), bound by the pass itself. Its own module (not `water_common.wesl`): it
// imports `bevy_pbr`'s light types, which the compute passes importing `water_common` must not need.
// Spec `water-caustics.md` "Apply" (V_csm), `water-shafts.md` (`csm_at`, `cookie_at`).

import bevy_pbr::render::mesh_view_types::{DirectionalLight, DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT};

// The light's cascaded shadow map at render-space `p`, `fwd` metres along the view's forward axis:
// one compare tap, no PCF, 1 past the cascades or with the light's shadows off. The rule of
// `sf_atmos_bevy`'s `csm_visibility` (`sun_visibility.wesl`), copied (no dependency on that crate):
// the cascade whose `far_bound` holds `fwd`, the light's depth bias along `to_light`.
fn csm_at(light: DirectionalLight, shadow_maps: texture_depth_2d_array, shadow_sampler: sampler_comparison, p: vec3<f32>, to_light: vec3<f32>, fwd: f32) -> f32 {
    if (light.flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u {
        return 1.0;
    }
    for (var c = 0u; c < light.num_cascades; c += 1u) {
        if fwd < light.cascades[c].far_bound {
            let bias = light.shadow_depth_bias * to_light;
            let clip = light.cascades[c].clip_from_world * vec4(p + bias, 1.0);
            let ndc = clip.xyz / clip.w;
            if any(abs(ndc.xy) > vec2(1.0)) || ndc.z < 0.0 || ndc.z > 1.0 {
                return 1.0;
            }
            let uv = ndc.xy * vec2(0.5, -0.5) + 0.5;
            let layer = i32(light.depth_texture_base_index + c);
            return textureSampleCompareLevel(shadow_maps, shadow_sampler, uv, layer, ndc.z);
        }
    }
    return 1.0;
}

// The light texture's uv at render-space `p` (Bevy's `DirectionalLightTexture` rule, vendored
// `pbr_lighting.wesl` and `clustered.rs`: `local_from_world` the affine inverse of the light's
// transform, `uv = local.xy * (-0.5, 0.5) + 0.5`); `tiled` wraps it, else a point outside 0..1 gets
// none (x = -1). U6a adds its CPU twin (`sf_water::shafts::cookie_uv`).
fn cookie_uv(local_from_world: mat4x4<f32>, tiled: bool, p: vec3<f32>) -> vec2<f32> {
    let local = (local_from_world * vec4(p, 1.0)).xyz;
    let uv = local.xy * vec2(-0.5, 0.5) + 0.5;
    if tiled {
        return uv - floor(uv);
    }
    if all(clamp(uv, vec2(0.0), vec2(1.0)) == uv) {
        return uv;
    }
    return vec2(-1.0);
}

// The light texture's transmission at `p` (`.r`, as Bevy reads it): 0 outside an untiled texture.
fn cookie_at(local_from_world: mat4x4<f32>, tiled: bool, tex: texture_2d<f32>, s: sampler, p: vec3<f32>) -> f32 {
    let uv = cookie_uv(local_from_world, tiled, p);
    if uv.x < 0.0 {
        return 0.0;
    }
    return textureSampleLevel(tex, s, uv, 0.0).r;
}
