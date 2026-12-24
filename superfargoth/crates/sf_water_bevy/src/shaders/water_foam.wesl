// The foam of every water (water-river-flow.md RF-4, FO-1): an amount cuts a foam texture. Thin foam is holes, then threads, then
// gone, never a fade; old foam is the same texture blurred. Twins of the cut: `sf_water::foam_pattern`.
// After Crest (MIT) through bevy-aqua 98d755f `bevy-aqua-foam/src/shade.wgsl:137-232` (MIT OR Apache-2.0: cut, bubble layer) and
// ocean-renderer-godot-csharp bea668b `foam_composite.gdshaderinc:23-125` (MIT: hex tiling after Mikkelsen 2022, age as blur).
import package::shaders::water_common::WaterParams;

struct Foam {
    // Share of the pixel the foam covers.
    cover: f32,
    // The foam's height gradient, render-space XZ.
    slope: vec2<f32>,
    // Air under the surface, 0-1.
    bubbles: f32,
}

fn foam_pcg(x: u32) -> u32 {
    let state = x * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

// One turned and shifted copy round lattice corner `v`: (pattern, its slope per tile). The corner is wrapped at the noise
// period (`foam.z` corners across, `foam.w` row pairs down), so the pattern has no edge where the floating origin wraps.
fn foam_copy(p: WaterParams, tex: texture_2d<f32>, s: sampler, uv: vec2<f32>, v: vec2<i32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let across = i32(p.foam_look.z);
    let pairs = i32(p.foam_look.w);
    let q = i32(floor(f32(v.y) / f32(2 * pairs)));
    let y = v.y - 2 * pairs * q;
    let x = (v.x + pairs * q) % across;
    let h = foam_pcg(u32(select(x, x + across, x < 0)) + foam_pcg(u32(y)));
    let start = vec2(f32(h & 0xffffu), f32(h >> 16u)) / 65536.0;
    let turn = 6.2831853 * f32(foam_pcg(h) >> 8u) / 16777216.0;
    let c = cos(turn);
    let n = sin(turn);
    let rot = mat2x2(vec2(c, n), vec2(-n, c));
    let tiles = p.foam_look.y;
    let centre = vec2((f32(v.x) + 0.5 * f32(v.y)) / f32(across), f32(v.y) / f32(2 * pairs)) * tiles;
    let t = textureSampleGrad(tex, s, rot * (uv - centre) + start, rot * dx, rot * dy).xyz;
    // (`sf_water::foam_pattern::FOAM_SLOPE_RANGE`.)
    return vec3(t.x, transpose(rot) * ((t.yz - 127.5 / 255.0) * 128.0));
}

// The texture at `at` (noise periods, 0-1) without a visible repeat.
fn foam_tiles(p: WaterParams, tex: texture_2d<f32>, s: sampler, at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let st = at * vec2(p.foam_look.z, 2.0 * p.foam_look.w);
    let skewed = vec2(st.x - 0.5 * st.y, st.y);
    let base = vec2<i32>(floor(skewed));
    let f = fract(skewed);
    let z = 1.0 - f.x - f.y;
    let far = step(z, 0.0);
    let k = 2.0 * far - 1.0;
    let i = i32(far);
    var w = max(vec3(-z * k, far - f.y * k, far - f.x * k), vec3(0.0));
    w = pow(w, vec3(p.foam_look4.w));
    w /= max(w.x + w.y + w.z, 1e-5);
    let uv = at * p.foam_look.y;
    return w.x * foam_copy(p, tex, s, uv, base + vec2(i, i), dx, dy) + w.y * foam_copy(p, tex, s, uv, base + vec2(i, 1 - i), dx, dy) + w.z * foam_copy(p, tex, s, uv, base + vec2(1 - i, i), dx, dy);
}

// Twin `sf_water::foam_pattern::cut`.
fn foam_cut(pattern: f32, amount: f32, soft: f32) -> f32 {
    let t = 1.0 + soft - (1.0 + 2.0 * soft) * saturate(amount);
    return smoothstep(t - soft, t + soft, pattern);
}

// How thick the foam stands where it covers: 0 at the edge of its holes, 1 at the picture's brightest ridges. Twin
// `sf_water::foam_pattern::thickness`.
fn foam_thick(pattern: f32, amount: f32) -> f32 {
    return saturate((pattern - 1.0 + amount) / max(amount, 1e-3));
}

// `amount` of foam (share of the surface), `fresh` 1 = just made, at render-space `xz` (pixel derivatives `dx`, `dy`, m) seen
// along `to_eye`. Moving water carries two copies (`offsets` m, `weights` summing to 1): twin `foam_pattern::share`.
fn foam_look(p: WaterParams, tex: texture_2d<f32>, s: sampler, xz: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, offsets: array<vec2<f32>, 2>, weights: vec2<f32>, taps: u32, amount: f32, fresh: f32, to_eye: vec3<f32>) -> Foam {
    var carried = offsets;
    let per_m = p.foam_look.y / 1024.0;
    let age = 1.0 - saturate(fresh);
    let soft = mix(p.foam_look2.x, p.foam_look2.y, age);
    let blur = exp2(p.foam_look2.z * age);
    // Tiles one pixel spans: past a share of a tile the pattern averages away and the covered share itself shows.
    let spans = max(length(dx), length(dy)) * per_m;
    let detail = 1.0 - smoothstep(0.06, 0.25, spans);
    // The picture's own greys stay in the foam: thin film lets the water through, ridges are white (0 = one flat white).
    let grain = p.foam_look5.x;
    var open = 1.0;
    var slope = vec2(0.0);
    for (var k = 0u; k < taps; k++) {
        let a = 1.0 - pow(1.0 - min(saturate(amount), 0.9999), weights[k]);
        let t = foam_tiles(p, tex, s, fract((p.shore3.zw + xz + carried[k]) / 1024.0), dx * per_m * blur, dy * per_m * blur);
        // (Far away: what that comes to on average, half the thickness.)
        let c = mix(a * (1.0 - 0.5 * grain), foam_cut(t.x, a, soft) * mix(1.0, foam_thick(t.x, a), grain), detail);
        open *= 1.0 - c;
        slope += weights[k] * c * t.yz;
    }
    // The air under the surface: the pattern far blurred, seen deeper by its depth, wider than the foam above it.
    let deep = xz + carried[0] - to_eye.xz / max(abs(to_eye.y), 0.2) * p.foam_look4.y;
    let air = textureSampleGrad(tex, s, fract((p.shore3.zw + deep) / 1024.0) * p.foam_look.y, dx * per_m * 16.0 + vec2(0.06, 0.0), dy * per_m * 16.0 + vec2(0.0, 0.06)).x;
    return Foam(1.0 - open, slope * p.foam_look2.w * per_m * detail, saturate(2.0 * air * amount) * p.foam_look4.x);
}

// How far one tier of the carried foam stands for the amount here (`water_material.wesl` `carried_at`): 0 at the tier's border and
// past it, 1 a border's width inside (`edge` = the least distance to a side in the tier's own uv, `off` = the water's level against
// the stored one, m, `grain` = what the map's coarser texels leave of it, `depth` = the stored depth: no water below -50).
fn tier_weight(edge: f32, off: f32, grain: f32, depth: f32) -> f32 {
    return smoothstep(0.0, 0.06, edge) * (1.0 - smoothstep(0.5 + 0.5 * grain, 1.0 + grain, off)) * step(-50.0, depth);
}

// What `acc` (foam all, fresh, share) becomes once a tier holding `foam` stands for `w` of the amount: the far tier first, the near
// one over it, so the amount stays what both say where they agree.
fn carry_mix(acc: vec3<f32>, foam: vec2<f32>, w: f32) -> vec3<f32> {
    return mix(acc, vec3(foam, 1.0), w);
}

// The foam the cut look draws under the style `swash`: all of `amount` past the shore window, none inside it (`window`, 0..1, is the
// share Swash's look has there), so whitecaps and surf beyond the square stay white and the two looks cross over at its border.
fn foam_past_window(amount: f32, window: f32) -> f32 {
    return amount * (1.0 - saturate(window));
}


// ---- RayEngine's foam (FO-3, `water.foam.style` rayengine; owner 2026-12-18). Ported from RayEngine (Apache-2.0) fee796c
// `shaders/surface/Waves.hlsli:68-154`, `shaders/water/Foam.h:93-121`, `shaders/surface/Ocean.hlsli:510-522`; twins in
// `sf_water::rayengine_foam` (see there for what we changed: lattices wrap at the 1024 m noise period, integer hash for the lace).

// The most foam a place holds, 1 = covered (`sf_water::rayengine_foam::FOAM_MOST`).
const RE_FOAM_MOST: f32 = 4.0;
// Aerated water's extinction per metre (`WHITEWATER_EXTINCTION`).
const RE_WHITEWATER_EXTINCTION: f32 = 60.0;
// The small bubbles' size and the lace's against the big ones'.
const RE_SMALL: f32 = 0.37;
const RE_LACE: f32 = 3.0;

// Whole cells of `size` metres across the noise period. Twin `cells`.
fn re_cells(size: f32) -> f32 {
    return max(floor(1024.0 / max(size, 0.01) + 0.5), 1.0);
}

fn re_wrap(c: vec2<f32>, n: f32) -> vec2<i32> {
    let m = i32(n);
    return ((vec2<i32>(c) % m) + m) % m;
}

// A cell's point in it, 0-1 each way (RayEngine `FoamCellPoint`). Twin `cell_point`.
fn re_cell_point(c: vec2<i32>) -> vec2<f32> {
    var h = (bitcast<u32>(c.x) * 1597334677u) ^ (bitcast<u32>(c.y) * 3812015801u);
    h = (h ^ (h >> 16u)) * 2246822519u;
    h ^= h >> 13u;
    let g = h * 3266489917u;
    return vec2(f32(h & 0xFFFFu), f32((g >> 16u) & 0xFFFFu)) * (1.0 / 65535.0);
}

// Bubble walls at `q` (cells, `n` across the period): 1 along the walls, 0 at the cells' points. Twin `bubble_walls`.
fn re_bubble_walls(q: vec2<f32>, n: f32) -> f32 {
    let cell = floor(q);
    let f = q - cell;
    var nearest = 8.0;
    var second = 8.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let g = vec2(f32(x), f32(y));
            let o = re_cell_point(re_wrap(cell + g, n));
            let r = g + o - f;
            let d = dot(r, r);
            if d < nearest {
                second = nearest;
                nearest = d;
            } else if d < second {
                second = d;
            }
        }
    }
    return 1.0 - saturate((sqrt(second) - sqrt(nearest)) * 2.5);
}

// Smooth blotches 0-1 at `q` (lattice units, `n` across the period): two octaves of value noise. Twin `pattern`.
fn re_pattern(q0: vec2<f32>, n0: f32) -> f32 {
    var value = 0.0;
    var weight = 0.5;
    var q = q0;
    var n = n0;
    for (var octave = 0; octave < 2; octave++) {
        let i = floor(q);
        let f = q - i;
        let u = f * f * (3.0 - 2.0 * f);
        let a = re_cell_point(re_wrap(i, n)).x;
        let b = re_cell_point(re_wrap(i + vec2(1.0, 0.0), n)).x;
        let c = re_cell_point(re_wrap(i + vec2(0.0, 1.0), n)).x;
        let e = re_cell_point(re_wrap(i + vec2(1.0, 1.0), n)).x;
        value += weight * mix(mix(a, b, u.x), mix(c, e, u.x), u.y);
        weight *= 0.5;
        q = q * 2.0 + vec2(17.3, 5.1);
        n *= 2.0;
    }
    return saturate(value / 0.75);
}

// Lace 0-1 at `p` (metres in the period, `n` lattice cells across it): 0 along winding lines. Twin `lace`.
fn re_lace(p: vec2<f32>, n: f32) -> f32 {
    let v = re_pattern((p + vec2(31.7, -12.3)) * (n / 1024.0), n);
    return saturate(abs(v - 0.5) * 4.0);
}

// The foam's pattern 0-1 at `p` (metres in the period), bubbles about `size` metres across, `footprint` metres a pixel: high on
// the walls and lace lines, each part easing to its average where the pixel is larger (RayEngine `FoamDetail`). Twin `detail`.
fn re_foam_detail(p: vec2<f32>, size: f32, footprint: f32) -> f32 {
    let nb = re_cells(size);
    let ns = re_cells(RE_SMALL * size);
    let nl = re_cells(RE_LACE * size);
    let s = 1024.0 / nb;
    var big = re_bubble_walls(p * (nb / 1024.0), nb);
    var small = re_bubble_walls(p * (ns / 1024.0) + vec2(19.1, 7.3), ns);
    var lace = 1.0 - re_lace(p, nl);
    big = mix(big, 0.45, saturate(footprint / (0.15 * s) - 1.0));
    small = mix(small, 0.45, saturate(footprint / (0.05 * s) - 1.0));
    lace = mix(lace, 0.5, saturate(footprint / (0.4 * s) - 1.0));
    return saturate(0.5 * big + 0.3 * small + 0.35 * lace);
}

// The share of the surface `foam` (RayEngine's amount) covers where the pattern is `detail` (RayEngine `FoamCover`). Twin `cover`.
fn re_foam_cover(foam: f32, detail: f32) -> f32 {
    return saturate((foam * 1.2 + detail - 1.0) * 4.0);
}

// RayEngine's amount for our foam share (ours settles at b / (b + l), theirs at b / l). Twin `amount`.
fn re_foam_amount(share: f32) -> f32 {
    let s = clamp(share, 0.0, 0.999);
    return min(s / (1.0 - s), RE_FOAM_MOST);
}

// The whitewater's thickness, metres: none up to 1, `height` at the most (RayEngine `FoamThickness`). Twin `thickness`.
fn re_foam_thickness(foam: f32, height: f32) -> f32 {
    let over = saturate((foam - 1.0) / (RE_FOAM_MOST - 1.0));
    return height * over * over * (3.0 - 2.0 * over);
}

// The share a roll `thickness` metres thick covers (RayEngine `WhitewaterCover`). Twin `whitewater_cover`.
fn re_whitewater_cover(thickness: f32) -> f32 {
    return select(0.0, 1.0 - exp(-RE_WHITEWATER_EXTINCTION * thickness), thickness > 0.0);
}

// The roll's slope over XZ from its change across the pixel (`tx`, `ty`) and the place's (`dx`, `dy`): RayEngine's
// `OceanWhitewaterSlope` differences the roll around the point, ours is made per pixel. Twin `roll_slope`.
fn re_roll_slope(tx: f32, ty: f32, dx: vec2<f32>, dy: vec2<f32>) -> vec2<f32> {
    let det = dx.x * dy.y - dx.y * dy.x;
    if abs(det) < 1e-12 {
        return vec2(0.0);
    }
    return clamp(vec2(tx * dy.y - ty * dx.y, ty * dx.x - tx * dy.x) / det, vec2(-1.0), vec2(1.0));
}
