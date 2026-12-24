{
    // Premultiplied. Light it adds only passes through the fog; as far as it covers, the fog's own light lies before it.
    let fog = particle_fog_pixel(particle.f32x4_0, in.position);
    let cover = particle.f32x3_1.x;
    color = vec4((color.rgb * fog.a + fog.rgb * cover) * color.a, color.a * cover);
}
