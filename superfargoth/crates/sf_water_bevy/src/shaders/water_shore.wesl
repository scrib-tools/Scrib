// sf_water_bevy: the Swash shore maths kept as a library for the water level map (M3, M4; `shore-sim.md` "Today's
// build": the patches and the `SHORE` vertex path are retired, R1). Verbatim from Swash at commit `339d120`
// (MIT, Copyright (c) 2026 Zicore): `src/render/common.wgsl:5-29` (`domain_uv`, `domain_mask`, `sample_smooth`),
// `src/render/materials/water.wgsl:88-94` (`water_level_at`), `src/render/materials/sand.wgsl:126-133` (`bed_shape`)
// and `src/sim/sand/sample.wgsl:80-95` (`sandsim_splineQuick`). `shore_chop` is ours (Swash `water.wgsl:146` runs
// `ocean_displace` over its wind-wave FFT; ours runs our FFT cascades through the same `ocean_attenuation`).
// No entry point: the clipmap vertex and the map compose import from here.

import super::water_common::{WaterParams, cascade_scale, cascade_uv, displacement_level, displacement_weight};

// Swash `common.wgsl:5` (`DOMAIN_SIZE` is the square's side, ours from `water.shore_frame.z`).
fn shore_domain_uv(xz: vec2<f32>, domain: f32) -> vec2<f32> { return xz / domain + 0.5; }

// Swash `common.wgsl:7-10`.
fn shore_domain_mask(xz: vec2<f32>, domain: f32) -> f32 {
    let e = 0.5 * domain - max(abs(xz.x), abs(xz.y));
    return smoothstep(0.1, 3.0, e);
}

// Swash `common.wgsl:19-29`: B-spline filter in four bilinear taps.
fn sample_smooth(t: texture_2d<f32>, smp: sampler, uv: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(t));
    let p = uv * size - 0.5;
    let i = floor(p);
    let f = p - i;
    let f2 = f * f;
    let f3 = f2 * f;
    let w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
    let w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    let w3 = f3 / 6.0;
    let w2 = 1.0 - w0 - w1 - w3;
    let g0 = w0 + w1;
    let g1 = w2 + w3;
    let a = (i - 0.5 + w1 / g0) / size;
    let b = (i + 1.5 + w3 / g1) / size;
    return (textureSampleLevel(t, smp, vec2<f32>(a.x, a.y), 0.0) * g0.x + textureSampleLevel(t, smp, vec2<f32>(b.x, a.y), 0.0) * g1.x) * g0.y
         + (textureSampleLevel(t, smp, vec2<f32>(a.x, b.y), 0.0) * g0.x + textureSampleLevel(t, smp, vec2<f32>(b.x, b.y), 0.0) * g1.x) * g1.y;
}

// Swash `water.wgsl:88-94`.
fn water_level_at(surf: texture_2d<f32>, smp: sampler, xz: vec2<f32>, spacing: f32, domain: f32) -> vec2<f32> {
    let uv = shore_domain_uv(xz, domain);
    let lod = log2(spacing * f32(textureDimensions(surf).x) / domain);
    let fine = sample_smooth(surf, smp, uv).xy;
    if (lod <= 0.5) { return fine; }
    return mix(fine, textureSampleLevel(surf, smp, uv, lod).xy, smoothstep(0.5, 1.0, lod));
}

// Swash `sim/sand/sample.wgsl:80-95`: height of the B-spline alone in four filtered taps.
fn sandsim_splineQuick(height: texture_2d<f32>, samp: sampler, xz: vec2<f32>, domain: f32) -> f32 {
    let n = vec2<f32>(textureDimensions(height));
    let p = (xz / domain + 0.5) * n - 0.5;
    let i = floor(p);
    let f = p - i;
    let g = 1.0 - f;
    let w0 = g * g * g / 6.0;
    let w3 = f * f * f / 6.0;
    let w1 = 2.0 / 3.0 - 0.5 * f * f * (2.0 - f);
    let s0 = w0 + w1;
    let s1 = 1.0 - s0;
    let a = (i - 0.5 + w1 / s0) / n;
    let b = (i + 1.5 + w3 / s1) / n;
    return (textureSampleLevel(height, samp, a, 0.0).x * s0.x + textureSampleLevel(height, samp, vec2<f32>(b.x, a.y), 0.0).x * s1.x) * s0.y
         + (textureSampleLevel(height, samp, vec2<f32>(a.x, b.y), 0.0).x * s0.x + textureSampleLevel(height, samp, b, 0.0).x * s1.x) * s1.y;
}

// ours: Swash's far ground (`bed_farAt`, `sand.wgsl:18-22`, `FarMap.ground`) is the shore scene's bed texture,
// clamped to the square until the far ground beyond it is an input of the map.
fn shore_bed_far(far: texture_2d<f32>, smp: sampler, xz: vec2<f32>, domain: f32) -> f32 {
    return textureSampleLevel(far, smp, clamp(shore_domain_uv(xz, domain), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).x;
}

// Swash `render/materials/sand.wgsl:126-133`.
fn bed_shape(heights: texture_2d<f32>, far: texture_2d<f32>, smp: sampler, xz: vec2<f32>, domain: f32) -> f32 {
    let k = shore_domain_mask(xz, domain);
    if (k <= 0.0) { return shore_bed_far(far, smp, xz, domain); }
    let y = sandsim_splineQuick(heights, smp, xz, domain);
    if (k >= 1.0) { return y; }
    return mix(shore_bed_far(far, smp, xz, domain), y, k);
}

// ours: Swash `water.wgsl:146` calls `ocean_displace(oceanMove, oceanSmp, xz, spacing, ocean_attenuation(depth, 0.0, 1.0))`
// over its wind-wave FFT; ours runs our FFT cascades (`WaterParams` `sizes`/`phases`/`displacement`, `water_common.wesl`
// `displacement_weight`, `cascade_scale`) through the same attenuation (water-look doc 2.4). `xz` and `camera` are
// render-space world XZ (our cascades' frame). Returns the offset (Dx, h, Dz) scaled by `att`.
fn shore_chop(p: WaterParams, map: texture_2d_array<f32>, smp: sampler, xz: vec2<f32>, camera: vec2<f32>, att: vec4<f32>) -> vec3<f32> {
    let d = distance(xz, camera);
    var disp = vec3<f32>(0.0);
    let n = u32(p.misc.x);
    let px = f32(textureDimensions(map).x);
    for (var c = 0u; c < n; c += 1u) {
        let w = displacement_weight(p, c, d, px) * cascade_scale(c, p.waves.xy) * att[c];
        if (w > 0.0) {
            disp += w * textureSampleLevel(map, smp, cascade_uv(p, c, xz), i32(c), displacement_level(p, c, d, px)).xyz;
        }
    }
    let fade = 1.0 - smoothstep(p.misc.z * 0.75, p.misc.z, d);
    return disp * fade;
}
