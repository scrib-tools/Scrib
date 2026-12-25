// The map of where falling things land, into a picture that is no depth texture (landing.rs).
@group(0) @binding(0) var map: texture_depth_2d;

@fragment
fn copy(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let depth = textureLoad(map, vec2<i32>(uv * vec2<f32>(textureDimensions(map))), 0);
    let coarse = floor(depth * 1024.0) / 1024.0;
    return vec4(coarse, (depth - coarse) * 1024.0, 0.0, 1.0);
}
