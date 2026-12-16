// sf_stage_bevy: the node of a stage (`look.rs`). The picture is premultiplied with its coverage and larger than the node:
// four taps average it down, the glow goes behind it, and the sum leaves with straight alpha, as the UI blends it.

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Look {
    // xy: a quarter of a screen pixel in uv; z: how far it has come in; w: where the right edge starts to fade.
    picture: vec4<f32>,
    // xy: the glow's middle; zw: 1 / its reach.
    glow_at: vec4<f32>,
    // rgb, strength.
    glow: vec4<f32>,
}

@group(1) @binding(0) var<uniform> look: Look;
@group(1) @binding(1) var picture: texture_2d<f32>;
@group(1) @binding(2) var picture_sampler: sampler;

// Jimenez 2014, "Next Generation Post Processing in Call of Duty: Advanced Warfare": interleaved gradient noise.
fn noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let q = look.picture.xy;
    var body = textureSampleLevel(picture, picture_sampler, in.uv + q * vec2<f32>(-1.0, -1.0), 0.0);
    body += textureSampleLevel(picture, picture_sampler, in.uv + q * vec2<f32>(1.0, -1.0), 0.0);
    body += textureSampleLevel(picture, picture_sampler, in.uv + q * vec2<f32>(-1.0, 1.0), 0.0);
    body += textureSampleLevel(picture, picture_sampler, in.uv + q * vec2<f32>(1.0, 1.0), 0.0);
    body *= 0.25;
    let off = (in.uv - look.glow_at.xy) * look.glow_at.zw;
    // A bell that is 0 at the reach, with no edge there.
    let bell = saturate(1.0 - dot(off, off));
    // The noise hides the steps of a wide, faint ramp.
    let grain = (noise(in.position.xy) - 0.5) / 255.0 * step(0.0001, look.glow.w * bell);
    let glow = saturate(look.glow.w * bell * bell + grain) * (1.0 - body.a);
    let alpha = body.a + glow;
    if alpha <= 0.0 {
        return vec4<f32>(0.0);
    }
    var edge = 1.0;
    if look.picture.w < 1.0 {
        edge = 1.0 - smoothstep(look.picture.w, 1.0, in.uv.x);
    }
    return vec4<f32>((body.rgb + look.glow.rgb * glow) / alpha, alpha * look.picture.z * edge);
}
