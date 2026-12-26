import bevy_render::{
    view::View,
    maths::powsafe,
};
import package::{
    fullscreen_vertex_shader::FullscreenVertexOutput,
    tonemapping::{tone_mapping, screen_space_dither},
    tonemapping::night_vision::night_vision, // superfargoth patch (own, PA-14: night vision)
};

@group(0) @binding(0) var<uniform> view: View;

@group(0) @binding(1) var hdr_texture: texture_2d<f32>;
@group(0) @binding(2) var hdr_sampler: sampler;
@group(0) @binding(3) var dt_lut_texture: texture_3d<f32>;
@group(0) @binding(4) var dt_lut_sampler: sampler;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    var hdr_color = textureSample(hdr_texture, hdr_sampler, in.uv);

    // superfargoth patch (own, PA-14: night vision). A value, not a def: no pipeline to compile when it turns on.
    if (view.color_grading.night_vision.x > 0.0) {
        hdr_color = vec4(
            night_vision(hdr_color.rgb, view.exposure, view.color_grading.exposure, view.color_grading.night_vision),
            hdr_color.a,
        );
    }

    var output_rgb = tone_mapping(hdr_color, view.color_grading).rgb;

@if(DEBAND_DITHER) {
    output_rgb = powsafe(output_rgb.rgb, 1.0 / 2.2);
    output_rgb = output_rgb + screen_space_dither(in.position.xy);
    // This conversion back to linear space is required because our output texture format is
    // SRGB; the GPU will assume our output is linear and will apply an SRGB conversion.
    output_rgb = powsafe(output_rgb.rgb, 2.2);
}

    return vec4<f32>(output_rgb, hdr_color.a);
}
