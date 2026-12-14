// Sky visibility (gi.md "Outdoors" O1; `sky_visibility.rs`): how much of the sky each point sees,
// from top-down height maps (Far Cry 4 sky occlusion, CryEngine height map AO). `march` runs at
// reduced resolution: from the depth prepass's point it walks the height field in a few directions,
// keeps the highest horizon of each, and weights the open sky above it by the surface normal. A near
// column that starts above the receiver (an eave, a bridge, a stall's roof) blocks only between its
// underside and its top: those parts go into a bit mask of the elevation, as in Bevy's ambient
// occlusion (`bevy_pbr` `ssao.wesl`, visibility bitmask, arXiv 2301.11376), because one horizon
// cannot hold a gap.
// Neighbouring pixels rotate the directions and shift the steps (a 4x4 pattern), `blur` averages the
// pattern away without crossing depth edges. The lit materials read the result at their own depth
// (`view.wesl` `surface_sky_visibility`).
// Refractive surfaces (water) are in no depth prepass, so their pixels hold the scene behind them. A
// second layer (z, w) holds the visibility where the pixel's ray first crosses one of their planes in
// front of that scene, facing up (BG-279); pipelines of refractive draws read it.

import bevy_render::view::View;

struct SkyParams {
    /// The near and far exposure packs (`exposure.rs`): render space to their clip.
    near_clip: mat4x4<f32>,
    far_clip: mat4x4<f32>,
    /// x: 1 when the pack holds a map; y: depth range (m); z: depth below the map centre (m);
    /// w: texel (m).
    near: vec4<f32>,
    far: vec4<f32>,
    /// x: directions; y: steps; z: first step (m); w: reach (m).
    march: vec4<f32>,
    /// x: share of the sky light leaves let through; y: pixels per texel of the result; z: the near map
    /// hands over to the far one at this share of its half width; w: the terrain blocks from this far
    /// on (m): closer, its own relief is the receiver's.
    look: vec4<f32>,
    /// x: the receiver leaves its surface by this many map texels, and casters rise by as much before
    /// they block (a map cannot tell a surface from itself within a texel); y: depth tolerance of the
    /// blur, share of the view depth; z: under a roof, walls are looked for this often between two steps
    /// (m); w: at most this many times a step.
    tolerance: vec4<f32>,
    /// x: how many of `planes` hold a refractive surface.
    plane_count: vec4<f32>,
    /// Per plane: its render-space XZ rectangle (min x, min z, max x, max z), then (level, 0, 0, 0).
    planes: array<vec4<f32>, 16>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> sky: SkyParams;
@group(0) @binding(2) var depth_texture: texture_depth_2d;
@group(0) @binding(3) var near_pack: texture_2d<f32>;
@group(0) @binding(4) var far_pack: texture_2d<f32>;
// The terrain's height clipmap and its parameters (`sf_terrain_bevy` `shaders/common.wesl`; a test
// checks the slots below against it). `P_VALID` 0: no terrain.
@group(0) @binding(5) var terrain_heights: texture_2d_array<f32>;
@group(0) @binding(6) var<storage, read> terrain_params: array<vec4<u32>>;
// x: visibility 0..1; y: view depth (m); z, w: the same of the refractive layer (the first where none).
@group(0) @binding(7) var result: texture_storage_2d<rgba32float, write>;
// `blur` reads what `march` wrote here.
@group(0) @binding(8) var marched: texture_2d<f32>;
// The near columns' lowest undersides over the map centre (m), in `near_pack`'s texels; the bottom plane
// where a column has none.
@group(0) @binding(9) var near_undersides: texture_2d<f32>;

const P_CAMERA: u32 = 0u;
const P_ORIGIN: u32 = 1u;
const P_VALID: u32 = 3u;
const P_HEIGHT: u32 = 19u; // tunables: const (layout: the terrain's parameter slots)
const HEIGHT_LEVELS: u32 = 10u; // tunables: const (layout: the terrain's clipmap levels)
const SIZE: i32 = 512; // tunables: const (layout: the terrain's clipmap size)

const HALF_PI: f32 = 1.5707963;
const TAU: f32 = 6.2831853;
/// No height: below everything.
const NONE: f32 = -1.0e6;
/// The elevations (horizon to straight up) a bit mask holds: one sector per bit.
const SECTORS: f32 = 32.0; // tunables: const (layout: the bits of a u32)
/// The slope of what lies straight above.
const STEEPEST: f32 = 1.0e6; // tunables: const (sentinel: straight up)
/// The view depth stored for the sky.
const SKY_Z: f32 = 1.0e6;

/// The terrain's render-space height at `xz`, from the finest resident clipmap level whose spacing
/// is at least about `footprint_m`.
fn terrain_height(xz: vec2<f32>, footprint_m: f32) -> f32 {
    let resident = terrain_params[P_VALID].x;
    if resident == 0u {
        return NONE;
    }
    let origin = bitcast<vec4<i32>>(terrain_params[P_ORIGIN]);
    let fraction = bitcast<vec4<f32>>(terrain_params[P_ORIGIN]).xy;
    // Level l has samples 0.5 m x 2^l apart.
    let first = u32(clamp(log2(max(footprint_m, 0.5) * 2.0), 0.0, 9.0));
    for (var l = first; l < HEIGHT_LEVELS; l += 1u) {
        if ((resident >> l) & 1u) == 0u {
            continue;
        }
        let mask = (1 << l) - 1;
        let low = vec2<f32>(f32(origin.z & mask), f32(origin.w & mask));
        let c = (low + fraction + 2.0 * xz) / f32(1u << l);
        let i0 = vec2<i32>(floor(c));
        let window = bitcast<vec4<i32>>(terrain_params[P_HEIGHT + l]);
        let rel = i0 - window.zw;
        if any(rel < vec2<i32>(0)) || any(rel >= vec2<i32>(SIZE - 1)) {
            continue;
        }
        let f = c - floor(c);
        let t = window.xy + i0;
        let wrap = vec2<i32>(SIZE - 1);
        let h00 = textureLoad(terrain_heights, t & wrap, i32(l), 0).r;
        let h10 = textureLoad(terrain_heights, (t + vec2(1, 0)) & wrap, i32(l), 0).r;
        let h01 = textureLoad(terrain_heights, (t + vec2(0, 1)) & wrap, i32(l), 0).r;
        let h11 = textureLoad(terrain_heights, (t + vec2(1, 1)) & wrap, i32(l), 0).r;
        let h = mix(mix(h00, h10, f.x), mix(h01, h11, f.x), f.y);
        return h - bitcast<f32>(terrain_params[P_CAMERA].w);
    }
    return NONE;
}

/// The antiderivative of `max(0, n.w)`'s integrand over elevation `e` in one azimuth, where the
/// normal has `a` along the azimuth and `b` up: (a cos e + b sin e) cos e.
fn cosine_part(a: f32, b: f32, e: f32) -> f32 {
    let s = sin(e);
    return a * (0.5 * e + 0.25 * sin(2.0 * e)) + 0.5 * b * s * s;
}

/// The normal-weighted sky between elevations `from_e` and `to_e` (0 the horizon, pi/2 straight up) in one
/// azimuth. Surfaces that face down see no sky with their cosine: they take the bare solid angle as
/// they turn over.
fn sky_between(a: f32, b: f32, from_e: f32, to_e: f32) -> f32 {
    if to_e <= from_e {
        return 0.0;
    }
    var lo = 0.0;
    var hi = HALF_PI;
    if a < 0.0 {
        lo = select(HALF_PI, atan2(-a, b), b > 0.0);
    }
    if b < 0.0 {
        hi = select(0.0, atan2(a, -b), a > 0.0);
    }
    lo = max(lo, from_e);
    hi = min(hi, to_e);
    var sum = 0.0;
    if hi > lo {
        sum = cosine_part(a, b, hi) - cosine_part(a, b, lo);
    }
    return sum + max(-b, 0.0) * (sin(to_e) - sin(from_e));
}

/// The sectors whose middle lies between two slopes.
fn sectors(low: f32, high: f32) -> u32 {
    let from_s = u32(round(atan(low) / HALF_PI * SECTORS));
    let to_s = u32(round(atan(high) / HALF_PI * SECTORS));
    return insertBits(0u, 0xffffffffu, from_s, max(to_s, from_s) - from_s);
}

/// The normal-weighted sky in one azimuth above the slope `horizon`, without the `floating` sectors.
fn sky_over(a: f32, b: f32, horizon: f32, floating: u32) -> f32 {
    let from_e = atan(horizon);
    var sum = sky_between(a, b, from_e, HALF_PI);
    var left = floating;
    // One turn per run of set sectors.
    while left != 0u {
        let first = firstTrailingBit(left);
        let below_end = left | insertBits(0u, 0xffffffffu, 0u, first);
        let end = select(firstTrailingBit(~below_end), 32u, below_end == 0xffffffffu);
        sum -= sky_between(a, b, max(from_e, f32(first) / SECTORS * HALF_PI), f32(end) / SECTORS * HALF_PI);
        left = insertBits(left, 0u, 0u, end);
    }
    return max(sum, 0.0);
}

/// A near column over the receiver (m): x its underside, y its top, z its leaves' top, the tops lowered by
/// `lift`. `clip` lies inside the near map.
fn near_column(clip: vec2<f32>, receiver: f32, lift: f32) -> vec3<f32> {
    let uv = clip * vec2(0.5, -0.5) + 0.5;
    let texel = vec2<i32>(uv * vec2<f32>(textureDimensions(near_pack)));
    let tops = textureLoad(near_pack, texel, 0).xy - receiver - lift;
    return vec3(textureLoad(near_undersides, texel, 0).x - receiver, tops);
}

fn depth_at(p: vec2<i32>) -> f32 {
    let top = vec2<i32>(view.main_pass_viewport.xy);
    let last = vec2<i32>(view.main_pass_viewport.zw) - 1;
    return textureLoad(depth_texture, top + clamp(p, vec2<i32>(0), last), 0);
}

fn world_at(p: vec2<i32>, depth: f32) -> vec3<f32> {
    let uv = (vec2<f32>(p) + 0.5) / view.main_pass_viewport.zw;
    let w = view.world_from_clip * vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), depth, 1.0);
    return w.xyz / w.w;
}

/// The offset to the neighbour on the same surface along `axis`: the one nearer in depth.
fn surface_step(p: vec2<i32>, here: vec3<f32>, depth: f32, axis: vec2<i32>) -> vec3<f32> {
    let d1 = depth_at(p + axis);
    let d0 = depth_at(p - axis);
    if abs(d1 - depth) <= abs(d0 - depth) {
        return world_at(p + axis, d1) - here;
    }
    return here - world_at(p - axis, d0);
}

fn view_depth(depth: f32) -> f32 {
    return view.clip_from_view[3][2] / depth;
}

/// The distance along `dir` (unit) from the eye to the nearest refractive plane it crosses within the
/// plane's rectangle, before `limit` (m); 0 when it crosses none.
fn plane_crossing(dir: vec3<f32>, limit: f32) -> f32 {
    let eye = view.world_position;
    var best = 0.0;
    for (var i = 0u; i < min(u32(sky.plane_count.x), 8u); i += 1u) {
        let bounds = sky.planes[2u * i];
        let level = sky.planes[2u * i + 1u].x;
        if abs(dir.y) < 1.0e-6 {
            continue;
        }
        let t = (level - eye.y) / dir.y;
        let at = eye.xz + dir.xz * t;
        if t > 0.0 && t < limit && (best == 0.0 || t < best) && all(at >= bounds.xy) && all(at <= bounds.zw) {
            best = t;
        }
    }
    return best;
}

@compute @workgroup_size(8, 8, 1)
fn march(@builtin(global_invocation_id) id: vec3<u32>) {
    let cell = vec2<i32>(id.xy);
    let divisor = i32(sky.look.y);
    let pixel = cell * divisor + divisor / 2;
    let depth = depth_at(pixel);
    var first = vec2(1.0, SKY_Z);
    var limit = SKY_Z;
    if depth > 0.0 {
        let here = world_at(pixel, depth);
        var n = cross(surface_step(pixel, here, depth, vec2(0, 1)), surface_step(pixel, here, depth, vec2(1, 0)));
        let len = length(n);
        n = select(vec3(0.0, 1.0, 0.0), n / len, len > 0.0);
        if dot(n, view.world_position - here) < 0.0 {
            n = -n;
        }
        first = vec2(visibility(here, n, view_depth(depth), cell), view_depth(depth));
        limit = distance(here, view.world_position);
    }
    // The refractive layer: the ray's first crossing of a water plane in front of that point, facing the
    // eye's side (reverse Z: depth 1 is the near plane).
    var second = first;
    let dir = normalize(world_at(pixel, 1.0) - view.world_position);
    let t = plane_crossing(dir, limit);
    if t > 0.0 {
        let p = view.world_position + dir * t;
        let up = select(-1.0, 1.0, view.world_position.y >= p.y);
        let z = t * dot(dir, -view.world_from_view[2].xyz);
        second = vec2(visibility(p, vec3(0.0, up, 0.0), z, cell), z);
    }
    textureStore(result, cell, vec4(first, second));
}

/// The share of the sky `here` sees (normal `n` toward the eye, view depth `z` m), marched in the
/// directions of `cell`'s place in the 4x4 pattern.
fn visibility(here: vec3<f32>, n: vec3<f32>, z: f32, cell: vec2<i32>) -> f32 {
    let near_c = sky.near_clip * vec4(here, 1.0);
    let near_on = sky.near.x > 0.0 && max(abs(near_c.x), abs(near_c.y)) < sky.look.z;
    let texel = select(sky.far.w, sky.near.w, near_on);
    // Far pixels see coarse LODs, off the maps' heights by a little more.
    let lift = sky.tolerance.x * texel + 0.001 * z;
    let q = here + n * lift;
    let near_q = sky.near_clip * vec4(q, 1.0);
    let far_q = sky.far_clip * vec4(q, 1.0);
    // The receiver's height over each map's centre, as the packs hold the casters'.
    let near_h = near_q.z * sky.near.y - sky.near.z;
    let far_h = far_q.z * sky.far.y - sky.far.z;
    let far_size = vec2<f32>(textureDimensions(far_pack));

    // What hangs over the receiver itself: a roof blocks straight up.
    var overhead = false;
    var overhead_m = 0.0;
    if sky.near.x > 0.0 && max(abs(near_q.x), abs(near_q.y)) < sky.look.z {
        overhead_m = near_column(near_q.xy, near_h, lift).x;
        overhead = overhead_m > 0.0;
    }

    let directions = u32(sky.march.x);
    let steps = u32(sky.march.y);
    let ratio = pow(sky.march.w / sky.march.z, 1.0 / f32(steps));
    let turn = (f32((((cell.x + cell.y) & 3) << 2u) + (cell.x & 3)) + 0.5) / 16.0;
    let shift = (f32((cell.y - cell.x) & 3) + 0.5) / 4.0;
    var seen = 0.0;
    var whole = 0.0;
    for (var d = 0u; d < directions; d += 1u) {
        let azimuth = TAU * (f32(d) + turn) / f32(directions);
        let dir = vec2(cos(azimuth), sin(azimuth));
        let near_step = sky.near_clip[0].xy * dir.x + sky.near_clip[2].xy * dir.y;
        let far_step = sky.far_clip[0].xy * dir.x + sky.far_clip[2].xy * dir.y;
        // Slopes (rise over run) of the horizon: solid casters and terrain, then leaves on top.
        var solid = 0.0;
        var leaves = 0.0;
        // The sectors blocked by columns that start above the receiver, and the last step's, if it was
        // one: the slopes of its underside and top, and its underside (m).
        var floating = 0u;
        var slab_on = overhead;
        var slab = vec2(STEEPEST);
        var slab_m = overhead_m;
        var t = sky.march.z * pow(ratio, shift);
        var before = 0.0;
        for (var i = 0u; i < steps; i += 1u) {
            let nc = near_q.xy + near_step * t;
            let fc = far_q.xy + far_step * t;
            // Under a roof the steps are too long for a wall: look between them.
            if slab_on {
                let looks = min(ceil((t - before) / sky.tolerance.z), sky.tolerance.w + 1.0);
                for (var k = 1.0; k < looks; k += 1.0) {
                    let at = before + (t - before) * k / looks;
                    let clip = near_q.xy + near_step * at;
                    if max(abs(clip.x), abs(clip.y)) >= sky.look.z {
                        break;
                    }
                    let column = near_column(clip, near_h, lift);
                    if column.x <= 0.0 && column.y + lift >= slab_m {
                        solid = max(solid, max(slab.x, column.y / at));
                        slab_on = false;
                        break;
                    }
                }
            }
            // x: solid casters' height over the receiver, y: leaves'.
            var over = vec2(NONE);
            // The underside of the solid ones.
            var under = NONE;
            if sky.near.x > 0.0 && max(abs(nc.x), abs(nc.y)) < sky.look.z {
                let column = near_column(nc, near_h, lift);
                under = column.x;
                over = column.yz;
            } else if sky.far.x > 0.0 && max(abs(fc.x), abs(fc.y)) < 1.0 {
                let uv = fc * vec2(0.5, -0.5) + 0.5;
                over = textureLoad(far_pack, vec2<i32>(uv * far_size), 0).xy - far_h - sky.tolerance.x * sky.far.w;
            }
            var ground = NONE;
            if t >= sky.look.w {
                ground = terrain_height(q.xz + dir * t, 0.125 * t) - q.y;
            }
            if under > 0.0 {
                // It blocks between its underside and its top. With the step before it is one roof: what
                // lies between the two steps is blocked too. A sheet's top can lie under its underside by
                // the lift.
                let now = vec2(under, max(over.x, under)) / t;
                var part = now;
                if slab_on {
                    part = vec2(min(now.x, slab.x), max(now.y, slab.y));
                }
                floating |= sectors(part.x, part.y);
                slab_on = true;
                slab = now;
                slab_m = under;
                solid = max(solid, ground / t);
            } else {
                // A wall that reaches the roof of the step before closes the gap under it.
                if slab_on && over.x + lift >= slab_m {
                    solid = max(solid, slab.x);
                }
                slab_on = false;
                solid = max(solid, max(over.x, ground) / t);
            }
            leaves = max(leaves, over.y / t);
            before = t;
            t *= ratio;
        }
        let a = dot(n.xz, dir);
        let open = sky_over(a, n.y, solid, floating);
        let under_leaves = sky_over(a, n.y, max(solid, leaves), floating);
        seen += mix(under_leaves, open, sky.look.x);
        whole += sky_between(a, n.y, 0.0, HALF_PI);
    }
    return select(1.0, clamp(seen / whole, 0.0, 1.0), whole > 1.0e-4);
}

/// Layer `l` (0 the prepass's points, 1 the refractive one) of the march at `at`: visibility, view depth.
fn marched_at(at: vec2<i32>, l: u32) -> vec2<f32> {
    let s = textureLoad(marched, at, 0);
    return select(s.xy, s.zw, l == 1u);
}

/// The 4x4 box over the pattern of layer `l`, each neighbour weighted by how close it lies to the plane
/// through this pixel (view depth and its slope).
fn blurred(cell: vec2<i32>, last: vec2<i32>, l: u32) -> vec2<f32> {
    let c = marched_at(cell, l);
    if c.y >= SKY_Z {
        return c;
    }
    let x1 = marched_at(min(cell + vec2(1, 0), last), l).y - c.y;
    let x0 = c.y - marched_at(max(cell - vec2(1, 0), vec2(0)), l).y;
    let y1 = marched_at(min(cell + vec2(0, 1), last), l).y - c.y;
    let y0 = c.y - marched_at(max(cell - vec2(0, 1), vec2(0)), l).y;
    let slope = vec2(select(x0, x1, abs(x1) < abs(x0)), select(y0, y1, abs(y1) < abs(y0)));
    var sum = 0.0;
    var weight = 0.0;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let at = clamp(cell + vec2(x, y), vec2(0), last);
            let s = marched_at(at, l);
            let plane = c.y + dot(slope, vec2<f32>(at - cell));
            let w = exp(-abs(s.y - plane) / (sky.tolerance.y * c.y));
            sum += s.x * w;
            weight += w;
        }
    }
    return vec2(sum / max(weight, 1.0e-4), c.y);
}

@compute @workgroup_size(8, 8, 1)
fn blur(@builtin(global_invocation_id) id: vec3<u32>) {
    let cell = vec2<i32>(id.xy);
    let divisor = sky.look.y;
    let last = vec2<i32>(ceil(view.main_pass_viewport.zw / divisor)) - 1;
    textureStore(result, cell, vec4(blurred(cell, last, 0u), blurred(cell, last, 1u)));
}
