{
    // A card can be metres wide: the fog at this pixel.
    color = vec4(fx_fogged(color.rgb, particle_fog_pixel(particle.f32x4_0, in.position)), color.a);
}
