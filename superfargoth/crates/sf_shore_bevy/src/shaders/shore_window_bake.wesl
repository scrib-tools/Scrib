// The origin map (`rg32float`, 1024 cells) and seepage (`r32float`, 1024 cells) of the entering strip after a
// copy-shift (`shore-sim.md` "The window", D2): Swash's `bake` (`src/sim/sand/ground.wgsl:25-28` at `339d120`, MIT)
// on a rect from the scene map; the seepage starts at 0. Bindings (group 0): 0 SandParams, 1 the origin-cell strip
// rect (x0, y0, x1, y1; exclusive end), 2 the scene map, 3 its sampler, 4 origin out (rg32float), 5 seepage out
// (r32float).

import package::shaders::shore_sand_common::SandParams;

@group(0) @binding(0) var<uniform> P: SandParams;
@group(0) @binding(1) var<uniform> R: vec4<u32>;
@group(0) @binding(2) var sceneTex: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;
@group(0) @binding(4) var originOut: texture_storage_2d<rg32float, write>;
@group(0) @binding(5) var seepOut: texture_storage_2d<r32float, write>;

@compute @workgroup_size(8, 8)
fn bake_rect(@builtin(global_invocation_id) id: vec3<u32>) {
  let c = R.xy + id.xy;
  if (c.x >= R.z || c.y >= R.w) { return; }
  let uv = (vec2f(c) + 0.5) / vec2f(textureDimensions(originOut));
  let o = textureSampleLevel(sceneTex, smp, uv, 0.0);
  textureStore(originOut, vec2<i32>(c), vec4<f32>(o.x, o.y, 0.0, 0.0));
  textureStore(seepOut, vec2<i32>(c), vec4<f32>(0.0));
}
