// The sand's state where nothing is simulated (`shore-sim.md` C4): Swash's dry far state (`materials/sand.wgsl`
// `bed_farState` at 339d120, MIT) with the damp band the ground water holds, as the shore's sand starts out and rests
// on sand the waves never reach (Swash `src/sim/sand/grid.wgsl` `init` and `evolve`, `common.wgsl` `sandsim_band`). Swash's
// far state leaves the band out; inside a square it holds up to ~0.9 m above the ground water, so without it the
// sand inside a square read damp and the sand beyond dry, along a straight edge at the square's rim (owner's look
// 2026-12-20). Patterns are drawn at world XZ, as the shore's sand draws them (`sf_shore_bevy`
// `shore_sand_common.wesl` `sandsim_onGround`). Plain functions, no bindings: the shore's tests link it to check the
// shore's sand against it.

// Swash `src/shaders/noise.wgsl` at 339d120: `hash21`, `noise_grad`, `gnoise` (verbatim).
fn sand_hash21(p: vec2<f32>) -> f32 {
  var q = fract(vec3<f32>(p.xyx) * vec3<f32>(0.1031, 0.1030, 0.0973));
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
fn sand_noise_grad(i: vec2<f32>) -> vec2<f32> {
  let a = sand_hash21(i) * 6.2831853;
  return vec2<f32>(cos(a), sin(a));
}
fn sand_gnoise(p: vec2<f32>) -> f32 {
  let i = floor(p);
  let f = p - i;
  let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  let a = dot(sand_noise_grad(i), f);
  let b = dot(sand_noise_grad(i + vec2<f32>(1.0, 0.0)), f - vec2<f32>(1.0, 0.0));
  let c = dot(sand_noise_grad(i + vec2<f32>(0.0, 1.0)), f - vec2<f32>(0.0, 1.0));
  let d = dot(sand_noise_grad(i + vec2<f32>(1.0, 1.0)), f - vec2<f32>(1.0, 1.0));
  return 1.5 * mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Swash `src/sim/sand/common.wgsl` `sandsim_retained`, `sandsim_band` and `grid.wgsl` `sandsim_patches`,
// `sandsim_uneven` (verbatim maths): share of the pores filled at `above` metres over the ground water, the damp
// band capillary rise holds there, and the band's uneven edge.
fn sand_retained(above: f32) -> f32 {
  return 0.0286 + 0.9714 * pow(1.0 + pow(max(3.5 * above, 1.0e-6), 4.5), -0.42);
}
fn sand_band(above: f32) -> f32 {
  return min(sand_retained(above), mix(0.9, 0.70, smoothstep(0.015, 0.10, above))) * (1.0 - smoothstep(0.45, 0.9, above));
}
fn sand_uneven(p: vec2<f32>) -> f32 {
  let patches = clamp(0.5 + 0.42 * sand_gnoise(p * 1.3 + 7.0) + 0.30 * sand_gnoise(p * 5.2) + 0.16 * sand_gnoise(p * 19.0), 0.0, 1.0);
  return 0.05 * (patches - 0.5);
}

// How far the sand at height `y` lies under water (0 dry, 1 under it): by the depth `water` the shore's simulation has
// there, times its weight `w`, and by the still `sea` where nothing is simulated (Swash `materials/sand.wgsl`
// `water_light`, `sand_fragment` 362). By the still sea alone, sand under a wave that ran up kept the drained beach's
// film and gloss, and the ground turned lighter along the still waterline, metres inside the water (BG-559).
fn sand_submerged(y: f32, sea: f32, water: f32, w: f32) -> f32 {
  return smoothstep(0.0, 0.004, mix(max(sea - y, 0.0), water, w));
}

// Where the sea bed's ripples end and the beach's begin: the still sea with an uneven edge (Swash `sand_fragment` 358).
fn sand_ripple_border(xz: vec2<f32>, sea: f32) -> f32 {
  return sea + 0.03 * sand_gnoise(xz * 0.9) + 0.012 * sand_gnoise(xz * 3.7);
}

// The face of the beach between the two kinds of ripples is washed smooth, so they never meet (Swash 359): the factor
// on the ripples' strength at height `y`.
fn sand_washed_smooth(y: f32, border: f32) -> f32 {
  return smoothstep(0.06, 0.17, abs(y - border - 0.06));
}

// Ground water level beyond the square: Swash's resting table (`common.wgsl` `sandsim_restingTable`, 0.15 m over the
// sea a few metres inland) far from the waterline, as the shore's `init` lays it, never above the sand or below the sea.
// tunables: const (Swash's sim law, the same number as the shore's sand; not a look setting)
const SAND_FAR_TABLE: f32 = 0.15;

// Beyond the square nothing is simulated: the sand there is wet below the reach of the waves, damp in the band the
// ground water holds and dry above, as the sand inside starts out (Swash `bed_farState` and `sandsim init`).
// `xz` world XZ, `y` height and `sea` the still sea level, world metres.
fn sand_far_state(xz: vec2<f32>, y: f32, sea: f32) -> vec4<f32> {
  let edge = y - sea + 0.05 * sand_gnoise(xz * 0.9 + 4.0) + 0.02 * sand_gnoise(xz * 3.1);
  let below = 1.0 - smoothstep(-0.02, 0.02, y - sea);
  let table = min(sea + SAND_FAR_TABLE, max(y, sea));
  let band = sand_band(y - table - sand_uneven(xz));
  return vec4<f32>(max(max(0.74 * (1.0 - smoothstep(0.20, 0.42, edge)), below), band), below, max(smoothstep(0.05, 0.3, edge), 0.85 * smoothstep(0.35, 1.0, sea - y)), 0.0);
}
