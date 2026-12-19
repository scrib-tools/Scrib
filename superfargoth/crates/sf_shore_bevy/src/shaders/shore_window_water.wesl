// The entering strips of a moving world grid (`shore-sim.md` "The window", D2): reset the water state of the cells a
// copy-shift leaves empty to still water at the outside level. The bed, solids and pressure head follow `prepare`'s
// reset branch (`shore_water.wesl:96-124`), so a strip matches a fresh reset of that rect; the level is the still sea
// plus `sea_at` at the cell's anchored position (`grid_cell_position`, D2). Foam, drift and damp start at 0.
//
// Bindings (group 0): 0 WaterParams, 1 state out, 2 bed (`sandHeight`), 3 solids, 4 load out, 5 foam out, 6 drift
// out, 7 damp out, 8 the strip rect (x0, y0, x1, y1; exclusive end), 9 the swell (`sea_at` and `grid_origin`,
// `shore_sea.wesl`). A compute stage holds at most four storage textures here, so `reset_rect` writes state, load,
// foam and damp, and `reset_drift_rect` writes drift (binding 6) in its own dispatch.

import package::shaders::shore_common::{WaterParams, touches_bed, grid_cell_position};
import package::shaders::shore_sea::{sea_at, grid_origin};

@group(0) @binding(0) var<uniform> P: WaterParams;
@group(0) @binding(1) var stateOut: texture_storage_2d<rgba32float, write>;
@group(0) @binding(2) var sandHeight: texture_2d<f32>;
@group(0) @binding(3) var solids: texture_2d<f32>;
@group(0) @binding(4) var loadOut: texture_storage_2d<r32float, write>;
@group(0) @binding(5) var foamOut: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var driftOut: texture_storage_2d<rgba32float, write>;
@group(0) @binding(7) var dampOut: texture_storage_2d<r32float, write>;
@group(0) @binding(8) var<uniform> R: vec4<u32>;

@compute @workgroup_size(8, 8)
fn reset_rect(@builtin(global_invocation_id) id: vec3<u32>) {
  let c = R.xy + id.xy;
  if (c.x >= R.z || c.y >= R.w) { return; }
  let i = vec2<i32>(c);
  let n = vec2<f32>(textureDimensions(stateOut));
  let sand = textureLoad(sandHeight, i, 0).x;
  let solid = textureLoad(solids, i, 0);
  let level = P.seaLevel + sea_at(grid_cell_position(i, P.dx, n.x, grid_origin()), 0.0).height;
  var bed = sand;
  var press = 0.0;
  if (solid.y > sand + 0.01) {
    if (touches_bed(solid.w, sand)) {
      bed = solid.y;
    } else {
      bed += max(min(solid.y, level) - solid.w, 0.0);
    }
  }
  if (solid.x > max(solid.y, sand) + 0.01) {
    let bottom = -solid.z;
    if (touches_bed(bottom, bed)) {
      bed = solid.x;
    } else {
      press = clamp(min(solid.x, level) - max(bottom, solid.y), 0.0, 3.0);
    }
  }
  textureStore(stateOut, i, vec4<f32>(max(level - bed - press, 0.0), 0.0, 0.0, bed));
  textureStore(loadOut, i, vec4<f32>(press, 0.0, 0.0, 0.0));
  textureStore(foamOut, i, vec4<f32>(0.0));
  textureStore(dampOut, i, vec4<f32>(0.0));
}

@compute @workgroup_size(8, 8)
fn reset_drift_rect(@builtin(global_invocation_id) id: vec3<u32>) {
  let c = R.xy + id.xy;
  if (c.x >= R.z || c.y >= R.w) { return; }
  textureStore(driftOut, vec2<i32>(c), vec4<f32>(0.0));
}
