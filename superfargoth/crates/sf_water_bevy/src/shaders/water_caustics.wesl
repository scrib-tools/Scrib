// sf_water_bevy: underwater caustics, the raster and the resolve (water-caustics.md "U5: caustics",
// slice U5b1). The CPU twin is `sf_water::caustics` (`landing`, `splat`).
//
// Raster (`raster_vertex` / `raster_fragment`): the finest drawn cascade's grid, two triangles per
// cell, drawn at their anchored landings on plane `instance_index` into a target `m` texels wider
// than the tile on each side; each vertex lands its triangle's three corners, so the landed area
// needs no derivatives, and every fragment adds `A0 / |A|` (Wallace's area ratio; cull none, so a
// triangle inverted past a focus still adds `|A|`). Convention (twin): grid point (i, j) at
// x0 = (i, j)·h, texel (i, j) of the cascade; triangles (i,j)(i+1,j)(i+1,j+1) and
// (i,j)(i+1,j+1)(i,j+1); target texel (i + m, j + m) covers [i, i+1)·h.
//
// Resolve (`resolve`, under `RESOLVE`): one array layer, each texel the sum of its aliases in the
// margin target (modulo N, at most 9 while m ≤ N), clamped at `max_ratio`.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

// `caustics.rs` `CausticsUniform` (field order is the layout).
struct Caustics {
    // xyz: unit direction toward the key light (y > 0); w: 1/n_w.
    to_sun: vec4<f32>,
    // xyz: the flat sea's refracted direction t0; w: the descent floor (`MIN_DESCENT`).
    flat: vec4<f32>,
    // x: grid N, y: margin m texels, z: target side N + 2m, w: the cascade layer f.
    grid: vec4<u32>,
    // x: tile L m, y: texel h = L/N m, z: rest area A0 = h²/2 m², w: max_ratio.
    tile: vec4<f32>,
    // Plane depths below the mean level, m (plane k = depths[k / 4][k % 4]).
    depths: array<vec4<f32>, 2>,
}

@group(0) @binding(0) var<uniform> caustics: Caustics;
@if(!RESOLVE) @group(0) @binding(1) var displacement: texture_2d_array<f32>;
@if(!RESOLVE) @group(0) @binding(2) var slopes: texture_2d_array<f32>;
@if(RESOLVE) @group(0) @binding(3) var margin: texture_2d<f32>;

struct Landed {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) ratio: f32,
}

// The anchored landing of grid point (i, j) (either may equal N: the wrapped corner, texel 0 at
// x0 = L) on the plane z m below the mean level, tile metres: q = x0 + D.xz + t.xz (z + η)/(−t.y),
// minus the flat sea's run t0.xz z/(−t0.y) (twin: `sf_water::caustics::landing`).
@if(!RESOLVE)
fn land(i: u32, j: u32, z: f32) -> vec2<f32> {
    let n = caustics.grid.x;
    let texel = vec2<i32>(vec2(i % n, j % n));
    let layer = i32(caustics.grid.w);
    let d = textureLoad(displacement, texel, layer, 0);
    let s = textureLoad(slopes, texel, layer, 0);
    // The water material's normal (`water_material.wesl`; twin `normal_from_slopes`).
    let normal = normalize(vec3(-s.x / max(1.0 + s.z, 0.2), 1.0, -s.y / max(1.0 + s.w, 0.2)));
    var t = refract(-caustics.to_sun.xyz, normal, caustics.to_sun.w);
    // Total internal reflection (never from air into water): straight down, as the twin.
    if dot(t, t) == 0.0 {
        t = vec3(0.0, -1.0, 0.0);
    }
    let t0 = caustics.flat.xyz;
    let run = t.xz * ((z + d.y) / max(-t.y, caustics.flat.w)) - t0.xz * (z / max(-t0.y, caustics.flat.w));
    return vec2<f32>(f32(i), f32(j)) * caustics.tile.y + d.xz + run;
}

@if(!RESOLVE)
@vertex
fn raster_vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) plane: u32) -> Landed {
    let n = caustics.grid.x;
    let tri = v / 3u;
    let cell = tri / 2u;
    let first = tri % 2u == 0u;
    let i = cell % n;
    let j = cell / n;
    let z = caustics.depths[plane / 4u][plane % 4u];
    let ob = select(vec2(1u, 1u), vec2(1u, 0u), first);
    let oc = select(vec2(0u, 1u), vec2(1u, 1u), first);
    let a = land(i, j, z);
    let b = land(i + ob.x, j + ob.y, z);
    let c = land(i + oc.x, j + oc.y, z);
    let area = 0.5 * ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x));
    let corner = v % 3u;
    var p = a;
    if corner == 1u {
        p = b;
    } else if corner == 2u {
        p = c;
    }
    // Target texels: x along +x, rows along +z from the top (NDC y down).
    let side = f32(caustics.grid.z);
    let texels = p / caustics.tile.y + f32(caustics.grid.y);
    var out: Landed;
    out.clip = vec4(texels.x / side * 2.0 - 1.0, 1.0 - texels.y / side * 2.0, 0.0, 1.0);
    out.ratio = min(caustics.tile.z / max(abs(area), 1e-12), caustics.tile.w);
    return out;
}

@if(!RESOLVE)
@fragment
fn raster_fragment(in: Landed) -> @location(0) vec4<f32> {
    return vec4(in.ratio, 0.0, 0.0, 1.0);
}

@if(RESOLVE)
@fragment
fn resolve(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let n = i32(caustics.grid.x);
    let m = i32(caustics.grid.y);
    let side = i32(caustics.grid.z);
    let p = vec2<i32>(in.position.xy) + vec2(m);
    var sum = 0.0;
    for (var a = -1; a <= 1; a++) {
        for (var b = -1; b <= 1; b++) {
            let q = p + vec2(a, b) * n;
            if all(q >= vec2(0)) && all(q < vec2(side)) {
                sum += textureLoad(margin, q, 0).x;
            }
        }
    }
    return vec4(min(sum, caustics.tile.w), 0.0, 0.0, 1.0);
}
