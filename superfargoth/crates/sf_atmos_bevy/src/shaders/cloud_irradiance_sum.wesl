// The sum of `cloud_irradiance.wesl`: each row of the directions texture (48×2, L·z per direction)
// into one texel of the 2×1 irradiance texture the trace reads. E = 2π/N Σ L z; the texel holds E / π.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(1) @binding(0) var directions: texture_2d<f32>;

@fragment
fn irradiance_sum(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let size = textureDimensions(directions);
    let row = i32(in.position.x);
    var e = vec3(0.0);
    for (var i = 0; i < i32(size.x); i += 1) {
        e += textureLoad(directions, vec2(i, row), 0).rgb;
    }
    return vec4(e * (2.0 / f32(size.x)), 1.0);
}
