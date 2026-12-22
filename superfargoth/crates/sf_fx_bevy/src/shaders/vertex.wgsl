{
    // Particles count from the anchor, the entity stands at the emitter's place.
    position = particle.position - particle.f32x4_1.xyz;
    let to_eye = get_camera_position_effect_space() - position;
    let far = max(length(to_eye), 0.01);
    // Never thinner than a pixel: it fades instead, so far sparks do not flicker. Gone right before the eye.
    let pixel = 2.0 * far / max(view.clip_from_view[1][1] * view.main_pass_viewport.w, 1.0);
    let thin = max(particle.size, pixel);
    let kept = particle.size / thin;
    // Lit: 1 nit of what the light makes of its colour. Glowing: as bright on screen as asked, and its own nits.
    color = vec4(color.rgb * (particle.f32x2_0.y + particle.f32x2_0.x * view.exposure), color.a * kept * smoothstep(0.3, 1.2, far / thin));
FACING
}
