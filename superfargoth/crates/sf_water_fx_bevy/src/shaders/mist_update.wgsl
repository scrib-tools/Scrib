{
    let s = properties[properties_array_index];
    let dt = sim_params.delta_time;
    let through = clamp(particle.age / particle.lifetime, 0.0, 1.0);
    let high = particle.position.y / max(s.look.w, 0.05);
    // It leaves the foot with the splash, then goes where the wind goes: hardly any on the water, all of it on top.
    let wind = s.wind.xyz * clamp(0.3 + 0.7 * high, 0.0, 1.0);
    particle.velocity += (wind - particle.velocity) * (1.0 - exp(-s.wind.w * dt));
    particle.size = s.look.x * mix(0.8, 1.2, particle.f32_0) * mix(0.5, 1.6, sqrt(through));
    // Thin where the sheet cuts through it: the sheet writes depth, half a card would end on it.
    let down = sqrt(clamp(1.0 - particle.position.y / max(s.shape.y, 0.05), 0.0, 1.0));
    let sheet = s.shape.z * (down - 1.0);
    let clear = smoothstep(-0.2, 0.4, (particle.position.z - sheet) / particle.size);
    let age = smoothstep(0.0, 0.2, through) * (1.0 - smoothstep(0.35, 1.0, through));
    // Wider cards hold the same water.
    particle.hdr_color = vec4(s.light.rgb, s.light.a * s.look.z * age * clear * (1.0 - smoothstep(0.8, 1.7, high)));
    particle.f32x4_0 = s.fog;
}
