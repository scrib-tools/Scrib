// The edges of the finished picture (lib.rs): blur, then grey and dark, then the tint.

struct ScreenEdges {
    tint_sides: vec4<f32>, // left, right, top, bottom
    tint: vec3<f32>,
    tint_reach: f32,
    darken: f32,
    desaturate: f32,
    rim_reach: f32,
    blur: f32,
    blur_reach: f32,
    blur_taps: f32,
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;
@group(0) @binding(2) var<uniform> edges: ScreenEdges;

// 0 up to `reach` from the edge, 1 at the edge. `r` is 1 in the middle of each side, more in a corner.
fn rim(r: f32, reach: f32) -> f32 {
    if reach <= 0.0 {
        return 0.0;
    }
    return smoothstep(0.0, 1.0, (r - (1.0 - reach)) / reach);
}

fn blurred(uv: vec2<f32>, amount: f32) -> vec4<f32> {
    let taps = i32(clamp(edges.blur_taps, 1.0, 64.0));
    let step = (vec2(0.5) - uv) * amount / f32(taps);
    var sum = vec4(0.0);
    for (var i = 0; i < taps; i++) {
        sum += textureSampleLevel(picture, picture_sampler, uv + step * f32(i), 0.0);
    }
    return sum / f32(taps);
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let from_centre = uv * 2.0 - 1.0;
    let r = length(from_centre);

    let blur = edges.blur * rim(r, edges.blur_reach);
    var out: vec4<f32>;
    if blur > 0.0 {
        out = blurred(uv, blur);
    } else {
        out = textureSampleLevel(picture, picture_sampler, uv, 0.0);
    }
    var colour = out.rgb;

    let shade = rim(r, edges.rim_reach);
    let grey = dot(colour, vec3(0.2126, 0.7152, 0.0722));
    colour = mix(colour, vec3(grey), clamp(edges.desaturate * shade, 0.0, 1.0));
    colour *= 1.0 - clamp(edges.darken * shade, 0.0, 1.0);

    // How much this pixel lies to each side: the four add up to 1, so equal sides make a ring.
    let d = from_centre / max(r, 1e-4);
    let toward = max(vec4(-d.x, d.x, -d.y, d.y), vec4(0.0));
    let tint = dot(edges.tint_sides, toward * toward) * rim(r, edges.tint_reach);
    colour = mix(colour, edges.tint, clamp(tint, 0.0, 1.0));

    return vec4(colour, out.a);
}
