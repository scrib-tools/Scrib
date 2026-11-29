// sf_water_bevy: the underwater light shafts' volume (spec `water-shafts.md` "U6: froxel shafts",
// slice U6b1). A camera froxel grid of its own (exponential slices from the eye, the layout of
// `sf_atmos::froxel`), run on a view under or split by the water (`shafts.rs`):
// - `inject` (default): per froxel, the key light the water scatters toward the eye,
//   `σ_s · e_key · φ(cos θ) · exp(−σ_t Kd z) · V · M` × exposure (`V` its CSM × cloud cookie, `M`
//   the caustics at the froxel's depth, `φ` = 4π × Henyey-Greenstein), 0 in the air above the
//   surface; then the temporal reprojection with a 3×3 clipped history (as `sf_atmos_bevy`
//   `froxel_inject.wesl`).
// - `integrate` (`INTEGRATE`): per column, front to back, Hillaire's step per channel with the
//   body's spectral `σ_t`; texel `s` holds the light from the eye to slice `s`'s far edge.
// CPU twin: `sf_water::shafts` (`column`, `phase_n`, `water_or_air`); the slice maps, the hash and
// the clip are `sf_atmos::froxel`'s (keep in step).

@if(!INTEGRATE) import super::water_common::{WaterParams, waterline_s, caustics_at, caustics_fade, caustics_view_fade, cascade_phase, cascade_uv};
@if(!INTEGRATE) import super::water_light::{csm_at, cookie_at};
@if(!INTEGRATE) import bevy_pbr::render::mesh_view_types::Lights;

// Field order is the layout: it matches `ShaftsUniform` (shafts.rs).
struct Shafts {
    // Unjittered: the ray and the reprojection agree (spec "When").
    world_from_clip: mat4x4<f32>,
    prev_clip_from_world: mat4x4<f32>,
    // The key light's `local_from_world` (its texture, the cloud cookie; Bevy's rule).
    cookie_from_world: mat4x4<f32>,
    camera: vec3<f32>,
    exposure: f32,
    prev_camera: vec3<f32>,
    near: f32,
    forward: vec3<f32>,
    far: f32,
    // Render-space shift of the floating origin since last frame (added to reproject).
    origin_shift: vec3<f32>,
    history: f32,
    // Tiles across, down, slices (as floats).
    size: vec3<f32>,
    history_valid: u32,
    // This frame's sample offset inside each froxel, 0..1 (`sf_atmos::froxel::frame_jitter`).
    jitter: vec3<f32>,
    // Bit 0: per-froxel rotation of the offset, history read at the froxel centre; bit 1: clip.
    flags: u32,
    // `sun_term` of the key light alone (before exposure), the body's phase asymmetry.
    e_key: vec3<f32>,
    g: f32,
    // The flat sea's refracted key light (unit, down), the body's rest level (render-space y).
    t0: vec3<f32>,
    level: f32,
    // Toward the key light, the body's waterline band (m).
    to_light: vec3<f32>,
    band: f32,
    // The body's extinction (floored), the waterline's fixed-point steps.
    sigma_t: vec3<f32>,
    iterations: u32,
    // The body's scattering; bit 0: the key light has a texture, bit 1: it tiles.
    sigma_s: vec3<f32>,
    cookie: u32,
    // σ_t × Kd (the light's falloff per metre of depth); the caustics' share in M (0: M = 1).
    kd: vec3<f32>,
    caustics_k: f32,
    // (the body's swell scale, froxel footprint per metre of distance, 0, 0).
    misc: vec4<f32>,
}

@group(0) @binding(0) var<uniform> shafts: Shafts;
@if(!INTEGRATE) @group(0) @binding(1) var<uniform> water: WaterParams;
@if(!INTEGRATE) @group(0) @binding(2) var<uniform> lights: Lights;
@if(!INTEGRATE) @group(0) @binding(3) var shadow_maps: texture_depth_2d_array;
@if(!INTEGRATE) @group(0) @binding(4) var shadow_sampler: sampler_comparison;
@if(!INTEGRATE) @group(0) @binding(5) var cookie: texture_2d<f32>;
@if(!INTEGRATE) @group(0) @binding(6) var cookie_sampler: sampler;
@if(!INTEGRATE) @group(0) @binding(7) var caustics_array: texture_2d_array<f32>;
@if(!INTEGRATE) @group(0) @binding(8) var caustics_sampler: sampler;
@if(!INTEGRATE) @group(0) @binding(9) var displacement: texture_2d_array<f32>;
@if(!INTEGRATE) @group(0) @binding(10) var slopes: texture_2d_array<f32>;
@if(!INTEGRATE) @group(0) @binding(11) var wave_sampler: sampler;
@if(!INTEGRATE) @group(0) @binding(12) var shore_field: texture_2d<f32>;
@if(!INTEGRATE) @group(0) @binding(13) var shore_sampler: sampler;
@if(!INTEGRATE) @group(0) @binding(14) var shore_bed: texture_2d<f32>;
@if(!INTEGRATE) @group(0) @binding(15) var history: texture_3d<f32>;
@if(!INTEGRATE) @group(0) @binding(16) var linear_sampler: sampler;
@if(!INTEGRATE) @group(0) @binding(17) var volume: texture_storage_3d<rgba16float, write>;
// rgb: σ_s × the light reaching the froxel (exposed); a: unused (σ_t is the body's, in the uniform).
@if(INTEGRATE) @group(0) @binding(1) var injected: texture_3d<f32>;
// rgb: the light scattered toward the eye up to the slice's far edge; a: the mean transmittance.
@if(INTEGRATE) @group(0) @binding(2) var integrated: texture_storage_3d<rgba16float, write>;

// Distance of slice coordinate `z` (0..1) along the view ray (`FroxelSettings::slice_distance`).
fn slice_distance(z: f32) -> f32 {
    return shafts.near * pow(shafts.far / shafts.near, z);
}

// Inverse of `slice_distance`, clamped to 0..1 (`FroxelSettings::slice_coord`).
fn slice_coord(d: f32) -> f32 {
    if d <= shafts.near {
        return 0.0;
    }
    return clamp(log(d / shafts.near) / log(shafts.far / shafts.near), 0.0, 1.0);
}

// Henyey-Greenstein × 4π, mean 1 over the sphere (`sf_water::shafts::phase_n`).
fn phase_n(g: f32, cos_theta: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-6);
    return (1.0 - g2) / (denom * sqrt(denom));
}

// The unjittered view ray through screen `uv` (0,0 top left).
@if(!INTEGRATE)
fn froxel_ray(uv: vec2<f32>) -> vec3<f32> {
    let p = shafts.world_from_clip * vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    return normalize(p.xyz / p.w - shafts.camera);
}

// A froxel's fixed offset, 0..1 per axis: pcg3d. CPU twin: `sf_atmos::froxel::froxel_hash`.
@if(!INTEGRATE)
fn froxel_hash(cell: vec3<u32>) -> vec3<f32> {
    var v = cell * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v >> vec3(8u)) * (1.0 / 16777216.0);
}

// Clips `prev` to the box `lo..hi` along the line to its centre (Karis 2014). CPU twin:
// `sf_atmos::froxel::clip_history`.
@if(!INTEGRATE)
fn clip_history(prev: vec4<f32>, lo: vec4<f32>, hi: vec4<f32>) -> vec4<f32> {
    let c = 0.5 * (hi + lo);
    let a = abs(prev - c) / (0.5 * (hi - lo) + 1e-7);
    let m = max(1.0, max(max(a.x, a.y), max(a.z, a.w)));
    return c + (prev - c) / m;
}

// `Shafts::flags` bits (shafts.rs `ShaftsUniform`).
const FLAG_PER_FROXEL: u32 = 1u;
const FLAG_CLAMP: u32 = 2u;

// 1 in the water, 0 in the air (`sf_water::shafts::water_or_air`): above `level + band` air, below
// `level − band` water, inside the band the sign of the drawn surface's `waterline_s`.
@if(!INTEGRATE)
fn water_or_air(p: vec3<f32>) -> f32 {
    if p.y > shafts.level + shafts.band {
        return 0.0;
    }
    if p.y < shafts.level - shafts.band {
        return 1.0;
    }
    let s = waterline_s(water, displacement, wave_sampler, shore_field, shore_sampler, shore_bed, p, shafts.iterations, shafts.camera.xz);
    return select(0.0, 1.0, s < 0.0);
}

// The key light among the view's directional lights: the one toward `to_light` (as the post's
// `key_light_index`); none (0xffffffff) when it is not among them.
@if(!INTEGRATE)
fn key_light_index(to_light: vec3<f32>) -> u32 {
    var best = 0.999;
    var li = 0xffffffffu;
    for (var i = 0u; i < lights.n_directional_lights; i += 1u) {
        let c = dot(lights.directional_lights[i].direction_to_light.xyz, to_light);
        if c > best {
            best = c;
            li = i;
        }
    }
    return li;
}

// The swell term's slopes at `xz` (the post's `long_slopes`): the cascades longer than the finest
// `f`, each at the mip one `footprint` (m) covers, × the body's swell scale.
@if(!INTEGRATE)
fn long_slopes(xz: vec2<f32>, f: u32, footprint: f32) -> vec2<f32> {
    let res = f32(textureDimensions(slopes).x);
    let top = f32(textureNumLevels(slopes) - 1);
    var s = vec2(0.0);
    for (var c = 0u; c < f; c++) {
        let lod = clamp(log2(max(footprint * res / water.sizes[c], 1e-3)), 0.0, top);
        s += textureSampleLevel(slopes, wave_sampler, cascade_uv(water, c, xz), i32(c), lod).xy;
    }
    return s * shafts.misc.x;
}

// The caustics factor `M` at `p`, `z` m deep, `t` m from the eye: `max(0, 1 + k_s (c − 1))` with
// U5's planes, lerps and anchoring (the floor's pattern), `k_s` = strength × the body's caustics ×
// its chop × the depth and view fades; 1 without planes this frame or a share.
@if(!INTEGRATE)
fn caustics_m(p: vec3<f32>, z: f32, t: f32) -> f32 {
    let planes = u32(water.caustics.z);
    if planes == 0u || shafts.caustics_k <= 0.0 {
        return 1.0;
    }
    let k = shafts.caustics_k * caustics_fade(z, water.caustics4.xyz) * caustics_view_fade(t, water.caustics5.xy);
    if k <= 0.0 {
        return 1.0;
    }
    let f = u32(water.misc.x) - 1u;
    let c = caustics_at(caustics_array, caustics_sampler, p.xz, z, cascade_phase(water, f), water.sizes[f], water.caustics3.xyz, long_slopes(p.xz, f, t * shafts.misc.y), water.caustics_depths[0], water.caustics_depths[1], planes);
    return max(0.0, 1.0 + k * c);
}

// This frame's in-scatter of froxel `id` (exposed; a 0).
@if(!INTEGRATE)
fn sample_froxel(id: vec3<u32>) -> vec4<f32> {
    var j = shafts.jitter;
    if (shafts.flags & FLAG_PER_FROXEL) != 0u {
        j = fract(j + froxel_hash(id));
    }
    let cell = vec3<f32>(id) + j;
    let rd = froxel_ray(cell.xy / shafts.size.xy);
    let t = slice_distance(cell.z / shafts.size.z);
    let p = shafts.camera + rd * t;
    if water_or_air(p) <= 0.0 {
        return vec4(0.0);
    }
    let z = max(shafts.level - p.y, 0.0);
    var v = 1.0;
    let li = key_light_index(shafts.to_light);
    if li != 0xffffffffu {
        v = csm_at(lights.directional_lights[li], shadow_maps, shadow_sampler, p, shafts.to_light, dot(p - shafts.camera, shafts.forward));
    }
    if (shafts.cookie & 1u) != 0u {
        v *= cookie_at(shafts.cookie_from_world, (shafts.cookie & 2u) != 0u, cookie, cookie_sampler, p);
    }
    if v <= 0.0 {
        return vec4(0.0);
    }
    let light = shafts.e_key * phase_n(shafts.g, -dot(rd, shafts.t0)) * exp(-shafts.kd * z) * (v * caustics_m(p, z, t));
    return vec4(shafts.sigma_s * light * shafts.exposure, 0.0);
}

// Threads per workgroup along x and y: `sf_atmos::froxel::INJECT_GROUP` (keep in step). Each group
// samples a GROUP² block of one slice into `current` and writes its inner TILE², so every written
// froxel has its 3×3 at hand (`sf_atmos::froxel::inject_cell`).
const GROUP: u32 = 16u;
const TILE: u32 = GROUP - 2u;
@if(!INTEGRATE) var<workgroup> current: array<vec4<f32>, 256>;

@if(!INTEGRATE)
@compute @workgroup_size(16, 16, 1)
fn inject(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_id) local: vec3<u32>) {
    let size = vec3<u32>(shafts.size);
    let raw = vec2<i32>(group.xy * TILE + local.xy) - 1;
    let id = vec3(vec2<u32>(clamp(raw, vec2(0), vec2<i32>(size.xy) - 1)), group.z);
    var value = sample_froxel(id);
    current[local.y * GROUP + local.x] = value;
    workgroupBarrier();
    if any(local.xy < vec2(1u)) || any(local.xy > vec2(TILE)) || any(raw >= vec2<i32>(size.xy)) {
        return;
    }
    // Where this froxel's centre was last frame (the unjittered previous matrix, the origin's
    // shift); off screen or past the volume: this frame's sample alone.
    if shafts.history_valid != 0u && shafts.history > 0.0 {
        let mid = vec3<f32>(id) + select(shafts.jitter, vec3(0.5), (shafts.flags & FLAG_PER_FROXEL) != 0u);
        let q = shafts.camera + froxel_ray(mid.xy / shafts.size.xy) * slice_distance(mid.z / shafts.size.z);
        let pp = q + shafts.origin_shift;
        let clip = shafts.prev_clip_from_world * vec4(pp, 1.0);
        if clip.w > 0.0 {
            let puv = clip.xy / clip.w * vec2(0.5, -0.5) + 0.5;
            let pd = length(pp - shafts.prev_camera);
            if all(puv >= vec2(0.0)) && all(puv <= vec2(1.0)) && pd < shafts.far {
                var prev = textureSampleLevel(history, linear_sampler, vec3(puv, slice_coord(pd)), 0.0);
                if (shafts.flags & FLAG_CLAMP) != 0u {
                    var lo = value;
                    var hi = value;
                    for (var dy = 0u; dy < 3u; dy += 1u) {
                        for (var dx = 0u; dx < 3u; dx += 1u) {
                            let n = current[(local.y + dy - 1u) * GROUP + local.x + dx - 1u];
                            lo = min(lo, n);
                            hi = max(hi, n);
                        }
                    }
                    prev = clip_history(prev, lo, hi);
                }
                value = mix(value, prev, shafts.history);
            }
        }
    }
    textureStore(volume, vec3<i32>(id), value);
}

@if(INTEGRATE)
@compute @workgroup_size(8, 8, 1)
fn integrate(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec3<u32>(shafts.size);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let sigma_t = shafts.sigma_t;
    var light = vec3(0.0);
    var t = vec3(1.0);
    var d0 = 0.0;
    for (var s = 0u; s < size.z; s += 1u) {
        // Slice 0 also covers the first `near` m (`FroxelSettings::slice_thickness`).
        let d1 = slice_distance(f32(s + 1u) / f32(size.z));
        let tr = exp(-sigma_t * (d1 - d0));
        let source = textureLoad(injected, vec3<i32>(vec2<i32>(id.xy), i32(s)), 0).rgb;
        light += t * source * (1.0 - tr) / sigma_t;
        t *= tr;
        textureStore(integrated, vec3<i32>(vec2<i32>(id.xy), i32(s)), vec4(light, (t.r + t.g + t.b) / 3.0));
        d0 = d1;
    }
}
