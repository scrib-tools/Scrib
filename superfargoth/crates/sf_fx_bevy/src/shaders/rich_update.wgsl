    // `erode`, `core`, `cover` for the fragment stage; whether there is a core.
    particle.f32x4_3 = vec4(s.erode.xy * sized, s.erode.zw);
    particle.f32x3_0 = s.core.xyz;
    particle.f32x3_1 = vec3(s.core.w, particle.f32x3_1.y, s.card.w);
