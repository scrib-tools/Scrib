// sf_water_bevy: rest bodies as an input of the water level map (`water-seams.md` J4). For every map texel
// inside a body's box it writes the body's rest water: level, ground, weight 1, mesh share in channel A and
// world-XZ flow, no foam, sea share 0 (held water) in channel B, levels and ground relative to the map's sea
// level. Two body kinds share the pass: a solved network (the solver's quadtree cells sampled exactly like
// `Network::sample` in `sf_water/src/network/mod.rs`, `sample_from`) and a guide body's shape (the query's
// `contains`, `sf_water/src/query.rs`: even-odd polygon rings with holes, or the nearest segment of a ribbon).
// A texel no body covers takes the body's value from the first covered neighbour one map texel away (the
// dilation of `water-seams.md` "2. The draw": a brook narrower than a texel stays visible under its banks).
// Bodies run in the order `RestBodies` gives them (networks first, then higher priority), the first covered
// body wins, as the CPU query's order. One dispatch writes one strip of one level: the strips the sea default just
// rewrote (the water stands still, so the rest of the map keeps its texels). Mesh share (channel A's w, `water_common.wesl` `map_owner`): 1 where the
// body's own mesh draws it (`RestBody.drawn`, `water.network.draw` = `mesh`), 0 where the clipmap draws it; a
// dilated texel is always 0: past the body's water the mesh may have no triangle, so the clipmap draws the body's
// level there (under its banks) and a pixel never falls between the two.

import super::water_common::{WaterParams, shore_at, shore_slope};

struct LevelMapUniform {
    // As `water_level_map.wesl`: per level, render-space XZ of the low corner of local texel (0, 0), its
    // texel size in metres, its side in metres; then (levels, texels, finest m, sea level render-space Y).
    origins: array<vec4<f32>, 14>,
    shape: vec4<f32>,
}

// As `water_level_map.wesl`: (level, axis: 0 = X column strip, 1 = Z row strip, start, count) in local texels.
struct LevelMapStrip {
    job: vec4<u32>,
}

struct RestUniform {
    // World offset of render space: (origin_cell.x * GRID_CELL, origin_cell.y * GRID_CELL, origin_cell.z * GRID_CELL, 0).
    origin: vec4<f32>,
    // Bodies to raster (the first `count` entries of `rest_bodies`).
    count: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

// One rest body; mirrors `sf_water_bevy::rest::RestBodyGpu` (96 B).
struct RestBody {
    // World XZ box: (min x, min z, max x, max z).
    bounds: vec4<f32>,
    // (cell metres, coarser levels, film depth, kind: 0 network, 1 polygon, 2 ribbon).
    grid: vec4<f32>,
    // (polygon level world Y, 0, body index as a float, mesh share: 1 drawn by its own mesh, 0 by the clipmap).
    info: vec4<f32>,
    // Network: (slots base in vec4 units, slot mask, cells base in cells, cells count).
    ranges: vec4<u32>,
    // Network: (cuts base in vec4 units, cuts count, 0, 0); shapes: (0, 0, shape data base in vec4 units, shape data count).
    cuts: vec4<u32>,
    // Polygon: (ring table base in vec4 units, ring count).
    shape: vec4<u32>,
}

// One network cell: `(level Y, current x, current z, agitation)` and `(bed Y, wet 1/0, 0, 0)`.
struct RestCell {
    water: vec4<f32>,
    bed: vec4<f32>,
}

struct RestSample {
    valid: bool,
    level: f32,
    depth: f32,
    flow: vec2<f32>,
}

@group(0) @binding(0) var<uniform> map: LevelMapUniform;
@group(0) @binding(1) var<uniform> rest: RestUniform;
@group(0) @binding(2) var<uniform> water: WaterParams;
@group(0) @binding(3) var shore_tex: texture_2d<f32>;
@group(0) @binding(4) var shore_smp: sampler;
@group(0) @binding(5) var bed_tex: texture_2d<f32>;
@group(0) @binding(6) var<storage, read> rest_bodies: array<RestBody>;
@group(0) @binding(7) var<storage, read> rest_cells: array<RestCell>;
@group(0) @binding(8) var<storage, read> rest_slots: array<vec4<u32>>;
@group(0) @binding(9) var<storage, read> rest_cuts: array<vec4<i32>>;
@group(0) @binding(10) var<storage, read> rest_shape: array<vec4<f32>>;
@group(0) @binding(11) var<storage, read> rest_rings: array<vec4<u32>>;
@group(0) @binding(12) var map_a: texture_storage_2d_array<rgba32float, write>;
@group(0) @binding(13) var map_b: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(14) var<uniform> strip: LevelMapStrip;

// Render-space XZ of local texel `texel`'s centre at `level` (as `water_level_map.wesl`).
fn texel_centre(map_u: LevelMapUniform, level: u32, texel: vec2<u32>) -> vec2<f32> {
    let o = map_u.origins[level];
    return o.xy + (vec2<f32>(texel) + 0.5) * o.z;
}

// The texture address of local texel `cell` (`0..n` on both axes) of the level with uniform row `origin`: its world
// texel coordinates modulo `n` (`LevelMapLayout::address`).
fn map_address(cell: vec2<i32>, origin: vec4<f32>, n: i32) -> vec2<i32> {
    let packed = i32(origin.w);
    let c = cell + vec2<i32>(packed & 4095, packed >> 12u);
    return select(c, c - n, c >= vec2<i32>(n));
}

// The map default's ground relative to the map's sea level (`water_level_map.wesl` `level_map_ground`): the
// sea's shore field. Guide shapes have no solved bed of their own, so their ground is this one.
fn level_map_ground(xz: vec2<f32>) -> f32 {
    let d = clamp(shore_at(water, shore_tex, shore_smp, xz).x, -water.shore2.x, water.shore2.x);
    return -shore_slope(water, bed_tex, shore_smp, xz) * d;
}

// FNV-1a over (level, node.x, node.y): `sf_water::rest_hash` is the same three steps.
fn rest_hash(level: u32, x: u32, y: u32) -> u32 {
    var h = 2166136261u;
    h = (h ^ level) * 16777619u;
    h = (h ^ x) * 16777619u;
    h = (h ^ y) * 16777619u;
    return h;
}

// `Grid::index` lookup of one network: the cell of `(level, node)` or -1.
fn rest_lookup(base: u32, mask: u32, level: u32, node: vec2<i32>) -> i32 {
    var h = rest_hash(level, bitcast<u32>(node.x), bitcast<u32>(node.y));
    for (var probe = 0u; probe <= mask; probe++) {
        let s = rest_slots[base + (h & mask)];
        if (s.w == 0xffffffffu) { return -1; }
        if (s.x == level && bitcast<i32>(s.y) == node.x && bitcast<i32>(s.z) == node.y) { return i32(s.w); }
        h = h + 1u;
    }
    return -1;
}

fn rest_has_cut(base: u32, count: u32, node: vec2<i32>, axis: i32) -> bool {
    for (var k = 0u; k < count; k++) {
        let c = rest_cuts[base + k];
        if (c.x == node.x && c.y == node.y && c.z == axis) { return true; }
    }
    return false;
}

// `Network::joined`: the four fine quadrants round `p` that belong together with `home`, one bit each.
fn rest_joined(base: u32, count: u32, low: vec2<i32>, home: vec2<i32>) -> u32 {
    var j = 0u;
    for (var k = 0u; k < 4u; k++) {
        let dx = i32(k & 1u);
        let dz = i32(k >> 1u);
        if (low.x + dx == home.x && low.y + dz == home.y) { j = j | (1u << k); }
    }
    for (var it = 0u; it < 3u; it++) {
        if (((j & 1u) != 0u) != ((j & 2u) != 0u) && !rest_has_cut(base, count, low, 0)) { j = j | 3u; }
        if (((j & 4u) != 0u) != ((j & 8u) != 0u) && !rest_has_cut(base, count, low + vec2<i32>(0, 1), 0)) { j = j | 12u; }
        if (((j & 1u) != 0u) != ((j & 4u) != 0u) && !rest_has_cut(base, count, low, 1)) { j = j | 5u; }
        if (((j & 2u) != 0u) != ((j & 8u) != 0u) && !rest_has_cut(base, count, low + vec2<i32>(1, 0), 1)) { j = j | 10u; }
    }
    return j;
}

// `Network::sample_from` on the flattened cells: wet cells' weighted mean level and current, bits of bed.
fn rest_network(bi: u32, p: vec2<f32>) -> RestSample {
    let b = rest_bodies[bi];
    let cell = b.grid.x;
    let levels = u32(b.grid.y);
    let home = vec2<i32>(floor(p / cell));
    let slots_base = b.ranges.x;
    let slot_mask = b.ranges.y;
    let cells_base = b.ranges.z;
    let cuts_base = b.cuts.x;
    let cuts_count = b.cuts.y;
    var sum_level = 0.0;
    var sum_cur = vec2<f32>(0.0);
    var wet = 0.0;
    var all = 0.0;
    var bed = 0.0;
    for (var lvl = 0u; lvl <= levels; lvl++) {
        let size = cell * f32(1u << lvl);
        let at = p / size - vec2<f32>(0.5);
        let fl = floor(at);
        let low = vec2<i32>(fl);
        let t = at - fl;
        var joined = 15u;
        if (lvl == 0u && cuts_count > 0u) {
            joined = rest_joined(cuts_base, cuts_count, low, home);
        }
        for (var k = 0u; k < 4u; k++) {
            if ((joined & (1u << k)) == 0u) { continue; }
            let dx = i32(k & 1u);
            let dz = i32(k >> 1u);
            let idx = rest_lookup(slots_base, slot_mask, lvl, low + vec2<i32>(dx, dz));
            if (idx < 0) { continue; }
            let c = rest_cells[cells_base + u32(idx)];
            let wx = select(1.0 - t.x, t.x, dx == 1);
            let wz = select(1.0 - t.y, t.y, dz == 1);
            let w = wx * wz;
            all = all + w;
            bed = bed + c.bed.x * w;
            if (c.bed.y > 0.5) {
                wet = wet + w;
                sum_level = sum_level + c.water.x * w;
                sum_cur = sum_cur + c.water.yz * w;
            }
        }
    }
    if (wet <= 1e-9) { return RestSample(false, 0.0, 0.0, vec2<f32>(0.0)); }
    let level = sum_level / wet;
    return RestSample(true, level, max(level - bed / all, 0.0), sum_cur / wet);
}

// Even-odd point in ring (`query.rs` `in_ring`), vertices in `rest_shape` from `first`.
fn rest_in_ring(first: u32, count: u32, p: vec2<f32>) -> bool {
    if (count < 3u) { return false; }
    var inside = false;
    var j = count - 1u;
    for (var i = 0u; i < count; i++) {
        let a = rest_shape[first + i].xy;
        let b = rest_shape[first + j].xy;
        if (((a.y > p.y) != (b.y > p.y)) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x) {
            inside = !inside;
        }
        j = i;
    }
    return inside;
}

// `query.rs` `contains` for a polygon: outline minus holes; level is the body's.
fn rest_polygon(bi: u32, p: vec2<f32>) -> RestSample {
    let b = rest_bodies[bi];
    let base = b.shape.x;
    let rings = b.shape.y;
    if (rings == 0u) { return RestSample(false, 0.0, 0.0, vec2<f32>(0.0)); }
    var inside = false;
    for (var r = 0u; r < rings; r++) {
        let ring = rest_rings[base + r];
        let hit = rest_in_ring(ring.x, ring.y, p);
        if (r == 0u) {
            inside = hit;
        } else if (hit) {
            return RestSample(false, 0.0, 0.0, vec2<f32>(0.0));
        }
    }
    if (!inside) { return RestSample(false, 0.0, 0.0, vec2<f32>(0.0)); }
    return RestSample(true, b.info.x, 0.0, vec2<f32>(0.0));
}

// `query.rs` `contains` for a ribbon: nearest segment within its half width, height and flow lerped along it.
// Two `rest_shape` entries per point: `(centre x, centre z, width, height)` then `(flow speed, 0, 0, 0)`.
fn rest_ribbon(bi: u32, p: vec2<f32>) -> RestSample {
    let b = rest_bodies[bi];
    let base = b.cuts.z;
    let count = b.cuts.w / 2u;
    if (count < 2u) { return RestSample(false, 0.0, 0.0, vec2<f32>(0.0)); }
    var best = RestSample(false, 0.0, 0.0, vec2<f32>(0.0));
    var best_d2 = 1e30;
    for (var k = 0u; k + 1u < count; k++) {
        let a = rest_shape[base + 2u * k];
        let fa = rest_shape[base + 2u * k + 1u].x;
        let c = rest_shape[base + 2u * (k + 1u)];
        let fc = rest_shape[base + 2u * (k + 1u) + 1u].x;
        let d = c.xy - a.xy;
        let t = clamp(dot(p - a.xy, d) / max(dot(d, d), 1e-12), 0.0, 1.0);
        let q = a.xy + d * t;
        let dist2 = dot(p - q, p - q);
        let half = (a.z + (c.z - a.z) * t) * 0.5;
        if (dist2 <= half * half && dist2 < best_d2) {
            let len = length(d);
            let dir = select(vec2<f32>(0.0), d / max(len, 1e-12), len > 1e-12);
            let speed = fa + (fc - fa) * t;
            best_d2 = dist2;
            best = RestSample(true, a.w + (c.w - a.w) * t, 0.0, dir * speed);
        }
    }
    return best;
}

fn rest_sample(bi: u32, p: vec2<f32>) -> RestSample {
    let kind = rest_bodies[bi].grid.w;
    if (kind < 0.5) { return rest_network(bi, p); }
    if (kind < 1.5) { return rest_polygon(bi, p); }
    return rest_ribbon(bi, p);
}

// Writes one texel: the sample's level and flow, ground from the body's solved bed (a network) or from the
// map default's ground at the texel (a guide shape), weight 1, mesh share `share`, no foam, sea share 0 (held water).
fn rest_write(level: u32, texel: vec2<u32>, render_xz: vec2<f32>, bi: u32, s: RestSample, share: f32) {
    let b = rest_bodies[bi];
    let sea = rest.origin.y + map.shape.w;
    var ground = s.level - s.depth;
    if (b.grid.w >= 0.5) {
        ground = level_map_ground(render_xz) + sea;
    }
    let cell = map_address(vec2<i32>(texel), map.origins[level], i32(map.shape.y));
    textureStore(map_a, cell, i32(level), vec4<f32>(s.level - sea, ground - sea, 1.0, share));
    textureStore(map_b, cell, i32(level), vec4<f32>(s.flow.x, s.flow.y, 0.0, 0.0));
}

const REST_OFFSETS = array<vec2<f32>, 8>(
    vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0),
    vec2<f32>(1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0), vec2<f32>(-1.0, -1.0),
);

@compute @workgroup_size(8, 8, 1)
fn compose_rest(@builtin(global_invocation_id) id: vec3<u32>) {
    let level = strip.job.x;
    if (id.x >= strip.job.w || id.y >= u32(map.shape.y) || rest.count == 0u) { return; }
    let along = strip.job.z + id.x;
    let texel = select(vec2<u32>(id.y, along), vec2<u32>(along, id.y), strip.job.y == 0u);
    let xz = texel_centre(map, level, texel);
    let world = xz + rest.origin.xz;
    // First covered body at the texel itself, then the same over its eight neighbours one texel away.
    for (var ring = 0u; ring < 2u; ring++) {
        for (var bi = 0u; bi < rest.count; bi++) {
            let b = rest_bodies[bi];
            if (ring == 0u) {
                if (world.x < b.bounds.x || world.x > b.bounds.z || world.y < b.bounds.y || world.y > b.bounds.w) { continue; }
                let s = rest_sample(bi, world);
                if (s.valid) {
                    rest_write(level, texel, xz, bi, s, b.info.w);
                    return;
                }
            } else {
                let t = map.origins[level].z;
                if (world.x < b.bounds.x - t || world.x > b.bounds.z + t || world.y < b.bounds.y - t || world.y > b.bounds.w + t) { continue; }
                for (var k = 0u; k < 8u; k++) {
                    let s = rest_sample(bi, world + REST_OFFSETS[k] * t);
                    if (s.valid) {
                        rest_write(level, texel, xz, bi, s, 0.0);
                        return;
                    }
                }
            }
        }
    }
}
