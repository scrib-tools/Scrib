// Lays one face of the clouds' layer (`cloud_env.wesl`) over the same face of the sky's environment
// cube: the blend is `layer.rgb + sky x layer.a`.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var layer: texture_2d<f32>;
@group(0) @binding(1) var layer_sampler: sampler;

@fragment
fn env_apply(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return textureSampleLevel(layer, layer_sampler, in.uv, 0.0);
}
