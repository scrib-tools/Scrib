// The view's depth, as it is, into a picture of a fixed size (scene_depth.rs).
import bevy_render::view::View;

@group(0) @binding(0) var<uniform> view: View;
@if(MULTISAMPLED)
@group(0) @binding(1) var depth: texture_depth_multisampled_2d;
@else
@group(0) @binding(1) var depth: texture_depth_2d;

@fragment
fn copy(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    // Under an upscaler the view fills only a part of its buffer.
    let at = view.main_pass_viewport.xy + uv * view.main_pass_viewport.zw;
    return vec4(textureLoad(depth, vec2<i32>(at), 0), 0.0, 0.0, 1.0);
}
