// The finished view, shrunk (render.rs): each pixel is the mean, in linear light, of all it covers. A tap on the corner
// of four texels is their mean, so half as many taps a side as texels leave none out and nothing shimmers.

@if(SRGB_TO_LINEAR) import bevy_render::color_operations::srgb_to_linear;
@if(OKLAB_TO_LINEAR) import bevy_render::color_operations::oklab_to_linear_rgb;

struct Framing {
    part: vec4<f32>, // the part of the view shown: corner, size (uv)
    size: vec2<f32>, // of the picture, pixels
    taps: vec2<u32>, // a pixel
}

@group(0) @binding(0) var view: texture_2d<f32>;
@group(0) @binding(1) var view_sampler: sampler;
@group(0) @binding(2) var<uniform> framing: Framing;

fn seen(uv: vec2<f32>) -> vec3<f32> {
    var color = textureSampleLevel(view, view_sampler, uv, 0.0).rgb;
    @if(SRGB_TO_LINEAR)
    color = srgb_to_linear(color);
    @if(OKLAB_TO_LINEAR)
    color = oklab_to_linear_rgb(color);
    // As the screen shows it: nothing is brighter than white.
    return clamp(color, vec3(0.0), vec3(1.0));
}

@fragment
fn fragment(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = floor(at.xy);
    let taps = max(framing.taps, vec2(1u));
    var sum = vec3(0.0);
    for (var y = 0u; y < taps.y; y++) {
        for (var x = 0u; x < taps.x; x++) {
            let inside = (vec2(f32(x), f32(y)) + 0.5) / vec2<f32>(taps);
            sum += seen(framing.part.xy + framing.part.zw * (pixel + inside) / framing.size);
        }
    }
    return vec4(sum / f32(taps.x * taps.y), 1.0);
}
