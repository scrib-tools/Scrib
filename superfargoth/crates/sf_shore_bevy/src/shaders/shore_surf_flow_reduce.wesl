// B1: the flow mip chain read back beside `surface` (shore-sim.md B1).
//
// `shore_surf.wesl` `foam` stores the depth-averaged flow (`vel`) into the `flow` texture at full resolution every
// frame (Swash `src/sim/surf.wgsl:204` at `339d120`, MIT). The CPU water query reads a coarse velocity field from the
// same readback as the reduced `surface` mip; Swash's `surface` has six mips (`Water.ts:172-199`), the flow chain is
// ours: each coarser mip is a 2x2 average of the one below, the same reduction as `shore_surf.wesl` `reduce`.

@group(0) @binding(0) var flowIn: texture_2d<f32>;
@group(0) @binding(1) var flowOut: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn reduce_flow(@builtin(global_invocation_id) gid: vec3u) {
  let o = vec2i(gid.xy);
  if (any(o >= vec2i(textureDimensions(flowOut)))) { return; }
  let p = o * 2;
  let a = textureLoad(flowIn, p, 0);
  let b = textureLoad(flowIn, p + vec2i(1, 0), 0);
  let c = textureLoad(flowIn, p + vec2i(0, 1), 0);
  let d = textureLoad(flowIn, p + vec2i(1, 1), 0);
  textureStore(flowOut, o, (a + b + c + d) * 0.25);
}
