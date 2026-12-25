    // A streak is thin: one look at the fog, at its middle.
    color = vec4(fx_fogged(color.rgb, particle_fog_point(particle.f32x4_0, transform_position_simulation_to_clip(position), far)), color.a);
