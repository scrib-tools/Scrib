// The far weather's volume, read (weather/fog.md "Far weather as its own term"; BG-291, BG-293): rain
// curtains and fog by location, marched per fog tile by `far_weather_march.wesl` with no scene depth.
// Solid pixels (the composite, at their own depth) and blended ones (the translucent media pass, at
// each slice's distance) call `medium_to`, the only reader. CPU twin: `sf_atmos::far_weather`.
//
// The texture stacks two halves of N slices in z: (light with the haze in front of it, pre-exposed;
// transmittance), then (the key light's share of that haze; distance × absorbed share). Slice `s`
// holds the column to `far_slice_end(s)`; the slices are quadratic in distance, as the march's samples.

import super::fog::Fog;
import super::froxel_common::{Froxels, fog_column, cloud_in_fog};

// Where the march starts (m): the near rain and fog are the camera's own. `sf_atmos::storm::STORM_T0`.
const FAR_T0: f32 = 32.0; // tunables: const (twin of sf_atmos::storm::STORM_T0)

struct FarColumn {
    light: vec3<f32>,
    transmittance: f32,
    key_haze: vec3<f32>,
    // The absorbed share's mean distance.
    dist: f32,
};

fn far_slice_end(s: u32, slices: u32, reach: f32) -> f32 {
    let u = f32(s + 1u) / f32(slices);
    return FAR_T0 + (reach - FAR_T0) * u * u;
}

// The far weather between the camera and `d` along screen `uv`'s ray; `reach` 0: none.
fn far_weather_at(volume: texture_3d<f32>, samp: sampler, uv: vec2<f32>, reach: f32, d: f32) -> FarColumn {
    if reach <= FAR_T0 || d <= FAR_T0 {
        return FarColumn(vec3(0.0), 1.0, vec3(0.0), d);
    }
    let depth = f32(textureDimensions(volume).z);
    let n = 0.5 * depth;
    let c = sqrt(saturate((d - FAR_T0) / (reach - FAR_T0))) * n;
    // Texel centres only: the halves never filter into each other.
    let z = clamp(c - 0.5, 0.5, n - 0.5);
    let k = saturate(c);
    let a = textureSampleLevel(volume, samp, vec3(uv, z / depth), 0.0);
    let b = textureSampleLevel(volume, samp, vec3(uv, (z + n) / depth), 0.0);
    let opacity = 1.0 - a.a;
    let dist = select(d, min(b.a / max(opacity, 1e-6), d), opacity > 1e-4);
    return FarColumn(a.rgb * k, 1.0 - opacity * k, b.rgb * k, dist);
}

// The medium from the camera to `dist`: the fog column with the far weather inside it, the fog to its
// mean distance in front of it (`split` false, `--off cloudfog`: all of it). `v_atmo`: the lit share
// of the haze in front of the curtain. The other arguments are `fog_column`'s; `fog.enabled` 0: no fog.
fn medium_to(fx: Froxels, froxels: texture_3d<f32>, samp: sampler, far_volume: texture_3d<f32>, valley: texture_3d<f32>, uv: vec2<f32>, fog: Fog, h_cam: f32, mu: f32, ratio: f32, src: vec3<f32>, reach: f32, v_atmo: f32, split: bool, dist: f32) -> vec4<f32> {
    var full = vec4(0.0, 0.0, 0.0, 1.0);
    if fog.enabled != 0u {
        full = fog_column(fx, froxels, samp, valley, uv, fog, h_cam, mu, ratio, src, dist);
    }
    let far = far_weather_at(far_volume, samp, uv, reach, dist);
    if far.transmittance > 0.9999 {
        return full;
    }
    var front = full;
    if split && fog.enabled != 0u {
        front = fog_column(fx, froxels, samp, valley, uv, fog, h_cam, mu, ratio, src, far.dist);
    }
    let light = max(far.light - (1.0 - v_atmo) * far.key_haze, vec3(0.0));
    return cloud_in_fog(full, front, vec4(light, far.transmittance));
}
