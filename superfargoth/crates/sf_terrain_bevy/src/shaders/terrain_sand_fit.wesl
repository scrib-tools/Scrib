// Adapted glue between Swash's sand look and our terrain material (`shore-sim.md` C4): Swash `materials/sand.wgsl`'s
// `sand_fragment` on our inputs. The simulated height grid, the detail field, water light, caustics, spray landing,
// fire and sky occlusion of Swash's material are not here (the terrain draws the ground; our renderer lights it).
// Wetness, film, ripple strength and packing come from the ground window (`ground_wet_at`), and the far state
// (`terrain_sand_far.wesl`: Swash's `bed_farState` with the ground water's damp band) where the window is not;
// everything else is `terrain_sand.wesl` verbatim.

import super::terrain_sand;
import super::terrain_sand_far::{sand_far_state, sand_submerged, sand_ripple_border, sand_washed_smooth};
import super::common::{pf, P_GROUND, P_GROUND_AXES, P_GROUND_SAND, ground_wet, ground_wet_sampler, ground_water_at};

// The sand state (moisture, film, ripple strength, packing) at render-space XZ `xz` (world XZ `wxz`, height `y`):
// the window's state blended with the far state (`terrain_sand_far.wesl`) by the window's weight, the far state alone outside it (the
// `swash` arm draws there too, the `texture` arm only where the weight is above 0, `terrain.wesl`).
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

// How far the sand at render-space XZ `xz` and height `y` lies under water: the window's own water inside it, the still
// sea outside. `P_GROUND_SAND.w` 0 (`terrain.sand_look.water_depth` off): the still sea everywhere.
fn sand_submerged_at(xz: vec2<f32>, y: f32, sea: f32) -> f32 {
  var water = vec2<f32>(0.0);
  if pf(P_GROUND_SAND).w > 0.5 {
    water = ground_water_at(xz);
  }
  return sand_submerged(y, sea, water.x, water.y);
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
  state_in: vec4<f32>,
  sea: f32,
  submerged: f32,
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
  var state = state_in;
  var border = sea;
  if pf(P_GROUND_SAND).w > 0.5 {
    border = sand_ripple_border(xz, sea);
    state.z *= sand_washed_smooth(y, border);
  }
  var P: terrain_sand::sand_Point;
  P.xz = xz;
  P.y = y;
  P.dx = dx;
  P.dy = dy;
  P.state = state;
  P.macroSlope = macro_slope;
  P.wind = wind;
  P.waves = wind;
  P.flavour = terrain_sand::sand_rippleFlavour(y, border);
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

// The `texture` arm of `terrain.sand_look.style`: the layer's own texture is the dry sand, and only what the waves do
// to it is Swash's, split as Swash splits it: the moisture part of `sand_surface` (pores fill: `sand_moistAlbedo` on
// the layer albedo, the gloss of wet sand as the same ratio on the layer roughness) and `sand_soakMargin` here,
// before our PBR lights the ground; `sand_shadeFilm` (the film and its sky mirror) after it, from `film`. Packing
// and the ripples, grains and glints of `sand_surface` belong to the procedural sand and are not drawn.
struct SandWetting {
  albedo: vec3<f32>,
  roughness: f32,
  /// Factor on the ground's reflectance: below the film the sand has no surface against air (`sand_soakMargin`).
  specular: f32,
  film: terrain_sand::sand_Film,
}

// Swash `sand_surface`'s moisture steps (moisture 0.1-0.3 damp, from 0.72 to 1 saturated; film or water above it
// soaks it) on `albedo` and `roughness` at world XZ `xz` (`submerged` from `sand_submerged_at`), the film laid as `sand_look` lays it.
fn sand_wetting(
  albedo: vec3<f32>,
  roughness: f32,
  xz: vec2<f32>,
  dx: vec2<f32>,
  dy: vec2<f32>,
  state: vec4<f32>,
  submerged: f32,
  time: f32,
  noiseMap: texture_2d<f32>,
  samp: sampler,
) -> SandWetting {
  let m = clamp(state.x, 0.0, 1.0);
  let film = clamp(state.y, 0.0, 1.0) * (1.0 - submerged);
  let damp = smoothstep(0.10, 0.30, m);
  let soaked = max(smoothstep(0.72, 1.0, m), max(film, submerged));
  let wet = max(0.4 * damp + 0.6 * soaked, soaked);
  let path = 1.0 + 0.8 * damp + 1.7 * soaked;
  let bulk = clamp(albedo, vec3<f32>(0.002), vec3<f32>(0.95));
  let F = terrain_sand::sand_filmAt(noiseMap, samp, xz, dx, dy, film, 0.0, time);
  var out: SandWetting;
  out.albedo = min(albedo * terrain_sand::sand_moistAlbedo(bulk, path) / bulk, vec3<f32>(0.95));
  // Swash's unresolved gloss: 0.92 dry, 0.62 wet, 0.07 less soaked; 0.30 at the film's margin.
  out.roughness = mix(roughness * (mix(0.92, 0.62, wet) - 0.07 * soaked) / 0.92, 0.30, F.margin);
  out.specular = 1.0 - F.coverage;
  out.film = F;
  return out;
}
