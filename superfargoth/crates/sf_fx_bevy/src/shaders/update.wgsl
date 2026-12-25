{
    let s = properties[properties_array_index];
    let dt = sim_params.delta_time;
SEAT
    // Its emitter's pull, gravity, and the air's drag toward its wind.
    particle.velocity += fx_turn(turn, s.pull.xyz) * (sized * dt);
    particle.velocity += (s.air.xyz - particle.velocity) * (1.0 - exp(-s.air.w * dt)) - vec3(0.0, 9.81 * s.shown.w * dt, 0.0);
    let through = clamp(particle.age / particle.lifetime, 0.0, 1.0);
    let wide = fx_ways(s.size_t, through);
    particle.size = mix(mix(mix(s.size_v.x, s.size_v.y, wide.x), s.size_v.z, wide.y), s.size_v.w, wide.z) * sized;
    if (s.card.x > 0.0) {
        particle.size *= clamp(particle.age / s.card.x, 0.0, 1.0);
    }
    if (s.card.y > 0.0) {
        particle.size *= clamp((particle.lifetime - particle.age) / s.card.y, 0.0, 1.0);
    }
    let hue = fx_ways(s.color_t0, through);
    let late = fx_ways(s.color_t1, through);
    let half_way = clamp((through - s.color_t0.w) / max(s.color_t1.x - s.color_t0.w, 1e-5), 0.0, 1.0);
    let first = mix(mix(mix(s.color_0, s.color_1, hue.x), s.color_2, hue.y), s.color_3, hue.z);
    particle.hdr_color = mix(mix(mix(mix(first, s.color_4, half_way), s.color_5, late.x), s.color_6, late.y), s.color_7, late.z);
    if (s.pull.w > 0.5) {
        particle.position += to - particle.f32x4_2.xyz;
    }
    particle.f32x4_2 = vec4(to, particle.f32x4_2.w + s.angle.z * dt);
    // The render stage reads no properties: what it needs travels with each particle.
    particle.f32x4_0 = s.fog;
    particle.f32x4_1 = vec4(s.place.xyz, s.shown.z);
    particle.f32x2_0 = s.shown.xy;
    particle.f32x2_1.y = s.card.z * sized;
WORDS
}
