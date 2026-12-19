// Zero the entering strip of a block map (fronts, zones, rollers, raft) after a copy-shift (`shore-sim.md` "The
// window", D2). Bindings (group 0): 0 the strip rect in this map's cells (x0, y0, x1, y1; exclusive end), 1 the map.

@group(0) @binding(0) var<uniform> R: vec4<u32>;
@group(0) @binding(1) var outTex: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn clear(@builtin(global_invocation_id) id: vec3<u32>) {
  let c = R.xy + id.xy;
  if (c.x >= R.z || c.y >= R.w) { return; }
  textureStore(outTex, vec2<i32>(c), vec4<f32>(0.0));
}
