{
    let s = properties[properties_array_index];
    let dt = sim_params.delta_time;
    // Gravity, and the air's drag toward its wind.
    particle.velocity += (s.air.xyz - particle.velocity) * (1.0 - exp(-s.air.w * dt)) - vec3(0.0, 9.81 * s.shown.w * dt, 0.0);
    let through = clamp(particle.age / particle.lifetime, 0.0, 1.0);
    let wide = fx_ways(s.size_t, through);
    particle.size = mix(mix(mix(s.size_v.x, s.size_v.y, wide.x), s.size_v.z, wide.y), s.size_v.w, wide.z);
    let hue = fx_ways(s.color_t, through);
    particle.hdr_color = mix(mix(mix(s.color_0, s.color_1, hue.x), s.color_2, hue.y), s.color_3, hue.z);
    // The render stage reads no properties: what it needs travels with each particle.
    particle.f32x4_0 = s.fog;
    particle.f32x4_1 = vec4(s.place.xyz, s.shown.z);
    particle.f32x2_0 = s.shown.xy;
}
