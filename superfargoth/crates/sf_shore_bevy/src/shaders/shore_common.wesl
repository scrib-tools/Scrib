// The uniform structs the solver and its surf passes share: the WGSL of Swash's `UniformStruct`
// (`src/gpu/struct.ts`, `src/sim/Water.ts:71-76` at `339d120`, MIT). `WaterParams` is Water.ts's PARAMS order
// (16 fields of 4 bytes, 64 B); `Impulses` 24 x 2 vec4f + count (784 B) and `Sources` 16 x 2 vec4f + count (528 B) are
// bound zero with count 0 until a slice adds a user (`shore-sim.md` decision 3).
//
// `touches_bed` is Swash's `BED_CONTACT`, concatenated into the head of both the solver and the surf module
// (`Water.ts:25-28`): the solver and the surface agree on which gaps are closed to water.

fn touches_bed(bottom: f32, bed: f32) -> bool { return bottom <= bed + 0.03; }

// `shore-sim.md` "The window" (D1-D2): cell centres of the simulated grid. `grid_local_position` is Swash's
// `cell_position` (`src/sim/water.wgsl:47-49`) in the grid's own frame, centred on the grid; `grid_cell_position`
// is the same cell in the window's anchored local frame, whose origin stays fixed while the grid moves: the grid's
// centre sits `origin` metres from the anchor (the grid origin helper, the one adapted kernel change). Swell
// phases and `sea_at` stay in the anchored frame, so a move never shifts the waves.
fn grid_local_position(i: vec2i, dx: f32, n: f32) -> vec2f {
  return (vec2f(i) + 0.5 - 0.5 * n) * dx;
}

fn grid_cell_position(i: vec2i, dx: f32, n: f32, origin: vec2f) -> vec2f {
  return grid_local_position(i, dx, n) + origin;
}

struct WaterParams {
  dt: f32, dx: f32, time: f32, frameDt: f32,
  seaLevel: f32, g: f32, manning: f32, calm: f32,
  rim: f32, swellGain: f32, foamGain: f32, foamLife: f32,
  driftReset: u32, reset: u32, driftCycle: f32, seep: f32,
  // J3 (water-seams.md "Design 2"): the held-water rim's sponge width, m. Then the stones' wetting (shore.stone.*) and the
  // fronts' widest face (shore.front.reach), and padding to the 96 B uniform size.
  riverRim: f32, dampWet: f32, dampFilm: f32, dampSpread: f32,
  dampFilmTime: f32, dampDry: f32, frontReach: f32, damPad0: f32,
}

struct Impulses {
  item: array<vec4f, 48>,
  count: u32,
}

struct Sources {
  item: array<vec4f, 32>,
  count: u32,
}

// Swash `common.wgsl:19-29`: B-spline filter in four bilinear taps.
fn sample_smooth(t: texture_2d<f32>, smp: sampler, uv: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(t));
    let p = uv * size - 0.5;
    let i = floor(p);
    let f = p - i;
    let f2 = f * f;
    let f3 = f2 * f;
    let w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
    let w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    let w3 = f3 / 6.0;
    let w2 = 1.0 - w0 - w1 - w3;
    let g0 = w0 + w1;
    let g1 = w2 + w3;
    let a = (i - 0.5 + w1 / g0) / size;
    let b = (i + 1.5 + w3 / g1) / size;
    return (textureSampleLevel(t, smp, vec2<f32>(a.x, a.y), 0.0) * g0.x + textureSampleLevel(t, smp, vec2<f32>(b.x, a.y), 0.0) * g1.x) * g0.y
         + (textureSampleLevel(t, smp, vec2<f32>(a.x, b.y), 0.0) * g0.x + textureSampleLevel(t, smp, vec2<f32>(b.x, b.y), 0.0) * g1.x) * g1.y;
}
