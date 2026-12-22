{
    // A slot that is born again takes another path (the template's seed is the slot's alone).
    seed = pcg_hash(seed ^ (particle_counter * 2654435769u));
    let s = properties[properties_array_index];
    let around = 6.2831853 * frand();
    let ring = vec3(cos(around), 0.0, sin(around));
    // Shapes (`Shape`), +Y being the direction: 0 a ball outward, 1 a disc outward, 2 a cone from a disc, 3 a box along the direction.
    var at = vec3(0.0);
    var way = vec3(0.0, 1.0, 0.0);
    if (s.shape.w < 0.5) {
        let up = 2.0 * frand() - 1.0;
        way = ring * sqrt(max(1.0 - up * up, 0.0)) + vec3(0.0, up, 0.0);
        at = way * s.shape.x * pow(frand(), 1.0 / 3.0);
    } else if (s.shape.w < 1.5) {
        way = ring;
        at = ring * s.shape.x * sqrt(frand());
    } else if (s.shape.w < 2.5) {
        at = ring * s.shape.x * sqrt(frand());
        // As many to each part of the cap the angle opens.
        let up = mix(1.0, cos(s.shape.y), frand());
        let aside = 6.2831853 * frand();
        way = vec3(cos(aside), 0.0, sin(aside)) * sqrt(max(1.0 - up * up, 0.0)) + vec3(0.0, up, 0.0);
    } else {
        at = (frand3() * 2.0 - 1.0) * s.shape.xyz;
    }
    // Spread over the way it went since the last frame, so that a fast one leaves no clumps.
    particle.position = mix(s.last.xyz, s.place.xyz, frand()) + fx_turn(s.turn, at);
    particle.velocity = fx_turn(s.turn, way) * mix(s.born.x, s.born.y, frand());
    particle.age = 0.0;
    particle.lifetime = max(mix(s.born.z, s.born.w, frand()), 1e-3);
    // The update that follows in the same frame writes these.
    particle.size = 0.0;
    particle.hdr_color = vec4(0.0);
    particle.f32x4_0 = vec4(0.0);
    particle.f32x4_1 = vec4(0.0);
    particle.f32x2_0 = vec2(0.0);
}
