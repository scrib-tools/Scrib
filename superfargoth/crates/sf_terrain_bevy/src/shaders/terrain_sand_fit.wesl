// Adapted glue between Swash's sand look and our terrain material (`shore-sim.md` C4): Swash `materials/sand.wgsl`'s
// `sand_fragment` on our inputs. The simulated height grid, the detail field, water light, caustics, spray landing,
// fire and sky occlusion of Swash's material are not here (the terrain draws the ground; our renderer lights it).
// Wetness, film, ripple strength and packing come from the ground window (`ground_wet_at`), and Swash's dry far
// state (`bed_farState`) where the window is not; everything else is `terrain_sand.wesl` verbatim.

import super::terrain_sand;
import super::common::{pf, P_GROUND, P_GROUND_AXES, ground_wet, ground_wet_sampler};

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

// Beyond the square nothing is simulated: the sand there is wet below the reach of the waves and dry above, as the
// sand inside starts out (Swash `materials/sand.wgsl` `bed_farState`, `sandsim init`).
fn sand_far_state(xz: vec2<f32>, y: f32, sea: f32) -> vec4<f32> {
  let edge = y - sea + 0.05 * sand_gnoise(xz * 0.9 + 4.0) + 0.02 * sand_gnoise(xz * 3.1);
  let below = 1.0 - smoothstep(-0.02, 0.02, y - sea);
  return vec4<f32>(max(0.74 * (1.0 - smoothstep(0.20, 0.42, edge)), below), below, max(smoothstep(0.05, 0.3, edge), 0.85 * smoothstep(0.35, 1.0, sea - y)), 0.0);
}

// The sand state (moisture, film, ripple strength, packing) at render-space XZ `xz` (world XZ `wxz`, height `y`):
// the window's state blended with Swash's dry far state by the window's weight (the look itself draws only where
// that weight is above 0, `terrain.wesl`), the far state alone outside it.
fn sand_state_at(xz: vec2<f32>, wxz: vec2<f32>, y: f32, sea: f32) -> vec4<f32> {
  let far = sand_far_state(wxz, y, sea);
  let f = pf(P_GROUND);
  let a = pf(P_GROUND_AXES);
  if f.w <= 0.0 || f.z <= 0.0 {
    return far;
  }
  let d = xz - f.xy;
  let local = vec2<f32>(dot(d, a.xy), dot(d, a.zw));
  let w = clamp(smoothstep(0.1, 3.0, 0.5 * f.z - max(abs(local.x), abs(local.y))) * f.w, 0.0, 1.0);
  if w <= 0.0 {
    return far;
  }
  return mix(far, textureSampleLevel(ground_wet, ground_wet_sampler, local / f.z + 0.5, 0.0), w);
}

// Wind and wave travel directions at the terrain material (world XZ, unit): inland along the window's local +Z
// (`P_GROUND_AXES.zw`, the way the swell runs in) inside the window, +X without one. Off the window the same
// direction keeps the dry far state's ripple flavour consistent across the rim.
fn sand_wind_dir() -> vec2<f32> {
  let a = pf(P_GROUND_AXES);
  let ez = a.zw;
  return select(vec2<f32>(1.0, 0.0), normalize(ez + vec2<f32>(1e-6, 0.0)), dot(ez, ez) > 1e-6);
}

struct SandLook {
  surface: terrain_sand::sand_Surface,
  film: terrain_sand::sand_Film,
  /// Shading normal: macro slope + detail slope (Swash `sand_fragment`).
  normal: vec3<f32>,
  /// Water skin normal of the film: macro slope + film slope.
  skin: vec3<f32>,
}

// Swash `sand_fragment` (the parts that need the baked sand maps and the sand state): the surface at world XZ `xz`
// (height `y`, derivatives `dx`/`dy`, `macro_slope` of the ground, `state` from `sand_state_at`), with the film
// laid on the surface (`sand_filmAt` at `time`, `sand_soakMargin`).
fn sand_look(
  xz: vec2<f32>,
  y: f32,
  dx: vec2<f32>,
  dy: vec2<f32>,
  macro_slope: vec2<f32>,
  state: vec4<f32>,
  sea: f32,
  wind: vec2<f32>,
  time: f32,
  sun: vec3<f32>,
  eye: vec3<f32>,
  grainColor: texture_2d<f32>,
  grainShape: texture_2d<f32>,
  detailColor: texture_2d<f32>,
  detailShape: texture_2d<f32>,
  noiseMap: texture_2d<f32>,
  rippleMap: texture_2d<f32>,
  samp: sampler,
) -> SandLook {
  let submerged = smoothstep(0.0, 0.004, sea - y);
  var P: terrain_sand::sand_Point;
  P.xz = xz;
  P.y = y;
  P.dx = dx;
  P.dy = dy;
  P.state = state;
  P.macroSlope = macro_slope;
  P.wind = wind;
  P.waves = wind;
  P.flavour = terrain_sand::sand_rippleFlavour(y, sea);
  P.submerged = submerged;
  P.relief = 0.0;
  P.sun = sun;
  P.eye = eye;
  var S = terrain_sand::sand_surface(P, grainColor, grainShape, detailColor, detailShape, noiseMap, rippleMap, samp);
  let F = terrain_sand::sand_filmAt(noiseMap, samp, xz, dx, dy, clamp(state.y, 0.0, 1.0) * (1.0 - submerged), S.height, time);
  S = terrain_sand::sand_soakMargin(S, F);
  let n = normalize(vec3<f32>(-macro_slope.x - S.slope.x, 1.0, -macro_slope.y - S.slope.y));
  let skin = normalize(vec3<f32>(-(macro_slope.x + F.slope.x), 1.0, -(macro_slope.y + F.slope.y)));
  var out: SandLook;
  out.surface = S;
  out.film = F;
  out.normal = n;
  out.skin = skin;
  return out;
}
