// sf_shore_bevy: the shore window as an input of the water level map (M3; `shore-sim.md` "Water: one surface",
// `water-seams.md` M3). For every texel of every map level that lies inside the window, it reads the simulated
// surface and writes the map's channels: A = (level, ground, weight, body index) and B = (flow x, flow z, foam,
// sea share). Levels and ground are relative to the main water's sea level uniform (`LevelMapUniform::shape.w`).
// Texels outside the window's mask are left as the sea default wrote them (weight 0).
//
// Swash's maths, verbatim from commit `339d120` (MIT, Copyright (c) 2026 Zicore), with the square's side passed
// as `domain` (ours is the level's `ShoreSetup::frame.size`, not a compile-time `DOMAIN_SIZE`):
// - `domain_uv`, `domain_mask`, `sample_smooth`: `src/render/common.wgsl:5-10,19-29`;
// - `water_level_at`: `src/render/materials/water.wgsl:88-94` (the mip chosen by the mesh spacing; here the map
//   level's texel size);
// - the flow texture's xy is the depth-averaged flow in the square's local axes (`src/sim/surf.wgsl:204`); the
//   map's channel B carries world XZ (as the rest input writes), so the window's `axes` turn it from local to
//   world (`ex * x + ez * z`, the same as `sf_shore::ShoreSurface::at`); the foam texture's x is the foam amount
//   (`src/render/underwater/medium.wgsl:99` samples it the same way).
// Ours: the map's texel grid and priority input (`sf_water_bevy::level_map`), the sea-level offset, ground =
// level - depth, body index -1 (not a body), sea share 1 (the window on open sea is sea water).
// J5 (BG-328, owner 2026-12-20): over a held rim (a river or lake crossing the window's edge, J2 rim kind 2) the map
// holds the river, never the sea: weight 1, level mixed from the rim target's held level to the sim by the mask,
// flow likewise, sea share the mask; and the held texels go on `HELD_SKIRT` texels past the edge, so the map's
// bilinear read stays on the river's level up to where the river's own mesh stops (`water_material.wesl` J5).

struct LevelMapUniform {
    // Mirror of `sf_water_bevy::level_map::LevelMapUniform` (`water_level_map.wesl`): per level, render-space XZ
    // of the low corner of local texel (0, 0), its texel size in metres, its side in metres; then
    // (levels, texels, finest m, sea level render-space Y).
    origins: array<vec4<f32>, 14>,
    shape: vec4<f32>,
}

struct ShoreLevelUniform {
    // Render-space xz of the window centre, its side in metres (`ShoreSetup::frame.size`), and the shore's sea
    // level minus the main water's sea level (render space, the offset from the sim's level to the map's).
    window: vec4<f32>,
    // Local +X and +Z of the window in render xz (`ShoreFrame::ex`, `ez`).
    axes: vec4<f32>,
    // x: fade 0..1 (D3; 1 for a pinned window), y, z, w: 0.
    params: vec4<f32>,
    // Per map level: the texels to visit in this level's local grid (x0, z0, x1, z1), exclusive end; zeros = none.
    rects: array<vec4<u32>, 14>,
}

@group(0) @binding(0) var<uniform> map: LevelMapUniform;
@group(0) @binding(1) var<uniform> window: ShoreLevelUniform;
@group(0) @binding(2) var surface_tex: texture_2d<f32>;
@group(0) @binding(3) var flow_tex: texture_2d<f32>;
@group(0) @binding(4) var foam_tex: texture_2d<f32>;
@group(0) @binding(5) var samp: sampler;
@group(0) @binding(6) var map_a: texture_storage_2d_array<rgba32float, write>;
@group(0) @binding(7) var map_b: texture_storage_2d_array<rgba16float, write>;
// The second foam side and which side is finished (x: 0 or 1), written after the solver's steps of the frame.
@group(0) @binding(8) var foam_tex_1: texture_2d<f32>;
@group(0) @binding(9) var<uniform> foam_side: vec4<u32>;
// The solver's rim targets (J2, `sf_shore::RimTargets`, one texel per cell): (held level relative to the still sea,
// local current x, z, kind). Read by the nearest cell.
@group(0) @binding(10) var rim_targets: texture_2d<f32>;

// How far past the window's edge the held rim's texels go, in texels of the map level. Not only the pixels past the
// mask's edge read them: the clipmap's vertices do, a ring's spacing apart, and a triangle drawn just inside the mask
// has a vertex up to one spacing outside it. A vertex reads the map at a level whose texel is at least half its
// spacing (`map_sample`'s LOD), so the held weight must be whole two texels out, and the bilinear tap reaches one
// more: 3.5 keeps every such vertex on the river's level (a vertex at weight < 1 sinks toward the sea's height and
// pulls the triangle under the bank: the dry band of the owner's look 2026-12-20, J6 seam test at 1 m vertices).
// tunables: const (format: two texels per vertex spacing plus the bilinear tap's reach and half a texel)
const HELD_SKIRT = 3.5;
// The rim kind of held water (`sf_shore::HELD`).
// tunables: const (format: the rim targets' kind code)
const RIM_HELD = 2.0;

// The rim target of the window cell nearest local `xz` (clamped into the window).
fn rim_at(xz: vec2<f32>, domain: f32) -> vec4<f32> {
    let n = vec2<i32>(textureDimensions(rim_targets));
    let c = clamp(vec2<i32>(floor(domain_uv(xz, domain) * vec2<f32>(n))), vec2<i32>(0), n - 1);
    return textureLoad(rim_targets, c, 0);
}

// Swash `common.wgsl:5`.
fn domain_uv(xz: vec2<f32>, domain: f32) -> vec2<f32> { return xz / domain + 0.5; }

// Swash `common.wgsl:7-10`.
fn domain_mask(xz: vec2<f32>, domain: f32) -> f32 {
    let e = 0.5 * domain - max(abs(xz.x), abs(xz.y));
    return smoothstep(0.1, 3.0, e);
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

// Swash `water.wgsl:88-94`: the drawn surface (level, depth) as a mesh with `spacing` metres between vertices
// carries it: a cubic B-spline near the eye, the surface's mips farther out, never finer than the spacing.
fn water_level_at(surf: texture_2d<f32>, smp: sampler, xz: vec2<f32>, spacing: f32, domain: f32) -> vec2<f32> {
    let uv = domain_uv(xz, domain);
    let lod = log2(spacing * f32(textureDimensions(surf).x) / domain);
    let fine = sample_smooth(surf, smp, uv).xy;
    if (lod <= 0.5) { return fine; }
    return mix(fine, textureSampleLevel(surf, smp, uv, lod).xy, smoothstep(0.5, 1.0, lod));
}

// Render-space XZ of local texel `texel`'s centre at `level` (as `water_level_map.wesl`).
fn texel_centre(map: LevelMapUniform, level: u32, texel: vec2<u32>) -> vec2<f32> {
    let o = map.origins[level];
    return o.xy + (vec2<f32>(texel) + 0.5) * o.z;
}

// One texel of one map level: where it lies in the window's local frame, the simulated surface there (mip by
// the level's texel size), and its weight (Swash's domain mask x fade). Texels outside the window are skipped.
@compute @workgroup_size(8, 8, 1)
fn compose_shore(@builtin(global_invocation_id) id: vec3<u32>) {
    let levels = u32(map.shape.x);
    let level = id.z;
    if (level >= levels) { return; }
    let r = window.rects[level];
    if (id.x < r.x || id.y < r.y || id.x >= r.z || id.y >= r.w) { return; }
    let texel = vec2<u32>(id.x, id.y);
    let spacing = map.origins[level].z;
    let domain = window.window.z;
    let d = texel_centre(map, level, texel) - window.window.xy;
    let local = vec2<f32>(dot(d, window.axes.xy), dot(d, window.axes.zw));
    let k = domain_mask(local, domain) * window.params.x;
    let edge = 0.5 * domain - max(abs(local.x), abs(local.y));
    let rim = rim_at(local, domain);
    let held = rim.w > RIM_HELD - 0.5 && edge > -HELD_SKIRT * spacing;
    if (k <= 0.0 && !held) { return; }
    let s = water_level_at(surface_tex, samp, local, spacing, domain);
    let uv = domain_uv(local, domain);
    let flow_local = textureSampleLevel(flow_tex, samp, uv, 0.0).xy;
    let flow = vec2<f32>(
        flow_local.x * window.axes.x + flow_local.y * window.axes.z,
        flow_local.x * window.axes.y + flow_local.y * window.axes.w,
    );
    let foam = select(textureSampleLevel(foam_tex, samp, uv, 0.0).x, textureSampleLevel(foam_tex_1, samp, uv, 0.0).x, foam_side.x == 1u);
    let level_y = s.x + window.window.w;
    let ground_y = level_y - s.y;
    let cell = vec2<i32>(i32(texel.x), i32(texel.y));
    if (held) {
        // The river at the rim, the sim inside: the clipmap's `mix(ocean, map, weight)` never reaches the sea here.
        let held_flow = vec2<f32>(
            rim.y * window.axes.x + rim.z * window.axes.z,
            rim.y * window.axes.y + rim.z * window.axes.w,
        );
        let held_y = mix(rim.x + window.window.w, level_y, k);
        let f = mix(held_flow, flow, k);
        textureStore(map_a, cell, i32(level), vec4<f32>(held_y, ground_y, 1.0, -1.0));
        textureStore(map_b, cell, i32(level), vec4<f32>(f.x, f.y, foam * k, k));
        return;
    }
    textureStore(map_a, cell, i32(level), vec4<f32>(level_y, ground_y, k, -1.0));
    textureStore(map_b, cell, i32(level), vec4<f32>(flow.x, flow.y, foam, 1.0));
}
