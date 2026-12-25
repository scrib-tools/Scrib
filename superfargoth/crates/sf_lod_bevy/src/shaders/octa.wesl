// The octahedral view mapping of an impostor atlas and its sampling: pure
// functions, no import and no binding (textures are arguments), plain WGSL,
// for every material that draws such an atlas (`OctaShaderPlugin` alone loads
// it). Mirrors sf_lod::octa (encode, decode, frame_dir, frame_basis,
// blend_frames) exactly. `mode`: 0 upper hemisphere,
// 1 full sphere; `n`: frames per side.

fn rotate_y(v: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec3<f32>(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

fn sign2(v: vec2<f32>) -> vec2<f32> {
    return select(vec2<f32>(-1.0), vec2<f32>(1.0), v >= vec2<f32>(0.0));
}

fn octa_encode(mode: u32, dir: vec3<f32>) -> vec2<f32> {
    let d = normalize(dir);
    let p = d / (abs(d.x) + abs(d.y) + abs(d.z));
    var e: vec2<f32>;
    if mode == 0u {
        let q = vec3<f32>(p.x, max(p.y, 0.0), p.z);
        let r = q / max(abs(q.x) + q.y + abs(q.z), 1e-20);
        e = vec2<f32>(r.x + r.z, r.x - r.z);
    } else {
        let xz = vec2<f32>(p.x, p.z);
        e = select((vec2<f32>(1.0) - vec2<f32>(abs(xz.y), abs(xz.x))) * sign2(xz), xz, p.y >= 0.0);
    }
    return clamp(e * 0.5 + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn octa_decode(mode: u32, uv: vec2<f32>) -> vec3<f32> {
    let e = uv * 2.0 - 1.0;
    if mode == 0u {
        let x = (e.x + e.y) * 0.5;
        let z = (e.x - e.y) * 0.5;
        return normalize(vec3<f32>(x, 1.0 - abs(x) - abs(z), z));
    }
    let y = 1.0 - abs(e.x) - abs(e.y);
    let t = max(-y, 0.0);
    let xz = e - sign2(e) * t;
    return normalize(vec3<f32>(xz.x, y, xz.y));
}

fn frame_dir(mode: u32, n: u32, ij: vec2<u32>) -> vec3<f32> {
    let s = f32(max(n, 2u) - 1u);
    return octa_decode(mode, vec2<f32>(ij) / s);
}

// (right, up, toward viewer), right-handed, up as close to +Y as possible.
fn frame_basis(dir: vec3<f32>) -> mat3x3<f32> {
    let f = normalize(dir);
    let world_up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, -1.0), abs(f.y) > 0.999);
    let right = normalize(cross(world_up, f));
    let up = cross(f, right);
    return mat3x3<f32>(right, up, f);
}

// UV of a model-space offset `q` (already divided by the radius) in frame
// `ij`, projected along the view direction `dm` onto the frame's plane.
fn frame_uv(mode: u32, n: u32, ij: vec2<u32>, q: vec3<f32>, dm: vec3<f32>) -> vec2<f32> {
    let b = frame_basis(frame_dir(mode, n, ij));
    let t = dot(q, b[2]) / max(dot(dm, b[2]), 0.1);
    let h = q - dm * t;
    return vec2<f32>(dot(h, b[0]) * 0.5 + 0.5, 0.5 - dot(h, b[1]) * 0.5);
}

// The three frames around a view direction, their weights sum to 1.
struct FrameBlend {
    a: vec2<u32>,
    b: vec2<u32>,
    c: vec2<u32>,
    weights: vec3<f32>,
}

// The corners of the grid triangle containing the model-space direction `dm`:
// each grid cell is split along its (0,0)-(1,1) diagonal.
fn blend_frames(mode: u32, n: u32, dm: vec3<f32>) -> FrameBlend {
    let s = f32(max(n, 2u) - 1u);
    let g = octa_encode(mode, dm) * s;
    let base = clamp(floor(g), vec2<f32>(0.0), vec2<f32>(s - 1.0));
    let f = g - base;
    let ij = vec2<u32>(base);
    var out: FrameBlend;
    out.a = ij;
    out.c = ij + vec2<u32>(1u, 1u);
    if f.x >= f.y {
        out.b = ij + vec2<u32>(1u, 0u);
        out.weights = vec3<f32>(1.0 - f.x, f.x - f.y, f.y);
    } else {
        out.b = ij + vec2<u32>(0u, 1u);
        out.weights = vec3<f32>(1.0 - f.y, f.y - f.x, f.x);
    }
    return out;
}

// One layer of `atlas_arrays`: `n` frames of `frame_px` texels per side.
struct AtlasLayer {
    n: u32,
    frame_px: u32,
    layer: u32,
}

struct ImpostorSample {
    albedo: vec3<f32>,
    alpha: f32,
    // Model-space normal.
    normal: vec3<f32>,
    // The rest only of pictures from `capture_lit`. Length of the mean normal: 1 where all normals agree.
    agree: f32,
    // Share of leaves.
    leaf: f32,
}

// Albedo + coverage and normal + depth of frame `i + j * n` at `uv` in it.
fn sample_frame(albedo: texture_2d_array<f32>, normal_depth: texture_2d_array<f32>, atlas_sampler: sampler, at: AtlasLayer, frame: u32, uv: vec2<f32>) -> array<vec4<f32>, 2> {
    let texel = 1.0 / f32(at.frame_px);
    let inside = all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0));
    // Half a texel in from the frame edge, so filtering stays in the frame.
    let local = clamp(uv, vec2<f32>(0.5 * texel), vec2<f32>(1.0 - 0.5 * texel));
    let cell = vec2<f32>(f32(frame % at.n), f32(frame / at.n));
    let atlas_uv = (cell + local) / f32(at.n);
    var a = textureSample(albedo, atlas_sampler, atlas_uv, at.layer);
    let nd = textureSample(normal_depth, atlas_sampler, atlas_uv, at.layer);
    a.a = select(0.0, a.a, inside);
    return array<vec4<f32>, 2>(a, nd);
}

// Three frames blended by `weights` and their coverage.
fn sample_blend(albedo: texture_2d_array<f32>, normal_depth: texture_2d_array<f32>, atlas_sampler: sampler, at: AtlasLayer, uv0: vec2<f32>, uv1: vec2<f32>, uv2: vec2<f32>, weights: vec3<f32>, frames: vec3<u32>) -> ImpostorSample {
    let s0 = sample_frame(albedo, normal_depth, atlas_sampler, at, frames.x, uv0);
    let s1 = sample_frame(albedo, normal_depth, atlas_sampler, at, frames.y, uv1);
    let s2 = sample_frame(albedo, normal_depth, atlas_sampler, at, frames.z, uv2);
    let w = weights * vec3<f32>(s0[0].a, s1[0].a, s2[0].a);
    let wsum = max(w.x + w.y + w.z, 1e-5);
    var out: ImpostorSample;
    out.alpha = dot(weights, vec3<f32>(s0[0].a, s1[0].a, s2[0].a));
    out.albedo = (s0[0].rgb * w.x + s1[0].rgb * w.y + s2[0].rgb * w.z) / wsum;
    let nrm = (s0[1].xyz * w.x + s1[1].xyz * w.y + s2[1].xyz * w.z) / wsum;
    let mean = nrm * 2.0 - 1.0;
    out.normal = normalize(mean);
    out.agree = min(length(mean), 1.0);
    out.leaf = (s0[1].a * w.x + s1[1].a * w.y + s2[1].a * w.z) / wsum;
    return out;
}
