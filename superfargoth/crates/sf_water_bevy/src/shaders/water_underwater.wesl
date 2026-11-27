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
// `below_source`) and `sf_water::waterline` (the line).

import super::water_common::Underwater;
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::view::View;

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
@if(REPLACE) @group(0) @binding(5) var live_colour: texture_2d<f32>;
@if(REPLACE) @group(0) @binding(6) var snapshot_colour: texture_2d<f32>;
@if(REPLACE) @group(0) @binding(7) var snapshot_depth: texture_2d<f32>;
@if(REPLACE) @group(0) @binding(8) var<storage, read> snapshot_args: array<u32>;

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
// below, a 1 px ramp), the transmittance and the exposed in-scatter.
struct Fog {
    under: f32,
    transmittance: vec3<f32>,
    inscatter: vec3<f32>,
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

fn fog(in: FullscreenVertexOutput) -> Fog {
    // The waterline (U4a): pixels from the line, a 1 px ramp; derivatives before any branch.
    let s = signed_height(in.uv);
    let d_px = s / max(length(vec2(dpdx(s), dpdy(s))), MIN_GRADIENT);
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
    out.transmittance = transmittance;
    out.inscatter = albedo * (medium.ambient.rgb + medium.sun.rgb) * falloff * (1.0 - transmittance) * view.exposure;
    return out;
}

// The blend path (fully under, MSAA, split views the replace pass cannot take): blended onto the
// live colour. Above the line: no medium.
@fragment
fn underwater(in: FullscreenVertexOutput) -> UnderwaterOut {
    let f = fog(in);
    let inscatter = f.inscatter * f.under;
    let transmittance = mix(vec3(1.0), f.transmittance, f.under);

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
// nothing nearer was drawn after it, else from the live colour.
@if(REPLACE)
@fragment
fn underwater_replace(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let f = fog(in);
    let p = vec2<i32>(in.position.xy);
    let live = textureLoad(live_colour, p, 0);
    var base = live.rgb;
    if snapshot_args[1] > 0u && from_snapshot(textureLoad(scene_depth, p, 0), textureLoad(snapshot_depth, p, 0).r) {
        base = textureLoad(snapshot_colour, p, 0).rgb;
    }
    let fogged = base * f.transmittance + f.inscatter;
    return vec4(mix(live.rgb, fogged, f.under), live.a);
}
