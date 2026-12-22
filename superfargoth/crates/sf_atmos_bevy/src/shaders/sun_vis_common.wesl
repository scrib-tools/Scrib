// The sun-visibility pass (aerial-shadow.md "Architecture review", FG-12 A2; `sun_visibility.rs`):
// its uniform, the uniform its consumers read, the sample distribution, the jitter and the
// history clip. CPU twin: `sf_atmos::sun_visibility` (change both together).

import super::fog::Fog;

// The march's and the resolve's uniform; field order is the layout: `SunVisUniform`
// (sun_visibility.rs).
struct SunVisPass {
    // Last frame's (jittered) clip-from-world, in last frame's render space.
    prev_clip_from_world: mat4x4<f32>,
    // The camera (render space) and how far the samples reach (m).
    camera: vec3<f32>,
    max_distance: f32,
    // The view axis (the cascades are picked by the distance along it).
    forward: vec3<f32>,
    samples: u32,
    // Toward the sun (world space, unit): the light the far and cloud maps are made for.
    sun_dir: vec3<f32>,
    frame: u32,
    // This frame's render space minus last frame's (floating origin).
    origin_shift: vec3<f32>,
    // History weight (`sky.sun_vis.history`).
    history: f32,
    // The cloud shadow map's basis (cloud_shadow.wesl); `cloud_shadow` 0: none.
    shadow_center: vec3<f32>,
    cloud_shadow: u32,
    shadow_x: vec3<f32>,
    history_valid: u32,
    shadow_y: vec3<f32>,
    // The fog's weights start here: the froxels' far (they shadow the near fog), 0 without them.
    fog_start: f32,
    // The planet (render space) and its radius (the fog's altitude, as the composite's).
    planet_center: vec3<f32>,
    inner_radius: f32,
    // The terrain's shadow-height map: (min x, min z, 1 / extent, base y); z 0: none.
    far_map: vec4<f32>,
    // The far shadow's rule (`sky.far_shadow.*`): penumbra per m, its floor, bias, bias per m.
    far_vis: vec4<f32>,
    // The pass's (half) and the view's internal resolution.
    half_size: vec2<f32>,
    full_size: vec2<f32>,
    // Where the far shadow fades to lit (fraction of the map's half extent).
    far_fade: f32,
    // Where a sky pixel's weights end (the fog's sky distance, at least `max_distance`), m.
    sky_end: f32,
    // 1: a ray shorter than `max_distance` takes fewer samples (`sample_count`).
    adaptive: u32,
    // Sky shafts: a sky ray marches to here and `V_atmo` covers exactly that span (no lit
    // remainder; `render_sky` masks the same meters); 0: off, sky rays as before.
    sky_reach: f32,
    // The cloud layer's base and top (altitude, m: the envelope shell) and the cloud shadow map's
    // mean past its edge (`sf_atmos::sun_visibility::cloud_term`).
    cloud_base: f32,
    cloud_top: f32,
    cloud_mean: f32,
    fog: Fog,
};

// What the composite reads; field order is the layout: `SunVisUseUniform` (sun_visibility.rs).
struct SunVisUse {
    // Toward the sun (world space).
    light_dir: vec3<f32>,
    // 1: the pass ran this frame; the fog's sun term takes its green channel (V_fog).
    enabled: u32,
    // 1: sky shafts; the haze in front of a cloud is masked with its red channel (V_atmo).
    sky: u32,
};

// Below this total weight a mean counts as no weight (lit): `sf_atmos::sun_visibility::MIN_WEIGHT`.
// tunables: const (maths: division guard)
const MIN_WEIGHT: f32 = 1e-12;
// Below this extinction a segment's weight is its linear limit (`atmo_segment`).
// tunables: const (maths: 0/0 guard of the closed form)
const MIN_EXTINCTION: f32 = 1e-12;
// The largest distance the raw target stores (f16), m: farther geometry reprojects from here.
// tunables: const (format: below f16's 65504 maximum)
const MAX_STORED_DISTANCE: f32 = 60000.0;

// The march's distance `x` (0..1) of the way through its samples: `reach · x²`, denser near the camera.
fn sample_distance(x: f32, reach: f32) -> f32 {
    return reach * x * x;
}

// Samples for a ray that stops at `reach` when a full `max_distance` ray takes `samples`: the full
// ray's spacing, no tighter (`sf_atmos::sun_visibility::sample_count`).
fn sample_count(samples: u32, reach: f32, max_distance: f32) -> u32 {
    let n = max(samples, 1u);
    if max_distance <= 0.0 || reach >= max_distance {
        return n;
    }
    return clamp(u32(ceil(f32(n) * sqrt(max(reach, 0.0) / max_distance))), 1u, n);
}

// Where one pixel's march stops: (reach, end, 1 = `V_atmo` counts the lit remainder `reach..end`).
// `geometry` false: a sky pixel; with `sky_reach` > 0 it reaches `sky_reach` and has no lit
// atmosphere remainder (`sf_atmos::sun_visibility::ray_span`).
fn ray_span(geometry: bool, scene: f32, max_distance: f32, sky_reach: f32, sky_end: f32) -> vec3<f32> {
    if geometry {
        return vec3(min(scene, max_distance), scene, 1.0);
    }
    if sky_reach > 0.0 {
        return vec3(sky_reach, max(sky_end, sky_reach), 0.0);
    }
    return vec3(max_distance, max(sky_end, max_distance), 1.0);
}

// The cloud shadow's share of the sun at a sample: `map` the shadow map there, `edge` the sample's
// light-plane offset from the camera in the map's half extents (at 1 and past it the repeating map
// holds other columns: its mean), `height` the sample's altitude; above the layer's top the sun is
// unshadowed, through the layer the shadow fades linearly (`sf_atmos::sun_visibility::cloud_term`).
fn cloud_term(map: f32, edge: f32, height: f32, base: f32, top: f32, mean: f32) -> f32 {
    let v = clamp(select(map, mean, edge >= 1.0), 0.0, 1.0);
    var above = select(0.0, 1.0, height >= base);
    if top > base {
        above = clamp((height - base) / (top - base), 0.0, 1.0);
    }
    return v + (1.0 - v) * above;
}

// This frame's jitter of half-resolution pixel `px` in [0, 1): R2 over the pixel, R1 over the
// frame (Roberts 2018; `sf_atmos::sun_visibility::jitter`).
fn sun_vis_jitter(px: vec2<u32>, frame: u32) -> f32 {
    let v = 0.5 + f32(px.x) * 0.7548777 + f32(px.y) * 0.5698403 + f32(frame % 4096u) * 0.618034;
    return fract(v);
}

// Clips `prev` to the box `lo..hi` along the line to its centre (Karis 2014; the froxels' rule,
// `sf_atmos::sun_visibility::clip_history`).
fn clip_history2(prev: vec2<f32>, lo: vec2<f32>, hi: vec2<f32>) -> vec2<f32> {
    let c = 0.5 * (hi + lo);
    let a = abs(prev - c) / (0.5 * (hi - lo) + 1e-7);
    let m = max(1.0, max(a.x, a.y));
    return c + (prev - c) / m;
}

// The readers' tap rule (BG-291; `sf_atmos::sun_visibility::tap_weight`): `pixel` and `tap` are
// scene distances in meters, 0 = sky. A half-resolution texel holds one ray's visibility (the
// nearest geometry of its 2×2 block), so a sky pixel takes sky texels only and a geometry pixel
// geometry texels, by a Gaussian in octaves of the distance ratio (`bank_edges.wesl` `DEPTH_SIGMA`
// 0.25 and its floor 1e-4).
fn sun_vis_tap_weight(pixel: f32, tap: f32) -> f32 {
    let sky_pixel = pixel <= 0.0;
    let sky_tap = tap <= 0.0;
    if sky_pixel || sky_tap {
        return select(0.0, 1.0, sky_pixel == sky_tap);
    }
    let e = (log2(max(tap, 1.0)) - log2(max(pixel, 1.0))) / 0.25;
    return exp(-0.5 * e * e) + 1e-4;
}

// (V_atmo, V_fog) of the resolved result (R, G; B = the texel's scene distance, 0 sky) for the
// full-resolution pixel at `uv` and scene distance `pixel` (0 = sky): its four bilinear taps
// weighted by `sun_vis_tap_weight`, plain bilinear when none is of its kind
// (`sf_atmos::sun_visibility::read`, `READ_MIN_WEIGHT`).
fn sun_vis_read(result: texture_2d<f32>, uv: vec2<f32>, pixel: f32) -> vec2<f32> {
    let size = vec2<f32>(textureDimensions(result));
    let hp = uv * size - 0.5;
    let base = floor(hp);
    let f = hp - base;
    let last = vec2<i32>(size) - 1;
    var sum = vec2(0.0);
    var plain = vec2(0.0);
    var total = 0.0;
    for (var i = 0; i < 4; i += 1) {
        let o = vec2<i32>(i & 1, i >> 1u);
        let s = textureLoad(result, clamp(vec2<i32>(base) + o, vec2(0), last), 0);
        let b = mix(1.0 - f.x, f.x, f32(o.x)) * mix(1.0 - f.y, f.y, f32(o.y));
        let w = b * sun_vis_tap_weight(pixel, s.b);
        plain += b * s.rg;
        sum += w * s.rg;
        total += w;
    }
    if total < 1e-6 {
        return plain;
    }
    return sum / total;
}

// `sun_vis_read` for many distances along one screen ray: the four texels and their bilinear weights
// are read once (`sun_vis_column`), then weighted per distance (`sun_vis_at`), the same sums.
struct SunVisColumn {
    atmo: vec4<f32>,
    fog: vec4<f32>,
    // log2 of the scene distance (at least 1 m); `sky` marks the texels without one.
    depth: vec4<f32>,
    sky: vec4<bool>,
    weight: vec4<f32>,
};

fn sun_vis_column(result: texture_2d<f32>, uv: vec2<f32>) -> SunVisColumn {
    let size = vec2<f32>(textureDimensions(result));
    let hp = uv * size - 0.5;
    let base = floor(hp);
    let f = hp - base;
    let last = vec2<i32>(size) - 1;
    let b = vec2<i32>(base);
    let s0 = textureLoad(result, clamp(b, vec2(0), last), 0);
    let s1 = textureLoad(result, clamp(b + vec2(1, 0), vec2(0), last), 0);
    let s2 = textureLoad(result, clamp(b + vec2(0, 1), vec2(0), last), 0);
    let s3 = textureLoad(result, clamp(b + vec2(1, 1), vec2(0), last), 0);
    let tap = vec4(s0.b, s1.b, s2.b, s3.b);
    var out: SunVisColumn;
    out.atmo = vec4(s0.r, s1.r, s2.r, s3.r);
    out.fog = vec4(s0.g, s1.g, s2.g, s3.g);
    out.depth = log2(max(tap, vec4(1.0)));
    out.sky = tap <= vec4(0.0);
    out.weight = vec4((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y);
    return out;
}

// `sun_vis_read` at scene distance `pixel` > 0 (a geometry pixel).
fn sun_vis_at(c: SunVisColumn, pixel: f32) -> vec2<f32> {
    let e = (c.depth - log2(max(pixel, 1.0))) / 0.25;
    let w = c.weight * select(exp(-0.5 * e * e) + 1e-4, vec4(0.0), c.sky);
    let total = dot(w, vec4(1.0));
    if total < 1e-6 {
        return vec2(dot(c.weight, c.atmo), dot(c.weight, c.fog));
    }
    return vec2(dot(w, c.atmo), dot(w, c.fog)) / total;
}
