{
    seed = pcg_hash(seed ^ (particle_counter * 2654435769u));
    let s = properties[properties_array_index];
    let landing = 2.0 * s.shape.y / max(s.shape.w, 0.05);
    let jitter = frand3() * 2.0 - 1.0;
    particle.position = vec3((frand() - 0.5) * s.shape.x, 0.15 * s.look.x, (0.25 + 0.2 * jitter.z) * s.look.x);
    // The air's drag (wind.w) stops it after `velocity / drag` metres: it stands at the height the look asks for.
    let up = s.look.w * s.wind.w * mix(0.35, 1.0, frand());
    particle.velocity = vec3(jitter.x * 0.12 * landing, up, (0.15 + 0.15 * jitter.y) * landing);
    particle.age = 0.0;
    particle.lifetime = s.look.y * mix(0.7, 1.3, frand());
    particle.size = s.look.x * 0.5;
    particle.f32_0 = frand();
    particle.hdr_color = vec4(0.0);
    particle.f32x4_0 = vec4(0.0);
}
