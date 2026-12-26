    // Encloses a box that stands on its place (`size` wide and deep, `tall` widths high) and faces the eye; it lies before the box, so that
    // only what is before all of the flame hides the card. What is inside it ends the look through it (`fragment_volume.wgsl`).
    let half_wide = 0.5 * particle.size;
    let half_high = half_wide * particle.f32x4_1.w;
    let eye = get_camera_position_effect_space();
    let foot = position;
    let middle = foot + vec3(0.0, half_high, 0.0) + 0.5 * particle.f32x3_2;
    let off = eye - middle;
    axis_z = normalize(off + vec3(0.0, 0.0, 1e-5));
    axis_x = get_camera_rotation_effect_space()[0];
    axis_x = normalize(axis_x - axis_z * dot(axis_x, axis_z));
    axis_y = cross(axis_z, axis_x);
    // Half sizes of the box, leaning, along any way.
    let box = vec3(half_wide, half_high, half_wide) + 0.5 * abs(vec3(particle.f32x3_2.x, 0.0, particle.f32x3_2.z));
    let front = dot(abs(axis_z), box);
    let deep = min(front, 0.8 * length(off));
    position = middle + axis_z * deep;
    // As wide as the box's front looks from here; right before the eye the card stands behind that front, and is so much wider.
    let near = clamp((length(off) - deep) / max(length(off) - front, 0.02 * length(off)), 1.0, 10.0);
    size = vec3(2.0 * near * dot(abs(axis_x), box), 2.0 * near * dot(abs(axis_y), box), 1.0);
    // The colours are read again in the fragment; what it cannot know, the foot from the eye, goes in their place.
    color = vec4(foot - eye, color.a);
