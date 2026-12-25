// World weather map resolve (weather.md WE4b): the GPU twin of
// `ClimateRaster::site_at` + `WeatherMap::blend` (map.rs). One thread per
// map texel: its climate weights from the raster (own square + the nearest
// other climate within the reach, `border_blend`), then the blend of the
// two table rows under the patches that drift over them (patch.rs), written
// to layers A, B, C, D, E at the texel's toroidal storage index (world texel mod size). Rects select what to write: the full window
// or the strips that entered it on a recenter.

struct MapParams {
    // World texel of the window's minimum corner.
    window: vec2<i32>,
    // Texels per side.
    size: i32,
    // Squares searched around the own square (half the band, rounded up).
    reach: i32,
    raster_size: vec2<i32>,
    // Raster origin in world texels: integer and fractional parts.
    origin_i: vec2<i32>,
    origin_f: vec2<f32>,
    cells_per_texel: f32,
    cell_m: f32,
    band_m: f32,
    rect_count: u32,
    // Rows of the table: the climates', then one per patch kind.
    climates: u32,
    kinds: u32,
    // (min x, min z, width, height) in world texels; dispatch z picks one.
    rects: array<vec4<i32>, 2>,
}

@group(0) @binding(0) var<uniform> params: MapParams;
// Each square's climate as a table row index.
@group(0) @binding(1) var<storage, read> raster: array<u32>;
// Five vec4 per row: A coverage, type, wetness, storm; B base, thickness,
// density, erosion; C cirrus, precipitation, height-fog density, dimming;
// D precipitation extinction and tint; E valley fog (density, falloff, lift).
@group(0) @binding(2) var<storage, read> rows: array<vec4<f32>>;
@group(0) @binding(3) var map_out: texture_storage_2d_array<rgba16float, write>;
// `WeatherMap::gpu_patches`: the climates' forced shares, the patch kinds, the patches.
@group(0) @binding(4) var<storage, read> patches: array<vec4<u32>>;
// `GroundTable::gpu_words`: per kind, square and wind (eight) a byte, 128 = 1.
@group(0) @binding(5) var<storage, read> ground: array<u32>;

// Size of the lumps in a ragged edge, as a share of the radius (patch.rs `LUMP`).
const LUMP: f32 = 0.7;

fn own_at(x: i32, z: i32) -> u32 {
    return raster[u32(x + z * params.raster_size.x)];
}

// Distance in squares from the point (fraction `f` in its square) to the
// square `d` squares away, along one axis.
fn gap(d: i32, f: f32) -> f32 {
    if d < 0 {
        return f + f32(-d - 1);
    }
    if d > 0 {
        return (1.0 - f) + f32(d - 1);
    }
    return 0.0;
}

// `sf_weather::border_weight`: the own climate's weight `distance_m` inside it.
fn border_weight(distance_m: f32, band_m: f32) -> f32 {
    let half = max(0.5 * band_m, 1e-3);
    let t = clamp(distance_m / half, 0.0, 1.0);
    return 0.5 + 0.5 * t * t * (3.0 - 2.0 * t);
}

fn smooth3(t: vec3<f32>) -> vec3<f32> {
    return t * t * (3.0 - 2.0 * t);
}

// Jarzynski and Olano, "Hash Functions for GPU Rendering", JCGT 2020 (patch.rs `pcg3d`: its first word).
fn pcg3d(p: vec3<u32>) -> u32 {
    var v = p * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3(16u);
    return v.x + v.y * v.z;
}

fn lattice(i: vec3<i32>, seed: u32) -> f32 {
    let u = bitcast<vec3<u32>>(i);
    return f32(pcg3d(vec3(u.x ^ seed, u.y, u.z)) >> 8u) / 16777216.0;
}

// The noise in one plane of the lattice, `z` 0 or 1 over `i`.
fn noise_plane(i: vec3<i32>, z: i32, s: vec2<f32>, seed: u32) -> f32 {
    let a = mix(lattice(i + vec3(0, 0, z), seed), lattice(i + vec3(1, 0, z), seed), s.x);
    let b = mix(lattice(i + vec3(0, 1, z), seed), lattice(i + vec3(1, 1, z), seed), s.x);
    return mix(a, b, s.y);
}

// No loop over the two planes: Direct3D's FXC has to unroll one that writes by index, and gives up inside the loops of `resolve`.
fn noise(p: vec3<f32>, seed: u32) -> f32 {
    let whole = floor(p);
    let s = smooth3(p - whole);
    let i = vec3<i32>(whole);
    return mix(noise_plane(i, 0, s.xy, seed), noise_plane(i, 1, s.xy, seed), s.z);
}

// One square's factor (x 128) in the wind `wind`, 0..8 (ground.rs `gain`).
fn ground_at(first: u32, g: vec2<i32>, wind: f32) -> f32 {
    let q = min(g, params.raster_size - 1);
    let word = first + 2u * u32(q.x + q.y * params.raster_size.x);
    let a = u32(wind) % 8u;
    let b = (a + 1u) % 8u;
    let x = f32((ground[word + a / 4u] >> (8u * (a % 4u))) & 255u);
    let y = f32((ground[word + b / 4u] >> (8u * (b % 4u))) & 255u);
    return x + (y - x) * fract(wind);
}

// `GroundTable::gain` at the centre of texel `t`; `first` is the kind's first word plus one, 0 without land.
fn ground_gain(first: u32, wind: f32, t: vec2<i32>) -> f32 {
    if first == 0u {
        return 1.0;
    }
    let at = (vec2<f32>(t - params.origin_i) + 0.5 - params.origin_f) * params.cells_per_texel - 0.5;
    let l = clamp(at, vec2(0.0), vec2<f32>(params.raster_size - 1));
    let low = vec2<i32>(floor(l));
    let f = l - floor(l);
    let north = mix(ground_at(first - 1u, low, wind), ground_at(first - 1u, low + vec2(1, 0), wind), f.x);
    let south = mix(ground_at(first - 1u, low + vec2(0, 1), wind), ground_at(first - 1u, low + vec2(1, 1), wind), f.x);
    return mix(north, south, f.y) / 128.0;
}

// `LivePatch::weight_at`: the patch at entry `i`, at the centre of texel `t`.
fn patch_weight(i: u32, t: vec2<i32>) -> f32 {
    let at = patches[i];
    let shape = bitcast<vec4<f32>>(patches[i + 1u]);
    let time = patches[i + 2u];
    let d = (vec2<f32>(t - bitcast<vec2<i32>>(at.xy)) + 0.5 - bitcast<vec2<f32>>(at.zw)) * params.cells_per_texel * params.cell_m;
    let away = length(d);
    let radius = shape.x;
    let edge = shape.y;
    let ragged = shape.z;
    if away >= radius + 0.5 * edge + ragged {
        return 0.0;
    }
    let n = noise(vec3(d / (radius * LUMP), bitcast<f32>(time.x)), time.y);
    let u = clamp((radius + 0.5 * edge - away - ragged * (2.0 * n - 1.0)) / edge, 0.0, 1.0);
    return min(shape.w * u * u * (3.0 - 2.0 * u) * ground_gain(time.z, bitcast<f32>(time.w), t), 1.0);
}

// `Window::ramp` per blend channel.
fn ramp(start: vec4<f32>, end: vec4<f32>, w: f32) -> vec4<f32> {
    let t = clamp((w - start) / max(end - start, vec4(1e-6)), vec4(0.0), vec4(1.0));
    return select(select(t * t * (3.0 - 2.0 * t), vec4(0.0), vec4(w) <= start), vec4(1.0), vec4(w) >= end);
}

fn forced(climate: u32) -> f32 {
    return bitcast<f32>(patches[climate / 4u][climate % 4u]);
}

// A share per blend channel (clouds, precipitation, fog, sky) as the weights of layer `k`'s four values.
fn of_layer(s: vec4<f32>, k: u32) -> vec4<f32> {
    switch k {
        case 0u, 1u: { return s.xxxx; }
        case 2u: { return s; }
        case 3u: { return s.yyyy; }
        default: { return vec4(s.zzz, s.x); }
    }
}

@compute @workgroup_size(8, 8, 1)
fn resolve(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.z >= params.rect_count {
        return;
    }
    let rect = params.rects[id.z];
    let local = vec2<i32>(id.xy);
    if local.x >= rect.z || local.y >= rect.w {
        return;
    }
    let t = rect.xy + local;
    // Texel center in raster squares; past the raster, projected toward its
    // center onto the edge (`ClimateRaster::site_at`'s radial rule).
    let rs = vec2<f32>(params.raster_size);
    let c = 0.5 * rs;
    let d = (vec2<f32>(t - params.origin_i) + 0.5 - params.origin_f) * params.cells_per_texel - c;
    let k = min(1.0, min(c.x / max(abs(d.x), 1e-6), c.y / max(abs(d.y), 1e-6)));
    let l = clamp(c + d * k, vec2(0.0), rs - 1e-4);
    let g = vec2<i32>(floor(l));
    let f = l - vec2<f32>(g);
    let own = own_at(g.x, g.y);
    var found = false;
    var best_d = 0.0;
    var best_c = own;
    for (var dz = -params.reach; dz <= params.reach; dz += 1) {
        for (var dx = -params.reach; dx <= params.reach; dx += 1) {
            let x = g.x + dx;
            let z = g.y + dz;
            if x < 0 || z < 0 || x >= params.raster_size.x || z >= params.raster_size.y {
                continue;
            }
            let c = own_at(x, z);
            if c == own {
                continue;
            }
            let d = length(vec2(gap(dx, f.x), gap(dz, f.y))) * params.cell_m;
            if !found || d < best_d || (d == best_d && c < best_c) {
                found = true;
                best_d = d;
                best_c = c;
            }
        }
    }
    var w = 1.0;
    if found {
        w = border_weight(best_d, params.band_m);
    }
    // The patches lie over the climates, share the room when they are more than one whole, and leave
    // the climates the rest (`patch::over`); a climate a script holds has no room for them.
    // Five variables, not an array: Direct3D's older compiler (FXC) unrolls every loop that writes `over[k]`, and gives up.
    var over_a = vec4(0.0);
    var over_b = vec4(0.0);
    var over_c = vec4(0.0);
    var over_d = vec4(0.0);
    var over_e = vec4(0.0);
    var covered = vec4(0.0);
    if params.kinds > 0u {
        let free = 1.0 - (forced(own) * w + forced(best_c) * (1.0 - w));
        let first_kind = (params.climates + 3u) / 4u;
        for (var i = 0u; i < params.kinds && free > 0.0; i += 1u) {
            let kind = first_kind + 3u * i;
            let list = patches[kind].xy;
            var weight = 0.0;
            for (var p = 0u; p < list.y; p += 1u) {
                weight += patch_weight(list.x + 3u * p, t) * free;
            }
            if weight <= 0.0 {
                continue;
            }
            let share = ramp(bitcast<vec4<f32>>(patches[kind + 1u]), bitcast<vec4<f32>>(patches[kind + 2u]), min(weight, 1.0));
            covered += share;
            let row = (params.climates + i) * 5u;
            over_a += rows[row] * of_layer(share, 0u);
            over_b += rows[row + 1u] * of_layer(share, 1u);
            over_c += rows[row + 2u] * of_layer(share, 2u);
            over_d += rows[row + 3u] * of_layer(share, 3u);
            over_e += rows[row + 4u] * of_layer(share, 4u);
        }
    }
    var over = array<vec4<f32>, 5>(over_a, over_b, over_c, over_d, over_e);
    let left = 1.0 - min(covered, vec4(1.0));
    let whole = 1.0 / max(covered, vec4(1.0));
    let s = ((t % params.size) + params.size) % params.size;
    for (var k = 0u; k < 5u; k += 1u) {
        var v = rows[own * 5u + k] * w;
        if found && w < 1.0 {
            v += rows[best_c * 5u + k] * (1.0 - w);
        }
        if params.kinds > 0u {
            v = v * of_layer(left, k) + over[k] * of_layer(whole, k);
        }
        textureStore(map_out, s, k, v);
    }
}
