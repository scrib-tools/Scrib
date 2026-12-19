// The simulated shore's bed and sand scene heights from the terrain (`shore-sim.md` C2, `fill_bed`): `fill_water`
// stores the terrain's base height relative to the still sea at the water grid's cell centres (the solver's bed,
// `r32float`), `fill_scene` the same at the sand grid's cell centres (the sand scene map's height channel, `r32float`,
// read by the jump flood and the finalize pass). Local cell centres and the window frame are `BedParams`
// (`bed.rs`); the terrain height comes from `sf_terrain_bevy::shaders::base_height`, whose clipmap bindings sit in
// group 0 at 100..113 (`TERRAIN_BLEND`, as `blend.wesl`).

import sf_terrain_bevy::shaders::base_height::base_height;

struct BedParams {
  // World XZ of the window centre, the still sea level (world Y), the window side (m).
  at: vec4<f32>,
  // Local +X and +Z of the window in world XZ.
  ex: vec4<f32>,
  ez: vec4<f32>,
  // Cell rectangle in this grid (x0, z0, x1, z1), exclusive end.
  rect: vec4<u32>,
  // Grid side (cells), cell size (m), the window centre in the terrain's render space XZ (world minus origin).
  grid: vec4<f32>,
}

@group(0) @binding(0) var<uniform> B: BedParams;
@group(0) @binding(1) var heightOut: texture_storage_2d<r32float, write>;

// Local (x, z) of a cell in the window's frame (`cell_position`: cell centres over the square).
fn cell_local(c: vec2<u32>) -> vec2<f32> {
  return (vec2<f32>(f32(c.x), f32(c.y)) + 0.5 - 0.5 * B.grid.x) * B.grid.y;
}

// The terrain's base height at a local point, relative to the still sea.
fn bed_at(local: vec2<f32>) -> f32 {
  let render = B.grid.zw + B.ex.xy * local.x + B.ez.xy * local.y;
  return base_height(render) - B.at.z;
}

@compute @workgroup_size(8, 8)
fn fill_water(@builtin(global_invocation_id) id: vec3<u32>) {
  let c = vec2<u32>(B.rect.x + id.x, B.rect.y + id.y);
  if (c.x >= B.rect.z || c.y >= B.rect.w) { return; }
  textureStore(heightOut, vec2<i32>(c), vec4<f32>(bed_at(cell_local(c)), 0.0, 0.0, 0.0));
}

@compute @workgroup_size(8, 8)
fn fill_scene(@builtin(global_invocation_id) id: vec3<u32>) {
  let c = vec2<u32>(B.rect.x + id.x, B.rect.y + id.y);
  if (c.x >= B.rect.z || c.y >= B.rect.w) { return; }
  textureStore(heightOut, vec2<i32>(c), vec4<f32>(bed_at(cell_local(c)), 0.0, 0.0, 0.0));
}
