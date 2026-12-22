{
    let q = uv * 2.0 - 1.0;
    let body = max(1.0 - dot(q, q), 0.0);
    // Height over the pool (the effect is only ever turned about the vertical): no hard line where the card meets the water.
    let high = particle.position.y + particle.size * ((uv.x - 0.5) * view.world_from_view[0].y + (0.5 - uv.y) * view.world_from_view[1].y);
    let turn = particle.f32_0 * 6.2831853;
    let torn = vec2(q.x * cos(turn) - q.y * sin(turn), q.x * sin(turn) + q.y * cos(turn));
    let wisps = spray_noise(torn * 1.6 + particle.f32_0 * 97.0 + particle.age * 0.15) * 0.65 + spray_noise(torn * 4.1 - particle.age * 0.25) * 0.35;
    color.a *= body * body * smoothstep(0.15, 0.85, wisps) * 1.6 * smoothstep(0.0, 0.3 * particle.size, high);
    // The same fog as every translucent, at this pixel and its own distance.
    let fog = particle_fog_pixel(particle.f32x4_0, in.position);
    color = vec4(color.rgb * fog.a + fog.rgb, color.a);
}
