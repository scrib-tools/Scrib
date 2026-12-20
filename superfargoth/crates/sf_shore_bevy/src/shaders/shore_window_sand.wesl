// The sand cells of the entering strip after a copy-shift (`shore-sim.md` "The window", D2): Swash's `init`
// (`src/sim/sand/grid.wgsl:250-262` at `339d120`, MIT) on a rect, from the scene map, and the hidden-change map
// cleared. Bindings (group 0): 0 SandParams, 1 the sand-cell strip rect (x0, y0, x1, y1; exclusive end), 2 the scene
// map, 3 its sampler, 4 height out (r32float), 5 state out (rgba16float), 6 hidden out (rg32float).

import package::shaders::shore_sand_common::{SandParams, sandsim_restingTable, sandsim_band, sandsim_onGround};
import package::shaders::shore_noise::gnoise;

@group(0) @binding(0) var<uniform> P: SandParams;
@group(0) @binding(1) var<uniform> R: vec4<u32>;
@group(0) @binding(2) var sceneTex: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;
@group(0) @binding(4) var heightOut: texture_storage_2d<r32float, write>;
@group(0) @binding(5) var stateOut: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var hiddenOut: texture_storage_2d<rg32float, write>;

// Swash's `sandsim_patches` and `sandsim_uneven` (`grid.wgsl:352-353`).
fn uneven_patches(p: vec2f) -> f32 { return clamp(0.5 + 0.42 * gnoise(p * 1.3 + 7.0) + 0.30 * gnoise(p * 5.2) + 0.16 * gnoise(p * 19.0), 0.0, 1.0); }
fn uneven(p: vec2f) -> f32 { return 0.05 * (uneven_patches(p) - 0.5); }

@compute @workgroup_size(8, 8)
fn init_rect(@builtin(global_invocation_id) id: vec3<u32>) {
  let c = R.xy + id.xy;
  if (c.x >= R.z || c.y >= R.w) { return; }
  let uv = (vec2f(c) + 0.5) / vec2f(textureDimensions(heightOut));
  let p = (uv - 0.5) * P.domain;
  let y = textureSampleLevel(sceneTex, smp, uv, 0.0).x;
  let shore = textureSampleLevel(sceneTex, smp, uv, 0.0).y;
  textureStore(heightOut, vec2<i32>(c), vec4<f32>(y, 0.0, 0.0, 0.0));
  // The last high waves left a damp band with an uneven edge.
  // Ours: the patterns at the spot's world place (`sandsim_onGround`), as `init` and `evolve` draw them.
  let at = sandsim_onGround(P, p);
  let edge = y - P.seaLevel + 0.05 * gnoise(at * 0.9 + 4.0) + 0.02 * gnoise(at * 3.1);
  let below = smoothstep(0.02, -0.02, y - P.seaLevel);
  let ripples = max(smoothstep(0.05, 0.3, edge), 0.85 * smoothstep(0.35, 1.0, P.seaLevel - y));
  // Above it the damp band that the ground water holds, as evolve keeps it.
  let table = min(sandsim_restingTable(P.seaLevel, shore), max(y, P.seaLevel));
  let band = sandsim_band(y - table - uneven(at));
  textureStore(stateOut, vec2<i32>(c), vec4<f32>(max(max(0.74 * smoothstep(0.42, 0.20, edge), below), band), below, ripples, 0.0));
  textureStore(hiddenOut, vec2<i32>(c), vec4<f32>(0.0));
}
