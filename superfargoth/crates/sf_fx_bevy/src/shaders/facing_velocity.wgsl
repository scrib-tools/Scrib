    // Drawn out along the way it moves across the view, as an eye (or a shutter) sees it.
    let toward = to_eye / far;
    let across = particle.velocity - toward * dot(particle.velocity, toward);
    axis_z = toward;
    axis_y = normalize(across + vec3(0.0, 1e-3, 0.0) + toward * 1e-4);
    axis_x = normalize(cross(axis_y, axis_z));
    axis_y = cross(axis_z, axis_x);
    size = vec3(thin, max(thin, particle.size + length(across) * particle.f32x4_1.w), 1.0);
    // A streak is thin: one look at the fog, at its middle.
    color = vec4(fx_fogged(color.rgb, particle_fog_point(particle.f32x4_0, transform_position_simulation_to_clip(position), far)), color.a);
