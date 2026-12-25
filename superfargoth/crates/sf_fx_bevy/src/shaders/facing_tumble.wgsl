    // Its own way round, whoever looks: flat across `axis_z`, one side along its level axis.
    axis_z = normalize(particle.axis_z);
    let level = vec3(cos(particle.f32x2_2.x), 1e-4, sin(particle.f32x2_2.x));
    axis_x = normalize(level - axis_z * dot(level, axis_z));
    axis_y = cross(axis_z, axis_x);
    size = vec3(thin, thin * particle.f32x4_1.w, 1.0);
    color.a *= kept;
