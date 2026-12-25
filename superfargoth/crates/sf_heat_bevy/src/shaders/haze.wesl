// Heat haze (docs/specs/heat-haze.md): hot air bends the look, so the picture is read a little beside the pixel.
//
// The plume and the noise are ported from bevy_elements (https://github.com/bevy-coven/bevy_elements, commit 2502eac,
// src/heat_haze/haze.wesl, src/noise.wesl; MIT OR Apache-2.0): hot air is a thin lens that pushes the picture outward, by a
// Gaussian's slope across the plume; nothing over the flame, thinner to the top, stirred by noise that rises. Changed: worked out
// along the look in metres from the eye, not on screen; the top ends softly; the noise also changes up the plume and is as coarse as
// the CPU says; what stands in the plume cuts it per pixel; what stands in front is not smeared. The layer is our own.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

// `sf_heat::Drawn`.
struct Source {
    // A plume: where its haze begins, its radius. A layer: the middle of its surface, its depth.
    place: vec4<f32>,
    // A plume: height, strength, cells of noise per metre. A layer: path_m, the most it bends, cells per radian. Then the noise's place.
    shape: vec4<f32>,
    // From the world's axes to the layer's.
    turn: vec4<f32>,
    // Half a layer's sides, 1 for a layer.
    spread: vec4<f32>,
    // Its part of the picture: left, bottom, right, top.
    bounds: vec4<f32>,
}

// `pass.rs` `HeatPicture`.
struct Haze {
    ahead: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    to_x: vec4<f32>,
    to_y: vec4<f32>,
    forward: vec4<f32>,
    // Pixels of the depth picture that are drawn, how many sources, how far the noise has risen.
    frame: vec4<f32>,
    bounds: vec4<f32>,
    // Radii at which a plume ends, depths at which a layer ends, the farthest a pixel is moved.
    limits: vec4<f32>,
    sources: array<Source, 16>,
}

@group(0) @binding(0) var<uniform> haze: Haze;
@group(0) @binding(1) var depth_picture: texture_depth_2d;
@group(0) @binding(2) var linear_sampler: sampler;
@group(0) @binding(3) var picture: texture_2d<f32>;

// Metres to the sky.
const SKY: f32 = 1.0e6; // tunables: const (maths: farther than any look)
// The plume's profile, in its radii: where the slope of exp(-r^2) is steepest, and from where on it is faded to nothing.
const PEAK: f32 = 0.70710678; // tunables: const (maths: 1 / sqrt 2)
const PROFILE_FADE: f32 = 0.7; // tunables: const (format: ported profile, share of its end)
// Up the plume, as shares of its height: full from here, thinner to the top, gone at it.
const CLEAR: f32 = 0.25; // tunables: const (format: ported profile)
const TOP_KEEPS: f32 = 0.4; // tunables: const (format: ported profile)
const TOP_FADE: f32 = 0.6; // tunables: const (format: profile, so that the top has no edge)
// The noise: how much it swells the push, and how much it pushes along the plume.
const SWING: f32 = 0.35; // tunables: const (format: ported noise pattern, scaled by the record's strength)
const SLIDE: f32 = 0.25; // tunables: const (format: ported noise pattern, scaled by the record's strength)
const OTHER_NOISE: vec3<f32> = vec3<f32>(31.0, 7.0, 0.0); // tunables: const (format: another place in the noise)
const NOISE_PERIOD: i32 = 4096; // tunables: const (maths: the noise's period)
// Nearer than this share of the pixel's own distance is something else, in front.
const IN_FRONT: f32 = 0.98; // tunables: const (maths: above the depth's own steps)

// PCG3D hash (Jarzynski & Olano 2020, "Hash Functions for GPU Rendering").
fn pcg3d(v_in: vec3<u32>) -> vec3<u32> {
    var v = v_in * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

fn lattice_gradient(cell: vec3<i32>) -> vec3<f32> {
    let w = bitcast<vec3<u32>>(cell & vec3<i32>(NOISE_PERIOD - 1));
    let h = vec3<f32>(pcg3d(w) >> vec3<u32>(8u)) * (1.0 / 16777216.0);
    return normalize(h * 2.0 - 1.0 + vec3<f32>(1e-6));
}

// Gradient noise, roughly -1 to 1.
fn perlin3(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = p - floor(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let va = dot(lattice_gradient(i), f);
    let vb = dot(lattice_gradient(i + vec3<i32>(1, 0, 0)), f - vec3<f32>(1.0, 0.0, 0.0));
    let vc = dot(lattice_gradient(i + vec3<i32>(0, 1, 0)), f - vec3<f32>(0.0, 1.0, 0.0));
    let vd = dot(lattice_gradient(i + vec3<i32>(1, 1, 0)), f - vec3<f32>(1.0, 1.0, 0.0));
    let ve = dot(lattice_gradient(i + vec3<i32>(0, 0, 1)), f - vec3<f32>(0.0, 0.0, 1.0));
    let vf = dot(lattice_gradient(i + vec3<i32>(1, 0, 1)), f - vec3<f32>(1.0, 0.0, 1.0));
    let vg = dot(lattice_gradient(i + vec3<i32>(0, 1, 1)), f - vec3<f32>(0.0, 1.0, 1.0));
    let vh = dot(lattice_gradient(i + vec3<i32>(1, 1, 1)), f - vec3<f32>(1.0, 1.0, 1.0));
    let near = mix(mix(va, vb, u.x), mix(vc, vd, u.x), u.y);
    let far = mix(mix(ve, vf, u.x), mix(vg, vh, u.x), u.y);
    return mix(near, far, u.z) * 1.1547;
}

fn turned(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

// How far a plume moves what is seen along `look` (metres), and how far from the eye it does. `solid`: metres to the scene.
fn plume(s: Source, look: vec3<f32>, solid: f32) -> vec4<f32> {
    let tip = s.place.xyz;
    let radius = s.place.w;
    // The stretch of the look inside the hot column: around its nearest place to the axis, between foot and top.
    let flat = max(length(look.xz), 1e-4);
    let nearest = dot(tip.xz, look.xz) / (flat * flat);
    var near = nearest - radius / flat;
    var far = nearest + radius / flat;
    if abs(look.y) > 1e-5 {
        let foot = tip.y / look.y;
        let top = (tip.y + s.shape.x) / look.y;
        near = max(near, min(foot, top));
        far = min(far, max(foot, top));
    } else if tip.y > 0.0 || tip.y + s.shape.x < 0.0 {
        return vec4<f32>(0.0);
    }
    if far <= near || far <= 0.0 || solid <= near {
        return vec4<f32>(0.0);
    }
    let open = saturate((min(solid, far) - max(near, 0.0)) / (far - near));
    let at = 0.5 * (near + far);
    let from_axis = look.xz * at - tip.xz;
    let off = length(from_axis);
    let r = off / radius;
    let end = haze.limits.x;
    if r >= end {
        return vec4<f32>(0.0);
    }
    let x = r / PEAK;
    let across = x * exp(0.5 * (1.0 - x * x)) * (1.0 - smoothstep(end * PROFILE_FADE, end, r));
    let height = look.y * at - tip.y;
    let t = saturate(height / s.shape.x);
    let along = mix(1.0, TOP_KEEPS, t) * smoothstep(0.0, CLEAR, t) * (1.0 - smoothstep(TOP_FADE, 1.0, t));
    let cell = vec3<f32>(from_axis.x, height, from_axis.y) * s.shape.z + vec3<f32>(s.shape.w, -haze.frame.w, 0.0);
    let push = across * along * s.shape.y * open * radius * (1.0 + SWING * perlin3(cell));
    let out = vec3<f32>(from_axis.x, 0.0, from_axis.y) / max(off, 1e-4);
    // An eye in the plume is moved by it as from its edge.
    return vec4<f32>((out + cross(look, out) * SLIDE * perlin3(cell + OTHER_NOISE)) * push, max(at, radius));
}

// The same for a layer, one metre from the eye. The heat along the look is `sf_heat::layer`'s closed form.
fn layer(s: Source, look: vec3<f32>, solid: f32) -> vec4<f32> {
    let depth = s.place.w;
    let eye = turned(s.turn, -s.place.xyz);
    let way = turned(s.turn, look);
    let inverse = 1.0 / select(way, vec3<f32>(1e-9), abs(way) < vec3<f32>(1e-9));
    let one = (vec3<f32>(-s.spread.x, 0.0, -s.spread.y) - eye) * inverse;
    let other = (vec3<f32>(s.spread.x, haze.limits.y * depth, s.spread.y) - eye) * inverse;
    let first = min(one, other);
    let last = max(one, other);
    let near = max(max(first.x, first.y), max(first.z, 0.0));
    let far = min(min(last.x, last.y), min(last.z, solid));
    if far <= near {
        return vec4<f32>(0.0);
    }
    let a = max(eye.y + way.y * near, 0.0);
    let b = max(eye.y + way.y * far, 0.0);
    let x = abs(b - a) / depth;
    let mean = select((1.0 - exp(-x)) / max(x, 1e-6), 1.0 - x * (0.5 - x / 6.0), x < 0.01);
    let heat = (far - near) * exp(-min(a, b) / depth) * mean;
    let bend = s.shape.y * (1.0 - exp(-heat / s.shape.x));
    let cell = look * s.shape.z + vec3<f32>(s.shape.w, -haze.frame.w, 0.0);
    return vec4<f32>((normalize(haze.right.xyz) * perlin3(cell) + normalize(haze.up.xyz) * perlin3(cell + OTHER_NOISE)) * bend, 1.0);
}

// How far what is seen at `at` (-1 to 1) has moved, in the same measure. Exactly 0 where nothing is hot.
fn moved(at: vec2<f32>, look: vec3<f32>, solid: f32) -> vec2<f32> {
    var sum = vec2<f32>(0.0);
    let count = min(u32(haze.frame.z), 16u);
    for (var i = 0u; i < count; i += 1u) {
        let bounds = haze.sources[i].bounds;
        if any(at < bounds.xy) || any(at > bounds.zw) {
            continue;
        }
        let s = haze.sources[i];
        var by: vec4<f32>;
        if s.spread.z > 0.0 {
            by = layer(s, look, solid);
        } else {
            by = plume(s, look, solid);
        }
        if by.w > 0.0 {
            let deep = max(by.w * dot(haze.forward.xyz, look), 1e-3);
            sum += (vec2<f32>(dot(haze.to_x.xyz, by.xyz), dot(haze.to_y.xyz, by.xyz)) - at * dot(haze.forward.xyz, by.xyz)) / deep;
        }
    }
    return clamp(sum, vec2<f32>(-haze.limits.z), vec2<f32>(haze.limits.z));
}

fn to_uv(at: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(0.5 + 0.5 * at.x, 0.5 - 0.5 * at.y);
}

fn metres(depth: f32) -> f32 {
    let below = depth + haze.ahead.w;
    return select(SKY, min(haze.right.w / max(below, 1e-12), SKY), below > 0.0);
}

// The nearest thing the main pass drew at this pixel of the depth picture, as a depth.
fn depth_at(texel: vec2<i32>) -> f32 {
    return textureLoad(depth_picture, clamp(texel, vec2<i32>(0), vec2<i32>(haze.frame.xy) - 1), 0);
}

@fragment
fn heat_haze(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let here = vec2<i32>(in.position.xy);
    let uv = in.position.xy / vec2<f32>(textureDimensions(picture));
    let at = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    if any(at < haze.bounds.xy) || any(at > haze.bounds.zw) {
        return textureLoad(picture, here, 0);
    }
    let ray = haze.ahead.xyz + haze.right.xyz * at.x + haze.up.xyz * at.y;
    let long = length(ray);
    let look = ray / long;
    let solid = metres(depth_at(vec2<i32>(uv * haze.frame.xy))) * long;
    var by = moved(at, look, solid);
    if all(by == vec2<f32>(0.0)) {
        return textureLoad(picture, here, 0);
    }
    // What is there, in the four pixels a bilinear read may touch, the nearest of them. If it stands in front of what this pixel
    // shows, only the hot air before it may bend: none, if it stands before the hot air.
    let corner = vec2<i32>(floor(to_uv(at - by) * haze.frame.xy - 0.5));
    let nearest = max(
        max(depth_at(corner), depth_at(corner + vec2<i32>(1, 0))),
        max(depth_at(corner + vec2<i32>(0, 1)), depth_at(corner + vec2<i32>(1, 1))),
    );
    let there = metres(nearest) * long;
    if there < solid * IN_FRONT {
        by = moved(at, look, there);
        if all(by == vec2<f32>(0.0)) {
            return textureLoad(picture, here, 0);
        }
    }
    return textureSampleLevel(picture, linear_sampler, saturate(to_uv(at - by)), 0.0);
}
