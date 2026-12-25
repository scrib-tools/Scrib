    // Stands on its place, its tip leaning with the wind, as long as without it. Turned to the eye round itself alone.
    let height = max(thin, particle.size * particle.f32x4_1.w);
    axis_y = normalize(vec3(0.0, height, 0.0) + particle.f32x3_2);
    position += axis_y * (0.5 * height);
    let aside = cross(axis_y, normalize(get_camera_position_effect_space() - position + vec3(0.0, 0.0, 1e-5)));
    let flat_on = length(aside);
    axis_x = get_camera_rotation_effect_space()[0];
    if (flat_on > 1e-3) {
        axis_x = aside / flat_on;
    }
    axis_z = cross(axis_x, axis_y);
    size = vec3(thin, height, 1.0);
    color.a *= particle.size * particle.f32x4_1.w / height;
