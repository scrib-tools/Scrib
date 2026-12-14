// The translucent media volume (render-order.md rule 1, BG-16): what an opaque pixel at each
// slice's far boundary gets from Bevy's `render_sky` (the aerial perspective) and the fog
// composite (froxels, then the analytic layers), so a blended surface drawn after both fogs itself
// with one fetch (`sf_render_order_bevy::translucent_fog` `froxel_fog_lookup`). Hillaire 2020
// (EGSR, section 5.4): the aerial perspective volume applied to translucents, in-scatter in RGB,
// the mean transmittance in A. CPU twin: `sf_atmos::translucent::media_texel` (change both
// together).
//
// The slices continue the froxels' exponential slicing past their far end to `reach`: texel `s`
// holds the medium to `near (reach / near)^((s + 1) / slices)`. Not in it (named limits): the
// ground-fog banks' noise, clouds and rain curtains in front of a translucent, the sun-visibility /
// light-shaft mask on its haze; past `reach` the last slice holds.

import bevy_pbr::atmosphere::bindings::view;
import bevy_pbr::atmosphere::bruneton_functions::sample_transmittance_lut_segment;
import bevy_pbr::atmosphere::functions::{sample_aerial_view_lut, get_view_position, uv_to_ray_direction};
import bevy_render::view::apply_hdr_ceiling;
import super::fog::fog_phase;
import super::froxel_common::{Froxels, froxel_fog, fog_column};

// Field order is the layout: it matches `MediaUniform` (render.rs).
struct Media {
    // The first slice boundary (the froxels' `near`), m.
    near: f32,
    // The last slice boundary, m.
    reach: f32,
    // Slices (the froxels' plus the far ones), as a float.
    slices: f32,
    // `sky.translucent_fog.far_media`: 1 the whole medium; 0 the froxels alone (the A/B arm).
    far_media: u32,
};

@group(1) @binding(0) var<uniform> fx: Froxels;
// The froxels' integrated volume (rgb in-scatter, pre-exposed; a transmittance).
@group(1) @binding(1) var froxel_volume: texture_3d<f32>;
@group(1) @binding(2) var froxel_sampler: sampler;
// `fog_light.wesl`: sky fill (texel 0), key light seen (1), its direction (2).
@group(1) @binding(3) var fog_light: texture_2d<f32>;
@group(1) @binding(4) var<uniform> slicing: Media;
// The shared `TranslucentFog` volume: rgb in-scatter (pre-exposed), a transmittance.
@group(1) @binding(5) var media_out: texture_storage_3d<rgba16float, write>;

// One texel per invocation; the dispatch is [tiles x / 8, tiles y / 8, slices].
@compute @workgroup_size(8, 8, 1)
fn media(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(media_out);
    if id.x >= size.x || id.y >= size.y || id.z >= size.z {
        return;
    }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size.xy);
    let d = slicing.near * pow(slicing.reach / slicing.near, (f32(id.z) + 1.0) / slicing.slices);
    let far_media = slicing.far_media != 0u;
    let rd = uv_to_ray_direction(uv);

    var medium = vec4(0.0, 0.0, 0.0, 1.0);
    if far_media && fx.fog.enabled != 0u {
        // The fog column as the composite draws it (the froxels to their far end, the analytic
        // layers past it), the banks unmodulated (ratio 0) and the sun unmasked.
        let ro_c = view.world_position - fx.planet_center;
        let r_fog = length(ro_c);
        let mu_fog = dot(ro_c / r_fog, rd);
        let key_seen = textureLoad(fog_light, vec2(1, 0), 0).rgb;
        let key_dir = textureLoad(fog_light, vec2(2, 0), 0).xyz;
        let ambient = textureLoad(fog_light, vec2(0, 0), 0).rgb * fx.fog.ambient;
        let src = fx.fog.albedo * (key_seen * fog_phase(fx.fog.phase_g, dot(rd, key_dir)) + ambient) * view.exposure;
        medium = fog_column(fx, froxel_volume, froxel_sampler, uv, fx.fog, r_fog - fx.inner_radius, mu_fog, 0.0, src, d);
    } else if fx.enabled != 0u {
        // The froxels alone, held at their far end (no fog layers, or the A/B arm).
        medium = froxel_fog(fx, froxel_volume, froxel_sampler, uv, min(d, fx.far));
    }
    if far_media {
        // Behind the fog, the aerial perspective as `render_sky` draws a geometry pixel at `d`.
        let world_pos = get_view_position();
        let mu = dot(rd, normalize(world_pos));
        let aerial = apply_hdr_ceiling(sample_aerial_view_lut(uv, d) * view.exposure);
        let t = sample_transmittance_lut_segment(length(world_pos), mu, d);
        medium = vec4(medium.rgb + medium.a * aerial, medium.a * (t.r + t.g + t.b) / 3.0);
    }
    textureStore(media_out, vec3<i32>(id), medium);
}
