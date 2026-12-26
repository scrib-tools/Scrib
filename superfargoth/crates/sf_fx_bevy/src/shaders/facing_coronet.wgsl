    // Encloses the coronet, an upright drum on its foot along the way it left, and faces the eye; it lies before it.
    let word = particle.f32x4_3;
    let along = particle.f32x3_2;
    let eye = get_camera_position_effect_space();
    let foot = position;
    let foot_far = length(eye - foot);
    let wide = fx_coronet_wide(particle.size, foot_far);
    // Its jets' beads are over it (`fx_coronet`).
    let high = 1.45 * wide * word.x * fx_coronet_up(particle.age / particle.lifetime);
    let half_wide = 0.5 * wide + word.y * high;
    let middle = foot + along * (0.5 * high);
    let off = eye - middle;
    axis_z = normalize(off + vec3(0.0, 0.0, 1e-5));
    axis_x = get_camera_rotation_effect_space()[0];
    axis_x = normalize(axis_x - axis_z * dot(axis_x, axis_z));
    axis_y = cross(axis_z, axis_x);
    // Half sizes of the drum along the card's axes.
    let lie = vec3(dot(axis_x, along), dot(axis_y, along), dot(axis_z, along));
    let half_drum = 0.5 * high * abs(lie) + half_wide * sqrt(max(1.0 - lie * lie, vec3(0.0)));
    let deep = min(half_drum.z, 0.8 * length(off));
    position = middle + axis_z * deep;
    let near = clamp((length(off) - deep) / max(length(off) - half_drum.z, 0.02 * length(off)), 1.0, 10.0);
    // A pixel more on each side for its soft edge.
    size = vec3(2.0 * near * (half_drum.xy + 1.5 * fx_pixel(foot_far)), 1.0);
    let grown = wide / max(particle.size, 1e-5);
    // The colours are read again in the fragment; what it cannot know, the foot from the eye, goes in their place.
    color = vec4(foot - eye, particle.hdr_color.a / (grown * grown) * smoothstep(0.3, 1.2, foot_far / wide));
