{
    let s = properties[properties_array_index];
    let dt = sim_params.delta_time;
    // Gravity, and the air's drag toward the wind.
    particle.velocity += (s.wind.xyz - particle.velocity) * (1.0 - exp(-s.wind.w * dt)) - vec3(0.0, 9.81 * dt, 0.0);
    // Back in the water.
    if (particle.position.y < 0.0 && particle.velocity.y < 0.0) {
        is_alive = false;
    }
    let left = 1.0 - particle.age / particle.lifetime;
    particle.hdr_color = vec4(s.light.rgb, s.light.a * s.look.z * smoothstep(0.0, 0.05, particle.age) * smoothstep(0.0, 0.3, left));
    particle.f32x4_0 = s.fog;
}
