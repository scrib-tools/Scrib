// The main pass of skin, eyes and hair: Bevy's StandardMaterial, with what `body_light` needs to know about the point.

import bevy_pbr::{
    decal::clustered::apply_decals,
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    },
};
import package::shaders::body_light::{body, body_here};
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;
@if(SURFACE_WEATHER)
import sf_surface_bevy::view::apply_surface_weather_standard;

/// Metres along the surface for one step of `u` and of `v`: the texture's own directions, on a skinned mesh too.
struct Frame {
    u: vec3<f32>,
    v: vec3<f32>,
}

fn frame(P: vec3<f32>, uv: vec2<f32>, N: vec3<f32>) -> Frame {
    let px = dpdx(P);
    let py = dpdy(P);
    let tx = dpdx(uv);
    let ty = dpdy(uv);
    let det = tx.x * ty.y - ty.x * tx.y;
    var f: Frame;
    if abs(det) < 1e-14 {
        // No picture lies here: any two directions.
        f.u = normalize(cross(N, select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(N.y) > 0.9)));
        f.v = cross(N, f.u);
        return f;
    }
    f.u = (px * ty.y - py * tx.y) / det;
    f.v = (py * tx.x - px * ty.x) / det;
    return f;
}

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(vec3<f32>(p.xyx) * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), s.x), mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), s.x), s.y);
}

/// How a bumpy surface leans at `p`.
fn pores(p: vec2<f32>) -> vec2<f32> {
    let h = noise(p);
    return vec2<f32>(noise(p + vec2<f32>(0.2, 0.0)) - h, noise(p + vec2<f32>(0.0, 0.2)) - h) * 5.0;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    apply_decals(&pbr);

    var uv = vec2<f32>(0.0);
@if(VERTEX_UVS_A)
    uv = in.uv;
    let N = pbr.N;
    let here = frame(in.world_position.xyz, uv, N);

@if(BODY_SKIN) {
    body_here = vec4<f32>(body.a.x, 0.0, 0.0, 0.0);
@if(BODY_FULL) {
    // Roundness from how the smooth normal turns over the pixel; a.w is the table's last row in 1/m.
    let turn = length(fwidth(normalize(in.world_normal)));
    let way = length(fwidth(in.world_position.xyz));
    body_here.x = saturate(turn / max(way, 1e-6) / body.a.w);
    // Pores, gone before they are smaller than a pixel. Their grid in the texture doubles as the texture is stretched, and one fades into the
    // next: how far it is stretched is not the same on two triangles, and a grid that followed it would break and swim.
    let seen = saturate(1.0 - way * body.b.z) * body.b.w;
    if seen > 0.0 {
        let fine = log2(max(sqrt(length(here.u) * length(here.v)) * body.b.z, 1.0));
        let slope = mix(pores(uv * exp2(floor(fine))), pores(uv * exp2(floor(fine) + 1.0)), fract(fine));
        pbr.N = normalize(N - (normalize(here.u) * slope.x + normalize(here.v) * slope.y) * seen);
    }
}
}

@if(BODY_EYE) {
    // a: middle, radius (of the texture), depth (of the radius). b: how much a ray slows in water, pupil, ring, bowl. c: iris, fibres. d: white.
    let radius = body.a.z * 0.5 * (length(here.u) + length(here.v));
    let offset = uv - body.a.xy;
    let p = here.u * offset.x + here.v * offset.y;
    let out = length(p) / radius;
    let iris = 1.0 - smoothstep(1.0 - body.b.z * 0.5, 1.0 + body.b.z * 0.5, out);
    // The view bends at the wet surface and goes on to the iris, which meets the white at its rim.
    let ray = refract(-pbr.V, N, body.b.x);
    let depth = body.a.w * radius * saturate(1.0 - out * out);
    let far = ray * (depth / max(dot(ray, -N), 0.2));
    let q = p + far - N * dot(far, N);
    let r = length(q) / radius;
    let angle = atan2(dot(q, normalize(here.v)), dot(q, normalize(here.u)));
    let fibre = mix(1.0, 0.5 + noise(vec2<f32>(angle * 14.0 + 100.0, r * 2.5)), body.c.w);
    let ring = 1.0 - 0.85 * smoothstep(1.0 - 2.0 * body.b.z, 1.0, r);
    let pupil = smoothstep(body.b.y - 0.05, body.b.y + 0.05, r);
    let color = mix(body.d.rgb, body.c.rgb * fibre * ring * pupil, iris);
    pbr.material.base_color = vec4<f32>(pbr.material.base_color.rgb * color, pbr.material.base_color.a);
    body_here = vec4<f32>(N, iris);
@if(BODY_FULL)
    body_here = vec4<f32>(normalize(N - q / radius * body.b.w), iris);
}

@if(BODY_HAIR) {
    // a: along v?, the two shifts, sharpness. b: through, roughness, unevenness.
    let along = select(here.u, here.v, body.a.x > 0.5);
    let across = select(uv.y, uv.x, body.a.x > 0.5);
    let strand = normalize(along - N * dot(along, N));
    let uneven = (noise(vec2<f32>(across * 160.0, 0.5)) - 0.5) * body.b.z;
    body_here = vec4<f32>(normalize(strand + N * uneven), 0.0);
}

@if(SURFACE_WEATHER)
    apply_surface_weather_standard(&pbr);

    var result: FragmentOutput;
    result.color = apply_pbr_lighting(pbr);
    result.color = main_pass_post_lighting_processing(pbr, result.color);
    return result;
}
