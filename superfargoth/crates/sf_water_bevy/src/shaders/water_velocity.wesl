// sf_water_bevy: the water's motion vectors (water.md "Water pass" step 4). The transparent
// phase writes no motion vectors, so after it the clipmap is drawn again (procedurally, the same
// vertex placement as the water draw) into the prepass motion-vector texture, where the water is
// the nearest surface: each Lagrangian point displaced now vs last frame, through this and last
// frame's unjittered view. Without it DLSS/TAA move the waves with the bed's motion (smear).

import super::water_local_swell::local_swell_earlier;
import super::water_common::{WaterParams, clipmap_xz, covered_by_finer, ring_spacing, surface_at};

struct VelocityView {
    clip_from_world: mat4x4<f32>,
    prev_clip_from_world: mat4x4<f32>,
    camera: vec4<f32>,
}

@group(0) @binding(0) var<uniform> water: WaterParams;
@group(0) @binding(1) var<uniform> vel: VelocityView;
@group(0) @binding(2) var displacement: texture_2d_array<f32>;
@group(0) @binding(3) var prev_displacement: texture_2d_array<f32>;
@group(0) @binding(4) var wave_sampler: sampler;
@group(0) @binding(6) var shore_field: texture_2d<f32>;
@group(0) @binding(7) var shore_sampler: sampler;
@group(0) @binding(8) var shore_bed: texture_2d<f32>;
// The water level map, the same surface the water draw's vertex places (M4).
@group(0) @binding(9) var level_map_a: texture_2d_array<f32>;
@group(0) @binding(10) var level_map_b: texture_2d_array<f32>;
@if(MULTISAMPLED) @group(0) @binding(5) var scene_depth: texture_depth_multisampled_2d;
@if(!MULTISAMPLED) @group(0) @binding(5) var scene_depth: texture_depth_2d;

struct VelocityVarying {
    @builtin(position) position: vec4<f32>,
    @location(0) clip_now: vec4<f32>,
    @location(1) clip_prev: vec4<f32>,
    @location(2) lagrangian: vec2<f32>,
    @location(3) @interpolate(flat) ring: u32,
}

@vertex
fn vertex(@builtin(vertex_index) vi: u32, @builtin(instance_index) ring: u32) -> VelocityVarying {
    let quads = u32(water.clip.y);
    let half = i32(quads / 2u);
    let hole = i32(quads / 4u) - 2;
    let q = vi / 6u;
    let corner = array<vec2<i32>, 6>(vec2(0, 0), vec2(0, 1), vec2(1, 0), vec2(1, 0), vec2(0, 1), vec2(1, 1))[vi % 6u];
    let cell = vec2<i32>(i32(q % quads), i32(q / quads)) - vec2(half);
    var out: VelocityVarying;
    if ring > 0u && cell.x >= -hole && cell.x < hole && cell.y >= -hole && cell.y < hole {
        out.position = vec4(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    let g = vec2<f32>(cell + corner);
    let camera = vel.camera.xz;
    let x0 = clipmap_xz(water, g, f32(ring), camera);
    let spacing = ring_spacing(water, min(ring, max(u32(water.clip.z), 1u) - 1u));
    // The drawn surface now and at the previous frame's time (shore waves, local swell and the water level map, M4),
    // as the water draw's vertex places it; the map is this frame's for both (no last frame's map is kept).
    let now = surface_at(water, displacement, wave_sampler, shore_field, shore_sampler, shore_bed, level_map_a, level_map_b, x0, camera, spacing).xyz;
    var earlier_p = water;
    earlier_p.misc2.x = water.swash.w;
    earlier_p.local_swell = local_swell_earlier(water.local_swell, water.local_swell.step.x);
    let prev = surface_at(earlier_p, prev_displacement, wave_sampler, shore_field, shore_sampler, shore_bed, level_map_a, level_map_b, x0, camera, spacing).xyz;
    out.clip_now = vel.clip_from_world * vec4(now, 1.0);
    out.clip_prev = vel.prev_clip_from_world * vec4(prev, 1.0);
    out.position = out.clip_now;
    out.lagrangian = x0;
    out.ring = ring;
    return out;
}

@fragment
fn fragment(in: VelocityVarying) -> @location(0) vec4<f32> {
    if covered_by_finer(water, in.ring, in.lagrangian, vel.camera.xz) {
        discard;
    }
    // Only where the water is the nearest surface (it wrote this depth in the transparent pass;
    // a relative tolerance absorbs the jitter between the two draws). The redraw's own depth unbiased
    // (`clip_now`, not `position`: the hardware depth test's bias, `water.velocity.depth_test`, may
    // reach `position.z`), so this test decides the same on both arms.
    let scene = textureLoad(scene_depth, vec2<i32>(in.position.xy), 0);
    let depth = in.clip_now.z / in.clip_now.w;
    if scene > depth * 1.02 + 1e-7 {
        discard;
    }
    let now = in.clip_now.xy / in.clip_now.w;
    let prev = in.clip_prev.xy / in.clip_prev.w;
    return vec4((now - prev) * vec2(0.5, -0.5), 0.0, 1.0);
}
