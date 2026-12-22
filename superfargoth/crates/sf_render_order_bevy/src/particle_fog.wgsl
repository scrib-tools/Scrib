// The fog every translucent takes (`froxel_fog_lookup`, before this text), for the shaders of a GPU particle effect: `view` is the
// view's uniform, `material_texture_0` the volume. rgb = the fog's light, exposed; a = what it lets through.

/// At a point that lands at `clip`, `far` metres away: for a card far smaller than the volume's cells, once.
fn particle_fog_point(params: vec4<f32>, clip: vec4<f32>, far: f32) -> vec4<f32> {
    let across_view = clamp(clip.xy / max(clip.w, 1e-4) * vec2(0.5, -0.5) + 0.5, vec2(0.0), vec2(1.0));
    return froxel_fog_lookup(material_texture_0, material_sampler_0, params, across_view, far);
}

/// At the pixel a fragment (`@builtin(position)`) is for, at its own distance: the depth along the view's axis (Bevy's infinite
/// reverse projection), longer by the slant of the ray through the pixel.
fn particle_fog_pixel(params: vec4<f32>, position: vec4<f32>) -> vec4<f32> {
    let across_view = (position.xy - view.main_pass_viewport.xy) / view.main_pass_viewport.zw;
    let ray = vec2(across_view.x * 2.0 - 1.0, 1.0 - across_view.y * 2.0) / vec2(view.clip_from_view[0][0], view.clip_from_view[1][1]);
    let far = length(vec3(ray, 1.0)) * view.clip_from_view[3][2] / max(position.z, 1e-7);
    return froxel_fog_lookup(material_texture_0, material_sampler_0, params, across_view, far);
}
