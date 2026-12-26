    // Another flame for each place: a number of where it was born, and of where its instance is.
    particle.f32x3_1.y = fract(sin(dot(particle.position, vec3(12.9898, 78.233, 37.719))) * 437.5453 + s.angle.w);
    particle.age = 0.0;
