// sf_water_bevy: the waterline grid (water-underwater.md U4a). Drawn before the underwater post on a
// camera split by a wavy surface (`medium.rs` LINE_GRID), a fullscreen triangle over a small R16Float
// target `grid.x` x `grid.y` (R16Float is a render attachment everywhere, a storage texture only
// with an optional feature, so a fragment pass stands in for the compute dispatch). Texel (i, j)
// is the near-plane point at NDC (-1 + 2 i/(w-1), 1 - 2 j/(h-1)) (edges inclusive: bilinear
// covers the screen); it stores `s = P0.y - h`, the point's signed height over the drawn surface
// (`water_common.wesl` `waterline_s`, through the same `surface_at` the water draw displaces by).
// The frame's jittered view (`world_from_clip`), so the line matches the depth buffer.

import super::water_common::{Underwater, WaterParams, waterline_s};
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::view::View;

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> water: WaterParams;
@group(0) @binding(2) var<uniform> medium: Underwater;
@group(0) @binding(3) var displacement: texture_2d_array<f32>;
@group(0) @binding(4) var wave_sampler: sampler;
@group(0) @binding(5) var shore_field: texture_2d<f32>;
@group(0) @binding(6) var shore_sampler: sampler;
@group(0) @binding(7) var shore_bed: texture_2d<f32>;
// The water level map, the same surface the water draw draws (M4).
@group(0) @binding(8) var level_map_a: texture_2d_array<f32>;
@group(0) @binding(9) var level_map_b: texture_2d_array<f32>;

@fragment
fn waterline_grid(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let ij = floor(in.position.xy);
    let ndc = vec2(-1.0 + 2.0 * ij.x * medium.grid.z, 1.0 - 2.0 * ij.y * medium.grid.w);
    // Reverse Z: the near plane is NDC z = 1.
    let w = view.world_from_clip * vec4(ndc, 1.0, 1.0);
    let p0 = w.xyz / w.w;
    let steps = u32(max(medium.line.z, 0.0));
    let s = waterline_s(water, displacement, wave_sampler, shore_field, shore_sampler, shore_bed, level_map_a, level_map_b, p0, steps, view.world_position.xz);
    return vec4(s, 0.0, 0.0, 1.0);
}
