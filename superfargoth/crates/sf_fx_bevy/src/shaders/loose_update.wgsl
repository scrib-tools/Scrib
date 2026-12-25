    if (particle.f32x2_3.y < 0.0) {
        let own = fract(particle.f32x2_3.x * 7.0);
        // Half to all of the speed, one way or the other.
        particle.f32x2_2.y += s.angle.z * dt * select(-0.5, 0.5, own > 0.5) * (1.0 + fract(own * 2.0));
        // The swing goes across its level axis, and tips it back at the ends.
        let aside = vec3(-sin(particle.f32x2_2.x), 0.0, cos(particle.f32x2_2.x));
        let swing = 6.2831853 * (particle.age / s.sway.y + particle.f32x2_3.x);
        particle.position += aside * (s.sway.x * sized * (sin(swing) - sin(swing - 6.2831853 * dt / s.sway.y)));
        let tip = particle.f32x2_2.y - s.sway.z * sin(swing);
        particle.axis_z = vec3(0.0, cos(tip), 0.0) + aside * sin(tip);
        // It would be through the ground by the next frame: it lies down on it, a little over it so that the two do not flicker.
        let over = dot(s.ground.xyz, particle.position) - s.ground.w - 0.015;
        if (s.rest.y > 0.0 && over + dot(s.ground.xyz, particle.velocity) * dt <= 0.0) {
            particle.position -= s.ground.xyz * over;
            particle.axis_z = s.ground.xyz;
            particle.f32x2_3.y = clamp(particle.age / particle.lifetime, 0.0, 1.0);
            particle.lifetime = particle.age + max(mix(s.rest.x, s.rest.y, own), 1e-3);
        }
    }
    let lies = particle.f32x2_3.y >= 0.0;
    if (lies) {
        particle.velocity = vec3(0.0);
    }
