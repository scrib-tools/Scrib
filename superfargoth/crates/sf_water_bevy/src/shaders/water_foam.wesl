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

