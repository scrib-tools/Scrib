// The sand scene map (`shore-sim.md` C2): `rgba32float` x = undisturbed height relative to the still sea (the filled
// sand-grid height), y = signed distance to the waterline from the jump flood's nearest seed, metres, positive
// inland; `+domain` / `-domain` when the square lies wholly on one side (as `signed_shore_distance`).

struct BedParams {
  at: vec4<f32>,
  ex: vec4<f32>,
  ez: vec4<f32>,
  rect: vec4<u32>,
  grid: vec4<f32>,
}

@group(0) @binding(0) var<uniform> B: BedParams;
@group(0) @binding(1) var seedIn: texture_2d<u32>;
@group(0) @binding(2) var heightIn: texture_2d<f32>;
@group(0) @binding(3) var sceneOut: texture_storage_2d<rgba32float, write>;

const NO_SEED: u32 = 0xffffffffu;

@compute @workgroup_size(8, 8)
fn jfa_finalize(@builtin(global_invocation_id) id: vec3<u32>) {
  let n = vec2<i32>(textureDimensions(heightIn));
  let c = vec2<i32>(id.xy);
  if (c.x >= n.x || c.y >= n.y) { return; }
  let h = textureLoad(heightIn, c, 0).x;
  let seed = textureLoad(seedIn, c, 0).x;
  let land = h >= 0.0;
  var d = B.at.w;
  if (seed != NO_SEED) {
    let s = vec2<f32>(f32(seed & 0xffffu), f32(seed >> 16u));
    d = length(s - vec2<f32>(c)) * B.grid.y;
  }
  textureStore(sceneOut, c, vec4<f32>(h, select(-d, d, land), 0.0, 0.0));
}
