// sf_water_bevy: the underwater post (water.md "Underwater", slice U3; research
// `underwater-2026-11-17.md` "Underwater medium"). Drawn on a view whose camera is under the water
// (`WaterMediumUniform.state` 2, `medium.rs` `post_on`), after the cloud/fog composite (which skips
// such a view, as Bevy's `render_sky` does: `bevy_pbr::SkyOccluded`) and before the transparent pass
// (render-order.md step 8b); and on a view split by the surface (state 1, U4a), where only the pixels
// below the waterline are fogged. Per pixel, over the distance from the lens to the depth buffer's
// hit: `scene * T + albedo * (ambient + sun) * exp(-Kd * z) * (1 - T)`, `T = exp(-sigma_t * d)` per
// channel, `z` the camera's depth below the surface. A pixel that hit nothing is infinitely far:
// T = 0, the medium's colour. The CPU reference and its exact tests are `sf_water::underwater`
// (`underwater_colour`) and `sf_water::waterline` (the line).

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

// sf_water::underwater::MIN_EXTINCTION (a division guard; the water draw floors sigma_t the same).
// tunables: const (maths: division guard, mirrors sf_water underwater MIN_EXTINCTION)
const MIN_EXTINCTION: f32 = 1e-4;
// `medium.rs` LINE_GRID / LINE_FLAT (`line.x`; 0 = the whole view under the water).
// tunables: const (format: shader mode codes, mirror medium.rs)
const LINE_GRID: f32 = 1.0;
const LINE_FLAT: f32 = 2.0;
// Metres of signed height per pixel floor (a division guard: a constant `s` has no gradient).
// tunables: const (maths: division guard)
const MIN_GRADIENT: f32 = 1e-9;

struct UnderwaterOut {
    // Dual-source: colour = inscatter + scene * transmittance per channel; else the mean
    // transmittance in alpha (Bevy's `render_sky` fallback).
    @if(DUAL_SOURCE_BLENDING) @location(0) @blend_src(0) inscatter: vec4<f32>,
    @if(DUAL_SOURCE_BLENDING) @location(0) @blend_src(1) transmittance: vec4<f32>,
    @if(!DUAL_SOURCE_BLENDING) @location(0) inscatter: vec4<f32>,
}

// Metres from the lens to the scene point at viewport `uv` with reverse-Z `depth` (> 0).
fn view_distance(uv: vec2<f32>, depth: f32) -> f32 {
    let ndc = vec3(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth);
    let w = view.world_from_clip * vec4(ndc, 1.0);
    return distance(w.xyz / w.w, view.world_position);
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
        // Reverse Z: the near plane is NDC z = 1.
        let w = view.world_from_clip * vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
        return w.y / w.w - medium.line.y;
    }
    return -1.0;
}

@fragment
fn underwater(in: FullscreenVertexOutput) -> UnderwaterOut {
    // The waterline (U4a): pixels from the line, a 1 px ramp; derivatives before any branch.
    let s = signed_height(in.uv);
    let d_px = s / max(length(vec2(dpdx(s), dpdy(s))), MIN_GRADIENT);
    let under = saturate(0.5 - d_px);
    // Sample 0 under MSAA, as the snapshot: one path per pixel.
    let depth = textureLoad(scene_depth, vec2<i32>(in.position.xy), 0);
    let sigma_t = max(medium.absorption.rgb + medium.scattering.rgb, vec3(MIN_EXTINCTION));
    let albedo = max(medium.scattering.rgb, vec3(0.0)) / sigma_t;
    // Reverse Z: 0 is the far plane at infinity, nothing was hit (full extinction).
    var transmittance = vec3(0.0);
    if depth > 0.0 {
        transmittance = exp(-sigma_t * view_distance(in.uv, depth));
    }
    let z = max(medium.params.x, 0.0);
    let falloff = exp(-sigma_t * max(medium.params.y, 0.0) * z);
    // The scene colour is pre-exposed; the in-scatter is lit like it. Above the line: no medium.
    let inscatter = albedo * (medium.ambient.rgb + medium.sun.rgb) * falloff * (1.0 - transmittance) * view.exposure * under;
    transmittance = mix(vec3(1.0), transmittance, under);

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
