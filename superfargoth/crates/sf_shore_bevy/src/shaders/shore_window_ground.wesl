// The coarse ground field (`rgba32float`, 512 cells) of the entering strip after a copy-shift (`shore-sim.md` "The
// window", D2): Swash's `fill` (`src/sim/sand/ground.wgsl:30-35` at `339d120`, MIT) on a rect from the origin map.
// Bindings (group 0): 0 SandParams, 1 the ground-cell strip rect (x0, y0, x1, y1; exclusive end), 2 the origin map,
// 3 its sampler, 4 ground out (rgba32float).

import package::shaders::shore_sand_common::{SandParams, sandsim_restingTable};

@group(0) @binding(0) var<uniform> P: SandParams;
@group(0) @binding(1) var<uniform> R: vec4<u32>;
@group(0) @binding(2) var originTex: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;
@group(0) @binding(4) var groundOut: texture_storage_2d<rgba32float, write>;

@compute @workgroup_size(8, 8)
fn fill_rect(@builtin(global_invocation_id) id: vec3<u32>) {
  let c = R.xy + id.xy;
  if (c.x >= R.z || c.y >= R.w) { return; }
  let uv = (vec2f(c) + 0.5) / vec2f(textureDimensions(groundOut));
  let o = textureSampleLevel(originTex, smp, uv, 0.0).xy;
  textureStore(groundOut, vec2<i32>(c), vec4<f32>(min(sandsim_restingTable(P.seaLevel, o.y), max(o.x, P.seaLevel)), o.x, 0.0, 0.0));
}
