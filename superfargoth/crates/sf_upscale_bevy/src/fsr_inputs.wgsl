// Copies the corner a view was rendered into out of the full-size targets, into textures of exactly the render
// resolution. After `bevy_framegen` 0.1.2 `src/inputs.wgsl` (MIT, `THIRD_PARTY_NOTICES.md`).

@group(0) @binding(0) var color: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var motion: texture_2d<f32>;
@group(0) @binding(3) var color_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var depth_out: texture_storage_2d<r32float, write>;
@group(0) @binding(5) var motion_out: texture_storage_2d<rg16float, write>;

@compute @workgroup_size(8, 8)
fn copy(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(depth_out)) {
        return;
    }
    // NaN and infinity never leave a temporal history.
    let texel = textureLoad(color, id.xy, 0);
    let finite = select(texel, vec4<f32>(0.0), texel != texel);
    textureStore(color_out, id.xy, clamp(finite, vec4<f32>(0.0), vec4<f32>(65000.0)));
    textureStore(depth_out, id.xy, vec4<f32>(textureLoad(depth, id.xy, 0), 0.0, 0.0, 0.0));
    textureStore(motion_out, id.xy, textureLoad(motion, id.xy, 0));
}
