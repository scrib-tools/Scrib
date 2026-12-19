// The jump flood's seed pass (`shore-sim.md` C2): every sand-grid cell on the waterline (a 4-neighbour of the other
// side of `height >= 0`, `sf_shore::sand::signed_shore_distance`'s boundary) holds its own packed cell index in the
// `r32uint` seed map; every other cell is `NO_SEED`. Replaces the CPU chamfer.

struct BedParams {
  at: vec4<f32>,
  ex: vec4<f32>,
  ez: vec4<f32>,
  rect: vec4<u32>,
  grid: vec4<f32>,
}

@group(0) @binding(0) var<uniform> B: BedParams;
@group(0) @binding(1) var heightIn: texture_2d<f32>;
@group(0) @binding(2) var seedOut: texture_storage_2d<r32uint, write>;

const NO_SEED: u32 = 0xffffffffu;

@compute @workgroup_size(8, 8)
fn jfa_seed(@builtin(global_invocation_id) id: vec3<u32>) {
  let n = vec2<i32>(textureDimensions(heightIn));
  let c = vec2<i32>(id.xy);
  if (c.x >= n.x || c.y >= n.y) { return; }
  let land = textureLoad(heightIn, c, 0).x >= 0.0;
  var boundary = false;
  let offsets = array<vec2<i32>, 4>(vec2<i32>(1, 0), vec2<i32>(-1, 0), vec2<i32>(0, 1), vec2<i32>(0, -1));
  for (var k = 0; k < 4; k += 1) {
    let q = c + offsets[k];
    if (q.x < 0 || q.y < 0 || q.x >= n.x || q.y >= n.y) { continue; }
    if ((textureLoad(heightIn, q, 0).x >= 0.0) != land) { boundary = true; }
  }
  let seed = select(NO_SEED, (u32(c.x) & 0xffffu) | (u32(c.y) << 16u), boundary);
  textureStore(seedOut, c, vec4<u32>(seed, 0u, 0u, 0u));
}
