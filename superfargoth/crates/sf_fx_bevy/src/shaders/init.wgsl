{
    // A slot that is born again takes another path (the template's seed is the slot's alone).
    seed = pcg_hash(seed ^ (particle_counter * 2654435769u));
    let s = properties[properties_array_index];
SEAT
    let around = 6.2831853 * frand();
    let ring = vec3(cos(around), 0.0, sin(around));
    // Shapes (`Shape`), +Y being the direction: 0 a ball outward, 1 a disc outward, 2 a cone from a disc, 3 a box along the direction,
    // 4 a box, tilted from it and turned round it.
    var at = vec3(0.0);
    var way = vec3(0.0, 1.0, 0.0);
    if (s.shape.w < 0.5) {
        let up = 2.0 * frand() - 1.0;
        way = ring * sqrt(max(1.0 - up * up, 0.0)) + vec3(0.0, up, 0.0);
        at = way * s.shape.xyz * pow(frand(), 1.0 / 3.0);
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
        if (s.shape.w > 3.5) {
            let tilt = mix(s.aim.x, s.aim.y, frand());
            let round = mix(s.aim.z, s.aim.w, frand());
            way = vec3(sin(tilt) * cos(round), cos(tilt), -sin(tilt) * sin(round));
        }
    }
    // Spread over the way it went since the last frame, so that a fast one leaves no clumps.
    let clings = s.pull.w > 0.5;
    particle.position = select(mix(was, to, frand()), to, clings) + fx_turn(turn, at) * sized;
    particle.velocity = fx_turn(turn, way) * mix(s.born.x, s.born.y, frand()) * sized;
    particle.age = 0.0;
    particle.lifetime = max(mix(s.born.z, s.born.w, frand()), 1e-3);
    particle.f32x4_2 = vec4(to, mix(s.angle.x, s.angle.y, frand()));
    particle.f32x2_1 = vec2(f32(seat), 0.0);
    if (warm) {
        // Of those that live at one moment, a life twice as long is there twice as often; any part of it may have passed.
        particle.lifetime = max(sqrt(mix(s.born.z * s.born.z, s.born.w * s.born.w, frand())), 1e-3);
        particle.age = frand() * particle.lifetime;
        let falls = vec3(0.0, -9.81 * s.shown.w, 0.0);
        let flown = fx_flown(particle.velocity, fx_turn(turn, s.pull.xyz) * sized + falls, s.air, particle.age);
        particle.position += flown[0];
        particle.velocity = flown[1];
        particle.f32x4_2.w += s.angle.z * particle.age;
    }
LANDING
    // The update that follows in the same frame writes these.
    particle.size = 0.0;
    particle.hdr_color = vec4(0.0);
    particle.f32x4_0 = vec4(0.0);
    particle.f32x4_1 = vec4(0.0);
    particle.f32x2_0 = vec2(0.0);
WORDS
}
