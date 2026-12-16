{
    // A slot that is born again takes another path (the template's seed is the slot's alone).
    seed = pcg_hash(seed ^ (particle_counter * 2654435769u));
    let s = properties[properties_array_index];
    let high = s.shape.y;
    let time = max(s.shape.w, 0.05);
    let forward = s.shape.z / time;
    let landing = 2.0 * high / time;
    let across = (frand() - 0.5) * s.shape.x;
    let jitter = frand3() * 2.0 - 1.0;
    if (frand() < 0.4) {
        // Torn off the sheet on its way down: more of them the farther it has fallen.
        let t = time * mix(0.3, 1.0, sqrt(frand()));
        let down = t / time;
        particle.position = vec3(across, high * (1.0 - down * down), s.shape.z * (down - 1.0)) + jitter * 0.05;
        particle.velocity = vec3(0.0, -landing * down * 0.8, forward) + jitter * vec3(0.12, 0.1, 0.16) * landing * down + vec3(0.0, 0.0, 0.08 * landing * down);
    } else {
        // Thrown up where it lands: most stay low, a few go high.
        let up = landing * mix(0.12, 0.5, pow(frand(), 2.0));
        particle.position = vec3(across, 0.03, jitter.z * (0.15 + 0.1 * forward));
        particle.velocity = vec3(jitter.x * 0.6 * up, up, (jitter.y * 0.6 + 0.35) * up + 0.2 * forward);
    }
    particle.age = 0.0;
    particle.lifetime = s.look.y * mix(0.6, 1.4, frand());
    particle.size = s.look.x * mix(0.5, 1.5, pow(frand(), 2.0));
    particle.hdr_color = vec4(0.0);
    particle.f32x4_0 = vec4(0.0);
}
