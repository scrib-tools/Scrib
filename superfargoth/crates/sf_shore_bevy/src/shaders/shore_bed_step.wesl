// One jump flood step (`shore-sim.md` C2, Rong & Tan / JFA): each cell keeps the nearest seed among the 3 x 3 taps
// `step` cells apart (packed cell index, `NO_SEED` where none).

struct BedParams {
  at: vec4<f32>,
  ex: vec4<f32>,
  ez: vec4<f32>,
  rect: vec4<u32>,
  grid: vec4<f32>,
}

struct StepParams {
  // x: step in cells.
  step: vec4<u32>,
}

@group(0) @binding(0) var<uniform> B: BedParams;
@group(0) @binding(1) var seedIn: texture_2d<u32>;
@group(0) @binding(2) var seedOut: texture_storage_2d<r32uint, write>;
@group(0) @binding(3) var<uniform> S: StepParams;

const NO_SEED: u32 = 0xffffffffu;

fn seed_pos(s: u32) -> vec2<f32> {
  return vec2<f32>(f32(s & 0xffffu), f32(s >> 16u));
}

@compute @workgroup_size(8, 8)
fn jfa_step(@builtin(global_invocation_id) id: vec3<u32>) {
  let n = vec2<i32>(textureDimensions(seedIn));
  let c = vec2<i32>(id.xy);
  if (c.x >= n.x || c.y >= n.y) { return; }
  let step = i32(S.step.x);
  var best = textureLoad(seedIn, c, 0).x;
  var best_d = 1.0e30;
  if (best != NO_SEED) {
    let d = seed_pos(best) - vec2<f32>(c);
    best_d = dot(d, d);
  }
  for (var dy = -1; dy <= 1; dy += 1) {
    for (var dx = -1; dx <= 1; dx += 1) {
      if (dx == 0 && dy == 0) { continue; }
      let q = c + vec2<i32>(dx, dy) * step;
      if (q.x < 0 || q.y < 0 || q.x >= n.x || q.y >= n.y) { continue; }
      let cand = textureLoad(seedIn, q, 0).x;
      if (cand == NO_SEED) { continue; }
      let d = seed_pos(cand) - vec2<f32>(c);
      let d2 = dot(d, d);
      if (d2 < best_d) {
        best_d = d2;
        best = cand;
      }
    }
  }
  textureStore(seedOut, c, vec4<u32>(best, 0u, 0u, 0u));
}
