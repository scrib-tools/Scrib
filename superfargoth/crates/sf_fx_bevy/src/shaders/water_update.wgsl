    // Daylight goes with its own depth, the water on the way to the eye hides it (`EyeMedium::seen`). Over the surface it is not there.
    let below = s.water.w - particle.position.y;
    let clear = exp(-s.water.rgb * distance(particle.position, s.water_eye.xyz));
    particle.hdr_color = vec4(particle.hdr_color.rgb * exp(-s.water.rgb * (s.water_light.w * max(below, 0.0))) * clearHAZE, particle.hdr_color.a);
    particle.size = select(0.0, particle.size, below > 0.0);
