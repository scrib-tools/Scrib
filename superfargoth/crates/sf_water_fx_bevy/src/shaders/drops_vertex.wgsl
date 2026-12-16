{
    let to_eye = get_camera_position_effect_space() - particle.position;
    let far = max(length(to_eye), 0.01);
    let toward = to_eye / far;
    // Drawn out along the way it moves across the view, as an eye (or a shutter) sees it.
    let across = particle.velocity - toward * dot(particle.velocity, toward);
    let speed = length(across);
    axis_z = toward;
    axis_y = normalize(across + vec3(0.0, 1e-3, 0.0) + toward * 1e-4);
    axis_x = normalize(cross(axis_y, axis_z));
    axis_y = cross(axis_z, axis_x);
    // Never thinner than a pixel: it fades instead, so far drops do not sparkle.
    let pixel = 2.0 * far / max(view.clip_from_view[1][1] * view.main_pass_viewport.w, 1.0);
    let thin = max(particle.size, pixel);
    size = vec3(thin, max(thin, particle.size + speed * SHUTTER_S), 1.0);
    color = vec4(color.rgb * view.exposure, color.a * particle.size / thin * smoothstep(0.2, 0.8, far));
    // The same fog as every translucent; a droplet is far smaller than the volume's cells: once, at its middle.
    let on_screen = transform_position_simulation_to_clip(particle.position);
    let across_view = clamp(on_screen.xy / max(on_screen.w, 1e-4) * vec2(0.5, -0.5) + 0.5, vec2(0.0), vec2(1.0));
    let fog = froxel_fog_lookup(material_texture_0, material_sampler_0, particle.f32x4_0, across_view, far);
    color = vec4(color.rgb * fog.a + fog.rgb, color.a);
}
