// sf_water_bevy: the underwater post (water.md "Underwater", slice U3; research
// `underwater-2026-11-17.md` "Underwater medium"). Drawn on a view whose camera is under the water
// (`WaterMediumUniform.state` 2, `medium.rs` `post_on`), after the cloud/fog composite (which skips
// such a view, as Bevy's `render_sky` does: `bevy_pbr::SkyOccluded`) and before the transparent pass
// (render-order.md step 8b); and on a view split by the surface (state 1, U4a), where only the pixels
// below the waterline are fogged. Per pixel, over the distance from the lens to the depth buffer's
// hit: `scene * T + albedo * (ambient + sun) * exp(-Kd * z) * (1 - T)`, `T = exp(-sigma_t * d)` per
// channel, `z` the camera's depth below the surface. A pixel that hit nothing is infinitely far:
// T = 0, the medium's colour. On a split view (U4b) the ray stops fogging where it leaves through the
// local surface plane (`d = min(d_scene, t_exit)`), and on a single-sample split view the post is a
// replace pass (`REPLACE`, `underwater_replace`): a below-line pixel with no water in front is fogged
// from the opaque snapshot (taken before the atmosphere composite: no air fog on a water path). The
// CPU reference and its exact tests are `sf_water::underwater` (`underwater_colour`, `fog_distance`,
// `below_source`) and `sf_water::waterline` (the line). Along the line (U4c) a thin bright film is
// mixed over the result on both paths, and on the replace path the film refracts the strip just
// above the line (`meniscus_weight`, `refract_offset`). Under `CAUSTICS` (U5d, `water-caustics.md`
// "From below") the scene part of a bed pixel below the line is multiplied by the caustics factor
// `max(0, 1 + k (c − 1))` (group 1), on both paths. Under `SHAFTS` (U6c, `water-shafts.md` "Apply")
// the key light's in-scatter comes from the shafts volume (`water_shafts.wesl`, group 1, or 2 beside
// the caustics) up to its far end and an analytic remainder past it; the other lights and the
// ambient stay analytic (`sun − e_key`), on both paths (CPU twin `sf_water::shafts::post_inscatter`).

import super::water_common::Underwater;
@if(SHAFTS) import super::water_common::Shafts;
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::view::View;
@if(CAUSTICS) import super::water_common::{WaterParams, caustics_at, caustics_fade, caustics_view_fade, cascade_phase, cascade_uv};
@if(CAUSTICS) import super::water_light::{csm_at, cookie_at};
@if(CAUSTICS) import bevy_pbr::render::mesh_view_types::Lights;

@if(DUAL_SOURCE_BLENDING)
enable dual_source_blending;

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> medium: Underwater;
@if(MULTISAMPLED) @group(0) @binding(2) var scene_depth: texture_depth_multisampled_2d;
@if(!MULTISAMPLED) @group(0) @binding(2) var scene_depth: texture_depth_2d;
// The waterline grid (U4a, `water_waterline.wesl`): signed height over the surface per near-plane texel.
@group(0) @binding(3) var waterline_grid: texture_2d<f32>;
@group(0) @binding(4) var grid_sampler: sampler;
// The replace pass (U4b, single-sample split views): the live colour (`post_process_write` source),
// the opaque snapshot's colour and depth (`water_snapshot.wesl`), and the gate's draw arguments (the
// snapshot draw first: its instance count is 0 when the gate skipped it; `render.rs` binds an
// always-drawn copy when the view has no gate).
// The live colour is filterable: the film's refraction reads it between pixels (with `grid_sampler`).
@if(REPLACE) @group(0) @binding(5) var live_colour: texture_2d<f32>;
@if(REPLACE) @group(0) @binding(6) var snapshot_colour: texture_2d<f32>;
@if(REPLACE) @group(0) @binding(7) var snapshot_depth: texture_2d<f32>;
@if(REPLACE) @group(0) @binding(8) var<storage, read> snapshot_args: array<u32>;

// The caustics from below (U5d, `caustics_below.rs` `UnderwaterCausticsUniform`, field order is the
// layout): (the camera's body's look caustics × its chop, the body's rest level render-space y,
// its swell scale, 0); the key light's texture (on, tiled, 0, 0) and its `local_from_world`.
struct UnderwaterCaustics {
    body: vec4<f32>,
    cookie: vec4<f32>,
    cookie_from_world: mat4x4<f32>,
}

// Group 1 (`caustics_below.rs` `below_layout`): the ocean's water params (the caustics slots, the
// cascades' phases and sizes), this view's caustics uniform, the caustics array + sampler, the
// cascades' slopes + sampler (the swell term), Bevy's lights (the key light's CSM), the
// directional shadow maps + comparison sampler, the key light's texture + sampler (a white stand-in
// without one), and the opaque snapshot's depth + draw arguments (a bed pixel is one the water
// surface is not in front of).
@if(CAUSTICS) @group(1) @binding(0) var<uniform> water: WaterParams;
@if(CAUSTICS) @group(1) @binding(1) var<uniform> below: UnderwaterCaustics;
@if(CAUSTICS) @group(1) @binding(2) var caustics_array: texture_2d_array<f32>;
@if(CAUSTICS) @group(1) @binding(3) var caustics_sampler: sampler;
@if(CAUSTICS) @group(1) @binding(4) var slopes: texture_2d_array<f32>;
@if(CAUSTICS) @group(1) @binding(5) var wave_sampler: sampler;
@if(CAUSTICS) @group(1) @binding(6) var<uniform> lights: Lights;
@if(CAUSTICS) @group(1) @binding(7) var shadow_maps: texture_depth_2d_array;
@if(CAUSTICS) @group(1) @binding(8) var shadow_sampler: sampler_comparison;
@if(CAUSTICS) @group(1) @binding(9) var cookie: texture_2d<f32>;
@if(CAUSTICS) @group(1) @binding(10) var cookie_sampler: sampler;
@if(CAUSTICS) @group(1) @binding(11) var bed_depth: texture_2d<f32>;
@if(CAUSTICS) @group(1) @binding(12) var<storage, read> bed_args: array<u32>;

// The shafts volume (U6c, `shafts.rs` `post_layout`): its uniform, the integrated volume (rgb: the key
// light scattered toward the eye from it to slice `s`'s far edge, exposed) and a clamped trilinear
// sampler; the group after the caustics' (`render.rs` `post_variants`).
@if(SHAFTS && !CAUSTICS) @group(1) @binding(0) var<uniform> shafts: Shafts;
@if(SHAFTS && !CAUSTICS) @group(1) @binding(1) var shafts_volume: texture_3d<f32>;
@if(SHAFTS && !CAUSTICS) @group(1) @binding(2) var shafts_sampler: sampler;
@if(SHAFTS && CAUSTICS) @group(2) @binding(0) var<uniform> shafts: Shafts;
@if(SHAFTS && CAUSTICS) @group(2) @binding(1) var shafts_volume: texture_3d<f32>;
@if(SHAFTS && CAUSTICS) @group(2) @binding(2) var shafts_sampler: sampler;

// sf_water::underwater::MIN_EXTINCTION (a division guard; the water draw floors sigma_t the same).
// tunables: const (maths: division guard, mirrors sf_water underwater MIN_EXTINCTION)
const MIN_EXTINCTION: f32 = 1e-4;
// `medium.rs` LINE_WHOLE / LINE_GRID / LINE_FLAT (`line.x`; 0 = the whole view under the water).
// tunables: const (format: shader mode codes, mirror medium.rs)
const LINE_WHOLE: f32 = 0.0; // tunables: const (format: shader mode code)
const LINE_GRID: f32 = 1.0; // tunables: const (format: shader mode code)
const LINE_FLAT: f32 = 2.0; // tunables: const (format: shader mode code)
// Metres of signed height per pixel floor (a division guard: a constant `s` has no gradient).
// tunables: const (maths: division guard)
const MIN_GRADIENT: f32 = 1e-9;
// sf_water::underwater::EXIT_MIN_RISE: a ray climbing slower never reaches the plane in view.
// tunables: const (maths: division guard, mirrors sf_water underwater EXIT_MIN_RISE)
const EXIT_MIN_RISE: f32 = 1e-6;
// Stands for an infinite distance (WGSL has no infinity literal): exp(-sigma_t * FAR) = 0.
// tunables: const (maths: infinity stand-in)
const FAR: f32 = 1e30;

struct UnderwaterOut {
    // Dual-source: colour = inscatter + scene * transmittance per channel; else the mean
    // transmittance in alpha (Bevy's `render_sky` fallback).
    @if(DUAL_SOURCE_BLENDING) @location(0) @blend_src(0) inscatter: vec4<f32>,
    @if(DUAL_SOURCE_BLENDING) @location(0) @blend_src(1) transmittance: vec4<f32>,
    @if(!DUAL_SOURCE_BLENDING) @location(0) inscatter: vec4<f32>,
}

// The medium over one pixel's ray, not yet weighted by the line: `under` (0 above the line, 1
// below, a 1 px ramp), the transmittance and the exposed in-scatter; the meniscus film (U4c): its
// exposed radiance and weight, and where the replace path reads the source above the line (pixels
// away from the line, 0 outside the refracted strip).
struct Fog {
    under: f32,
    // The scene's reverse-Z depth at the pixel (sample 0): the caustics' receiver.
    depth: f32,
    transmittance: vec3<f32>,
    inscatter: vec3<f32>,
    film: vec3<f32>,
    film_w: f32,
    refract: vec2<f32>,
}

// Metres from the lens to the scene point at viewport `uv` with reverse-Z `depth` (> 0).
fn view_distance(uv: vec2<f32>, depth: f32) -> f32 {
    let ndc = vec3(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth);
    let w = view.world_from_clip * vec4(ndc, 1.0);
    return distance(w.xyz / w.w, view.world_position);
}

// The near-plane point at viewport `uv` (reverse Z: the near plane is NDC z = 1), as the grid's.
fn near_point(uv: vec2<f32>) -> vec3<f32> {
    let w = view.world_from_clip * vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    return w.xyz / w.w;
}

// The near-plane point at viewport `uv`'s signed height over the surface (> 0 above, metres): from
// the grid (texel i at uv i/(w-1), so its centre is at (uv (w-1) + 0.5) / w), a flat body's level,
// or -1 when the whole view is under (U3).
fn signed_height(uv: vec2<f32>) -> f32 {
    if medium.line.x == LINE_GRID {
        let tc = (uv * (medium.grid.xy - 1.0) + 0.5) / medium.grid.xy;
        return textureSampleLevel(waterline_grid, grid_sampler, tc, 0.0).r;
    }
    if medium.line.x == LINE_FLAT {
        return near_point(uv).y - medium.line.y;
    }
    return -1.0;
}

// How far the ray runs through the water from the near plane (U4b "Exit"): the twin of
// `sf_water::underwater::fog_distance` with `h - p0.y = -s` (the grid's signed height): the plane
// exit `-s / dir_y` for a lens under the local surface on a climbing ray, else FAR (infinity).
fn fog_distance(scene_d: f32, s: f32, dir_y: f32) -> f32 {
    var exit = FAR;
    if s < 0.0 && dir_y > EXIT_MIN_RISE {
        exit = max(-s / dir_y, 0.0);
    }
    return min(scene_d, exit);
}

// The twin of `sf_water::underwater::below_source` (reverse-Z device depths): true = fog the
// snapshot (nothing nearer was drawn after it), false = the live colour (the water is in front).
fn from_snapshot(live_depth: f32, snap_depth: f32) -> bool {
    return live_depth <= snap_depth;
}

// The film's weight `d_px` pixels from the line, either side: the twin of
// `sf_water::waterline::meniscus_weight` (WGSL's smoothstep is the same cubic).
fn meniscus_weight(d_px: f32, w: f32, strength: f32) -> f32 {
    if w <= 0.0 {
        return 0.0;
    }
    return (1.0 - smoothstep(0.0, w, abs(d_px))) * strength;
}

// Pixels the source read moves away from the line `d_px` above it: the twin of
// `sf_water::waterline::refract_offset` (0 below the line and from the band's top on).
fn refract_offset(d_px: f32, band: f32, px: f32) -> f32 {
    if !(d_px > 0.0 && d_px < band) {
        return 0.0;
    }
    let k = 1.0 - d_px / band;
    return px * k * k;
}

// The volume's slice maps (`water_shafts.wesl` `slice_distance` / `slice_coord`, the layout of
// `sf_atmos::froxel`) and its phase (`phase_n`, 4π × Henyey-Greenstein): keep in step.
@if(SHAFTS)
fn shafts_slice_distance(z: f32) -> f32 {
    return shafts.near * pow(shafts.far / shafts.near, z);
}

@if(SHAFTS)
fn shafts_slice_coord(d: f32) -> f32 {
    if d <= shafts.near {
        return 0.0;
    }
    return clamp(log(d / shafts.near) / log(shafts.far / shafts.near), 0.0, 1.0);
}

@if(SHAFTS)
fn shafts_phase_n(g: f32, cos_theta: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-6);
    return (1.0 - g2) / (denom * sqrt(denom));
}

// The volume's light up to `d` metres at viewport `uv` (`L_vol`, the twin of
// `sf_water::shafts::volume_at`): slice 0 ramps linearly from 0 to its texel over `0..d_1`, then a
// linear read at slice coordinate `slice_coord(min(d, far))` (texel `s` sits at `(s + 1) / n`). Exposed.
@if(SHAFTS)
fn shafts_volume_at(uv: vec2<f32>, d: f32) -> vec3<f32> {
    let n = shafts.size.z;
    let d_1 = shafts_slice_distance(1.0 / n);
    if d < d_1 {
        return textureSampleLevel(shafts_volume, shafts_sampler, vec3(uv, 0.5 / n), 0.0).rgb * (max(d, 0.0) / d_1);
    }
    let u = shafts_slice_coord(min(d, shafts.far)) * n;
    return textureSampleLevel(shafts_volume, shafts_sampler, vec3(uv, (u - 0.5) / n), 0.0).rgb;
}

// The analytic remainder past the volume (`L_rest`, the twin of `sf_water::shafts::rest`): 0 up to
// `far` and once the ray's point at `far` is above the level (it left the water), else
// `albedo · e_key · φ(cos θ) · e^{−σ_t Kd z_far} · (T(far) − T(d))`, × exposure (`d` = FAR: T = 0).
@if(SHAFTS)
fn shafts_rest(dir: vec3<f32>, d: f32, albedo: vec3<f32>, sigma_t: vec3<f32>) -> vec3<f32> {
    let far = shafts.far;
    let p_far = view.world_position + dir * far;
    if d <= far || p_far.y > shafts.level {
        return vec3(0.0);
    }
    let z_far = max(shafts.level - p_far.y, 0.0);
    let phase = shafts_phase_n(shafts.g, -dot(dir, shafts.t0));
    return albedo * shafts.e_key * phase * exp(-shafts.kd * z_far) * (exp(-sigma_t * far) - exp(-sigma_t * d)) * view.exposure;
}

// The post's in-scatter with the volume (U6c "Apply", the twin of `sf_water::shafts::post_inscatter`):
// `albedo · (ambient + sun − e_key) · falloff · (1 − T(d)) · exposure + L_vol(d) + L_rest(d)`, the
// key light alone through the volume, every other light and the ambient analytic.
@if(SHAFTS)
fn shafts_inscatter(uv: vec2<f32>, d: f32, albedo: vec3<f32>, sigma_t: vec3<f32>, falloff: vec3<f32>, transmittance: vec3<f32>) -> vec3<f32> {
    let dir = normalize(near_point(uv) - view.world_position);
    let rest_light = max(medium.ambient.rgb + medium.sun.rgb - shafts.e_key, vec3(0.0));
    let analytic = albedo * rest_light * falloff * (1.0 - transmittance) * view.exposure;
    return analytic + shafts_volume_at(uv, d) + shafts_rest(dir, d, albedo, sigma_t);
}

fn fog(in: FullscreenVertexOutput) -> Fog {
    // The waterline (U4a): pixels from the line, a 1 px ramp; derivatives before any branch.
    let s = signed_height(in.uv);
    let grad = vec2(dpdx(s), dpdy(s));
    let grad_len = max(length(grad), MIN_GRADIENT);
    let d_px = s / grad_len;
    let under = saturate(0.5 - d_px);
    // Sample 0 under MSAA, as the snapshot: one path per pixel.
    let depth = textureLoad(scene_depth, vec2<i32>(in.position.xy), 0);
    let sigma_t = max(medium.absorption.rgb + medium.scattering.rgb, vec3(MIN_EXTINCTION));
    let albedo = max(medium.scattering.rgb, vec3(0.0)) / sigma_t;
    // Reverse Z: 0 is the far plane at infinity, nothing was hit (full extinction, unless the ray
    // leaves the water first).
    var scene_d = FAR;
    if depth > 0.0 {
        scene_d = view_distance(in.uv, depth);
    }
    var d = scene_d;
    // A split view (U4b): the ray from the lens (eye to near plane, t0) stops fogging where it leaves
    // through the local surface. Fully under, the U3 path: the whole distance (the sky is occluded).
    if medium.line.x != LINE_WHOLE {
        let p0 = near_point(in.uv);
        let t0 = distance(p0, view.world_position);
        let dir = normalize(p0 - view.world_position);
        d = t0 + fog_distance(scene_d - t0, s, dir.y);
    }
    let transmittance = exp(-sigma_t * d);
    let z = max(medium.params.x, 0.0);
    let falloff = exp(-sigma_t * max(medium.params.y, 0.0) * z);
    // The scene colour is pre-exposed; the in-scatter is lit like it.
    var out: Fog;
    out.under = under;
    out.depth = depth;
    out.transmittance = transmittance;
    out.inscatter = albedo * (medium.ambient.rgb + medium.sun.rgb) * falloff * (1.0 - transmittance) * view.exposure;
    // U6c: the key light's share from the volume and the remainder past it.
    @if(SHAFTS) {
        out.inscatter = shafts_inscatter(in.uv, d, albedo, sigma_t, falloff, transmittance);
    }
    // The meniscus (U4c): the light at the surface, tinted toward the medium's albedo; a whole view
    // under the water has no line (`d_px` ~ -1e9: no film, no refraction).
    out.film = (medium.ambient.rgb + medium.sun.rgb) * view.exposure * mix(vec3(1.0), albedo, medium.meniscus.z);
    out.film_w = meniscus_weight(d_px, medium.meniscus.x, medium.meniscus.y);
    out.refract = grad / grad_len * refract_offset(d_px, medium.refract.y, medium.refract.x);
    return out;
}

// The key light's directional light: the one toward `to_light` (`water.caustics2`, the CPU's
// `sf_water::caustics::key_light`), as the water draw finds it (`water_material.wesl`
// `key_light_index`); none (0xffffffff) when it is not among the view's lights.
@if(CAUSTICS)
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

// The swell term's slopes at render-space `xz` (spec "Lookup" `∇η_long`): the cascades longer than
// the finest `f`, each at the mip one `footprint` (metres per pixel) covers, so a far bed does not
// shimmer; × the body's swell scale.
@if(CAUSTICS)
fn long_slopes(xz: vec2<f32>, f: u32, footprint: f32) -> vec2<f32> {
    let res = f32(textureDimensions(slopes).x);
    let top = f32(textureNumLevels(slopes) - 1);
    var s = vec2(0.0);
    for (var c = 0u; c < f; c++) {
        let lod = clamp(log2(max(footprint * res / water.sizes[c], 1e-3)), 0.0, top);
        s += textureSampleLevel(slopes, wave_sampler, cascade_uv(water, c, xz), i32(c), lod).xy;
    }
    return s * below.body.z;
}

// The caustics factor on the scene at pixel `px` (viewport `uv`, reverse-Z `depth`; U5d, spec
// "Apply" / "From below"): `max(0, 1 + k (c − 1))`, `k` = strength × s_dir (CPU) × the body's look
// caustics × its chop × V (the key light's CSM × its texture) × the depth and view fades, `d` = the
// body's rest level above the receiver. 1 on a pixel the water surface (or anything drawn after the
// opaque snapshot) is in front of, and where nothing applies.
@if(CAUSTICS)
fn caustics_from_below(uv: vec2<f32>, depth: f32, px: vec2<i32>) -> f32 {
    let planes = u32(water.caustics.z);
    let k0 = water.caustics.x * below.body.x;
    if planes == 0u || k0 <= 0.0 || depth <= 0.0 {
        return 1.0;
    }
    // A bed pixel: the snapshot drew this frame and nothing nearer was drawn after it.
    if bed_args[1] == 0u || depth > textureLoad(bed_depth, px, 0).r {
        return 1.0;
    }
    let w = view.world_from_clip * vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let r = w.xyz / w.w;
    let d = below.body.y - r.y;
    let distance_m = distance(r, view.world_position);
    let fade = caustics_fade(d, water.caustics4.xyz) * caustics_view_fade(distance_m, water.caustics5.xy);
    if fade <= 0.0 {
        return 1.0;
    }
    let to_light = water.caustics2.xyz;
    let li = key_light_index(to_light);
    if li == 0xffffffffu {
        return 1.0;
    }
    let fwd = -(view.view_from_world * vec4(r, 1.0)).z;
    var v = csm_at(lights.directional_lights[li], shadow_maps, shadow_sampler, r, to_light, fwd);
    if below.cookie.x > 0.0 {
        v *= cookie_at(below.cookie_from_world, below.cookie.y > 0.0, cookie, cookie_sampler, r);
    }
    let k = k0 * fade * v;
    if k <= 0.0 {
        return 1.0;
    }
    let f = u32(water.misc.x) - 1u;
    let footprint = distance_m * 2.0 / (view.viewport.w * view.clip_from_view[1][1]);
    let c = caustics_at(caustics_array, caustics_sampler, r.xz, d, cascade_phase(water, f), water.sizes[f], water.caustics3.xyz, long_slopes(r.xz, f, footprint), water.caustics_depths[0], water.caustics_depths[1], planes, water.caustics5.zw);
    return max(0.0, 1.0 + k * c);
}

// The caustics factor of a fogged pixel: 1 without `CAUSTICS`.
fn caustics_factor(in: FullscreenVertexOutput, f: Fog) -> f32 {
    var m = 1.0;
    @if(CAUSTICS) {
        m = caustics_from_below(in.uv, f.depth, vec2<i32>(in.position.xy));
    }
    return m;
}

// The blend path (fully under, MSAA, split views the replace pass cannot take): blended onto the
// live colour. Above the line: no medium. The caustics multiply the scene's share (the
// transmittance), below the line only; a factor above 1 needs the float HDR target.
@fragment
fn underwater(in: FullscreenVertexOutput) -> UnderwaterOut {
    let f = fog(in);
    let fog_in = f.inscatter * f.under;
    let fog_t = mix(vec3(1.0), f.transmittance * caustics_factor(in, f), f.under);
    // The film over it (U4c), `mix(c, film, w)` as a blend: c (1 - w) + film w.
    let inscatter = mix(fog_in, f.film, f.film_w);
    let transmittance = fog_t * (1.0 - f.film_w);

    var out: UnderwaterOut;
    @if(DUAL_SOURCE_BLENDING) {
        out.inscatter = vec4(inscatter, 0.0);
        out.transmittance = vec4(transmittance, 1.0);
    }
    @if(!DUAL_SOURCE_BLENDING) {
        out.inscatter = vec4(inscatter, (transmittance.r + transmittance.g + transmittance.b) / 3.0);
    }
    return out;
}

// The replace path (U4b "Source", single-sample split views): every pixel written, `mix(live,
// fogged, under)`; below the line the fog starts from the snapshot where it drew this frame and
// nothing nearer was drawn after it, else from the live colour. Just above the line the live colour
// is read a little further from it (U4c: the film magnifies the strip), then the film over all.
@if(REPLACE)
@fragment
fn underwater_replace(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let f = fog(in);
    let p = vec2<i32>(in.position.xy);
    let live = textureLoad(live_colour, p, 0);
    var base = live.rgb;
    // Inside the snapshot: sized from the render world's report, it lags a resolution change a frame.
    let inside = all(p < vec2<i32>(textureDimensions(snapshot_depth)));
    if snapshot_args[1] > 0u && inside && from_snapshot(textureLoad(scene_depth, p, 0), textureLoad(snapshot_depth, p, 0).r) {
        base = textureLoad(snapshot_colour, p, 0).rgb;
    }
    // The caustics only on a snapshot pixel (`caustics_from_below` tests the same depths).
    let fogged = base * f.transmittance * caustics_factor(in, f) + f.inscatter;
    var above = live.rgb;
    if any(f.refract != vec2(0.0)) {
        let uv = (in.position.xy + f.refract) / view.viewport.zw;
        above = textureSampleLevel(live_colour, grid_sampler, uv, 0.0).rgb;
    }
    let c = mix(above, fogged, f.under);
    return vec4(mix(c, f.film, f.film_w), live.a);
}
