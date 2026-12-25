// The fine ring of shaped prints (foot-shapes.md): one dispatch over the 1024² ring of 1/64 m
// texels, reading last frame's ring and writing this frame's. Per texel: keep last frame's value if
// it held the same world texel, let the falling snow fill it, press the marks in order. The CPU
// twin is `sf_surface::print` (`print_texel_update`, `Mark::press`, `Picture::at`); constants come
// in the uniform or are checked against it by `prints_pass_compiles_and_matches_the_cpu_twin`.

struct Mark {
    /// xy: render X, Z of the centre; zw: unit facing.
    center_axis: vec4<f32>,
    /// xy: the shape's half extents; zw: the coarse print's zone (m).
    half_zone: vec4<f32>,
    /// x: relief (m); y: depth share; z: already filled (m).
    relief: vec4<f32>,
    /// x: picture; y: 1 left foot; z: 1 only into texels that entered the ring.
    flags: vec4<u32>,
}

struct PrintParams {
    /// xy: render X, Z of the new window's first texel's min corner; z: texel (m); w: depth (m).
    window: vec4<f32>,
    /// xy: the new window's first world texel; zw: the old one.
    mins: vec4<i32>,
    /// x: marks; y: 1 when the old window is valid; z: ring edge; w: picture edge (texels).
    counts: vec4<u32>,
    /// x: refill this pass (m); y: lip height (share of depth); z: lip width; w: wall.
    shape: vec4<f32>,
    marks: array<Mark, 64>,
}

// tunables: const (a format: hides the coarse ring's bilinear bleed; twin print.rs)
const ZONE_FADE: f32 = 0.15;
// tunables: const (a format: the last quarter of A is the blend; twin print.rs)
const ZONE_GAIN: f32 = 4.0;

@group(0) @binding(0) var<uniform> p: PrintParams;
@group(0) @binding(1) var prev: texture_2d<f32>;
@group(0) @binding(2) var next: texture_storage_2d<rgba16float, write>;
/// Per shape: R the outline's distance (half widths, -1..1 as 0..1), G the pressed pattern.
@group(0) @binding(3) var pictures: texture_2d_array<f32>;

fn wrap(a: vec2<i32>, n: i32) -> vec2<i32> {
    return ((a % n) + n) % n;
}

/// `sf_surface::print::Picture::at`: x the outline's distance (half widths), y the pattern.
fn picture_at(layer: u32, uv: vec2<f32>) -> vec2<f32> {
    let n = i32(p.counts.w);
    let t = uv * f32(n) - 0.5;
    let i = vec2<i32>(floor(t));
    let f = t - floor(t);
    let lo = clamp(i, vec2(0), vec2(n - 1));
    let hi = clamp(i + 1, vec2(0), vec2(n - 1));
    let a = mix(textureLoad(pictures, lo, layer, 0).xy, textureLoad(pictures, vec2(hi.x, lo.y), layer, 0).xy, f.x);
    let b = mix(textureLoad(pictures, vec2(lo.x, hi.y), layer, 0).xy, textureLoad(pictures, hi, layer, 0).xy, f.x);
    let v = mix(a, b, f.y);
    return vec2(v.x * 2.0 - 1.0, v.y);
}

/// `sf_surface::print::print_profile`: (depression share, lip share).
fn profile(d: f32) -> vec2<f32> {
    let x = (d - p.shape.w) / p.shape.z;
    let lip = select(0.0, 4.0 * x * (1.0 - x), x > 0.0 && x < 1.0);
    return vec2(1.0 - smoothstep(0.0, p.shape.w, d), lip);
}

/// `sf_surface::print::Mark::press`.
fn press(v: vec4<f32>, m: Mark, q: vec2<f32>) -> vec4<f32> {
    let d = q - m.center_axis.xy;
    let depth = p.window.w;
    let h = depth * m.relief.y;
    let half = m.half_zone.xy;
    let reach = half + half.y;
    let far = max(length(reach), max(m.half_zone.z, m.half_zone.w) * (1.0 + ZONE_FADE));
    let filled = m.relief.z;
    if h <= 0.0 || filled >= h || dot(d, d) > far * far {
        return v;
    }
    let axis = m.center_axis.zw;
    let foot = vec2(dot(d, axis), dot(d, vec2(-axis.y, axis.x)) * select(1.0, -1.0, m.flags.y != 0u));
    var zone = 1.0 - smoothstep(1.0, 1.0 + ZONE_FADE, length(foot / m.half_zone.zw));
    var pr = vec2(0.0);
    var pattern = 0.0;
    if all(abs(foot) < reach) {
        let s = picture_at(m.flags.x, foot / (2.0 * reach) + 0.5);
        pr = profile(s.x);
        pattern = s.y;
    }
    zone = max(zone, pr.x);
    let lip_h = p.shape.y;
    let r = min(v.x, min(-h * pr.x + filled, 0.0));
    let g = max(v.y, max(lip_h * h * pr.y - filled * lip_h, 0.0));
    let relief = min(m.relief.x, depth);
    let base = mix(relief, v.z, clamp(v.w * ZONE_GAIN, 0.0, 1.0));
    let left = mix(base, relief * (1.0 - pattern), pr.x);
    return vec4(r, g, mix(v.z, left, zone), max(v.w, zone * (1.0 - filled / h)));
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = i32(p.counts.z);
    let a = vec2<i32>(id.xy);
    if a.x >= n || a.y >= n {
        return;
    }
    let rel = wrap(a - p.mins.xy, n);
    let entered = p.counts.y == 0u || any(p.mins.zw + wrap(a - p.mins.zw, n) != p.mins.xy + rel);
    let depth = p.window.w;
    let lip_h = p.shape.y;
    var v = vec4(0.0);
    if !entered {
        let last = textureLoad(prev, a, 0);
        let fade = select(1.0, p.shape.x / depth, depth > 0.0);
        v = vec4(min(last.x + p.shape.x, 0.0), max(last.y - p.shape.x * lip_h, 0.0), last.z, max(last.w - fade, 0.0));
    }
    let q = p.window.xy + (vec2<f32>(rel) + 0.5) * p.window.z;
    for (var i = 0u; i < p.counts.x; i++) {
        if p.marks[i].flags.z == 0u || entered {
            v = press(v, p.marks[i], q);
        }
    }
    let left = select(0.0, clamp(1.0 + v.x / depth, 0.0, 1.0), depth > 0.0);
    v.y = min(v.y, lip_h * depth * left);
    textureStore(next, a, select(vec4(0.0), v, v.w > 0.0));
}
