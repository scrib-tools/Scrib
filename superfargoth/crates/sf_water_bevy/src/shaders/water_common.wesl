// sf_water_bevy: what the water draw and the velocity redraw share (water.md "Mesh",
// "Floating origin"): the clipmap's vertex placement and the cascade lookups.

import super::water_local_swell::{LocalSwell, ocean_attenuation, sea_at, sea_breaking, square_distance};
import super::water_thin_film::film_level;

struct WaterParams {
    phase01: vec4<f32>,
    phase23: vec4<f32>,
    sizes: vec4<f32>,
    lambda_min: vec4<f32>,
    absorption: vec4<f32>,
    scattering: vec4<f32>,
    clip: vec4<f32>,
    foam: vec4<f32>,
    misc: vec4<f32>,
    // (swell scale, chop scale, bounded 0/1, shore field on 0/1).
    waves: vec4<f32>,
    // Render-space XZ rectangle (min x, min z, max x, max z) of a bounded body.
    bounds: vec4<f32>,
    // Shore field: render-space XZ of its corner, 1 / its extent (m).
    shore: vec4<f32>,
    // (range m, swell ramp m, chop ramp m, chop floor).
    shore2: vec4<f32>,
    // (time s, shore foam band m, shore normal floor, shore foam of the body's own look).
    misc2: vec4<f32>,
    // Optics map: render-space XZ of cell (0, 0)'s centre, 1 / cell size, on 0/1.
    regions: vec4<f32>,
    // SSPR: (wave distortion; reflection texel scale, 0 = off for this surface; plane level; 1 = second bounce).
    reflection: vec4<f32>,
    // A sloping water's mirror (RF-6): (how far its image may slip, radians; 0 = this surface is level;
    // the same for a level surface that does not lie in the mirrored plane, 0 = it does and mirrors whole; 0, 0).
    mirror: vec4<f32>,
    // Shore waves (W-GERSTNER, `sf_water::ShoreWaves`): (ω per train rad/s ×3, previous frame's time s);
    // (offshore amplitude m, swash m, beach slope, band m); (land margin m, variation, noise origin
    // x, z m: the floating origin modulo `sf_water::shore_waves::NOISE_PERIOD`).
    swash: vec4<f32>,
    swash2: vec4<f32>,
    swash3: vec4<f32>,
    // A sea-state transition (W-WIND, `sf_water::ShoreWaves::blend`): (ω of the trains crossfaded
    // from ×3, weight of `swash.xyz` against them; 1 = none).
    swash4: vec4<f32>,
    // Shore foam (WA-6): (breaking ratio of a full band, `sf_water::ShoreSettings::foam_full_breaking`;
    // breaker foam on 0/1 (SF-1, `--off surffoam` = 0); its lace's noise origin x, z m: the floating
    // origin modulo `sf_water::shore_waves::NOISE_PERIOD`, set on every surface).
    shore3: vec4<f32>,
    // Breaker foam (SF-1, `sf_water::SurfFoam`): (birth start, birth full, bore decay rad, front rad);
    // (lace cells per noise period, lace width fresh, aged, feather in cells); (lace variation,
    // albedo fresh, aged, aged tint); (aged opacity, glow, relief m, swash residue rad); (contact
    // on calm water, contact line share, swash spread, 0).
    surf: vec4<f32>,
    surf2: vec4<f32>,
    surf3: vec4<f32>,
    surf4: vec4<f32>,
    surf5: vec4<f32>,
    // Rain rings (R1, `sf_water_bevy::WaterRain`): (intensity 0..1, 0 = no rings or switched off;
    // ring clock s; strength; 0); (fade near m, fade far m of pixel footprint; 0, 0).
    rain: vec4<f32>,
    rain2: vec4<f32>,
    // River flow (`sf_water_bevy::WaterFlowSettings`, read only with `WATER_FLOW`): (cycle clock s,
    // cycle s, advection scale, phase noise share); (phase noise cells per noise period, normal
    // gain, foam start m/s, foam full m/s); (foam cover at full speed; join fade 0..1, read with
    // `WATER_RIVERNESS`: 0 = the ribbon ends hard; the river's own ripples on 0/1, read with `WATER_RIBBON`; their
    // slope per texture unit); (the ripples' tiles per metre: broad across and along the river, fine across and
    // along); (the drift so far along the river, broad and fine, tiles; drift m/s; 1 / streak);
    // (directions the ripples run in; current of full ripples m/s; 0, 0), read with `WATER_CURRENT`.
    flow: vec4<f32>,
    flow2: vec4<f32>,
    flow3: vec4<f32>,
    flow4: vec4<f32>,
    flow5: vec4<f32>,
    flow6: vec4<f32>,
    // Falling water (`fall.rs`), read with `WATER_FALL`: (white; largest share of holes; the strands' noise periods per metre of
    // pattern; metres of pattern per second of falling); (how far the white pattern has fallen m, and the strands', periods; relief;
    // a strand's width m).
    fall: vec4<f32>,
    fall2: vec4<f32>,
    // Surf shape (SF-2, `sf_water::SurfShape`; its height gain is already in `swash2.x`): (break
    // sharpness p when on, 0 = off (`--off surfskew`); breaker γ; steepen start; bore start); (bore full; skew at the end of the
    // steepening; skew of the full bore; bore loop cap); (minimum crest height at the break line m;
    // gap cells per noise period; gap share; gap feather).
    shape: vec4<f32>,
    shape2: vec4<f32>,
    shape3: vec4<f32>,
    // The surface seen from below (U2, `medium.rs` `WaterBelow::slot`): (light at the surface the
    // medium in-scatters, before exposure; Snell + TIR on the back faces 0/1, `water.below`).
    below: vec4<f32>,
    // Caustics from above (U5c, `caustics.rs` `WaterCausticsSlots`): (strength × the direct share
    // s_dir; the body's own look caustics; planes drawn, 0 = off; 0).
    caustics: vec4<f32>,
    // (unit direction toward the key light; 0).
    caustics2: vec4<f32>,
    // (the flat sea's refracted direction t0; 0).
    caustics3: vec4<f32>,
    // (fade in m, fade start m, depth max m; 0).
    caustics4: vec4<f32>,
    // (view fade start m, view fade end m; the one-plane mode's blend depth m (0 = planes), its coarsest mip).
    caustics5: vec4<f32>,
    // Plane depths, m (plane k = caustics_depths[k / 4][k % 4]).
    caustics_depths: array<vec4<f32>, 2>,
    // The foam texture's look (FO-1, `water_foam.wesl`): (on 0/1; its tiles, lattice corners across and lattice row pairs down per
    // noise period); (edge softness fresh, aged; mips an aged foam is blurred by; relief m); (albedo fresh, aged; aged tint;
    // roughness); (air under the surface 0-1, its depth m; amount scale; lattice blend exponent).
    foam_look: vec4<f32>,
    foam_look2: vec4<f32>,
    foam_look3: vec4<f32>,
    foam_look4: vec4<f32>,
    // (How much of the picture's greys shows in the foam 0-1; foam style code: 0 = cut, 1 = RayEngine (FO-3),
    // 2 = Swash's foam look (F1); its bubbles' size m; its whitewater's height m at the most foam).
    foam_look5: vec4<f32>,
    // RayEngine's foam (FO-3): (its colour RGB; its roughness).
    foam_look6: vec4<f32>,
    // The carried foam (`foam_field.rs`), near and far tier: (render-space XZ of its low corner, 1 / its side, render-space Y its
    // levels count from); (near on, far on, foam against standing things, 1 / the current of all of it); (the share of it in still
    // water; the most foam it comes to; 0, 0).
    foam_field: vec4<f32>,
    foam_field2: vec4<f32>,
    foam_field3: vec4<f32>,
    foam_field4: vec4<f32>,
    // The reacting window (`reactive.rs`): (render-space XZ of its low corner, 1 / its texture's side, render-space Y its levels
    // count from); (share of the texture it uses, 0 = off or 1 + how far ripples raise held water, how near the camera the sea is not raised, its texel m).
    reactive: vec4<f32>,
    reactive2: vec4<f32>,
    // Optics table for the map, 3 vec4 per entry: (absorption, whitecaps), (scattering, contact
    // depth), (roughness, shore foam, caustics, 0).
    looks: array<vec4<f32>, 24>,
    // Swash shore patches (`SHORE` vertex path, `water_shore.wesl`; S3a): the typical wavenumber k of each of the four
    // FFT cascades, m^-1 (Swash's `ocean_tiles[c].w = sqrt(from * to)`, `WindWaves.ts:115`), for `ocean_attenuation`.
    chop_k: vec4<f32>,
    // The shore square's local frame in render space: (at.x, at.z, domain size m, 0) and (local +X in world xz,
    // local +Z in world xz: `ShoreFrame::ex`, `ShoreFrame::ez`). Sea level (local y = 0) is `clip.w`.
    shore_frame: vec4<f32>,
    shore_axes: vec4<f32>,
    // The local swell around a shore square (S3b; `water_local_swell.wesl`): Swash's `sea_at` components, the square's
    // frame and depths, on 0/1 (`frame.w`). All zero and off: the FFT swell and shore trains alone.
    local_swell: LocalSwell,
    // The water level map's uniform (M2-M4, `sf_water_bevy::level_map::LevelMapUniform`): per level, render-space XZ
    // of the low corner of local texel (0, 0), its texel size m and the texture address of that
    // texel (`map_address`); then (levels, texels, finest m, sea level render-space Y). `map_shape.x == 0`: no map, the sea's analytic function alone.
    map_origins: array<vec4<f32>, 14>,
    map_shape: vec4<f32>,
    // Swash's foam look inside the shore window (F1, `foam_swash.rs`): (drift phase B blend weight, window fade 0..1;
    // 0, 0). All zero with `shore_frame.z == 0`: no shore window, the Swash foam style draws no foam.
    foam_look7: vec4<f32>,
    // The join of the sea's surface with rivers and lakes drawn by their own meshes (`water-seams.md` J5, amended):
    // x 1 on a mesh whose body is in the map (it keeps the pixels the map's mesh share gives it, `map_owner`), y 1 on
    // the ocean while a body in the map is drawn by its own mesh (it leaves them); z the map's levels `map_owner`
    // reads (a mesh in the map carries the map's origins and shape with `map_shape.x` 0, so `map_sample` stays off).
    join: vec4<f32>,
    // Waves out to the clipmap's end (`far_waves.rs`): (the displacement's coarsest mip a vertex reads, 0 = off; 0, 0, 0).
    far_waves: vec4<f32>,
    // The look of the held water (river, lake) the ocean draws from the map (BG-350), laid out as one entry of
    // `looks`; `[2].w` 1 = on.
    held_look: array<vec4<f32>, 3>,
    // The light through the crests (`crest_light.rs`): (strength; 1 / a full crest's height, 1/m;
    // 1 / the pinch of a breaking crest; how narrow round the sun, 0 = off).
    crest_light: vec4<f32>,
}

// Shore field sample at render-space `xz`: (signed distance to the shoreline m, openness,
// shoreward direction xz; `sf_water::ShoreField::encode_rgba16f`); open deep water outside the
// field or without one.
fn shore_at(p: WaterParams, tex: texture_2d<f32>, s: sampler, xz: vec2<f32>) -> vec4<f32> {
    if p.waves.w < 0.5 {
        return vec4(1e4, 1.0, 0.0, 0.0);
    }
    let uv = (xz - p.shore.xy) * p.shore.zw;
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) {
        return vec4(p.shore2.x, 1.0, 0.0, 0.0);
    }
    return textureSampleLevel(tex, s, uv, 0.0);
}

// Local bed slope β at render-space `xz` (W-GERSTNER-DEPTH; `sf_water::ShoreField::sample_slope`
// is the CPU twin): the baked `R16Float` over the shore field's extent, or one texel of the beach
// slope without bathymetry; the beach slope (`swash2.z`) outside the field.
fn shore_slope(p: WaterParams, tex: texture_2d<f32>, s: sampler, xz: vec2<f32>) -> f32 {
    let uv = (xz - p.shore.xy) * p.shore.zw;
    if p.waves.w < 0.5 || any(uv < vec2(0.0)) || any(uv > vec2(1.0)) {
        return p.swash2.z;
    }
    return textureSampleLevel(tex, s, uv, 0.0).x;
}

// ---- Shore waves (W-GERSTNER): `sf_water::shore_waves` is the CPU twin and the reference for
// every constant and law (Eckart dispersion over the beach slope, Green's-law shoaling capped by
// the McCowan breaker, finite-depth Gerstner orbits under a no-loop limit, Stockdon swash). ----

const SW_SHARES = vec3(0.5, 0.3, 0.2);
const SW_PHASE_SPREAD = vec3(1.0, -0.7, 1.3);
const SW_BREAKER = 0.78;
const SW_MICHE = 0.44610616;
const SW_STEEPNESS = 0.75;
const SW_ORBIT = 0.4;
const SW_MIN_DEPTH = 0.1;
const SW_PHASE_NOISE = 0.8;
const SW_SET_FLOOR = 0.6;
const SW_SKEW = 0.5;
const SW_ZONE = 0.3;
// tunables: const (the twin of sf_water SKEW_RATE_LIMIT, a no-fold bound)
const SW_SKEW_RATE_LIMIT = 0.1;
const SW_ECKART_LINEAR = 4.0;
const SW_GRAVITY = 9.81;
const SW_REPEAT = 256.0;
const SW_TAU = 6.2831853;

fn sw_hash(x: u32, y: u32, seed: u32) -> f32 {
    var h = (x * 0x8da6b343u) ^ (y * 0xd8163841u) ^ (seed * 0xcb1ab31fu);
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return f32(h >> 8u) / 16777216.0;
}

fn sw_noise(uv: vec2<f32>, cells: u32, seed: u32) -> f32 {
    let g = uv * f32(cells);
    let i = floor(g);
    let f = g - i;
    let x0 = u32(i.x) % cells;
    let y0 = u32(i.y) % cells;
    let x1 = (x0 + 1u) % cells;
    let y1 = (y0 + 1u) % cells;
    let s = f * f * (vec2(3.0) - 2.0 * f);
    let top = sw_hash(x0, y0, seed) + (sw_hash(x1, y0, seed) - sw_hash(x0, y0, seed)) * s.x;
    let bottom = sw_hash(x0, y1, seed) + (sw_hash(x1, y1, seed) - sw_hash(x0, y1, seed)) * s.x;
    return top + (bottom - top) * s.y;
}

fn sw_eckart_closed(u: f32) -> f32 {
    let v = sqrt(tanh(u));
    return atanh(v) + atan(v);
}

fn sw_eckart(u: f32) -> f32 {
    if u < SW_ECKART_LINEAR {
        return sw_eckart_closed(u);
    }
    return sw_eckart_closed(SW_ECKART_LINEAR) + u - SW_ECKART_LINEAR;
}

// (local wave number rad/m, phase Φ rad) of `omega` at depth `h` on slope `beta`.
fn sw_local_wave(omega: f32, h: f32, beta: f32) -> vec2<f32> {
    let k0 = omega * omega / SW_GRAVITY;
    let k = k0 / sqrt(tanh(k0 * max(h, SW_MIN_DEPTH)));
    if h >= SW_MIN_DEPTH {
        return vec2(k, sw_eckart(k0 * h) / beta);
    }
    return vec2(k, (sw_eckart(k0 * SW_MIN_DEPTH) - k * (SW_MIN_DEPTH - h)) / beta);
}

struct ShoreWave {
    // Displacement (x, y, z), m.
    offset: vec3<f32>,
    // (∂y/∂x, ∂y/∂z, ∂Dx/∂x, ∂Dz/∂z), added to the FFT's slopes.
    slope: vec4<f32>,
    // sin of the main train's phase (1 on its crests).
    crest: f32,
    // How close the trains come to breaking, 0-1 (`sf_water::ShoreWave::breaking`).
    breaking: f32,
    // cos of the main train's phase (SF-1: with `crest`, the phase the breaker foam trails).
    crest_cos: f32,
    // The main train's phase θ rad (the dominant set's through a transition; counts the waves).
    phase: f32,
    // Swash (SF-1): (weight 0-1, swash phase g rad; `sf_water::ShoreWave::swash`).
    swash: vec2<f32>,
    // Surf lifecycle (SF-2): (phase skew s, bore weight 0-1 with the break gaps;
    // `sf_water::ShoreWave::lifecycle`).
    lifecycle: vec2<f32>,
}

// Share of the shore foam band at breaking ratio `breaking`, full from `full`: the local wave
// energy, ∝ ratio² (WA-6; `sf_water::shore_foam_weight` is the CPU twin).
fn shore_foam_weight(breaking: f32, full: f32) -> f32 {
    let r = saturate(breaking / max(full, 1e-3));
    return r * r;
}

// ---- Breaker foam (SF-1): `sf_water::surf_foam` is the CPU twin (same terms, same order). ----

const SW_PI = 3.14159265;

// (F2 − F1 in cells, its gradient per cell) of a periodic cellular (Worley) noise over uv ∈ [0, 1)
// with `cells` cells a side: 0 on the cell borders (the foam lace's field).
fn sw_cells(uv: vec2<f32>, cells: u32, seed: u32) -> vec3<f32> {
    let g = uv * f32(cells);
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let n = i32(cells);
    var d1 = 1e9;
    var d2 = 1e9;
    var r1 = vec2(0.0);
    var r2 = vec2(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = vec2<u32>(((i + vec2(x, y)) % n + n) % n);
            let r = vec2(f32(x), f32(y)) + vec2(sw_hash(c.x, c.y, seed), sw_hash(c.x, c.y, seed + 1u)) - f;
            let dd = dot(r, r);
            if dd < d1 {
                d2 = d1;
                r2 = r1;
                d1 = dd;
                r1 = r;
            } else if dd < d2 {
                d2 = dd;
                r2 = r;
            }
        }
    }
    let a = sqrt(d1);
    let b = sqrt(d2);
    return vec3(b - a, r1 / max(a, 1e-5) - r2 / max(b, 1e-5));
}

fn surf_birth(p: WaterParams, breaking: f32) -> f32 {
    return smoothstep(p.surf.x, max(p.surf.y, p.surf.x + 1e-3), breaking);
}

fn bore_profile(p: WaterParams, psi: f32) -> f32 {
    let front = max(p.surf.w, 1e-3);
    return smoothstep(0.0, front, psi) * exp(-max(psi - front, 0.0) / max(p.surf.z, 1e-3));
}

fn behind_crest(p: WaterParams, theta: f32) -> f32 {
    let x = 0.5 * SW_PI + max(p.surf.w, 1e-3) - theta;
    return x - SW_TAU * floor(x / SW_TAU);
}

// (lace 0-1, ∂lace/∂e) of the cellular field `e` for a lace `width` and `feather` (cells).
fn foam_lace(e: f32, width: f32, feather: f32) -> vec2<f32> {
    let f = max(feather, 1e-3);
    let t = saturate((e - (width - f)) / (2.0 * f));
    return vec2(1.0 - t * t * (3.0 - 2.0 * t), -6.0 * t * (1.0 - t) / (2.0 * f));
}

fn swash_edge(p: WaterParams, swash: vec2<f32>) -> f32 {
    let x = 1.5 * SW_PI - swash.y;
    let age = x - SW_TAU * floor(x / SW_TAU);
    var shape = exp(-(age - SW_PI) / max(p.surf4.w, 1e-3));
    if age < SW_PI {
        shape = smoothstep(0.0, max(p.surf.w, 1e-3), age);
    }
    return saturate(swash.x) * shape;
}

// One fragment's inputs (`sf_water::SurfFoamInput`; `vertical` ≥ 1e5 where unknown).
struct SurfInput {
    breaking: f32,
    phase: f32,
    swash: vec2<f32>,
    vertical: f32,
    contact: f32,
    lace: f32,
    variation: f32,
    strength: f32,
    detail: f32,
}

// (`sf_water::SurfFoamTerms`.)
struct SurfTerms {
    bore: f32,
    waterline: f32,
    coverage: f32,
    fresh: f32,
    glow: f32,
    d_lace: f32,
}

fn surf_foam(p: WaterParams, i: SurfInput) -> SurfTerms {
    let detail = saturate(i.detail);
    let birth = surf_birth(p, i.breaking) * saturate(i.strength);
    let profile = bore_profile(p, behind_crest(p, i.phase));
    let v = 1.0 + p.surf3.x * (2.0 * saturate(i.variation) - 1.0);
    let lb = foam_lace(i.lace, mix(p.surf2.z, p.surf2.y, profile) * v, p.surf2.w);
    let bore = birth * profile * mix(profile, lb.x, detail);
    let edge = swash_edge(p, i.swash);
    var waterline = 0.0;
    var fresh_w = 0.0;
    var dl_w = 0.0;
    if i.contact > 1e-3 && i.vertical < 1e5 {
        let tau = max(birth, edge);
        let amount = mix(p.surf5.x, 1.0, tau);
        let x = max(i.vertical, 0.0) / (i.contact * (1.0 + p.surf5.z * edge));
        let line = 1.0 - smoothstep(0.0, max(p.surf5.y, 1e-3), x);
        let out = 1.0 - smoothstep(0.0, 1.0, x);
        let lw = foam_lace(i.lace, mix(p.surf2.z, p.surf2.y, out * tau), p.surf2.w);
        let lace = out * mix(out, lw.x, detail);
        waterline = amount * (1.0 - (1.0 - line) * (1.0 - lace));
        fresh_w = line + (1.0 - line) * tau * out;
        dl_w = amount * (1.0 - line) * out * detail * lw.y;
    }
    let coverage = 1.0 - (1.0 - bore) * (1.0 - waterline);
    let fresh = (bore * profile + waterline * fresh_w) / max(bore + waterline, 1e-6);
    return SurfTerms(bore, waterline, coverage, fresh, p.surf4.y * birth * profile, (1.0 - waterline) * birth * profile * detail * lb.y + (1.0 - bore) * dl_w);
}

// The surf lifecycle (SF-2, `sf_water::surf_life` is the CPU twin) at breaking ratio `b` (before
// the smooth min), its shore-distance rate `db_dd` (1/m), gap mask `open` (1 = breaks) and the orbit
// the skew warps `orbit` (m, Q₀·Σ A·coth): (phase skew s, bore weight with the gaps, |∂s/∂d| of the
// steepening 1/m). The steepening's skew is capped so its peak growth stretches the map by at most
// SW_SKEW_RATE_LIMIT.
fn surf_life(p: WaterParams, b: f32, db_dd: f32, open: f32, orbit: f32) -> vec3<f32> {
    let span = max(p.shape.w - p.shape.z, 1e-3);
    let x = saturate((b - p.shape.z) / span);
    let steep_w = x * x * (3.0 - 2.0 * x);
    let bore_ramp = smoothstep(p.shape.w, max(p.shape2.x, p.shape.w + 1e-3), b);
    let bore = bore_ramp * saturate(open);
    let skew_steepen = clamp(p.shape2.y, 0.0, 0.9);
    let skew_bore = clamp(p.shape2.z, 0.0, 0.9);
    let grow = orbit * skew_steepen * 1.5 / span * abs(db_dd);
    let lead = skew_steepen * min(SW_SKEW_RATE_LIMIT / max(grow, 1e-12), 1.0);
    let skew = lead * steep_w * (1.0 - bore) + skew_bore * bore;
    let rate = lead * 6.0 * x * (1.0 - x) / span * abs(db_dd);
    return vec3(skew, bore, rate);
}

// The envelope at the break line (SF-2's minimum visible crest; `sf_water::surf_envelope`): the
// smooth min `soft` raised to the sharper min of exponent `shape.x` up to half `shape3.x`.
fn surf_envelope(p: WaterParams, shoal: f32, breaker: f32, soft: f32) -> f32 {
    let lo = min(shoal, breaker);
    let hi = max(shoal, breaker);
    let e = clamp(p.shape.x, 1.0, 32.0);
    let sharp = lo / pow(1.0 + pow(max(lo / max(hi, 1e-20), 1e-12), e), 1.0 / e);
    let raised = min(sharp, 0.5 * max(p.shape3.x, 0.0));
    return select(soft, raised, raised > soft);
}

// ---- Local swell (S3b; water-look doc 2.5). `sea_at` around a shore square takes the FFT swell's and the shore
// trains' place: weighted as the FFT swell's complement over `sea_depth_far`'s 150 m ramp from the square's rim
// (`seaSample.ts:26`), beyond which the FFT swell and the trains stay ours. ----

// Metres from the square's rim over which the local swell hands back to our own swell (`sea_depth_far`'s ramp).
// tunables: const (Swash's shelf geometry, `seaSample.ts:26`, as sf_water::local_swell::FAR_RAMP_M)
const LOCAL_SWELL_RAMP_M: f32 = 150.0;
// The clipmap's vertex spacing at `d` metres from the eye is about `d / 48` (`displacement_weight`'s spacing).
// tunables: const (our clipmap's geometry estimate, not a look)
const LOCAL_SWELL_SPACING_D: f32 = 48.0;

// The square's local xz at render-space `xz` (`ShoreFrame`), and the local swell's weight there.
fn local_swell_aligned(s: LocalSwell, xz: vec2<f32>) -> vec2<f32> {
    let d = xz - s.frame.xy;
    return vec2<f32>(dot(d, s.axes.xy), dot(d, s.axes.zw));
}

fn local_swell_weight(s: LocalSwell, xz: vec2<f32>) -> f32 {
    if s.frame.w < 0.5 { return 0.0; }
    return 1.0 - smoothstep(0.0, LOCAL_SWELL_RAMP_M, square_distance(s, local_swell_aligned(s, xz)));
}

// What is drawn of (the local swell, our own FFT swell and shore trains). The two seas know nothing of each other, so shares by
// height partly cancel (-30 % half way); with `step.z` they share by power and the height stays. Twin `LocalSwell::shares`.
fn local_swell_shares(s: LocalSwell, xz: vec2<f32>) -> vec2<f32> {
    let w = local_swell_weight(s, xz);
    if s.step.z < 0.5 || w <= 0.0 || w >= 1.0 { return vec2<f32>(w, 1.0 - w); }
    return vec2<f32>(sin(w * 0.5 * SW_PI), cos(w * 0.5 * SW_PI));
}

// Foam of the local swell's waves that break on the way in (`water.sea_outer_surf`, `step.w`): the shore trains' bore behind each
// crest too high for the depth there.
fn outer_surf(p: WaterParams, xz: vec2<f32>) -> f32 {
    let s = p.local_swell;
    if s.step.w <= 0.0 { return 0.0; }
    let share = local_swell_shares(s, xz).x;
    if share <= 0.0 { return 0.0; }
    let b = sea_breaking(s, local_swell_aligned(s, xz));
    let birth = surf_birth(p, b.x);
    if birth <= 0.0 { return 0.0; }
    return saturate(s.step.w * share * birth * bore_profile(p, behind_crest(p, b.y + 0.5 * SW_PI)));
}

// The local swell at render-space `xz` seen with `footprint` m: (height m, world slope x, world slope z, lost),
// weighted. Zero when off or beyond the ramp.
fn local_swell_at(s: LocalSwell, xz: vec2<f32>, footprint: f32) -> vec4<f32> {
    let w = local_swell_shares(s, xz).x;
    if w <= 0.0 { return vec4<f32>(0.0); }
    let a = sea_at(s, local_swell_aligned(s, xz), footprint);
    // Local slopes and velocities turn to render xz: `ex * v.x + ez * v.y`.
    let slope = s.axes.xy * a.slope.x + s.axes.zw * a.slope.y;
    return vec4<f32>(a.height, slope, a.lost) * w;
}

// The clipmap vertex's offset of the local swell at `xz` (footprint: the clipmap's spacing, `d / 48`).
fn local_swell_offset(s: LocalSwell, xz: vec2<f32>, camera: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(0.0, local_swell_at(s, xz, distance(xz, camera) / LOCAL_SWELL_SPACING_D).x, 0.0);
}

// The shore waves at Lagrangian render-space `xz` with shore sample `sh` (`shore_at`) over bed
// slope `bed` (`shore_slope`) at time `t` (s mod 256). `lod_k`: trains whose wave number is above it
// are faded out (the clipmap's or the pixel's resolution; a very large value keeps all). Zero
// outside the band and when off (`ShoreWaves::eval_on`). Faded by the local swell's complement (S3b):
// `sea_at` takes their role around the square.
fn shore_waves(p: WaterParams, sh: vec4<f32>, bed: f32, xz: vec2<f32>, t: f32, lod_k: f32) -> ShoreWave {
    let to = shore_trains(p, p.swash.xyz, sh, bed, xz, t, lod_k);
    var out = to;
    if !(p.swash4.w >= 1.0 || all(p.swash4.xyz == p.swash.xyz)) {
        // A sea-state transition (W-WIND): crossfade the trains it comes from (`ShoreWaves::eval`).
        let prior = shore_trains(p, p.swash4.xyz, sh, bed, xz, t, lod_k);
        let w = max(p.swash4.w, 0.0);
        let late = w >= 0.5;
        out = ShoreWave(mix(prior.offset, to.offset, w), mix(prior.slope, to.slope, w), mix(prior.crest, to.crest, w), mix(prior.breaking, to.breaking, w), mix(prior.crest_cos, to.crest_cos, w), select(prior.phase, to.phase, late), vec2(mix(prior.swash.x, to.swash.x, w), select(prior.swash.y, to.swash.y, late)), mix(prior.lifecycle, to.lifecycle, w));
    }
    let keep = local_swell_shares(p.local_swell, xz).y;
    if keep >= 1.0 { return out; }
    return ShoreWave(out.offset * keep, out.slope * keep, out.crest * keep, out.breaking * keep, out.crest_cos * keep, out.phase, vec2(out.swash.x * keep, out.swash.y), vec2(out.lifecycle.x, out.lifecycle.y * keep));
}

// One set of trains with angular frequencies `om` (rad/s) for `shore_waves`.
fn shore_trains(p: WaterParams, om: vec3<f32>, sh: vec4<f32>, bed: f32, xz: vec2<f32>, t: f32, lod_k: f32) -> ShoreWave {
    var out = ShoreWave(vec3(0.0), vec4(0.0), 0.0, 0.0, 0.0, 0.0, vec2(0.0), vec2(0.0));
    let d = sh.x;
    let band = p.swash2.w;
    let margin = p.swash3.x;
    if !(d < band && d > -margin) || (p.swash2.x <= 0.0 && p.swash2.y <= 0.0) {
        return out;
    }
    let o = sh.y;
    let dir = sh.zw;
    let beta = max(bed, 1e-3);
    let h = beta * max(d, 0.0);
    let h_edge = beta * band;
    let w = o * (1.0 - smoothstep(0.0, band, d));
    let noise = fract((p.swash3.zw + xz) / 1024.0);
    let fade = 0.5 - 0.5 * cos(SW_TAU * t / SW_REPEAT);
    let n1 = sw_noise(noise, 32u, 1u);
    let sets = n1 + (sw_noise(noise, 32u, 2u) - n1) * fade;
    let variation = p.swash3.y;
    let group = 1.0 - variation * (1.0 - SW_SET_FLOOR) * (1.0 - sets);
    let psi = variation * SW_PHASE_NOISE * (2.0 * sw_noise(noise, 16u, 3u) - 1.0);
    // γ: SW_BREAKER with `--off surfskew`, the tunable `breaker_gamma` otherwise (SF-2).
    let on = p.shape.x > 0.5;
    let gamma = select(SW_BREAKER, clamp(p.shape.y, 0.1, 2.0), on);
    let shoal = p.swash2.x * pow(max(h_edge / max(h, SW_MIN_DEPTH), 1.0), 0.25);
    let breaker = 0.5 * gamma * h;
    let env = shoal * breaker / pow(shoal * shoal * shoal * shoal + breaker * breaker * breaker * breaker + 1e-20, 0.25);
    // env / breaker, the breaker held at SW_MIN_DEPTH so the beach and the swash keep the ratio.
    let breaker_r = 0.5 * gamma * max(h, SW_MIN_DEPTH);
    out.breaking = w * group * shoal / pow(shoal * shoal * shoal * shoal + breaker_r * breaker_r * breaker_r * breaker_r + 1e-20, 0.25);
    var crest_env = env;
    if on {
        crest_env = surf_envelope(p, shoal, breaker, env);
    }
    // The minimum visible crest at the break line (SF-2).
    let amp = crest_env * w * group;
    var a = vec3(0.0);
    var k = vec3(0.0);
    var coth = vec3(0.0);
    var theta = vec3(0.0);
    var steep = 0.0;
    let shares = SW_SHARES;
    let spread = SW_PHASE_SPREAD;
    // The orbit's envelope term held at SW_ORBIT on any bed (W-GERSTNER-DEPTH).
    let coth_cap = SW_ORBIT / (0.5 * gamma * beta);
    var orbit = 0.0;
    for (var i = 0u; i < 3u; i++) {
        let lw = sw_local_wave(om[i], h, beta);
        let th = tanh(lw.x * max(h, SW_MIN_DEPTH));
        a[i] = min(shares[i] * amp, SW_MICHE * th / lw.x);
        k[i] = lw.x;
        coth[i] = min(1.0 / th, coth_cap);
        theta[i] = -(lw.y + om[i] * t + psi * spread[i]);
        steep += lw.x * a[i] * coth[i];
        orbit += a[i] * coth[i];
    }
    // The surf lifecycle (SF-2, `ShoreWaves::life`): the breaking ratio before the smooth min, its
    // rate with shore distance (the depth part held at SW_MIN_DEPTH's: continuous), the break gaps
    // at the point's shoreline foot, the skew capped by the unskewed orbit Q₀·Σ A·coth.
    var life = vec3(0.0);
    if on {
        let ratio = shoal / max(breaker_r, 1e-20);
        let b = w * group * ratio;
        let xb = saturate(d / band);
        let depth_rate = 1.25 * beta / max(h, SW_MIN_DEPTH);
        let db_dd = b * depth_rate + o * group * ratio * 6.0 * xb * (1.0 - xb) / band;
        let foot = fract(noise + d * dir / 1024.0);
        let cells = u32(p.shape3.y);
        let g1 = sw_noise(foot, cells, 4u);
        let gaps = g1 + (sw_noise(foot, cells, 5u) - g1) * fade;
        let feather = max(p.shape3.w, 1e-3);
        let open = 1.0 - variation * (1.0 - smoothstep(p.shape3.z - feather, p.shape3.z + feather, gaps));
        life = surf_life(p, b, db_dd, open, orbit * min(SW_STEEPNESS / max(steep, 1e-6), 1.0));
    }
    // The loop budget (SF-2): the skew steepens the horizontal map by up to 1 + s (its growth is held
    // by the cap above); the bore raises the cap to `shape2.w`. The old SW_STEEPNESS / steep when off.
    let s = life.x;
    let limit = SW_STEEPNESS + (p.shape2.w - SW_STEEPNESS) * life.y;
    let budget = steep * (1.0 + s * (1.0 - life.y));
    let q = min(limit / max(budget, 1e-6), 1.0);
    var y = 0.0;
    var along = 0.0;
    var dy = 0.0;
    var dalong = 0.0;
    for (var i = 0u; i < 3u; i++) {
        // Resolution fade (the CPU twin keeps every train: lod_k = ∞).
        let r = 1.0 - smoothstep(0.5 * lod_k, lod_k, k[i]);
        // The skewed phase θ' = θ − s·sin θ (SF-2; θ when s = 0), its derivative 1 − s·cos θ.
        let warped = theta[i] - s * sin(theta[i]);
        let m = 1.0 - s * cos(theta[i]);
        let sn = sin(warped);
        let cs = cos(warped);
        y += r * a[i] * sn;
        along += r * q * a[i] * coth[i] * cs;
        dy += r * a[i] * k[i] * cs * m;
        dalong -= r * q * a[i] * coth[i] * k[i] * sn * m;
    }
    let phi0 = sw_local_wave(om.x, 0.0, beta).y;
    let theta0 = -(phi0 + om.x * t + psi * SW_PHASE_SPREAD.x);
    // Stockdon's swash ∝ β: `swash2.y` is at the beach slope `swash2.z`.
    let swash_w = o * group * (1.0 - smoothstep(0.0, SW_ZONE * band, d)) * smoothstep(-margin, -0.5 * margin, d);
    let swash = p.swash2.y * (beta / max(p.swash2.z, 1e-3)) * swash_w;
    let g = theta0 - SW_SKEW * sin(theta0);
    y += swash * sin(g);
    out.offset = vec3(dir.x * along, y, dir.y * along);
    out.slope = vec4(dy * dir.x, dy * dir.y, dalong * dir.x * dir.x, dalong * dir.y * dir.y);
    // The main train's skewed phase: the visible crest the foam follows.
    let crest_phase = theta.x - s * sin(theta.x);
    out.crest = sin(crest_phase);
    out.crest_cos = cos(crest_phase);
    out.phase = crest_phase;
    out.lifecycle = life.xy;
    out.swash = vec2(select(0.0, swash_w, p.swash2.y > 0.0), g);
    return out;
}

// The shore waves' vertex displacement at Lagrangian `x0`: faded with the camera distance as the
// cascades are (`displacement_weight`: a train fades where the clipmap's ≈ d/48 spacing can no longer
// carry it, at 10-16 wavelengths; `displaced`'s far fade).
fn shore_wave_offset(p: WaterParams, sh: vec4<f32>, bed: f32, x0: vec2<f32>, camera: vec2<f32>, t: f32) -> vec3<f32> {
    let d = distance(x0, camera);
    let lod_k = SW_TAU * 16.0 / max(d, 1e-3);
    let fade = 1.0 - smoothstep(p.misc.z * 0.75, p.misc.z, d);
    return shore_waves(p, sh, bed, x0, t, lod_k).offset * fade;
}

// (swell, chop) amplitude scales at a shore sample (`sf_water::ShoreField::swell_scale` and
// `chop_scale` are the CPU twins), times the body's own scales. The swell keeps `local_swell_shares(xz).y` of
// itself (S3b: `sea_at` takes its place around a shore square; the chop stays ours).
fn shore_scales(p: WaterParams, sh: vec2<f32>, xz: vec2<f32>) -> vec2<f32> {
    let swell = sh.y * smoothstep(0.0, p.shore2.y, sh.x) * local_swell_shares(p.local_swell, xz).y;
    let chop = (p.shore2.w + (1.0 - p.shore2.w) * sh.y) * smoothstep(0.0, p.shore2.z, sh.x);
    return vec2(swell, chop) * p.waves.xy;
}

// The same for the shading normal (W-SHORE; `sf_water::ShoreField::normal_chop_scale` is the CPU
// twin): the swell fades as above, the chop's shore ramp holds at the normal floor (`misc2.z`) so
// wind wavelets stay where the vertices have settled. Floor 0 = `shore_scales`.
fn shore_normal_scales(p: WaterParams, sh: vec2<f32>, xz: vec2<f32>) -> vec2<f32> {
    let swell = sh.y * smoothstep(0.0, p.shore2.y, sh.x) * local_swell_shares(p.local_swell, xz).y;
    let chop = (p.shore2.w + (1.0 - p.shore2.w) * sh.y) * max(smoothstep(0.0, p.shore2.z, sh.x), p.misc2.z);
    return vec2(swell, chop) * p.waves.xy;
}

// The chop's per-cascade attenuation where the local swell owns the sea: Swash's `ocean_attenuation` at the depth
// our shore field gives (`bed_slope * shore_distance`, the shore trains' `h`; the clipmap has no bed texture),
// mixed out with the local swell's weight. All ones where the local swell is off.
fn local_chop_att(p: WaterParams, sh: vec4<f32>, bed: f32, xz: vec2<f32>) -> vec4<f32> {
    let w = local_swell_weight(p.local_swell, xz);
    if w <= 0.0 { return vec4<f32>(1.0); }
    let depth = max(bed, 1e-3) * max(sh.x, 0.0);
    return mix(vec4<f32>(1.0), ocean_attenuation(depth, 0.0, 1.0, p.chop_k), w);
}

// The amplitude scale of cascade `c` (0-1: swell, 2-3: chop).
fn cascade_scale(c: u32, scales: vec2<f32>) -> f32 {
    return select(scales.y, scales.x, c < 2u);
}

fn ring_spacing(p: WaterParams, ring: u32) -> f32 {
    return p.clip.x * f32(1u << ring);
}

// A ring's centre: the camera snapped to twice the ring's spacing (so a ring's vertices never
// swim, and each finer ring's centre lies on the coarser ring's grid).
fn ring_centre(p: WaterParams, ring: u32, camera: vec2<f32>) -> vec2<f32> {
    let s2 = 2.0 * ring_spacing(p, ring);
    return floor(camera / s2 + 0.5) * s2;
}

// Lagrangian (undisplaced) render-space XZ of clipmap vertex `g` (grid units) of `ring_in`
// (`rings` / `rings + 1`: the skirt's inner / outer vertices).
fn clipmap_xz(p: WaterParams, g: vec2<f32>, ring_in: f32, camera: vec2<f32>) -> vec2<f32> {
    let rings = u32(p.clip.z);
    let half = p.clip.y * 0.5;
    let r = u32(ring_in + 0.5);
    if r >= rings {
        let last = rings - 1u;
        let c = ring_centre(p, last, camera);
        if r == rings {
            return c + g * ring_spacing(p, last);
        }
        return c + normalize(g) * p.misc.y;
    }
    let c = ring_centre(p, r, camera);
    // CDLOD morph: over the outer cells, odd vertices slide onto the next ring's grid, so the
    // edge matches the coarser ring exactly (no cracks, no T-junction pops).
    let edge = max(abs(g.x), abs(g.y));
    let m = saturate((edge - (half - 12.0)) / 10.0);
    let gm = g - fract(g * 0.5) * 2.0 * m;
    return c + gm * ring_spacing(p, r);
}

// True where a finer ring covers this point of `ring` (the fragment is drawn by that one).
fn covered_by_finer(p: WaterParams, ring: u32, xz: vec2<f32>, camera: vec2<f32>) -> bool {
    if ring == 0u || ring >= u32(p.clip.z) {
        return false;
    }
    let inner = ring - 1u;
    let q = abs(xz - ring_centre(p, inner, camera));
    // One fine cell short of its edge: there the finer ring is fully morphed onto this ring's
    // grid (identical surface), so the overlap hides rasterisation seams between the two.
    return max(q.x, q.y) < (p.clip.y * 0.5 - 1.0) * ring_spacing(p, inner);
}

fn cascade_phase(p: WaterParams, c: u32) -> vec2<f32> {
    switch c {
        case 0u: { return p.phase01.xy; }
        case 1u: { return p.phase01.zw; }
        case 2u: { return p.phase23.xy; }
        default: { return p.phase23.zw; }
    }
}

// Texture coordinates of render-space `xz` in cascade `c`: exact under the floating origin
// (`sf_water::origin_phase` holds the integer part of the origin).
fn cascade_uv(p: WaterParams, c: u32, xz: vec2<f32>) -> vec2<f32> {
    return fract((cascade_phase(p, c) + xz) / p.sizes[c]);
}

// Vertex displacement weight of cascade `c` at horizontal distance `d`: a cascade fades out
// where the clipmap's spacing (≈ d/48) can no longer carry its shortest waves. A function of
// distance, not of the ring, so two rings meeting at an edge displace it identically.
// With `far_waves` the mips take the short waves out (`displacement_level`), so the cascade stays until the spacing
// passes its coarsest mip's texel. `px`: the displacement's texels across.
fn displacement_weight(p: WaterParams, c: u32, d: f32, px: f32) -> f32 {
    if p.far_waves.x > 0.0 {
        let coarsest = p.sizes[c] / px * exp2(p.far_waves.x);
        return 1.0 - smoothstep(1.0, 2.0, d / LOCAL_SWELL_SPACING_D / coarsest);
    }
    let l = p.lambda_min[c];
    return 1.0 - smoothstep(10.0 * l, 16.0 * l, d);
}

// The displacement's mip at distance `d`: its texel is half the clipmap's vertex spacing there (0 without `far_waves`). The box and
// the bilinear read take the rest; a whole spacing lost 14 % of the height the vertices carry at 400 m (`far_waves_gpu_tests.rs`).
fn displacement_level(p: WaterParams, c: u32, d: f32, px: f32) -> f32 {
    return clamp(log2(max(0.5 * d / LOCAL_SWELL_SPACING_D * px / p.sizes[c], 1.0)), 0.0, p.far_waves.x);
}

// The FFT cascades' offset at Lagrangian point `x0` (dx, dy, dz), faded out past the displacement range.
// `scales`: the shore's (swell, chop) scales at x0 (`shore_scales`). `att`: per-cascade attenuation (ones where the
// local swell is off; `local_chop_att` around a shore square).
fn fft_offset(p: WaterParams, tex: texture_2d_array<f32>, s: sampler, x0: vec2<f32>, camera: vec2<f32>, scales: vec2<f32>, att: vec4<f32>) -> vec3<f32> {
    let d = distance(x0, camera);
    var disp = vec3(0.0);
    let n = u32(p.misc.x);
    let px = f32(textureDimensions(tex).x);
    for (var c = 0u; c < n; c++) {
        let w = displacement_weight(p, c, d, px) * cascade_scale(c, scales) * att[c];
        if w > 0.0 {
            disp += w * textureSampleLevel(tex, s, cascade_uv(p, c, x0), i32(c), displacement_level(p, c, d, px)).xyz;
        }
    }
    let fade = 1.0 - smoothstep(p.misc.z * 0.75, p.misc.z, d);
    return disp * fade;
}

// The displaced render-space position of Lagrangian point `x0`.
fn displaced(p: WaterParams, tex: texture_2d_array<f32>, s: sampler, x0: vec2<f32>, camera: vec2<f32>, scales: vec2<f32>, att: vec4<f32>) -> vec4<f32> {
    let o = fft_offset(p, tex, s, x0, camera, scales, att);
    // xyz: position; w: displaced height (crest scattering).
    return vec4(x0.x + o.x, p.clip.w + o.y, x0.y + o.z, o.y);
}

// The clipmap's vertex spacing at render-space `xz` for a camera at `camera` (the ring holding the point).
fn clipmap_spacing(p: WaterParams, xz: vec2<f32>, camera: vec2<f32>) -> f32 {
    let rings = max(u32(p.clip.z), 1u);
    let d = max(abs(xz.x - camera.x), abs(xz.y - camera.y));
    let r = floor(log2(max(d / (max(p.clip.y * 0.5, 1.0) * max(p.clip.x, 1e-4)), 1.0)));
    return ring_spacing(p, min(u32(max(r, 0.0)), rings - 1u));
}

// One sample of the water level map (water-seams.md "2. The draw", M4): the CPU twin is
// `sf_water::MapSample` / `MapGrid`.
struct MapSample {
    // Render-space Y of the water surface and of the ground, the weight (0 = the sea's function, 1 = the map's water),
    // the flow XZ (m/s), the foam amount and the sea share S (1 = sea water, 0 = held water).
    level: f32,
    ground: f32,
    weight: f32,
    flow: vec2<f32>,
    foam: f32,
    sea_share: f32,
}

// How much of the water at `m` is held water (a river's, a lake's: the map's, less the sea's share), 0-1.
fn held_share(m: MapSample) -> f32 {
    return m.weight * (1.0 - m.sea_share);
}

// The resting level the reacting window's ripples are matched against on the clipmap: the sea's `sea`, held water's own.
fn reacts_level(m: MapSample, sea: f32) -> f32 {
    return mix(sea, m.level, held_share(m));
}

// How far ripples raise the clipmap: all of it on the sea, `held` (`water.reactive.held_lift`) on held water, whose own meshes
// show ripples by light only (BG-349: a river must react alike on both sides of the shore square's edge).
fn reacts_lift(m: MapSample, held: f32) -> f32 {
    return mix(1.0, held, held_share(m));
}

// The texture address of local texel `cell` (`0..n` on both axes) of the level with uniform row `origin`: its world
// texel coordinates modulo `n` (`LevelMapLayout::address`).
fn map_address(cell: vec2<i32>, origin: vec4<f32>, n: i32) -> vec2<i32> {
    let packed = i32(origin.w);
    let c = cell + vec2<i32>(packed & 4095, packed >> 12u);
    return select(c, c - n, c >= vec2<i32>(n));
}

// The texel after address `c` on each axis (no divisions: they are slow by a run-time `n` and this runs for every
// water vertex and pixel, BG-358).
fn map_next(c: vec2<i32>, n: i32) -> vec2<i32> {
    return select(c + 1, vec2<i32>(0), c + 1 == vec2<i32>(n));
}

// Bilinear tap of one map level at render-space `xz` (texel centres at +0.5, toroidal wrap, `textureLoad`:
// channel A is Rgba32Float, not filterable everywhere).
fn map_texel(t: texture_2d_array<f32>, level: u32, xz: vec2<f32>, origin: vec4<f32>) -> vec4<f32> {
    let n = i32(textureDimensions(t).x);
    let q = (xz - origin.xy) / origin.z - 0.5;
    let i = vec2<i32>(floor(q));
    let f = q - vec2<f32>(i);
    let lo = map_address(i, origin, n);
    let hi = map_next(lo, n);
    let c00 = textureLoad(t, lo, i32(level), 0);
    let c10 = textureLoad(t, vec2<i32>(hi.x, lo.y), i32(level), 0);
    let c01 = textureLoad(t, vec2<i32>(lo.x, hi.y), i32(level), 0);
    let c11 = textureLoad(t, hi, i32(level), 0);
    return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
}

struct MapTexels {
    a: vec4<f32>,
    b: vec4<f32>,
}

// `map_texel` of both channels (one size, one grid): the texels are found once.
fn map_texels(ta: texture_2d_array<f32>, tb: texture_2d_array<f32>, level: u32, xz: vec2<f32>, origin: vec4<f32>) -> MapTexels {
    let n = i32(textureDimensions(ta).x);
    let q = (xz - origin.xy) / origin.z - 0.5;
    let i = vec2<i32>(floor(q));
    let f = q - vec2<f32>(i);
    let lo = map_address(i, origin, n);
    let hi = map_next(lo, n);
    let l = i32(level);
    let a = mix(
        mix(textureLoad(ta, lo, l, 0), textureLoad(ta, vec2<i32>(hi.x, lo.y), l, 0), f.x),
        mix(textureLoad(ta, vec2<i32>(lo.x, hi.y), l, 0), textureLoad(ta, hi, l, 0), f.x),
        f.y,
    );
    let b = mix(
        mix(textureLoad(tb, lo, l, 0), textureLoad(tb, vec2<i32>(hi.x, lo.y), l, 0), f.x),
        mix(textureLoad(tb, vec2<i32>(lo.x, hi.y), l, 0), textureLoad(tb, hi, l, 0), f.x),
        f.y,
    );
    return MapTexels(a, b);
}

// Whether render-space `xz` lies inside map level `origin`'s window with one texel to spare on every side (the
// bilinear tap's four texels are this window's own, never a toroidal neighbour from the far side, M2).
fn map_holds(origin: vec4<f32>, n: f32, xz: vec2<f32>) -> bool {
    let q = (xz - origin.xy) / origin.z - 0.5;
    return all(q >= vec2<f32>(1.0)) && all(q <= vec2<f32>(n - 2.0));
}

// The map at render-space `xz` with vertex `footprint` metres, blended across the two levels around the footprint
// (Crest's LOD blend: smoothstep in log2(footprint / finest)), never finer than the first level whose window holds
// the point (the levels nest, so every coarser one holds it too). `map_shape.x == 0`, or a point past the coarsest
// level's window: the sea default (weight 0).
fn map_sample(map_a: texture_2d_array<f32>, map_b: texture_2d_array<f32>, p: WaterParams, xz: vec2<f32>, footprint: f32) -> MapSample {
    let levels = u32(p.map_shape.x);
    let none = MapSample(0.0, 0.0, 0.0, vec2<f32>(0.0), 0.0, 1.0);
    if levels == 0u { return none; }
    let last = levels - 1u;
    let n = p.map_shape.y;
    var first = levels;
    for (var l = 0u; l < levels; l++) {
        if map_holds(p.map_origins[l], n, xz) {
            first = l;
            break;
        }
    }
    if first == levels { return none; }
    let lod = clamp(log2(max(footprint, 1e-6) / max(p.map_shape.z, 1e-6)), f32(first), f32(last));
    let lo = u32(floor(lod));
    let hi = min(lo + 1u, last);
    let t = lod - f32(lo);
    let w = t * t * (3.0 - 2.0 * t);
    var m = map_texels(map_a, map_b, lo, xz, p.map_origins[lo]);
    // (At the last level `t` is 0.)
    if w > 0.0 {
        let coarser = map_texels(map_a, map_b, hi, xz, p.map_origins[hi]);
        m = MapTexels(mix(m.a, coarser.a, w), mix(m.b, coarser.b, w));
    }
    let sea = p.map_shape.w;
    return MapSample(sea + m.a.x, sea + m.a.y, saturate(m.a.z), m.b.xy, m.b.z, m.b.w);
}

// Who draws the water at render-space `xz` (water-seams.md J5 amended, "one owner per pixel"): the map's mesh share
// (channel A's w: 1 where a body's own mesh draws its water, 0 where the clipmap draws it), bilinear at the finest
// level whose window holds the point, over `levels` levels (`WaterParams.join.z`, set on the clipmap and on every
// mesh whose body is in the map). It does not depend on the pixel's footprint, so the clipmap's fragment and a
// body mesh's fragment at one pixel read the same value; the clipmap keeps the pixel where it is <= the pixel's
// dither and the mesh where it is >, so each pixel has exactly one of them. 0 past the map.
fn map_owner(map_a: texture_2d_array<f32>, p: WaterParams, xz: vec2<f32>) -> f32 {
    let levels = u32(p.join.z);
    let n = p.map_shape.y;
    for (var l = 0u; l < levels; l++) {
        if map_holds(p.map_origins[l], n, xz) {
            return saturate(map_texel(map_a, l, xz, p.map_origins[l]).w);
        }
    }
    return 0.0;
}

// Uniform cubic B-spline weights of the four taps around fraction `f` (Swash `render/common.wgsl:26-29`
// `sample_smooth`). CPU twin: `sf_water::bspline_weights`.
fn bspline_weights(f: f32) -> vec4<f32> {
    let f2 = f * f;
    let f3 = f2 * f;
    let w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
    let w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    let w3 = f3 / 6.0;
    return vec4<f32>(w0, w1, 1.0 - w0 - w1 - w3, w3);
}

// The mapped water's depth over its ground at render-space `xz`: a cubic B-spline (16 `textureLoad` taps; the map is
// not filterable) over the finest level whose window holds the point with two texels to spare, else `fallback`. The
// thin film's cover reads it: Swash reads its depth per pixel through `sample_smooth` (`render/materials/water.wgsl:9,
// 167`), and the map's bilinear read (`map_sample`) turns the wet edge into a polyline with a kink per texel (sf_water
// `film_edge_tests`: 2.2-3.8 mm steps between 1 cm rows against Swash's 0.6-2.7). CPU twin: `MapGrid::depth_smooth`.
fn map_depth_smooth(map_a: texture_2d_array<f32>, p: WaterParams, xz: vec2<f32>, fallback: f32) -> f32 {
    let levels = u32(p.map_shape.x);
    let n = p.map_shape.y;
    for (var l = 0u; l < levels; l++) {
        let o = p.map_origins[l];
        let q = (xz - o.xy) / o.z - 0.5;
        if all(q >= vec2<f32>(2.0)) && all(q <= vec2<f32>(n - 3.0)) {
            let i = floor(q);
            let wx = bspline_weights(q.x - i.x);
            let wz = bspline_weights(q.y - i.y);
            let c = vec2<i32>(i);
            var depth = 0.0;
            for (var dz = 0; dz < 4; dz++) {
                var row = 0.0;
                for (var dx = 0; dx < 4; dx++) {
                    let a = textureLoad(map_a, map_address(c + vec2<i32>(dx - 1, dz - 1), o, i32(n)), i32(l), 0);
                    row += wx[dx] * (a.x - a.y);
                }
                depth += wz[dz] * row;
            }
            return depth;
        }
    }
    return fallback;
}

// The drawn surface over Lagrangian point `x0`: `mix(ocean(xz), map_level + K x chop, map_weight)` (water-seams.md
// "2. The draw", M4). `ocean` is today's function (the FFT cascades scaled by the shore field, the shore waves over the
// bed slope at this frame's time `misc2.x`, the local swell around a shore square, S3b); `map_level` is the map's water
// (the sim window, M3) and `K` the wave weight per cascade: the sea share `S` times `ocean_attenuation` at the mapped
// depth (Swash `ocean_displace`, `water.wgsl:123-153`), multiplying the FFT displacement with unit shore scales.
// `spacing` is the vertex spacing (the map's LOD blend). xyz: render-space position; w: the displaced height (crest
// scattering). The water draw's vertex shader, its motion vectors and the waterline grid all call it, so the drawn
// surface and the grid cannot drift.
fn surface_at(p: WaterParams, disp: texture_2d_array<f32>, wave_s: sampler, shore: texture_2d<f32>, shore_s: sampler, bed: texture_2d<f32>, map_a: texture_2d_array<f32>, map_b: texture_2d_array<f32>, x0: vec2<f32>, camera: vec2<f32>, spacing: f32) -> vec4<f32> {
    return surface_from(p, disp, wave_s, shore, shore_s, bed, map_sample(map_a, map_b, p, x0, spacing), x0, camera);
}

// `surface_at` with the map already read at `x0` (`m`): the motion vectors draw two surfaces over one read.
fn surface_from(p: WaterParams, disp: texture_2d_array<f32>, wave_s: sampler, shore: texture_2d<f32>, shore_s: sampler, bed: texture_2d<f32>, m: MapSample, x0: vec2<f32>, camera: vec2<f32>) -> vec4<f32> {
    // Where the map owns the water outright, the sea's function is not drawn.
    var ocean = vec4<f32>(0.0);
    if m.weight < 1.0 {
        let sh = shore_at(p, shore, shore_s, x0);
        let scales = shore_scales(p, sh.xy, x0);
        let slope = shore_slope(p, bed, shore_s, x0);
        let g = shore_wave_offset(p, sh, slope, x0, camera, p.misc2.x);
        let l = local_swell_at(p.local_swell, x0, distance(x0, camera) / LOCAL_SWELL_SPACING_D);
        ocean = displaced(p, disp, wave_s, x0, camera, scales, local_chop_att(p, sh, slope, x0)) + vec4(g, g.y) + vec4(0.0, l.x, 0.0, l.x);
    }
    if m.weight <= 0.0 { return ocean; }
    let depth = max(m.level - m.ground, 0.0);
    let k = m.sea_share * ocean_attenuation(depth, 0.0, 1.0, p.chop_k);
    let chop = fft_offset(p, disp, wave_s, x0, camera, vec2<f32>(1.0, 1.0), k);
    // A thin film rides a hair above its ground (Swash `water.wgsl:130`, W2): the beach's dry and drying cells never
    // lie in the ground, and the fragment's cover (`film_cover`) shows the ground through them.
    // W3: sideways chop only where it cannot drag the waterline around (Swash `water.wgsl:148`, verbatim; the vertical
    // chop stays). Measured before: 2.5-18 mm sideways at 5-30 cm depth, where Swash has none.
    let side = smoothstep(0.35, 1.0, depth); // tunables: const (Swash verbatim, render/materials/water.wgsl:148)
    let mapped = vec4(x0.x + chop.x * side, film_level(m.level, m.ground) + chop.y, x0.y + chop.z * side, chop.y);
    return mix(ocean, mapped, m.weight);
}

// The shafts volume's uniform (U6b1, `shafts.rs` `ShaftsUniform`; field order is the layout): the
// volume's inject and integrate (`water_shafts.wesl`) and the underwater post's apply (U6c) read it.
struct Shafts {
    // Unjittered: the ray and the reprojection agree (spec "When").
    world_from_clip: mat4x4<f32>,
    prev_clip_from_world: mat4x4<f32>,
    // The key light's `local_from_world` (its texture, the cloud cookie; Bevy's rule).
    cookie_from_world: mat4x4<f32>,
    camera: vec3<f32>,
    exposure: f32,
    prev_camera: vec3<f32>,
    near: f32,
    forward: vec3<f32>,
    far: f32,
    // Render-space shift of the floating origin since last frame (added to reproject).
    origin_shift: vec3<f32>,
    history: f32,
    // Tiles across, down, slices (as floats).
    size: vec3<f32>,
    history_valid: u32,
    // This frame's sample offset inside each froxel, 0..1 (`sf_atmos::froxel::frame_jitter`).
    jitter: vec3<f32>,
    // Bit 0: per-froxel rotation of the offset, history read at the froxel centre; bit 1: clip.
    flags: u32,
    // `sun_term` of the key light alone (before exposure), the body's phase asymmetry.
    e_key: vec3<f32>,
    g: f32,
    // The flat sea's refracted key light (unit, down), the body's rest level (render-space y).
    t0: vec3<f32>,
    level: f32,
    // Toward the key light, the body's waterline band (m).
    to_light: vec3<f32>,
    band: f32,
    // The body's extinction (floored), the waterline's fixed-point steps.
    sigma_t: vec3<f32>,
    iterations: u32,
    // The body's scattering; bit 0: the key light has a texture, bit 1: it tiles.
    sigma_s: vec3<f32>,
    cookie: u32,
    // σ_t × Kd (the light's falloff per metre of depth); the caustics' share in M (0: M = 1).
    kd: vec3<f32>,
    caustics_k: f32,
    // (the body's swell scale, froxel footprint per metre of distance, this frame's exposure over the
    // one the history was stored at, 0).
    misc: vec4<f32>,
}

// `medium.rs` `UnderwaterUniform` (field order is the layout): the underwater post (U3) and the
// waterline grid (U4a) read it.
struct Underwater {
    // Per metre, linear RGB (the body's optics, as its surface draw reads them).
    absorption: vec4<f32>,
    scattering: vec4<f32>,
    // Radiance-like light at the surface (before exposure): the directional lights'
    // `sf_water::sun_term`, and the ambient plus the sky fill.
    sun: vec4<f32>,
    ambient: vec4<f32>,
    // (camera depth below the surface m, >= 0; Kd scale; the body's phase asymmetry g (U6c); 0).
    params: vec4<f32>,
    // The waterline (U4a): (mode, `medium.rs` LINE_*: 0 whole view, 1 grid, 2 flat; a flat body's
    // level, render-space y; the grid's fixed-point steps; the grid's texels across).
    line: vec4<f32>,
    // The grid's size (w, h, 1/(w-1), 1/(h-1)).
    grid: vec4<f32>,
    // The meniscus film (U4c): (width each side px, strength, tint toward the albedo, 0).
    meniscus: vec4<f32>,
    // The film's refraction above the line (U4c): (px at the line, 0 below High water; band px; 0; 0).
    refract: vec4<f32>,
}

// How much of the mirror image a place `off` metres above or below the mirrored plane keeps, `far` metres from the camera (twin
// `sf_water::mirror_share`); all of it on a level surface (`tolerance` 0).
fn mirror_share(off: f32, far: f32, tolerance: f32) -> f32 {
    if tolerance <= 0.0 {
        return 1.0;
    }
    return 1.0 - smoothstep(tolerance, 3.0 * tolerance, 2.0 * abs(off) / max(far, 1e-3));
}

// Signed height of the near-plane point `p0` over the drawn surface (> 0 above): the twin of
// `sf_water::waterline::waterline_s`. Fixed-point inversion of the horizontal displacement
// (`x0 <- p0.xz - D(x0).xz`, `steps` times; 0 = none), then the surface height at `x0`.
fn waterline_s(p: WaterParams, disp: texture_2d_array<f32>, wave_s: sampler, shore: texture_2d<f32>, shore_s: sampler, bed: texture_2d<f32>, map_a: texture_2d_array<f32>, map_b: texture_2d_array<f32>, p0: vec3<f32>, steps: u32, camera: vec2<f32>) -> f32 {
    var x0 = p0.xz;
    for (var k = 0u; k < steps; k++) {
        let d = surface_at(p, disp, wave_s, shore, shore_s, bed, map_a, map_b, x0, camera, clipmap_spacing(p, x0, camera));
        x0 = p0.xz - (d.xz - x0);
    }
    return p0.y - surface_at(p, disp, wave_s, shore, shore_s, bed, map_a, map_b, x0, camera, clipmap_spacing(p, x0, camera)).y;
}

// The surface seen from below (U2): water's refractive index against air,
// `sf_water::underwater::WATER_IOR`.
// tunables: const (physics: a material constant, mirrors sf_water underwater WATER_IOR)
const WATER_IOR: f32 = 1.333;
// `sf_water::underwater::MIN_EXTINCTION` (a division guard; the water draw floors sigma_t the same).
// tunables: const (maths: division guard, mirrors sf_water underwater MIN_EXTINCTION)
const MEDIUM_MIN_EXTINCTION: f32 = 1e-4;

// A view ray from below at `cos_i` to the (into-water) normal: (unpolarised Fresnel R from the
// water side, 1 under total internal reflection; cos of the transmitted angle, 0 under TIR). The
// twin of `sf_water::underwater::snell`.
fn snell(cos_i_in: f32) -> vec2<f32> {
    let cos_i = clamp(cos_i_in, 0.0, 1.0);
    let n = WATER_IOR;
    let sin_t2 = n * n * (1.0 - cos_i * cos_i);
    if sin_t2 >= 1.0 {
        return vec2(1.0, 0.0);
    }
    let cos_t = sqrt(1.0 - sin_t2);
    let rs = (n * cos_i - cos_t) / (n * cos_i + cos_t);
    let rp = (n * cos_t - cos_i) / (n * cos_t + cos_i);
    return vec2(0.5 * (rs * rs + rp * rp), cos_t);
}

// The medium's radiance at infinity at the surface (U2 "Reflected"): the underwater post's
// in-scatter with T = 0 at depth 0, `albedo * light`; the twin of
// `sf_water::underwater::underwater_colour(_, inf, 0, ..)`. `light` before exposure.
fn medium_at_infinity(absorption: vec3<f32>, scattering: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    let sigma_t = max(absorption + scattering, vec3(MEDIUM_MIN_EXTINCTION));
    return max(scattering, vec3(0.0)) / sigma_t * light;
}

// Caustics (U5, `water-caustics.md` "Lookup" / "Apply"); the water draw applies them from above
// (U5c), the underwater post from below (U5d). `sf_water::caustics::MIN_DESCENT`.
// tunables: const (maths: a division guard on t.y, mirrors sf_water caustics MIN_DESCENT)
const CAUSTICS_MIN_DESCENT: f32 = 1e-4;

// `smoothstep` with a hard step where the edges meet (twin `sf_water::caustics` `smoothstep`).
fn caustics_step(e0: f32, e1: f32, x: f32) -> f32 {
    if e1 <= e0 {
        return step(e0, x);
    }
    return smoothstep(e0, e1, x);
}

// The depth fade (twin `sf_water::caustics::fade`): `f` = (fade in, fade start, depth max).
fn caustics_fade(d: f32, f: vec3<f32>) -> f32 {
    return caustics_step(0.0, f.x, d) * (1.0 - caustics_step(f.y, f.z, d));
}

// The view-distance fade (twin `sf_water::caustics::view_fade`): `f` = (start, end).
fn caustics_view_fade(distance: f32, f: vec2<f32>) -> f32 {
    return 1.0 - caustics_step(f.x, f.y, distance);
}

// The receiver's uv in the caustics array (twin `sf_water::caustics::lookup_uv`): render-space
// `xz` at depth `d`, the finest cascade's origin `phase` and tile `size`, the flat refracted `t0`,
// the other cascades' slopes `grad_long` (∂η/∂x, ∂η/∂z).
fn caustics_uv(xz: vec2<f32>, d: f32, phase: vec2<f32>, size: f32, t0: vec3<f32>, grad_long: vec2<f32>) -> vec2<f32> {
    let sun_offset = t0.xz * (d / max(-t0.y, CAUSTICS_MIN_DESCENT));
    let swell = grad_long * (d * (1.0 - 1.0 / WATER_IOR));
    return fract((xz + phase - sun_offset - swell) / size);
}

// Which planes a receiver `d` deep reads (twin `sf_water::caustics::PlaneMix::at`): (lo, hi, t),
// lo −1 = the surface (ratio 1); linear in d above the first plane, in log d between two, the
// last plane alone past it. `depths` ascending, `planes` ≥ 1.
fn caustics_mix(d: f32, d0: vec4<f32>, d1: vec4<f32>, planes: u32) -> vec3<f32> {
    var depths = array<vec4<f32>, 2>(d0, d1);
    let last = planes - 1u;
    let first = depths[0][0];
    if d <= first {
        return vec3(-1.0, 0.0, clamp(d / first, 0.0, 1.0));
    }
    let deepest = depths[last / 4u][last % 4u];
    if d >= deepest {
        return vec3(f32(last), f32(last), 1.0);
    }
    var hi = last;
    for (var k = 1u; k < planes; k++) {
        if depths[k / 4u][k % 4u] >= d {
            hi = k;
            break;
        }
    }
    let a = depths[(hi - 1u) / 4u][(hi - 1u) % 4u];
    let b = depths[hi / 4u][hi % 4u];
    return vec3(f32(hi - 1u), f32(hi), log(d / a) / log(b / a));
}

// The caustic ratio minus 1 at render-space `xz`, `d` below the surface (spec "Lookup"): the two
// planes of `caustics_mix` blended (`PlaneMix::apply`), each read at `caustics_uv`. `mip` = (blend
// depth m, coarsest mip) of the one-plane mode (spec "Depth modes", HDRP's form; twin
// `sf_water::caustics::MipBlend`), x 0 with planes: the one plane read at mip `(1 − w)·max_lod`,
// `w = saturate(d / blend)`, its pattern scaled by `w`.
fn caustics_at(tex: texture_2d_array<f32>, s: sampler, xz: vec2<f32>, d: f32, phase: vec2<f32>, size: f32, t0: vec3<f32>, grad_long: vec2<f32>, d0: vec4<f32>, d1: vec4<f32>, planes: u32, mip: vec2<f32>) -> f32 {
    let uv = caustics_uv(xz, d, phase, size, t0, grad_long);
    if mip.x > 0.0 {
        let w = saturate(d / mip.x);
        return w * (textureSampleLevel(tex, s, uv, 0, (1.0 - w) * mip.y).r - 1.0);
    }
    let pm = caustics_mix(d, d0, d1, planes);
    var a = 1.0;
    if pm.x >= 0.0 {
        a = textureSampleLevel(tex, s, uv, i32(pm.x), 0.0).r;
    }
    let b = textureSampleLevel(tex, s, uv, i32(pm.y), 0.0).r;
    return a + (b - a) * pm.z - 1.0;
}
